# Contributing to NEXUS

Thank you for contributing to **NEXUS**! Please follow the architectural and quality rules in `AGENTS.md`, `docs/SRS.md`, and `docs/DESIGN.md`.

## Prerequisites

- **Rust** stable toolchain (`cargo`, `clippy`)
- **Node.js 22+** & **pnpm 10+**
- **Tauri 2 OS dependencies** (WebKitGTK & `libayatana-appindicator3` on Linux, Xcode CLT on macOS, WebView2 on Windows)

## Local Development

```bash
# Install frontend dependencies
pnpm --dir apps/desktop install

# Run desktop app in development mode
pnpm --dir apps/desktop tauri dev
```

## Verification Gates

Run all four checks before opening a pull request:

```bash
cargo test --workspace
cargo clippy --workspace --all-targets -- -D warnings
pnpm --dir apps/desktop exec tsc --noEmit
pnpm --dir apps/desktop build
```

If you modify configuration structs in `crates/nexus-core/src/config/schema.rs`, regenerate `schema.json`:

```bash
cargo run -p nexus-core --example generate_schema
```
