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
        ",
    )
    .ok()
});

/// Masks API key patterns (`sk-ant-*`, `sk-*`, `AIza*`) with `[REDACTED]`.
pub fn redact(input: &str) -> Cow<'_, str> {
    match SECRET_PATTERNS.as_ref() {
        Some(pattern) => pattern.replace_all(input, REDACTED),
        None => Cow::Borrowed(REDACTED),
    }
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
}
