//! Secret redaction utility.
//!
//! Every log line, error message, and audit entry that may contain user input
//! or provider responses must pass through [`redact`] before leaving the core.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// Replacement text used for any detected secret.
pub const REDACTED: &str = "[REDACTED]";

static SECRET_PATTERNS: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        sk-ant-[A-Za-z0-9_\-]{6,} | \bsk-ant-[A-Za-z0-9_\-]+   # Anthropic API keys (sk-ant-...)
        | sk-[A-Za-z0-9_\-]{8,} | \bsk-[A-Za-z0-9_\-]+          # OpenAI / generic sk-* keys (sk-..., sk-proj-...)
        | AIza[0-9A-Za-z_\-]{10,} | \bAIza[0-9A-Za-z_\-]+       # Google / Gemini API keys
        | ya29\.[0-9A-Za-z_\-\.]+                               # Google OAuth access tokens
        | 1//[0-9A-Za-z_\-\.]+                                 # Google OAuth refresh tokens
        | GOCSPX-[0-9A-Za-z_\-]+                                # Google OAuth client secrets
        | nxr_[A-Za-z0-9_\-]{6,} | \bnxr_[A-Za-z0-9_\-]+        # NEXUS remote worker bearer tokens
        ",
    )
    .ok()
});

static BEARER_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"(?i)\b(Bearer\s+)([A-Za-z0-9_\-\.~+/=]+)").ok()
});

static KV_SECRET_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(
        r#"(?i)("?(?:refresh_token|refreshToken|client_secret|clientSecret)"?\s*[:=]\s*"?)([^\["&\s,}\]]+)("?)"#,
    )
    .ok()
});

static ANSI_PATTERN: LazyLock<Option<Regex>> = LazyLock::new(|| {
    Regex::new(r"\x1b\[[0-?]*[ -/]*[@-~]|\x1b\][^\x07\x1b]*(?:\x07|\x1b\\)|\x1b[@-Z\\\-_]").ok()
});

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

/// Masks API key and OAuth/worker token patterns (`sk-ant-*`, `sk-*`, `AIza*`,
/// `ya29.*`, `1//*`, `GOCSPX-*`, `nxr_*`, `Bearer <token>`, `refresh_token`, `client_secret`) with `[REDACTED]`.
pub fn redact(input: &str) -> Cow<'_, str> {
    let mut current: Cow<'_, str> = match SECRET_PATTERNS.as_ref() {
        Some(pattern) => pattern.replace_all(input, REDACTED),
        None => return Cow::Borrowed(REDACTED),
    };

    if let Some(bearer) = BEARER_PATTERN.as_ref()
        && bearer.is_match(current.as_ref())
    {
        let replaced = bearer
            .replace_all(current.as_ref(), |caps: &regex::Captures<'_>| {
                format!("{}{REDACTED}", &caps[1])
            })
            .into_owned();
        current = Cow::Owned(replaced);
    }

    if let Some(kv) = KV_SECRET_PATTERN.as_ref()
        && kv.is_match(current.as_ref())
    {
        let mut any_changed = false;
        let replaced = kv
            .replace_all(current.as_ref(), |caps: &regex::Captures<'_>| {
                let val = &caps[2];
                if val.eq_ignore_ascii_case("null")
                    || val.eq_ignore_ascii_case("true")
                    || val.eq_ignore_ascii_case("false")
                    || val.starts_with("{env:")
                    || val == REDACTED
                {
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

    current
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
}
