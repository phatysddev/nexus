//! Secret redaction utility.
//!
//! Every log line, error message, and audit entry that may contain user input
//! or provider responses must pass through [`redact`] before leaving the core.

use std::borrow::Cow;
use std::sync::LazyLock;

use regex::Regex;

/// Replacement text used for any detected secret.
pub const REDACTED: &str = "[REDACTED]";

// Static, compile-time-known patterns: `expect` is acceptable here (AGENTS.md §3).
static SECRET_PATTERNS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?x)
        sk-[A-Za-z0-9_\-]{8,}        # OpenAI / Anthropic style keys (sk-..., sk-proj-...)
        | AIza[0-9A-Za-z_\-]{10,}    # Google / Gemini API keys
        ",
    )
    .expect("static secret regex must compile")
});

/// Masks API key patterns (`sk-*`, `AIza*`) with `[REDACTED]`.
pub fn redact(input: &str) -> Cow<'_, str> {
    SECRET_PATTERNS.replace_all(input, REDACTED)
}

/// Masks a known secret value for display (e.g. in `Debug` impls).
pub(crate) fn mask_secret(secret: &str) -> &'static str {
    if secret.is_empty() { "\"\"" } else { REDACTED }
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
}
