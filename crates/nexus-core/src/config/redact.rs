//! Secret redaction utility.
//!
//! Every log line, error message, and audit entry that may contain user input
//! or provider responses must pass through [`redact`] before leaving the core.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// Replacement text used for any detected secret.
pub const REDACTED: &str = "[REDACTED]";

// Match home paths in prose as well as standalone paths, including Windows
// verbatim paths returned by canonicalize(). Keep any surrounding punctuation.
static HOME_PATH_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(^|[^\p{L}\p{N}/\\:._~-])(?:/(?:Users|home)/[^/\\\r\n`"'<>]+/|(?:\\\\\?\\)?[a-z]:[/\\]Users[/\\][^/\\\r\n`"'<>]+[/\\]([^\s`"'<>]*))"#,
    )
    .ok()
});

pub(crate) fn collapse_home_path(raw: &str) -> String {
    if let Some(pattern) = HOME_PATH_PATTERN.as_ref()
        && pattern.is_match(raw)
    {
        return pattern
            .replace_all(raw, |parts: &regex::Captures<'_>| {
                let tail = parts.get(2).map_or("", |m| m.as_str());
                format!("{}~/{}", &parts[1], tail.replace('\\', "/"))
            })
            .into_owned();
    }

    // Also handle nonstandard local home roots for standalone paths.
    if (raw.starts_with('/') || cfg!(windows))
        && !raw.contains(['\r', '\n'])
        && let Some(dirs) = directories::BaseDirs::new()
        && let Ok(rest) = std::path::Path::new(raw).strip_prefix(dirs.home_dir())
    {
        return if rest.as_os_str().is_empty() {
            "~".into()
        } else {
            format!("~/{}", rest.to_string_lossy().replace('\\', "/"))
        };
    }

    raw.to_owned()
}

pub(crate) fn sanitize_brain_text(raw: &str) -> String {
    redact(&collapse_home_path(raw)).into_owned()
}

static PEM_PRIVATE_KEY_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"-----BEGIN [A-Z0-9 ]*PRIVATE KEY-----(?:[\s\S]*?)-----END [A-Z0-9 ]*PRIVATE KEY-----",
    )
    .ok()
});

/// Redacts full multiline blocks before callers select or number individual lines.
pub(crate) fn redact_preserving_lines(raw: &str) -> String {
    let pem_safe = PEM_PRIVATE_KEY_PATTERN
        .as_ref()
        .map_or(Cow::Borrowed(raw), |pattern| {
            pattern.replace_all(raw, |matches: &regex::Captures<'_>| {
                let newlines = matches[0].bytes().filter(|&byte| byte == b'\n').count();
                format!("{REDACTED}{}", "\n".repeat(newlines))
            })
        });
    redact(&pem_safe).into_owned()
}

static CONNECTION_STRING_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"([A-Za-z][A-Za-z0-9+.\-]{1,20}://[^/\s:@"'<>\\]{1,128}:)([^/\s@"'<>\\]{1,256})(@)"#,
    )
    .ok()
});

static SECRET_PATTERNS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        sk-ant-[A-Za-z0-9_\-]{6,} | \bsk-ant-[A-Za-z0-9_\-]+                    # Anthropic API keys (sk-ant-...)
        | sk-[A-Za-z0-9_\-]{8,} | \bsk-[A-Za-z0-9_\-]+                          # OpenAI / generic sk-* keys (sk-..., sk-proj-...)
        | sk%2[Dd](?:[A-Za-z0-9_\-]|%[0-9A-Fa-f]{2}){8,}                        # URL-encoded sk-* keys
        | AIza[0-9A-Za-z_\-]{10,} | \bAIza[0-9A-Za-z_\-]+                       # Google / Gemini API keys
        | ya29\.(?:[0-9A-Za-z_\-\.]|%[0-9A-Fa-f]{2})+                           # Google OAuth access tokens (raw or URL-encoded)
        | 1(?://|\\\/\\\/|%2[Ff]%2[Ff])(?:[0-9A-Za-z_\-\.]|\\/|%[0-9A-Fa-f]{2})+ # Google OAuth refresh tokens (raw, JSON-escaped, or URL-encoded)
        | GOCSPX-[0-9A-Za-z_\-]+                                                # Google OAuth client secrets
        | nxr_[A-Za-z0-9_\-]{6,} | \bnxr_[A-Za-z0-9_\-]+                        # NEXUS remote worker bearer tokens
        | nxr%5[Ff](?:[A-Za-z0-9_\-]|%[0-9A-Fa-f]{2}){6,}                       # URL-encoded nxr_* tokens
        | nxb_[A-Za-z0-9_\-]{6,} | \bnxb_[A-Za-z0-9_\-]+                        # NEXUS local bridge bearer tokens
        | \bgh[pousr]_[A-Za-z0-9]{20,} | \bgithub_pat_[A-Za-z0-9_]{20,}         # GitHub personal access tokens
        | \bAKIA[0-9A-Z]{16}\b                                                  # AWS access key IDs
        ",
    )
    .ok()
});

