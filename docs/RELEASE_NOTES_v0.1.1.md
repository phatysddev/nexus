# NEXUS v0.1.1

## Before upgrading

**macOS users:** This release has no Apple Developer ID signature or notarization. Gatekeeper may block the first launch. Tauri updater packages are signed with the existing NEXUS updater key.

- New profiles start with monthly limits of USD 40 for OpenAI and USD 10 for Gemini. Existing explicit caps and empty cap maps are preserved. If you started on v0.1.0, check **Settings → Models & Providers** or run `nexus budget` before using paid models. Provider invoices can differ from local estimates.
- Review automation settings before scheduling a run. Manual requires approval for tool calls and blocks external process launches that lack a launch approval. Adaptive pauses writes. Autonomous can reuse matching, unexpired grants within their limits. Denied tools stay blocked. Choose **Global** in Agent Studio to inherit settings. Global Manual takes precedence over agent preferences.
- If you previously installed a higher-numbered milestone build, install the current desktop release manually once. Back up your data first.

## Fixes

- Rebuild updater metadata from the current draft after verifying all six package signatures. The macOS entries on v0.1.0 have also been repaired.
- Isolate managed Git operations from machine-wide filters. Repository-defined filters still block governed coding writes.
- Improve Windows Git executable discovery, worktree path handling and schema checks on CRLF checkouts.
- Require workspace CI before preparing a release draft. Verify both macOS architectures and check Developer ID and Gatekeeper when Apple credentials are configured.

The macOS desktop bundle targets Apple Silicon and Intel. The macOS CLI archive targets Apple Silicon. Verify the CLI download against `SHA256SUMS.txt`.
