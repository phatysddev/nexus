use super::*;
use crate::config::{Config, NexusPaths};
use crate::scheduler::EventEmitter;
use std::sync::Arc;
use std::time::{Duration, Instant};
use wiremock::MockServer;

const WARMUP: usize = 40;
const SAMPLES: usize = 500;
const THREAD: &str = "visual-benchmark";

struct SilentEvents;

impl EventEmitter for SilentEvents {
    fn emit(&self, _: RuntimeEvent<'_>) {}

    fn notify(&self, _: &str, _: &str) -> Result<(), String> {
        Ok(())
    }
}

fn report(label: &str, mut samples: Vec<Duration>) {
    samples.sort_unstable();
    let ms = |percentile: usize| {
        samples[(samples.len() * percentile).div_ceil(100) - 1].as_secs_f64() * 1000.0
    };
    println!(
        "{label} | p50={:.3} ms | p95={:.3} ms | n={}",
        ms(50),
        ms(95),
        samples.len()
    );
}

fn message(db: &Database, thread: &str, role: &str, content: &str, metadata: &Value) {
    db.append_chat_message(&NewChatMessage {
        thread_id: thread,
        role,
        content,
        metadata,
        agent_id: None,
        model_id: None,
        title_hint: None,
        project_id: None,
        now: 1,
    })
    .unwrap();
}

fn seed_thread(runtime: &NexusRuntime) -> Value {
    let db = runtime.db.lock().unwrap();
    let artifact_path = runtime.paths().artifacts_dir().join("fixture.png");
    std::fs::write(
        &artifact_path,
        super::super::image_sanitizer::tests::minimal_png(32, 32, false),
    )
    .unwrap();
    let variants: Vec<_> = (0..6)
        .map(|index| {
            let id = format!("art-fixture-{index}");
            db.insert_artifact(NewArtifact {
                id: id.clone(),
                run_id: "var-fixture".into(),
                agent_id: "benchmark-artist".into(),
                kind: "variant".into(),
                parent_artifact_id: None,
                edited_from: None,
                variant_index: index,
                file_path: artifact_path.display().to_string(),
                prompt_used: "Create a pixel art landscape".into(),
                provider: "openai".into(),
                model: "openai/mock-image".into(),
                reference_ids_json: "[]".into(),
                cost_usd: 0.0,
            })
            .unwrap();
            json!({ "artifactId": id, "filePath": artifact_path, "variantIndex": index })
        })
        .collect();
    let visual = json!({
        "sourcePrompt": "Create a pixel art landscape",
        "variants": variants,
    });
    for _ in 0..250 {
        message(&db, THREAD, "user", "Can you elaborate?", &json!({}));
        message(
            &db,
            THREAD,
            "assistant",
            "Previous conversation text",
            &json!({}),
        );
    }
    message(&db, THREAD, "assistant", "Generated 6 images.", &visual);
    for _ in 0..3 {
        message(&db, THREAD, "assistant", "Other recent turn", &json!({}));
    }
    visual
}

fn measure_context(runtime: &NexusRuntime, label: &str, input: &ChatInput) {
    let mut samples = Vec::with_capacity(SAMPLES);
    for iteration in 0..WARMUP + SAMPLES {
        let start = Instant::now();
        let recent = runtime.recent_visual_context(input).unwrap();
        let elapsed = start.elapsed();
        if input.active_artifact_id.is_some() {
            assert_eq!(recent.len(), 6);
            assert!(recent.iter().any(|item| item.is_active_selection));
        } else {
            assert!(recent.is_empty());
        }
        if iteration >= WARMUP {
            samples.push(elapsed);
        }
    }
    report(label, samples);
}

async fn measure_hi(runtime: &NexusRuntime, label: &str) {
    let input = ChatInput {
        conversation_id: "empty-thread".into(),
        ..Default::default()
    };
    let mut samples = Vec::with_capacity(SAMPLES);
    for iteration in 0..WARMUP + SAMPLES {
        let start = Instant::now();
        let cfg = Config::load(runtime.paths().clone()).unwrap();
        let recent = runtime.recent_visual_context(&input).unwrap();
        let route = runtime
            .decide_agent_route("hi", None, true, false, &cfg, (true, &recent))
            .await;
        let elapsed = start.elapsed();
        assert!(recent.is_empty());
        assert_eq!(route.source, RoutingSource::GeneralFallback);
        assert_eq!(
            route.user_intent,
            Some(crate::services::UserIntent::GeneralConversation)
        );
        assert!(route.reason.starts_with("Fast path"));
        assert_eq!(route.candidate_count, 0);
        assert!(route.decision_model_used.is_none());
        if iteration >= WARMUP {
            samples.push(elapsed);
        }
    }
    report(label, samples);
}

#[tokio::test]
#[ignore = "manual latency benchmark; run with --ignored --nocapture"]
async fn benchmark_visual_context_and_hi_routing() {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let paths = NexusPaths::from_root(dir.path());
    paths.ensure_dirs().unwrap();
    std::fs::write(
        paths.agents_dir().join("pixel-gen-style.md"),
        "---\nname: pixel-gen-style\ndescription: Pixel art generator.\narchetype: generative\ntier: imageGen\nauto_route_enabled: true\n---\nPixel art prompt",
    )
    .unwrap();
    std::fs::write(
        paths.config_file(),
        json!({
            "providers": {"openai": {"baseUrl": server.uri(), "apiKey": "test-credential"}},
            "models": {"triage": "openai/mock-decision"}
        })
        .to_string(),
    )
    .unwrap();
    let runtime = NexusRuntime::at(paths, Arc::new(SilentEvents)).unwrap();
    let visual = seed_thread(&runtime);
    let input = ChatInput {
        conversation_id: THREAD.into(),
        active_artifact_id: Some("art-fixture-5".into()),
        ..Default::default()
    };
    measure_context(
        &runtime,
        "SQLite context (504 messages, 6 variants)",
        &input,
    );
    let approval_thread = "approval-visual-benchmark";
    {
        let db = runtime.db.lock().unwrap();
        message(
            &db,
            approval_thread,
            "assistant",
            "Generated 6 images.",
            &visual,
        );
        let preview = format!("data:image/png;base64,{}", "A".repeat(1024 * 1024));
        let approval = json!({
            "pendingApprovals": [{
                "payloadJson": json!({ "images": [{ "previewDataUrl": preview }] }).to_string(),
            }],
        });
        for _ in 0..3 {
            message(
                &db,
                approval_thread,
                "assistant",
                "Paused for approval.",
                &approval,
            );
        }
    }
    measure_context(
        &runtime,
        "SQLite context (3 × 1 MiB approval previews)",
        &ChatInput {
            conversation_id: approval_thread.into(),
            active_artifact_id: input.active_artifact_id.clone(),
            ..Default::default()
        },
    );
    for meta in [visual, json!({}), json!({}), json!({})] {
        runtime.record_temporary_visual_turn(THREAD, &meta);
    }
    measure_context(
        &runtime,
        "Temporary Chat context (6 variants)",
        &ChatInput {
            temporary: true,
            ..input
        },
    );
    measure_hi(&runtime, "hi (seeded agent catalog)").await;
    for index in 0..40 {
        std::fs::write(
            runtime.paths().agents_dir().join(format!("catalog-{index}.md")),
            "---\nenabled: true\nauto_route_enabled: true\nrouting_tags: ['design', 'catalog', 'production']\n---\nCatalog and product design agent.",
        ).unwrap();
    }
    measure_hi(&runtime, "hi (seeded catalog + 40 agents)").await;
    let requests = server.received_requests().await.unwrap();
    println!(
        "HTTP calls to mock provider (including Decision Model): {}",
        requests.len()
    );
    assert!(requests.is_empty());
}
