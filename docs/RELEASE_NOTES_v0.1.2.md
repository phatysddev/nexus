# NEXUS v0.1.2

## Before upgrading

**macOS users:** Like v0.1.1, this release has no Apple Developer ID signature or notarization. Gatekeeper may warn on a fresh install. Tauri updater packages remain signed with the existing NEXUS updater key.

- **Existing Google OAuth sessions:** If you connected Google Workspace on v0.1.0/v0.1.1 before `gmail.compose` or Workspace scopes were requested, open **Settings → Plugins & Connections → Google Workspace OAuth → Manage** and re-authenticate once to grant least-privilege scopes for all enabled Google services.
- **Google Cloud APIs:** Ensure **Gmail API**, **Google Sheets API**, **Google Drive API**, and **Google Calendar API** are enabled in your Google Cloud project and use a **Desktop app** OAuth 2.0 Client ID (including Client Secret).

## Improvements & Fixes

- **Live-first Google Workspace defaults & 1-click Connect:** Gmail, Google Sheets, Google Drive, and Google Calendar now start in `live_native` (`Not connected`) instead of `Mock`. Each Google plugin row shows a direct **Connect** button that launches Google OAuth immediately when `NEXUS_GOOGLE_CLIENT_ID` / `NEXUS_GOOGLE_CLIENT_SECRET` is configured (or opens the setup modal with `Import credentials.json` otherwise).
- **Google Workspace live OAuth & auto-promotion:** Connecting Google OAuth requests least-privilege scopes for all enabled Google services (including `gmail.compose` when `create_draft` is not denied; never `gmail.send` or `mail.google.com`) and automatically switches legacy `mock` Google plugins matching granted scopes to `live_native`.
- **Complete live Google REST connectors:** Added live handlers for `gmail:create_draft`, `google-sheets:read_sheet` (with default `allow` read policy), `google-drive:update_file`, `google-drive:share_file`, and `google-calendar:update_event`, plus actionable `403` errors for missing scopes and disabled Google Cloud APIs.
- **Live Google tools in General Chat:** General Chat now attaches connected `live_native` and configured `stdio` MCP servers when Local-only mode is off, while never attaching `mock` servers.
- **OAuth setup modal UX:** Added in-memory `Import credentials.json` support for Google Cloud Console Desktop OAuth JSON files, clarified Client Secret requirements, and listed the four APIs to enable.
- **Local tools UI fix:** Fixed Tailwind CSS v4 `Select` width override that caused compact policy dropdowns in **Plugins & Connections → Local tools** to collapse tool names and descriptions.
