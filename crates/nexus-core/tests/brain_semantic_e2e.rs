use std::collections::BTreeMap;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use nexus_core::NexusRuntime;
use nexus_core::config::{
    EmbeddingProvider, MemoryConfig, NexusConfig, NexusPaths, ProviderConfig,
};
use nexus_core::db::Database;
use nexus_core::domain::brain::{BrainMatchMode, BrainScope};
use nexus_core::domain::project::{SaveProjectInput, WorkspaceAccess};
use nexus_core::domain::task::{PlanAndDispatchInput, TaskPriority};
use nexus_core::providers::Router;
use nexus_core::scheduler::{EventEmitter, RuntimeEvent};
use nexus_core::services::{ChatInput, SearchBrainInput};
use nexus_core::storage::brain_index::{
    chunk_markdown, reindex_all_brain, search_brain, sync_brain_index,
};
use nexus_core::storage::brain_store::Brain;
use nexus_core::storage::brain_watcher::{BrainWatcherHandle, should_ignore_brain_path};
use serde_json::json;
use tempfile::TempDir;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

#[derive(Default)]
struct RecordingEvents {
    brain_updates: Mutex<Vec<usize>>,
}

impl EventEmitter for RecordingEvents {
    fn emit(&self, event: RuntimeEvent<'_>) {
        if let RuntimeEvent::BrainIndexUpdated(report) = event {
            self.brain_updates
                .lock()
                .unwrap()
                .push(report.status.indexed_files);
        }
    }
    fn notify(&self, _title: &str, _body: &str) -> Result<(), String> {
        Ok(())
    }
}

fn test_http() -> reqwest::Client {
    reqwest::Client::builder().no_proxy().build().unwrap()
}

fn mock_ollama_config(ollama_uri: &str) -> NexusConfig {
    let mut cfg = NexusConfig::default();
    cfg.providers.insert(
        "ollama".into(),
        ProviderConfig {
            base_url: Some(ollama_uri.to_string()),
            enabled: Some(true),
            ..Default::default()
        },
    );
    cfg.memory.embedding_provider = EmbeddingProvider::Ollama;
    cfg.memory.embedding_model = Some("nomic-embed-text".into());
    cfg.memory.min_score = 0.25;
    cfg
}

#[test]
fn markdown_chunking_is_heading_aware_and_respects_overlap_and_code_fences() {
    let md = "\
# Game Art Bible

Intro paragraph explaining the project overview.

## Visual Style
```bash
# not a heading inside code fence
echo \"pixel art\"
```
Use 32x32 sprites with crisp 1px outlines and top-left lighting.

## Palette
Primary colours: deep indigo, warm gold, moss green.
";

    let chunks = chunk_markdown(md, 1200, 200);
    assert_eq!(chunks.len(), 3);
    assert_eq!(chunks[0].heading, "Game Art Bible");
    assert_eq!(chunks[1].heading, "Game Art Bible > Visual Style");
    assert!(
        chunks[1]
            .content
            .contains("# not a heading inside code fence")
    );
    assert_eq!(chunks[2].heading, "Game Art Bible > Palette");

    // Oversized section splitting with overlap and Unicode safety.
    let long = format!(
        "# Thai Notes\n\n{}",
        "สวัสดีครับ NEXUS Semantic Brain ทดสอบการแบ่งข้อความภาษาไทย ".repeat(12)
    );
    let split = chunk_markdown(&long, 120, 30);
    assert!(
        split.len() >= 3,
        "expected multiple chunks, got {}",
        split.len()
    );
    for c in &split {
        assert_eq!(c.heading, "Thai Notes");
        assert!(!c.content.is_empty());
        assert!(c.token_estimate >= 1);
    }
    let tail_of_first: String = split[0]
        .content
        .chars()
        .rev()
        .take(15)
        .collect::<Vec<_>>()
        .into_iter()
        .rev()
        .collect();
    assert!(
        split[1].content.contains(&tail_of_first),
        "expected overlap '{}' in '{}'",
        tail_of_first,
        split[1].content
    );
}

