//! Deterministic regression tests for P1 Round 4B security & hygiene findings:
//! S-15, S-30 (release workflow hardening & .gitignore), S-21 (CSP & split capabilities),
//! and HC-01 (no personal project leakage in production sources).

use std::fs;
use std::path::{Path, PathBuf};

fn repo_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .parent()
        .unwrap()
        .parent()
        .unwrap()
        .to_path_buf()
}

fn collect_files(dir: &Path, exts: &[&str], out: &mut Vec<PathBuf>) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            if path.file_name().is_some_and(|n| n == "tests") {
                continue;
            }
            collect_files(&path, exts, out);
        } else if path
            .extension()
            .and_then(|e| e.to_str())
            .is_some_and(|e| exts.contains(&e))
        {
            out.push(path);
        }
    }
}

#[test]
fn s15_s30_release_workflow_and_gitignore_are_hardened() {
    let root = repo_root();
    let release_yaml = fs::read_to_string(root.join(".github/workflows/release.yml")).unwrap();
    let ci_yaml = fs::read_to_string(root.join(".github/workflows/ci.yml")).unwrap();
    let gitignore = fs::read_to_string(root.join(".gitignore")).unwrap();

    // No workflow-wide contents: write; top-level permissions must be contents: read.
    for (name, yaml) in [("release.yml", &release_yaml), ("ci.yml", &ci_yaml)] {
        let jobs_idx = yaml.find("\njobs:").unwrap();
        let header = &yaml[..jobs_idx];
        assert!(
            header.contains("permissions:\n  contents: read"),
            "{name} must set top-level permissions to contents: read"
        );
        assert!(
            !header.contains("contents: write"),
            "{name} must not grant workflow-wide contents: write"
        );
    }

    // Tightened semver tag trigger.
    assert!(release_yaml.contains("\"v[0-9]*.[0-9]*.[0-9]*\""));
    assert!(!release_yaml.contains("- \"v*\""));

    // Fail closed when TAURI_SIGNING_PRIVATE_KEY is missing on tag releases.
    assert!(release_yaml.contains("TAURI_SIGNING_PRIVATE_KEY is required for release builds"));
    assert!(release_yaml.contains("SHA256SUMS.txt"));

    // No direct ${{ github.ref_name }} or ${{ matrix.* }} interpolation inside any `run:` block.
    let lines: Vec<&str> = release_yaml.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let trimmed = lines[i].trim_start();
        if let Some(after_run) = trimmed.strip_prefix("run:") {
            let run_indent = lines[i].len() - trimmed.len();
            if !after_run.trim().is_empty() && after_run.trim() != "|" && after_run.trim() != ">" {
                assert!(
                    !after_run.contains("${{"),
                    "expression interpolation found in inline run: {after_run}"
                );
            } else {
                let mut j = i + 1;
                while j < lines.len() {
                    let l = lines[j];
                    if l.trim().is_empty() {
                        j += 1;
                        continue;
                    }
                    let indent = l.len() - l.trim_start().len();
                    if indent <= run_indent {
                        break;
                    }
                    assert!(
                        !l.contains("${{"),
                        "expression interpolation found inside run: block line {}: {l}",
                        j + 1
                    );
                    j += 1;
                }
            }
        }
        i += 1;
    }

    // .gitignore covers secrets, WAL files, signing keys, backups, and local overrides.
    for entry in [
        "bridge.json",
        "remote-token",
        ".env",
        ".env.*",
        "!.env.example",
        "auth.json",
        "auth.json.*",
        ".auth.*.tmp",
        "*.db-wal",
        "*.db-shm",
        "*.sqlite-wal",
        "*.sqlite-shm",
        "*.sqlite3*",
        "*.key",
        "*.pem",
        "*.p12",
        "*.sig",
        "nexus.key*",
        "TAURI_SIGNING_*",
        "backups/",
        "restore-staging/",
        "*.nexus-backup.zip",
        "*.nexus-export.zip",
        "config.local.jsonc",
    ] {
        assert!(
            gitignore.lines().any(|l| l.trim() == entry),
            ".gitignore is missing required entry `{entry}`"
        );
    }
}

#[test]
fn s21_tauri_csp_is_restrictive_and_capabilities_are_split_by_window() {
    let root = repo_root();
    let conf_text =
        fs::read_to_string(root.join("apps/desktop/src-tauri/tauri.conf.json")).unwrap();
    let conf: serde_json::Value = serde_json::from_str(&conf_text).unwrap();
    let csp = conf["app"]["security"]["csp"]
        .as_str()
        .expect("production CSP must be a non-null string");
    assert!(
        !csp.contains("unsafe-eval"),
        "CSP must not allow unsafe-eval"
    );
    assert!(csp.contains("default-src 'self'"));
    assert!(csp.contains("script-src 'self'"));
    assert!(!csp.contains("script-src 'self' 'unsafe-inline'"));
    assert!(csp.contains("object-src 'none'"));
    assert!(csp.contains("base-uri 'self'"));
    assert!(csp.contains("frame-ancestors 'none'"));

    let cap_dir = root.join("apps/desktop/src-tauri/capabilities");
    assert!(
        !cap_dir.join("default.json").exists(),
        "combined default.json capability must be replaced by per-window capabilities"
    );

    let main_cap: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(cap_dir.join("main.json")).unwrap()).unwrap();
    assert_eq!(main_cap["windows"], serde_json::json!(["main"]));

    let qb_cap: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(cap_dir.join("quickbar.json")).unwrap()).unwrap();
    assert_eq!(qb_cap["windows"], serde_json::json!(["quickbar"]));
    let qb_perms: Vec<&str> = qb_cap["permissions"]
        .as_array()
        .unwrap()
        .iter()
        .filter_map(serde_json::Value::as_str)
        .collect();
    for forbidden in [
        "updater",
        "process",
        "opener",
        "dialog",
        "notification",
        "global-shortcut",
    ] {
        assert!(
            qb_perms.iter().all(|p| !p.contains(forbidden)),
            "quickbar capability must not grant `{forbidden}` permission: {qb_perms:?}"
        );
    }
}

#[test]
fn hc01_no_personal_project_leakage_in_production_sources() {
    let root = repo_root();
    let mut files = Vec::new();
    collect_files(&root.join("apps/desktop/src"), &["ts", "tsx"], &mut files);
    collect_files(&root.join("crates/nexus-core/src"), &["rs"], &mut files);
    collect_files(&root.join("apps/cli/src"), &["rs"], &mut files);

    let forbidden = ["proovexa", "yodsavee", "/users/you"];
    let mut hits = Vec::new();
    for file in files {
        let raw = fs::read_to_string(&file).unwrap();
        let prod_text = if file.extension().and_then(|e| e.to_str()) == Some("rs") {
            raw.split("#[cfg(test)]").next().unwrap_or(&raw)
        } else {
            raw.as_str()
        };
        let lower = prod_text.to_ascii_lowercase();
        for needle in forbidden {
            if lower.contains(needle) {
                hits.push(format!("{} contains `{needle}`", file.display()));
            }
        }
    }
    assert!(
        hits.is_empty(),
        "found personal project leakage in production files:\n{}",
        hits.join("\n")
    );
}