static BEARER_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(Bearer(?:\s+|%20|\+))((?:[A-Za-z0-9_\-\.~+/=]|%[0-9A-Fa-f]{2}|\\/)+)").ok()
});

static KV_QUOTED_SECRET_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)((?:\\?["'])?\b(?:api_key|apiKey|x-api-key|x_api_key|access_token|accessToken|refresh_token|refreshToken|client_secret|clientSecret|authorization|password|passwd|secret|token|private_key|privateKey|auth_token|authToken|id_token|idToken|session_token|sessionToken|bearer_token|bearerToken)\b(?:\\?["'])?\s*[:=]\s*(?:\\"|["']))((?:[^"'\\\r\n]|\\[^"'\r\n])+)(\\"|["'])"#,
    )
    .ok()
});

static KV_UNQUOTED_SECRET_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)(\b(?:api_key|apiKey|x-api-key|x_api_key|access_token|accessToken|refresh_token|refreshToken|client_secret|clientSecret|authorization|password|passwd|secret|token|private_key|privateKey|auth_token|authToken|id_token|idToken|session_token|sessionToken|bearer_token|bearerToken)\b\s*[:=]\s*)([^\["'&\s,}\];\r\n]+)"#,
    )
    .ok()
});

static DOTENV_SECRET_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)\b([A-Za-z_][A-Za-z0-9_]*_(?:KEY|TOKEN|SECRET|PASSWORD|PASSWD|CREDENTIAL|CREDENTIALS)\s*=\s*)(?:"([^"\r\n]*)"|'([^'\r\n]*)'|([^\s"'#,\r\n;&}]+))"#,
    )
    .ok()
});

static ANSI_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\\-_]").ok()
});

fn is_non_secret_placeholder(val: &str) -> bool {
    let trimmed = val.trim();
    trimmed.is_empty()
        || trimmed.eq_ignore_ascii_case("null")
        || trimmed.eq_ignore_ascii_case("true")
        || trimmed.eq_ignore_ascii_case("false")
        || trimmed.eq_ignore_ascii_case("none")
        || trimmed.eq_ignore_ascii_case("bearer")
        || trimmed.eq_ignore_ascii_case("bearer [redacted]")
        || trimmed.starts_with("{env:")
        || trimmed.starts_with("{google_oauth:")
        || trimmed.starts_with("auth:")
        || trimmed.starts_with('$')
        || trimmed == REDACTED
        || trimmed.contains("••••")
}

/// Strips ANSI/VT100 escape sequences (CSI, OSC, and 2-byte ESC sequences)
/// and carriage returns (`\r`).
pub fn strip_ansi(input: &str) -> Cow<'_, str> {
    let mut current: Cow<'_, str> = match ANSI_PATTERN.as_ref() {
        Some(pattern) if input.contains('\x1b') => pattern.replace_all(input, ""),
        _ => Cow::Borrowed(input),
    };
    if current.contains('\r') {
        current = Cow::Owned(current.replace('\r', ""));
    }
    current
}

/// Sanitizes a streamed CLI output line: strips ANSI/VT100 escapes, redacts
/// secret patterns, and trims trailing `\r`/`\n`.
pub fn sanitize_stream_line(input: &str) -> String {
    let no_ansi = strip_ansi(input);
    let redacted = redact(no_ansi.as_ref());
    redacted.trim_end_matches(['\r', '\n']).to_string()
}