#[tokio::test]
async fn incremental_sync_skips_unchanged_cleans_deleted_and_rebuilds_on_dim_mismatch() {
    let dir = TempDir::new().unwrap();
    let brain = Brain::new(dir.path().join("brain"));
    brain.ensure_defaults().unwrap();
    brain
        .write("profile.md", "# Profile\nDeveloper notes.")
        .unwrap();
    brain
        .write(
            "projects/game-art-bible.md",
            "# Game Art Bible\nPixel art sprite guidelines.",
        )
        .unwrap();
    brain
        .write(
            "personal/rust-notes.md",
            "# Rust\nMemory safety and zero-cost abstractions.",
        )
        .unwrap();

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embedding": [1.0, 0.0, 0.0]
        })))
        .mount(&server)
        .await;

    let cfg = mock_ollama_config(&server.uri());
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let router = Router::with_http_client(test_http(), cfg.clone(), BTreeMap::new(), db.clone());

    let r1 = sync_brain_index(&brain, &db, &router, &cfg, false)
        .await
        .unwrap();
    assert_eq!(r1.files_scanned, 3);
    assert_eq!(r1.files_updated, 3);
    assert_eq!(r1.status.embedding_dim, Some(3));
    assert!(r1.status.vector_chunks > 0);

    // Second sync with no changes skips every file.
    let r2 = sync_brain_index(&brain, &db, &router, &cfg, false)
        .await
        .unwrap();
    assert_eq!(r2.files_updated, 0);
    assert_eq!(r2.files_skipped, 3);
    assert!(!r2.vector_rebuilt);

    // Delete file and confirm stale chunks/vectors/FTS entries are cleaned up.
    brain.delete("personal/rust-notes.md").unwrap();
    let r3 = sync_brain_index(&brain, &db, &router, &cfg, false)
        .await
        .unwrap();
    assert_eq!(r3.files_removed, 1);
    assert_eq!(r3.status.indexed_files, 2);

    // Switch embedding dimension from 3 -> 4 and edit one file; automatic vec0 rebuild happens.
    server.reset().await;
    Mock::given(method("POST"))
        .and(path("/api/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embedding": [0.5, 0.5, 0.0, 0.7]
        })))
        .mount(&server)
        .await;

    brain
        .write(
            "personal/new-doc.md",
            "# Updated\nNew 4D embedding vector doc.",
        )
        .unwrap();
    let r4 = sync_brain_index(&brain, &db, &router, &cfg, false)
        .await
        .unwrap();
    assert!(
        r4.vector_rebuilt,
        "expected dimension mismatch to rebuild vec0"
    );
    assert_eq!(r4.status.embedding_dim, Some(4));
    assert_eq!(r4.status.indexed_files, 3);
    assert_eq!(r4.status.vector_chunks, r4.status.indexed_chunks);
}

#[tokio::test]
async fn hybrid_rrf_ranking_and_scope_filtering() {
    let dir = TempDir::new().unwrap();
    let brain = Brain::new(dir.path().join("brain"));
    brain.ensure_defaults().unwrap();
    brain
        .write(
            "personal/coffee.md",
            "# Coffee\nI drink single-origin pour-over espresso every morning.",
        )
        .unwrap();
    brain
        .write(
            "agents/coffee-bot.md",
            "# Coffee Agent\nAutomated espresso timer and roast tracker.",
        )
        .unwrap();
    brain
        .write(
            "projects/quantum.md",
            "# Quantum\nUnrelated physics notes about photons.",
        )
        .unwrap();

    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/embeddings"))
        .respond_with(|req: &wiremock::Request| {
            let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let prompt = body["prompt"].as_str().unwrap_or("");
            let vec = if prompt.to_lowercase().contains("espresso")
                || prompt.to_lowercase().contains("coffee")
            {
                vec![0.95, 0.05, 0.0]
            } else {
                vec![0.0, 0.0, 1.0]
            };
            ResponseTemplate::new(200).set_body_json(json!({ "embedding": vec }))
        })
        .mount(&server)
        .await;

    let cfg = mock_ollama_config(&server.uri());
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let router = Router::with_http_client(test_http(), cfg.clone(), BTreeMap::new(), db.clone());

    reindex_all_brain(&brain, &db, &router, &cfg, false)
        .await
        .unwrap();

    let all_hits = search_brain(&db, &router, &cfg, "espresso", None, Some(5), false)
        .await
        .unwrap();
    assert!(!all_hits.is_empty());
    assert!(
        all_hits
            .iter()
            .any(|h| h.match_mode == BrainMatchMode::Hybrid),
        "expected Hybrid match mode in {all_hits:?}"
    );
    assert!(
        all_hits
            .iter()
            .all(|h| h.file_path != "projects/quantum.md"),
        "orthogonal unrelated vector should be filtered out"
    );

    let personal_only = search_brain(
        &db,
        &router,
        &cfg,
        "espresso",
        Some(&[BrainScope::Personal]),
        Some(5),
        false,
    )
    .await
    .unwrap();
    assert_eq!(personal_only.len(), 1);
    assert_eq!(personal_only[0].file_path, "personal/coffee.md");
    assert_eq!(personal_only[0].scope, BrainScope::Personal);

    let agents_only = search_brain(
        &db,
        &router,
        &cfg,
        "espresso",
        Some(&[BrainScope::Agents]),
        Some(5),
        false,
    )
    .await
    .unwrap();
    assert_eq!(agents_only.len(), 1);
    assert_eq!(agents_only[0].file_path, "agents/coffee-bot.md");
}

