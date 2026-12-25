# NEXUS Release & Auto-Updater Guide

NEXUS uses **Tauri v2 Updater** (`tauri-plugin-updater`) with cryptographic signature verification and GitHub Releases (`latest.json`) across macOS, Ubuntu (Linux), and Windows.

---

## 3-Step Maintainer Release Flow

### Step 1: Generate a Signing Keypair

Run the Tauri CLI signer once on a trusted maintainer machine (never commit the private key):

```bash
pnpm --dir apps/desktop tauri signer generate -w ~/.tauri/nexus.key
```

This creates:
- `~/.tauri/nexus.key` — your **private signing key** (keep secret; protect with a password)
- `~/.tauri/nexus.key.pub` — your **public verification key**

### Step 2: Configure Public Key & GitHub Secrets

1. **Public key in `tauri.conf.json`:**
   Copy the full contents of `~/.tauri/nexus.key.pub` into [`apps/desktop/src-tauri/tauri.conf.json`](../apps/desktop/src-tauri/tauri.conf.json) under `plugins.updater.pubkey`.

2. **GitHub Actions Secrets:**
   In your GitHub repository **Settings → Secrets and variables → Actions**, add:
   - `TAURI_SIGNING_PRIVATE_KEY`: full contents of `~/.tauri/nexus.key`
   - `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`: the password you chose when generating the key

> **Note:** On `vX.Y.Z` tag pushes, [`.github/workflows/release.yml`](../.github/workflows/release.yml) **fails closed** if `TAURI_SIGNING_PRIVATE_KEY` is missing. Unsigned draft builds are only allowed via manual `workflow_dispatch` with `allow_unsigned_draft: true`.

### Step 3: Tag & Publish `vX.Y.Z`

1. Verify versions match across [`Cargo.toml`](../Cargo.toml), [`apps/desktop/package.json`](../apps/desktop/package.json), and [`apps/desktop/src-tauri/tauri.conf.json`](../apps/desktop/src-tauri/tauri.conf.json).
2. Run pre-release checks locally:
   ```bash
   cargo test --workspace
   cargo clippy --workspace --all-targets -- -D warnings
   pnpm --dir apps/desktop exec tsc --noEmit
   pnpm --dir apps/desktop build
   ```
3. Create and push the release tag:
   ```bash
   git tag v0.1.0
   git push origin v0.1.0
   ```
4. The Release workflow builds signed desktop bundles (`.dmg`, `.deb`, `.AppImage`, `.msi`/`.exe`), `.sig` signature files, the `latest.json` updater manifest, and `nexus-cli` archives into a **draft** GitHub Release.
5. Review the draft release notes and assets on GitHub, then click **Publish release**.

---

## v0.1.0 Release Highlights

- **Docker / Podman Container Sandbox & Remote Runtime (`nexus serve`):** Hardened container isolation (`--cap-drop=ALL`, `--network=none`, `--read-only`, `:ro`/`:rw` worktree mounts), authenticated HTTP/SSE remote worker protocol (`nxr_*` token redaction, `localOnlyRequests` enforcement), and `nexus sandbox check`.
- **Generative `Asset Variants` & Cloud Image Transfer Privacy Gate:** Multi-variant image generation with reference image management, pure-Rust PNG/JPEG/WebP validation and EXIF stripping, SQLite `artifacts` lineage tracking, and Approval Gate previews for private reference transfers.
- **Scoped Approvals Engine & Filterable Audit Log:** Bounded approval rules (`max_uses`, expiration, destination patterns) with hard security guardrails (never overriding `deny`, `delete_file`, `send_email`, `delete_email`, `git push`, or `localOnlyRequests`), plus paginated/searchable redacted JSON & CSV audit log export.
- **Tasks Board / List / Backlog / Sprint Management:** 5-column Kanban workflow (`To Do`, `In Progress`, `Blocked`, `In Review`, `Done`), sprint progress tracking, Backlog-to-Sprint assignment, automatic approval blocking/review sync, and owner `Accept` transitions.
- **Scheduled Verified Backups, Safe Restore & Data Export:** Online SQLite WAL backup snapshots with `manifest.json` SHA-256 verification (excluding `auth.json`, `worktrees/`, and `cache/`), Zip Slip–safe restore with pre-restore safety snapshot and Brain re-indexing, automatic retention pruning, portable personal data export (`nexus export`), and guarded Danger Zone reset.
- **Full Appearance & Chat Preferences:** Dark Calm Obsidian default + low-glare Light and System themes, Comfortable/Compact density, 90%/100%/110% UI scale, Reduce Motion, Chat Composer defaults, and live-rebindable Global Quick Bar shortcut with automatic rollback.