/// Masks API keys, OAuth/worker tokens, connection string passwords, PEM private keys,
/// dotenv secret assignments, structured key-value secrets, and URL/JSON-escaped variants
/// with `[REDACTED]`.
pub fn redact(input: &str) -> Cow<'_, str> {
    let mut current: Cow<'_, str> = Cow::Borrowed(input);

    if let Some(pem) = PEM_PRIVATE_KEY_PATTERN.as_ref()
        && current.contains("PRIVATE KEY-----")
        && pem.is_match(current.as_ref())
    {
        current = Cow::Owned(pem.replace_all(current.as_ref(), REDACTED).into_owned());
    }

    if let Some(conn) = CONNECTION_STRING_PATTERN.as_ref()
        && current.contains("://")
        && current.contains('@')
        && conn.is_match(current.as_ref())
    {
        let mut any_changed = false;
        let replaced = conn
            .replace_all(current.as_ref(), |caps: &regex::Captures<'_>| {
                let pass = &caps[2];
                if is_non_secret_placeholder(pass) {
                    caps[0].to_string()
                } else {
                    any_changed = true;
                    format!("{}{REDACTED}{}", &caps[1], &caps[3])
                }
            })
            .into_owned();
        if any_changed {
            current = Cow::Owned(replaced);
        }
    }

    match SECRET_PATTERNS.as_ref() {
        Some(pattern) => {
            if pattern.is_match(current.as_ref()) {
                current = Cow::Owned(pattern.replace_all(current.as_ref(), REDACTED).into_owned());
            }
        }
        None => return Cow::Borrowed(REDACTED),
    }

    if let Some(bearer) = BEARER_PATTERN.as_ref()
        && bearer.is_match(current.as_ref())
    {
        let mut any_changed = false;
        let replaced = bearer
            .replace_all(current.as_ref(), |caps: &regex::Captures<'_>| {
                let val = &caps[2];
                if is_non_secret_placeholder(val) {
                    caps[0].to_string()
                } else {
                    any_changed = true;
                    format!("{}{REDACTED}", &caps[1])
                }
            })
            .into_owned();
        if any_changed {
            current = Cow::Owned(replaced);
        }
    }

    if let Some(dotenv) = DOTENV_SECRET_PATTERN.as_ref()
        && dotenv.is_match(current.as_ref())
    {
        let mut any_changed = false;
        let replaced = dotenv
            .replace_all(current.as_ref(), |caps: &regex::Captures<'_>| {
                let prefix = &caps[1];
                if let Some(dq) = caps.get(2) {
                    let val = dq.as_str();
                    if is_non_secret_placeholder(val) {
                        caps[0].to_string()
                    } else {
                        any_changed = true;
                        format!("{prefix}\"{REDACTED}\"")
                    }
                } else if let Some(sq) = caps.get(3) {
                    let val = sq.as_str();
                    if is_non_secret_placeholder(val) {
                        caps[0].to_string()
                    } else {
                        any_changed = true;
                        format!("{prefix}'{REDACTED}'")
                    }
                } else if let Some(raw) = caps.get(4) {
                    let val = raw.as_str();
                    if is_non_secret_placeholder(val) {
                        caps[0].to_string()
                    } else {
                        any_changed = true;
                        format!("{prefix}{REDACTED}")
                    }
                } else {
                    caps[0].to_string()
                }
            })
            .into_owned();
        if any_changed {
            current = Cow::Owned(replaced);
        }
    }

    if let Some(kv_quoted) = KV_QUOTED_SECRET_PATTERN.as_ref()
        && kv_quoted.is_match(current.as_ref())
    {
        let mut any_changed = false;
        let replaced = kv_quoted
            .replace_all(current.as_ref(), |caps: &regex::Captures<'_>| {
                let val = &caps[2];
                if is_non_secret_placeholder(val) {
                    caps[0].to_string()
                } else {
                    any_changed = true;
                    format!("{}{REDACTED}{}", &caps[1], &caps[3])
                }
            })
            .into_owned();
        if any_changed {
            current = Cow::Owned(replaced);
        }
    }

    if let Some(kv_unquoted) = KV_UNQUOTED_SECRET_PATTERN.as_ref()
        && kv_unquoted.is_match(current.as_ref())
    {
        let mut any_changed = false;
        let replaced = kv_unquoted
            .replace_all(current.as_ref(), |caps: &regex::Captures<'_>| {
                let val = &caps[2];
                if is_non_secret_placeholder(val) {
                    caps[0].to_string()
                } else {
                    any_changed = true;
                    format!("{}{REDACTED}", &caps[1])
                }
            })
            .into_owned();
        if any_changed {
            current = Cow::Owned(replaced);
        }
    }

    current
}