#[tokio::test]
async fn privacy_local_only_never_calls_cloud_and_falls_back_to_fts5() {
    let dir = TempDir::new().unwrap();
    let brain = Brain::new(dir.path().join("brain"));
    brain.ensure_defaults().unwrap();
    brain
        .write(
            "personal/billing.md",
            "# Billing\nMonthly software subscriptions include GitHub Copilot and Notion.",
        )
        .unwrap();

    let cloud_mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "embedding": [0.1, 0.2, 0.3] }],
            "usage": { "prompt_tokens": 10 }
        })))
        .expect(0)
        .mount(&cloud_mock)
        .await;

    let mut cfg = NexusConfig::default();
    cfg.privacy.local_only_requests = true;
    cfg.providers.insert(
        "openai".into(),
        ProviderConfig {
            base_url: Some(cloud_mock.uri()),
            enabled: Some(true),
            ..Default::default()
        },
    );
    // Point Ollama to an unreachable port with disabled=false so fallback to FTS5 triggers.
    cfg.providers.insert(
        "ollama".into(),
        ProviderConfig {
            base_url: Some("http://127.0.0.1:9".into()),
            enabled: Some(true),
            ..Default::default()
        },
    );
    // Even if user previously selected OpenAI embeddings, localOnlyRequests must block it.
    cfg.memory.embedding_provider = EmbeddingProvider::Openai;

    let keys = BTreeMap::from([("openai".into(), "sk-test-12345678".into())]);
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let router = Router::with_http_client(test_http(), cfg.clone(), keys, db.clone());

    let report = sync_brain_index(&brain, &db, &router, &cfg, false)
        .await
        .unwrap();
    assert_eq!(report.status.active_source, "FTS5 fallback");
    assert_eq!(report.status.vector_chunks, 0);

    let hits = search_brain(&db, &router, &cfg, "GitHub Copilot", None, Some(5), false)
        .await
        .unwrap();
    assert!(!hits.is_empty());
    assert_eq!(hits[0].file_path, "personal/billing.md");
    assert_eq!(hits[0].match_mode, BrainMatchMode::Keyword);
}

#[tokio::test]
async fn cloud_embedding_records_api_usage_for_budget_tracking() {
    let dir = TempDir::new().unwrap();
    let brain = Brain::new(dir.path().join("brain"));
    brain.ensure_defaults().unwrap();
    brain
        .write(
            "personal/cloud-note.md",
            "# Cloud Note\nEmbedding usage tracking fixture.",
        )
        .unwrap();

    let openai_mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/embeddings"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "data": [{ "embedding": [0.25, 0.75, 0.5] }],
            "usage": { "prompt_tokens": 250000, "total_tokens": 250000 }
        })))
        .mount(&openai_mock)
        .await;

    let mut cfg = NexusConfig::default();
    cfg.privacy.local_only_requests = false;
    cfg.privacy.cloud_model_usage = true;
    cfg.memory = MemoryConfig {
        embedding_provider: EmbeddingProvider::Openai,
        embedding_model: Some("openai/text-embedding-3-small".into()),
        ..Default::default()
    };
    cfg.providers.insert(
        "openai".into(),
        ProviderConfig {
            base_url: Some(openai_mock.uri()),
            enabled: Some(true),
            ..Default::default()
        },
    );

    let keys = BTreeMap::from([("openai".into(), "sk-test-openai-key-123".into())]);
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let router = Router::with_http_client(test_http(), cfg.clone(), keys, db.clone());

    let report = sync_brain_index(&brain, &db, &router, &cfg, false)
        .await
        .unwrap();
    assert_eq!(report.status.active_source, "OpenAI");

    let guard = db.lock().unwrap();
    let status = guard.budget_status("openai", &cfg.budget).unwrap();
    assert!(status.spent_usd > 0.0, "expected embedding spend logged");
    let recent = guard.recent_usage(5).unwrap();
    assert!(
        recent
            .iter()
            .any(|r| r.kind == "embedding" && r.provider == "openai")
    );
}

