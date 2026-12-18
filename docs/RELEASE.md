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

> **Note:** If `TAURI_SIGNING_PRIVATE_KEY` is omitted, [`.github/workflows/release.yml`](../.github/workflows/release.yml) emits a CI warning and still produces unsigned draft installers without failing the workflow.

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
   git tag v0.4.1
   git push origin v0.4.1
   ```
4. The Release workflow builds signed desktop bundles (`.dmg`, `.deb`, `.AppImage`, `.msi`/`.exe`), `.sig` signature files, the `latest.json` updater manifest, and `nexus-cli` archives into a **draft** GitHub Release.
5. Review the draft release notes and assets on GitHub, then click **Publish release**.