/// Bounded lookback/overlap streaming redactor for CLI stdout/stderr chunks.
/// Ensures secrets split across chunk boundaries or multiline PEM blocks are masked
/// before emission without unbounded memory growth.
#[derive(Debug, Clone)]
pub struct StreamingRedactor {
    overlap_bytes: usize,
    max_buffer_bytes: usize,
    pending: String,
}

impl Default for StreamingRedactor {
    fn default() -> Self {
        Self::new()
    }
}

impl StreamingRedactor {
    pub const DEFAULT_OVERLAP_BYTES: usize = 256;
    pub const DEFAULT_MAX_BUFFER_BYTES: usize = 16 * 1024;

    pub fn new() -> Self {
        Self {
            overlap_bytes: Self::DEFAULT_OVERLAP_BYTES,
            max_buffer_bytes: Self::DEFAULT_MAX_BUFFER_BYTES,
            pending: String::new(),
        }
    }

    pub fn with_bounds(overlap_bytes: usize, max_buffer_bytes: usize) -> Self {
        let overlap = overlap_bytes.clamp(32, 4096);
        let max_buf = max_buffer_bytes.max(overlap.saturating_mul(2));
        Self {
            overlap_bytes: overlap,
            max_buffer_bytes: max_buf,
            pending: String::new(),
        }
    }

    /// Feeds the next streamed chunk (stripping ANSI escapes) and returns any
    /// safely-redacted prefix ready for emission.
    pub fn push_chunk(&mut self, chunk: &str) -> String {
        if !chunk.is_empty() {
            let clean = strip_ansi(chunk);
            self.pending.push_str(clean.as_ref());
        }
        if self.pending.is_empty() {
            return String::new();
        }

        // Hold unclosed PEM private key blocks until the END marker arrives (up to max_buffer_bytes).
        if let Some(pem_start) = find_unclosed_pem_start(&self.pending) {
            if self.pending.len() < self.max_buffer_bytes {
                if let Some(nl) = self.pending[..pem_start].rfind('\n') {
                    let cut = nl + 1;
                    let emit = self.pending[..cut].to_string();
                    self.pending.drain(..cut);
                    return redact(&emit).into_owned();
                }
                return String::new();
            }
            // Buffer reached hard cap on an unclosed PEM block: redact and emit prefix safely.
            let cut = safe_split_index(&self.pending, self.overlap_bytes);
            if cut == 0 {
                return String::new();
            }
            let emit = self.pending[..cut].to_string();
            self.pending.drain(..cut);
            return redact(&emit).into_owned();
        }

        // Flush complete newline-terminated segments when no PEM block is open.
        if let Some(last_nl) = self.pending.rfind('\n') {
            let cut = last_nl + 1;
            let emit = self.pending[..cut].to_string();
            self.pending.drain(..cut);
            return redact(&emit).into_owned();
        }

        // For very long single lines without newlines, enforce the memory cap while keeping lookback.
        if self.pending.len() >= self.max_buffer_bytes {
            let cut = safe_split_index(&self.pending, self.overlap_bytes);
            if cut > 0 {
                let emit = self.pending[..cut].to_string();
                self.pending.drain(..cut);
                return redact(&emit).into_owned();
            }
        }

        String::new()
    }

    /// Flushes and redacts any buffered tail at end-of-stream.
    pub fn finish(&mut self) -> String {
        if self.pending.is_empty() {
            return String::new();
        }
        let rem = std::mem::take(&mut self.pending);
        redact(&rem).into_owned()
    }
}