#[tokio::test]
async fn gemini_embedding_logs_usage_while_cloud_model_usage_false_blocks_and_max_tokens_caps() {
    let dir = TempDir::new().unwrap();
    let brain = Brain::new(dir.path().join("brain"));
    brain
        .write(
            "personal/alpha.md",
            &format!("# Alpha\nNEXUS architecture {}", "details ".repeat(110)),
        )
        .unwrap();
    brain
        .write(
            "personal/beta.md",
            &format!("# Beta\nNEXUS architecture {}", "notes ".repeat(110)),
        )
        .unwrap();

    let gemini_mock = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/models/text-embedding-004:embedContent"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "embedding": { "values": [0.4, 0.6, 0.2] },
            "usageMetadata": { "promptTokenCount": 200000 }
        })))
        .mount(&gemini_mock)
        .await;

    let mut cfg = NexusConfig::default();
    cfg.privacy.cloud_model_usage = true;
    cfg.privacy.local_only_requests = false;
    cfg.memory = MemoryConfig {
        embedding_provider: EmbeddingProvider::Gemini,
        embedding_model: Some("gemini/text-embedding-004".into()),
        max_context_tokens: 280,
        ..Default::default()
    };
    cfg.providers.insert(
        "gemini".into(),
        ProviderConfig {
            base_url: Some(gemini_mock.uri()),
            enabled: Some(true),
            ..Default::default()
        },
    );

    let keys = BTreeMap::from([("gemini".into(), "AIzaTestGeminiKey123456".into())]);
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let router = Router::with_http_client(test_http(), cfg.clone(), keys.clone(), db.clone());

    let report = sync_brain_index(&brain, &db, &router, &cfg, false)
        .await
        .unwrap();
    assert_eq!(report.status.active_source, "Gemini");

    {
        let guard = db.lock().unwrap();
        let status = guard.budget_status("gemini", &cfg.budget).unwrap();
        assert!(
            status.spent_usd > 0.0,
            "expected Gemini embedding spend logged"
        );
        let recent = guard.recent_usage(5).unwrap();
        assert!(
            recent
                .iter()
                .any(|r| r.kind == "embedding" && r.provider == "gemini")
        );
    }

    // maxContextTokens caps returned chunks to fit within budget (only 1 of the ~160-token chunks fits).
    let capped_hits = search_brain(
        &db,
        &router,
        &cfg,
        "NEXUS architecture",
        None,
        Some(5),
        false,
    )
    .await
    .unwrap();
    assert_eq!(capped_hits.len(), 1);

    // When cloudModelUsage == false, zero cloud embedding requests are permitted.
    gemini_mock.reset().await;
    Mock::given(method("POST"))
        .and(path("/models/text-embedding-004:embedContent"))
        .respond_with(ResponseTemplate::new(200))
        .expect(0)
        .mount(&gemini_mock)
        .await;

    cfg.privacy.cloud_model_usage = false;
    cfg.providers.insert(
        "ollama".into(),
        ProviderConfig {
            base_url: Some("http://127.0.0.1:9".into()),
            enabled: Some(true),
            ..Default::default()
        },
    );
    let restricted_router = Router::with_http_client(test_http(), cfg.clone(), keys, db.clone());
    let fts_hits = search_brain(
        &db,
        &restricted_router,
        &cfg,
        "NEXUS architecture",
        None,
        Some(5),
        false,
    )
    .await
    .unwrap();
    assert!(!fts_hits.is_empty());
    assert_eq!(fts_hits[0].match_mode, BrainMatchMode::Keyword);
}

