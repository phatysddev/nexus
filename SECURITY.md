# Security Policy

## Reporting a Vulnerability

Please **do not** report security vulnerabilities through public GitHub Issues.

Instead, report vulnerabilities privately using **GitHub Security Advisories**:

1. Go to the **Security** tab of this repository: `https://github.com/phatysddev/nexus/security/advisories/new`
2. Click **Report a vulnerability** and include:
   - Affected version (e.g., `v0.1.0`) and operating system (macOS, Linux, or Windows)
   - Clear description and reproduction steps (or proof of concept)
   - Potential impact (e.g., secret exposure, path traversal, approval bypass, sandbox escape)

Please **never** include real API keys, `auth.json` contents, OAuth tokens, or private repository data in any report.

## Response Expectations

- Maintainers will aim to acknowledge reports within **7 days**.
- Validated issues affecting supported releases (`v0.1.0` and newer) will be triaged, patched, and disclosed responsibly after a fix is published.

## Built-In Privacy & Security Model

- **Local-First Sovereignty:** Configuration, Markdown Personal Brain, SQLite history, and artifacts live locally under `~/.config/nexus/` (`%APPDATA%\nexus\` on Windows).
- **Plaintext Key Isolation:** API keys live in `auth.json` (`0600` permissions on Unix) or `{env:VAR_NAME}` references—excluded from Git, backups, and portable exports.
- **Secret Redaction:** Logs, audit records, and CLI outputs redact known token patterns (such as `sk-*`, `AIza*`, `sk-ant-*`, `nxr_*`).
- **Local-Only Mode:** Enabling Local-only mode blocks outbound cloud requests and pauses update checks/downloads.
- **Governed Autonomy:** Sensitive actions pause at the Approval Gate, and container sandboxes drop Linux capabilities and default to `--network=none`.