fn find_unclosed_pem_start(buf: &str) -> Option<usize> {
    let start = buf.rfind("-----BEGIN ")?;
    let tail = &buf[start..];
    // Could still be typing the header itself or inside a PRIVATE KEY block.
    let header_line_end = tail.find('\n');
    match header_line_end {
        None => {
            // Incomplete header line at end of buffer; hold back.
            Some(start)
        }
        Some(end_idx) => {
            let header = &tail[..end_idx];
            if !header.contains("PRIVATE KEY-----") {
                return None;
            }
            if tail[end_idx..].contains("-----END ") && tail[end_idx..].contains("PRIVATE KEY-----")
            {
                None
            } else {
                Some(start)
            }
        }
    }
}

fn safe_split_index(buf: &str, overlap_bytes: usize) -> usize {
    if buf.len() <= overlap_bytes {
        return 0;
    }
    let mut target = buf.len() - overlap_bytes;
    while target > 0 && !buf.is_char_boundary(target) {
        target -= 1;
    }
    // Prefer splitting at a whitespace/delimiter boundary before `target` so we never chop a token.
    let search_start = target.saturating_sub(overlap_bytes);
    let mut best = None;
    for (idx, ch) in buf[search_start..target].char_indices().rev() {
        let abs = search_start + idx;
        if ch.is_ascii_whitespace() || matches!(ch, ',' | ';' | '\n') {
            // Avoid splitting immediately after `Bearer `.
            let before = buf[..abs].trim_end();
            if before.len() >= 6 && before[before.len() - 6..].eq_ignore_ascii_case("bearer") {
                continue;
            }
            best = Some(abs + ch.len_utf8());
            break;
        }
    }
    best.unwrap_or(target)
}

/// Hide entire dotenv hunks, including context, comments and multiline values.
pub(crate) fn redact_diff(raw: &[u8], limit: usize) -> (String, bool) {
    let mut preview = String::new();
    let mut hidden = false;
    for line in String::from_utf8_lossy(raw).split_inclusive('\n') {
        if line.starts_with("diff --git ") {
            hidden = line.to_ascii_lowercase().contains(".env");
        }
        let safe = if hidden && !line.starts_with("diff --git ") {
            format!(
                "{}[REDACTED]\n",
                line.chars()
                    .next()
                    .filter(|c| "+- ".contains(*c))
                    .unwrap_or(' ')
            )
        } else {
            redact(line).into_owned()
        };
        if preview.len() + safe.len() > limit {
            return (preview, true);
        }
        preview.push_str(&safe);
    }

    (preview, false)
}

/// Masks a known secret value for display (e.g. in `Debug` impls).
pub(crate) fn mask_secret(secret: &str) -> &'static str {
    if secret.is_empty() { "\"\"" } else { REDACTED }
}