#[tokio::test]
async fn notify_watcher_updates_index_on_create_modify_and_delete_while_ignoring_tmp() {
    let dir = TempDir::new().unwrap();
    let brain_root = dir.path().join("brain");
    let brain = Brain::new(&brain_root);
    brain.ensure_defaults().unwrap();

    assert!(should_ignore_brain_path(
        brain_root.join(".DS_Store").as_path()
    ));
    assert!(should_ignore_brain_path(
        brain_root.join("note.md.swp").as_path()
    ));
    assert!(should_ignore_brain_path(
        brain_root.join("draft.tmp").as_path()
    ));
    assert!(!should_ignore_brain_path(
        brain_root.join("personal/note.md").as_path()
    ));

    let cfg = NexusConfig {
        memory: MemoryConfig {
            semantic_search_enabled: false,
            ..Default::default()
        },
        ..Default::default()
    };
    let db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let router = Arc::new(Router::with_http_client(
        test_http(),
        cfg.clone(),
        BTreeMap::new(),
        db.clone(),
    ));

    sync_brain_index(&brain, &db, &router, &cfg, false)
        .await
        .unwrap();

    let running = Arc::new(AtomicBool::new(false));
    let sync_count = Arc::new(Mutex::new(0usize));
    let brain_c = brain.clone();
    let db_c = db.clone();
    let router_c = router.clone();
    let cfg_c = cfg.clone();
    let running_c = running.clone();
    let count_c = sync_count.clone();

    let _watcher = BrainWatcherHandle::start(
        brain_root.clone(),
        Duration::from_millis(120),
        running.clone(),
        move || {
            let brain = brain_c.clone();
            let db = db_c.clone();
            let router = router_c.clone();
            let cfg = cfg_c.clone();
            let count = count_c.clone();
            let running_val = running_c.load(Ordering::Relaxed);
            async move {
                if sync_brain_index(&brain, &db, &router, &cfg, running_val)
                    .await
                    .is_ok()
                {
                    *count.lock().unwrap() += 1;
                }
            }
        },
    )
    .unwrap();

    // Ignored temp file should not appear in brain_files.
    fs::write(brain_root.join("personal/ignore.tmp"), "temp").unwrap();

    // Create markdown file
    let note_path = brain_root.join("personal/watched.md");
    fs::write(&note_path, "# Watched\nInitial zebra keyword.").unwrap();

    let mut found_initial = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let hits = search_brain(&db, &router, &cfg, "zebra", None, Some(5), false)
            .await
            .unwrap();
        if !hits.is_empty() {
            found_initial = true;
            break;
        }
    }
    assert!(found_initial, "watcher did not index created file");

    // Modify markdown file
    fs::write(&note_path, "# Watched\nUpdated giraffe keyword.").unwrap();
    let mut found_updated = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let hits = search_brain(&db, &router, &cfg, "giraffe", None, Some(5), false)
            .await
            .unwrap();
        if !hits.is_empty() {
            found_updated = true;
            break;
        }
    }
    assert!(found_updated, "watcher did not re-index modified file");

    // Delete markdown file
    fs::remove_file(&note_path).unwrap();
    let mut removed = false;
    for _ in 0..30 {
        tokio::time::sleep(Duration::from_millis(100)).await;
        let hits = search_brain(&db, &router, &cfg, "giraffe", None, Some(5), false)
            .await
            .unwrap();
        if hits.is_empty() {
            removed = true;
            break;
        }
    }
    assert!(removed, "watcher did not remove deleted file from index");
    assert!(*sync_count.lock().unwrap() >= 3);
}

