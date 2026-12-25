## Summary
Briefly describe what this PR changes and why.

## Type of Change
- [ ] Bug fix
- [ ] New feature
- [ ] Documentation / templates
- [ ] Refactor / maintenance
- [ ] Security hardening

## Verification Checklist
Run the checks relevant to your changes (see `CONTRIBUTING.md`):
- [ ] `cargo test --workspace`
- [ ] `cargo clippy --workspace --all-targets -- -D warnings`
- [ ] `pnpm --dir apps/desktop exec tsc --noEmit` (for desktop UI/IPC changes)
- [ ] `pnpm --dir apps/desktop build` (for desktop UI/IPC changes)
- [ ] Regenerated `schema.json` via `cargo run -p nexus-core --example generate_schema` (if config schema changed)

## Safety & Privacy Checklist
- [ ] No secrets, API keys, `auth.json`, `.env`, or personal absolute paths committed
- [ ] Preserves existing SQLite migrations and `~/.config/nexus/` data compatibility
- [ ] No raw secrets logged or exposed in UI/CLI output (uses redaction)