/// Masks a raw API key for UI display while preserving its recognized prefix.
pub fn mask_key_prefix(raw: &str) -> String {
    if raw.is_empty() {
        String::new()
    } else if raw.starts_with("sk-ant-") {
        "sk-ant-••••••••".to_string()
    } else if raw.starts_with("sk-") {
        "sk-••••••••".to_string()
    } else if raw.starts_with("AIza") {
        "AIza••••••••".to_string()
    } else if raw.starts_with("nxr_") {
        "nxr_••••••••".to_string()
    } else {
        "••••••••".to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn redacts_openai_keys() {
        let s = "auth failed for key sk-proj-AbCdEf123456_789 at openai";
        assert_eq!(redact(s), "auth failed for key [REDACTED] at openai");
    }

    #[test]
    fn redacts_anthropic_keys() {
        let s = "invalid x-api-key sk-ant-api03-AbCdEf123456_789 at anthropic";
        assert_eq!(redact(s), "invalid x-api-key [REDACTED] at anthropic");
    }

    #[test]
    fn redacts_gemini_keys() {
        let s = "url=https://x?key=AIzaSyA1b2C3d4E5f6G7h8 done";
        assert_eq!(redact(s), "url=https://x?key=[REDACTED] done");
    }

    #[test]
    fn redacts_multiple_keys() {
        let s = "sk-aaaaaaaaaaaa and AIzaBBBBBBBBBBBB";
        assert_eq!(redact(s), "[REDACTED] and [REDACTED]");
    }

    #[test]
    fn leaves_innocent_text_untouched() {
        let s = "task-runner sk- is short, AIza too";
        assert!(matches!(redact(s), Cow::Borrowed(_)));
        assert_eq!(redact(s), s);
    }

    #[test]
    fn masks_key_prefixes_for_display() {
        assert_eq!(mask_key_prefix(""), "");
        assert_eq!(
            mask_key_prefix("sk-ant-api03-secret123456"),
            "sk-ant-••••••••"
        );
        assert_eq!(mask_key_prefix("sk-proj-secret123456"), "sk-••••••••");
        assert_eq!(mask_key_prefix("AIzaSyA1b2C3d4E5f6"), "AIza••••••••");
        assert_eq!(mask_key_prefix("custom-token-value"), "••••••••");
    }

    #[test]
    fn redacts_google_oauth_tokens_and_secrets() {
        let s = "Authorization: Bearer ya29.a0AfH6SMBxSecretToken123 refresh_token=1//0gAbCdEfGhIjKlMnOp client_secret=GOCSPX-abc123XYZ_456";
        let out = redact(s);
        assert!(!out.contains("ya29.a0AfH6SMBxSecretToken123"), "{out}");
        assert!(!out.contains("1//0gAbCdEfGhIjKlMnOp"), "{out}");
        assert!(!out.contains("GOCSPX-abc123XYZ_456"), "{out}");
        assert_eq!(
            out,
            "Authorization: Bearer [REDACTED] refresh_token=[REDACTED] client_secret=[REDACTED]"
        );
        // Idempotent on already redacted text
        assert_eq!(redact(&out), out);
    }

    #[test]
    fn redacts_json_bearer_refresh_token_and_client_secret() {
        let raw = r#"{"headers":"Bearer custom.opaque.jwt_token","refreshToken":"opaque-rt-999","clientSecret":"custom-sec-888","note":null}"#;
        let out = redact(raw);
        assert!(!out.contains("custom.opaque.jwt_token"), "{out}");
        assert!(!out.contains("opaque-rt-999"), "{out}");
        assert!(!out.contains("custom-sec-888"), "{out}");
        assert!(out.contains(r#""note":null"#), "{out}");
    }

    #[test]
    fn strips_ansi_sequences_and_redacts_stream_lines() {
        let raw = "\x1b[31mERROR\x1b[0m \x1b]0;title\x07Bearer sk-ant-secret123456 and AIzaSyAbCdEf123456\r\n";
        let clean = sanitize_stream_line(raw);
        assert!(!clean.contains('\x1b'), "{clean}");
        assert!(!clean.contains('\r'), "{clean}");
        assert!(!clean.contains('\n'), "{clean}");
        assert!(!clean.contains("sk-ant-secret"), "{clean}");
        assert!(!clean.contains("AIzaSyAbCdEf"), "{clean}");
        assert_eq!(clean, "ERROR Bearer [REDACTED] and [REDACTED]");
    }

    #[test]
    fn redacts_remote_worker_nxr_tokens() {
        let s = "worker auth failed for nxr_abc123def456_789 at https://worker.lan:7420";
        assert_eq!(
            redact(s),
            "worker auth failed for [REDACTED] at https://worker.lan:7420"
        );
        assert_eq!(mask_key_prefix("nxr_abc123def456"), "nxr_••••••••");
    }

    #[test]
    fn redacts_url_encoded_json_escaped_dotenv_connstr_and_pem_secrets() {
        // URL-encoded Bearer & tokens
        let url_enc = "Authorization=Bearer%20eyJhbGci%2Fsecret%3D%3D&refresh_token=1%2F%2F0gSecret%2BToken%3D&key=sk%2Dproj%2Dabc123456789";
        let out = redact(url_enc);
        assert!(!out.contains("eyJhbGci"), "{out}");
        assert!(!out.contains("0gSecret"), "{out}");
        assert!(!out.contains("abc123456789"), "{out}");

        // JSON-escaped secrets
        let json_esc = r#"{\"api_key\":\"my\/escaped\/secret99\",\"password\":\"hunter2!\",\"token\":\"tok\/val\"}"#;
        let out_json = redact(json_esc);
        assert!(!out_json.contains("escaped"), "{out_json}");
        assert!(!out_json.contains("hunter2"), "{out_json}");
        assert!(!out_json.contains("tok\\/val"), "{out_json}");
        assert!(
            out_json.contains(r#"\"api_key\":\"[REDACTED]\""#),
            "{out_json}"
        );

        // General dotenv assignments (quoted & unquoted, upper & lower)
        let dotenv = "MY_API_SECRET=super_secret_val\ndb_password=\"p@ss word 123\"\nCUSTOM_TOKEN='single_tok'\nSAFE_ENV={env:MY_SECRET}\n";
        let out_env = redact(dotenv);
        assert!(!out_env.contains("super_secret_val"), "{out_env}");
        assert!(!out_env.contains("p@ss word 123"), "{out_env}");
        assert!(!out_env.contains("single_tok"), "{out_env}");
        assert!(out_env.contains("MY_API_SECRET=[REDACTED]"), "{out_env}");
        assert!(out_env.contains("db_password=\"[REDACTED]\""), "{out_env}");
        assert!(out_env.contains("SAFE_ENV={env:MY_SECRET}"), "{out_env}");

        // Connection string password
        let conn = "postgres://nexus_user:s3cr3t%2Fpass@db.local:5432/nexus";
        let out_conn = redact(conn);
        assert_eq!(
            out_conn,
            "postgres://nexus_user:[REDACTED]@db.local:5432/nexus"
        );

        // Multiline PEM private key
        let pem = "start\n-----BEGIN RSA PRIVATE KEY-----\nMIIEowIBAAKCAQEAt0pS3cr3t\nLINE2SECRET==\n-----END RSA PRIVATE KEY-----\nend";
        let out_pem = redact(pem);
        assert!(!out_pem.contains("MIIEowIBAAKCAQEAt0pS3cr3t"), "{out_pem}");
        assert!(!out_pem.contains("LINE2SECRET"), "{out_pem}");
        assert_eq!(out_pem, "start\n[REDACTED]\nend");
    }

    #[test]
    fn streaming_redactor_masks_secrets_split_across_chunks_and_multiline_pem() {
        let mut redactor = StreamingRedactor::new();
        let mut combined = String::new();
        combined.push_str(&redactor.push_chunk("status ok\nleaked key=sk-proj-AbCd"));
        combined.push_str(&redactor.push_chunk("Ef1234567890 done\n"));
        combined.push_str(&redactor.push_chunk("-----BEGIN EC PRIVATE KEY-----\nMHcCAQEEI"));
        combined.push_str(
            &redactor.push_chunk("SecretBodyBytes==\n-----END EC PRIVATE KEY-----\nafter"),
        );
        combined.push_str(&redactor.finish());

        assert!(combined.contains("status ok\n"), "{combined}");
        assert!(!combined.contains("sk-proj-AbCd"), "{combined}");
        assert!(!combined.contains("Ef1234567890"), "{combined}");
        assert!(!combined.contains("MHcCAQEEI"), "{combined}");
        assert!(!combined.contains("SecretBodyBytes"), "{combined}");
        assert!(combined.contains("after"), "{combined}");

        // Long unbroken line split across max_buffer_bytes boundary
        let mut bounded = StreamingRedactor::with_bounds(32, 96);
        let mut long_out = String::new();
        let prefix = "x ".repeat(60);
        long_out.push_str(&bounded.push_chunk(&format!("{prefix}sk-proj-split")));
        long_out.push_str(&bounded.push_chunk("AcrossBoundary12345 tail"));
        long_out.push_str(&bounded.finish());
        assert!(!long_out.contains("sk-proj-split"), "{long_out}");
        assert!(!long_out.contains("AcrossBoundary12345"), "{long_out}");
        assert!(long_out.contains("[REDACTED] tail"), "{long_out}");
    }
}

/// Hold only ambiguous suffixes in prose. Keep structured assignments together
/// so the full redactor sees both the field name and its value.
#[derive(Default)]
pub(crate) struct ChatRedactor(String);
impl ChatRedactor {
    pub fn push(&mut self, text: &str) -> String {
        self.0.push_str(text);
        let mut cut = self.0.len();
        const PREFIXES: &[&str] = &[
            "sk-",
            "sk%2D",
            "sk%2d",
            "AIza",
            "nxb_",
            "nxr_",
            "nxr%5F",
            "nxr%5f",
            "ya29.",
            "GOCSPX-",
            "1//",
            "1%2F",
            "ghp_",
            "gho_",
            "ghu_",
            "ghs_",
            "ghr_",
            "github_pat_",
            "AKIA",
            "-----BEGIN ",
        ];
        let line = self.0.rfind('\n').map_or(0, |i| i + 1);
        let tail = &self.0[line..];
        let lower = tail.to_ascii_lowercase();
        let structured = tail.split_inclusive([':', '=']).any(|part| {
            let key = part
                .trim_end_matches([':', '='])
                .trim_end()
                .rsplit([' ', '\t', '{', ','])
                .next()
                .unwrap_or_default();
            (part.ends_with([':', '=']) && sensitive_key(key))
                || key.to_ascii_lowercase().ends_with("_credentials")
        });
        if structured
            || tail.contains("://")
            || lower.contains("bearer")
            || find_unclosed_pem_start(&self.0).is_some()
        {
            cut = find_unclosed_pem_start(&self.0).unwrap_or(line).min(line);
        } else {
            let word = tail.rsplit(char::is_whitespace).next().unwrap_or_default();
            for prefix in PREFIXES {
                if let Some(i) = word.find(prefix) {
                    cut = cut.min(self.0.len() - word.len() + i);
                }
                for n in 1..prefix.len() {
                    if word.ends_with(&prefix[..n]) {
                        cut = cut.min(self.0.len() - n);
                    }
                }
            }
            if lower.ends_with("bear")
                || lower.ends_with("beare")
                || lower.ends_with("bea")
                || lower.ends_with("be")
                || lower.ends_with('b')
            {
                cut = cut.min(self.0.len() - word.len());
            }
            if let Some(i) = tail.rfind([' ', '\t']) {
                let key = tail[..i]
                    .trim_end()
                    .rsplit(char::is_whitespace)
                    .next()
                    .unwrap_or_default();
                if sensitive_key(key) {
                    cut = cut.min(line + tail[..i].trim_end().len() - key.len());
                }
            }
            if sensitive_key(word) {
                cut = cut.min(self.0.len() - word.len());
            }
        }
        redact(&self.0.drain(..cut).collect::<String>()).into_owned()
    }
    pub fn finish(&mut self) -> String {
        redact(&std::mem::take(&mut self.0)).into_owned()
    }
}
fn sensitive_key(word: &str) -> bool {
    let lower = word.trim_matches(['"', '\'']).to_ascii_lowercase();
    !lower.is_empty()
        && [
            "password",
            "passwd",
            "token",
            "secret",
            "authorization",
            "apikey",
            "api_key",
            "privatekey",
            "private_key",
            "x-api-key",
            "x_api_key",
            "access_token",
            "accesstoken",
            "refresh_token",
            "refreshtoken",
            "client_secret",
            "clientsecret",
            "auth_token",
            "id_token",
            "session_token",
            "bearer_token",
            "bearer",
        ]
        .iter()
        .any(|k| k.starts_with(&lower) || lower.ends_with(k))
}

#[cfg(test)]
#[test]
fn chat_redaction_at_every_boundary() {
    for key in [
        "sk-testSecret987",
        "AIza1234567890abc",
        "nxb_abcdefghij",
        "nxr_abcdefghij",
    ] {
        for i in 0..=key.len() {
            let mut filter = ChatRedactor::default();
            let mut out = filter.push(&format!("Hello {}", &key[..i]));
            assert_eq!(out, "Hello ");
            out += &filter.push(&format!("{} done", &key[i..]));
            out += &filter.finish();
            assert_eq!(out, "Hello [REDACTED] done");
        }
    }
}