#[tokio::test]
async fn chat_and_planner_retrieve_targeted_memories_and_respect_temporary_mode() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/chat/completions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "choices": [{ "message": { "content": "You prefer Rust and 32x32 sprites." } }],
            "usage": { "prompt_tokens": 80, "completion_tokens": 12 }
        })))
        .mount(&server)
        .await;

    let dir = TempDir::new().unwrap();
    let config_json = json!({
        "models": {"primary": "openai/mock-chat", "planning": "openai/mock-plan"},
        "providers": {
            "openai": {
                "apiKey": "sk-test-openai-key-12345678",
                "baseUrl": server.uri(),
                "models": ["mock-chat", "mock-plan"]
            },
            "ollama": {
                "baseUrl": "http://127.0.0.1:9",
                "enabled": false
            }
        },
        "memory": {
            "semanticSearchEnabled": true,
            "embeddingProvider": "disabled"
        },
        "chat": {
            "enableBuiltinTools": false
        }
    });
    fs::create_dir_all(dir.path()).unwrap();
    fs::write(
        dir.path().join("config.jsonc"),
        serde_json::to_string_pretty(&config_json).unwrap(),
    )
    .unwrap();

    let events = Arc::new(RecordingEvents::default());
    let runtime = NexusRuntime::at(NexusPaths::from_root(dir.path()), events.clone()).unwrap();

    // Save a targeted memory note.
    runtime
        .save_memory(nexus_core::services::SaveMemoryInput {
            path: None,
            scope: Some("personal".into()),
            filename: Some("stack.md".into()),
            content: "# Tech Stack\nPreferred systems language is Rust with Tauri 2.".into(),
        })
        .unwrap();

    // Search via runtime API.
    let hits = runtime
        .search_brain(SearchBrainInput {
            query: "Rust Tauri".into(),
            scopes: None,
            top_k: Some(3),
        })
        .await
        .unwrap();
    assert!(!hits.is_empty());
    assert_eq!(hits[0].file_path, "personal/stack.md");

    // Newly saved Thai notes must be searchable without a manual re-index.
    runtime
        .save_memory(nexus_core::services::SaveMemoryInput {
            path: None,
            scope: Some("personal".into()),
            filename: Some("thai-coffee.md".into()),
            content: "NEXUS-BRAIN-E2E-01: ชอบดื่มกาแฟคั่วกลางแบบอเมริกาโน่เย็นไม่ใส่น้ำตาล ปกติดื่มตอน 9 โมงเช้า"
                .into(),
        })
        .unwrap();
    let thai_hits = runtime
        .search_brain(SearchBrainInput {
            query: "กาแฟ".into(),
            scopes: Some(vec![BrainScope::Personal]),
            top_k: Some(3),
        })
        .await
        .unwrap();
    assert!(
        thai_hits
            .iter()
            .any(|hit| hit.file_path == "personal/thai-coffee.md"),
        "incrementally saved Thai note was not immediately searchable: {thai_hits:?}"
    );

    // Chat in temporary mode: pulls targeted citation, writes zero messages/memories.
    let out = runtime
        .chat(ChatInput {
            conversation_id: "temp-conv".into(),
            messages: vec![nexus_core::providers::ChatMessage::user(
                "What language do I prefer with Tauri?",
            )],
            tier: None,
            model: None,
            temporary: true,
            local_only: false,
            auto_route: Some(false),
            agent_name: None,
            project_id: None,
            ..Default::default()
        })
        .await
        .unwrap();
    assert!(
        out.brain_citations
            .iter()
            .any(|c| c.file_path == "personal/stack.md"),
        "expected stack.md in citations: {:?}",
        out.brain_citations
    );

    // Planner uses semantic brain search as well.
    let repo_dir = dir.path().join("proovexa");
    fs::create_dir_all(repo_dir.join(".git")).unwrap();
    fs::write(repo_dir.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
    runtime
        .save_project(SaveProjectInput {
            id: Some("proovexa".into()),
            name: "Proovexa".into(),
            root_path: repo_dir.display().to_string(),
            default_access: Some(WorkspaceAccess::ReadOnly),
            permission_mode: None,
            description: Some("Rust Tauri security target".into()),
            brain_doc: None,
            linked_agents: None,
            create_brain_doc: Some(true),
        })
        .unwrap();
    runtime.reindex_brain().await.unwrap();
    assert!(
        !events.brain_updates.lock().unwrap().is_empty(),
        "expected BrainIndexUpdated event after reindex_brain"
    );

    let plan_res = runtime
        .plan_and_dispatch_goal(PlanAndDispatchInput {
            goal_prompt: "Run security audit on Rust Tauri stack".into(),
            project_id: Some("proovexa".into()),
            priority: Some(TaskPriority::High),
            synthetic: Some(true),
        })
        .await
        .unwrap();
    assert!(!plan_res.plan.brain_sources.is_empty());
}

#[tokio::test]
async fn thai_brain_keyword_trigram_and_zero_overlap_semantic_hybrid_search() {
    let note_body = "# Preferences\n\nNEXUS-BRAIN-E2E-01: ชอบดื่มกาแฟคั่วกลางแบบอเมริกาโน่เย็นไม่ใส่น้ำตาล ปกติดื่มตอน 9 โมงเช้า\n";
    let unrelated_body = "# Hardware\n\nNEXUS-BRAIN-E2E-02: MacBook Pro with a คีย์บอร์ดสวิตช์ tactile เสียงเบา for late-night work.\n";

    // --- 1. Pure FTS / Local-only mode (no embeddings) ---
    let fts_dir = TempDir::new().unwrap();
    let fts_brain = Brain::new(fts_dir.path().join("brain"));
    fts_brain.write("personal/coffee.md", note_body).unwrap();
    fts_brain
        .write("personal/hardware.md", unrelated_body)
        .unwrap();

    let mut fts_cfg = NexusConfig::default();
    fts_cfg.privacy.local_only_requests = true;
    fts_cfg.memory.semantic_search_enabled = true;
    fts_cfg.memory.embedding_provider = EmbeddingProvider::Ollama;
    fts_cfg.providers.insert(
        "ollama".into(),
        ProviderConfig {
            base_url: Some("http://127.0.0.1:9".into()),
            enabled: Some(true),
            ..Default::default()
        },
    );
    let fts_db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let fts_router = Arc::new(Router::with_http_client(
        test_http(),
        fts_cfg.clone(),
        BTreeMap::new(),
        fts_db.clone(),
    ));

    let fts_report = sync_brain_index(&fts_brain, &fts_db, &fts_router, &fts_cfg, false)
        .await
        .unwrap();
    assert_eq!(fts_report.status.vector_chunks, 0);
    assert_eq!(fts_report.status.active_source, "FTS5 fallback");
    assert!(
        fts_report.status.fallback_reason.is_some(),
        "expected honest fallback_reason when embeddings fail: {:?}",
        fts_report.status
    );

    for q in [
        "กาแฟ",
        "ฉันชอบกาแฟแบบไหน",
        "อเมริกาโน่เย็น",
        "คีย์บอร์ดสวิตช์",
        "NEXUS-BRAIN-E2E-01 กาแฟ",
    ] {
        let hits = search_brain(&fts_db, &fts_router, &fts_cfg, q, None, Some(5), true)
            .await
            .unwrap();
        assert_eq!(
            hits.len(),
            1,
            "expected Thai FTS hit for `{q}`, got {hits:?}"
        );
        let expected_path = if q == "คีย์บอร์ดสวิตช์" {
            "personal/hardware.md"
        } else {
            "personal/coffee.md"
        };
        assert_eq!(hits[0].file_path, expected_path);
        assert_eq!(hits[0].match_mode, BrainMatchMode::Keyword);
    }

    // Wrong exact identifier must return 0 hits.
    let bad_id = search_brain(
        &fts_db,
        &fts_router,
        &fts_cfg,
        "NEXUS-BRAIN-9999 กาแฟ",
        None,
        Some(5),
        true,
    )
    .await
    .unwrap();
    assert!(bad_id.is_empty(), "{bad_id:?}");

    // A genuinely zero-overlap query in pure FTS mode returns 0 hits.
    let zero_fts = search_brain(
        &fts_db,
        &fts_router,
        &fts_cfg,
        "รสนิยมที่เหมาะสม",
        None,
        Some(5),
        true,
    )
    .await
    .unwrap();
    assert!(
        zero_fts.is_empty(),
        "expected 0 FTS hits for zero-overlap Thai query, got {zero_fts:?}"
    );

    // --- 2. Hybrid / Semantic mode ---
    let vec_dir = TempDir::new().unwrap();
    let vec_brain = Brain::new(vec_dir.path().join("brain"));
    vec_brain.write("personal/coffee.md", note_body).unwrap();
    vec_brain
        .write("personal/hardware.md", unrelated_body)
        .unwrap();

    // Mock embeddings returning ~0.35 cosine for a zero-overlap Thai semantic query vs coffee
    // (above calibrated MIN_VECTOR_COSINE_SIM=0.28, below old 0.42), and ~0.0 cosine for hardware.
    let embed_server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/embeddings"))
        .respond_with(|req: &wiremock::Request| {
            let body: serde_json::Value = serde_json::from_slice(&req.body).unwrap_or_default();
            let input = body["input"].as_str().unwrap_or("");
            let vec = if input.contains("กาแฟ") || input.contains("NEXUS-BRAIN-E2E-01") {
                vec![1.0, 0.0, 0.0]
            } else if input.contains("คีย์บอร์ด") || input.contains("NEXUS-BRAIN-E2E-02")
            {
                vec![0.0, 0.0, 1.0]
            } else if input.contains("เครื่องดื่มที่ชอบ") || input.contains("รสนิยมที่เหมาะสม")
            {
                // cosine = 0.35 with [1, 0, 0]
                vec![0.35, 0.936_749_7, 0.0]
            } else {
                vec![0.0, 1.0, 0.0]
            };
            ResponseTemplate::new(200).set_body_json(json!({
                "data": [{ "embedding": vec }],
                "usage": { "prompt_tokens": 5 }
            }))
        })
        .mount(&embed_server)
        .await;

    let mut vec_cfg = NexusConfig::default();
    vec_cfg.memory.semantic_search_enabled = true;
    vec_cfg.memory.embedding_provider = EmbeddingProvider::Openai;
    vec_cfg.memory.embedding_model = Some("openai/text-embedding-3-small".into());
    vec_cfg.memory.min_score = 0.25;
    vec_cfg.providers.insert(
        "openai".into(),
        ProviderConfig {
            base_url: Some(embed_server.uri()),
            enabled: Some(true),
            monthly_budget_usd: Some(20.0),
            ..Default::default()
        },
    );
    let vec_db = Arc::new(Mutex::new(Database::open_in_memory().unwrap()));
    let keys = BTreeMap::from([("openai".into(), "sk-test-thai-embed-123".into())]);
    let vec_router = Arc::new(Router::with_http_client(
        test_http(),
        vec_cfg.clone(),
        keys,
        vec_db.clone(),
    ));

    let report = reindex_all_brain(&vec_brain, &vec_db, &vec_router, &vec_cfg, false)
        .await
        .unwrap();
    assert_eq!(report.status.vector_chunks, report.status.indexed_chunks);
    assert!(report.status.fallback_reason.is_none());

    // The exact Thai phrase shares `ดื่ม` with this fixture, so lexical evidence is valid.
    let phrase_hits = search_brain(
        &vec_db,
        &vec_router,
        &vec_cfg,
        "เครื่องดื่มที่ชอบ",
        Some(&[BrainScope::Personal]),
        Some(5),
        false,
    )
    .await
    .unwrap();
    assert_eq!(phrase_hits.len(), 1, "{phrase_hits:?}");
    assert_eq!(phrase_hits[0].file_path, "personal/coffee.md");
    assert_eq!(phrase_hits[0].match_mode, BrainMatchMode::Hybrid);

    // A genuinely zero-FTS-overlap semantic query must return Vector at ~0.35 cosine.
    let semantic_hits = search_brain(
        &vec_db,
        &vec_router,
        &vec_cfg,
        "รสนิยมที่เหมาะสม",
        Some(&[BrainScope::Personal]),
        Some(5),
        false,
    )
    .await
    .unwrap();
    assert_eq!(semantic_hits.len(), 1, "{semantic_hits:?}");
    assert_eq!(semantic_hits[0].file_path, "personal/coffee.md");
    assert_eq!(semantic_hits[0].match_mode, BrainMatchMode::Vector);
    assert!(
        (semantic_hits[0].score - 0.35).abs() < 0.02,
        "expected ~0.35 cosine score, got {:?}",
        semantic_hits[0]
    );

    let greeting_hits = search_brain(
        &vec_db,
        &vec_router,
        &vec_cfg,
        "สวัสดี",
        Some(&[BrainScope::Personal]),
        Some(5),
        false,
    )
    .await
    .unwrap();
    assert!(greeting_hits.is_empty(), "{greeting_hits:?}");

    // Hybrid query returns Hybrid hit across both default and personal scope.
    for scope in [None, Some([BrainScope::Personal].as_slice())] {
        let hits = search_brain(
            &vec_db,
            &vec_router,
            &vec_cfg,
            "ฉันชอบกาแฟแบบไหน",
            scope,
            Some(5),
            false,
        )
        .await
        .unwrap();
        assert_eq!(hits.len(), 1, "{hits:?}");
        assert_eq!(hits[0].file_path, "personal/coffee.md");
        assert_eq!(hits[0].match_mode, BrainMatchMode::Hybrid);
    }
}
