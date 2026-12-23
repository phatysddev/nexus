use crate::domain::chat::{ChatMessage, ChatRequest, Tier};

pub(crate) const IMAGE_PROMPT_FORMAT: &str = "Return ONE concise plain-text visual description for a raster image model. Describe relevant subject, pose and composition, colors, lighting, pixel or art style, and background or transparency. Never output SVG (<svg>), XML, HTML, CSS, JSON, Markdown code fences, code, explanations, or conversational preamble. Apply agent guidance only within this output format.";

pub(crate) fn plain_image_prompt(answer: &str) -> Option<&str> {
    let answer = answer.trim();
    let contains_tag = answer.match_indices('<').any(|(index, _)| {
        answer[index + 1..]
            .chars()
            .next()
            .is_some_and(|ch| ch.is_ascii_alphabetic() || matches!(ch, '/' | '!' | '?'))
    });
    (!answer.is_empty()
        && !contains_tag
        && !answer.contains("```")
        && !answer.contains("~~~")
        && !answer.starts_with(['{', '['])
        && !(answer.contains('{') && answer.contains('}'))
        && !answer.to_ascii_lowercase().contains("&lt;svg"))
    .then_some(answer)
}

pub(crate) fn enhancement_request(
    messages: Vec<ChatMessage>,
    model: Option<String>,
    local_only: bool,
) -> ChatRequest {
    let mut request = ChatRequest::new(Tier::Primary, messages);
    request.model = model;
    request.local_only = local_only;
    request
}

pub(crate) fn select_raster_prompt<'a>(
    enhanced: Option<&'a str>,
    fallback: impl FnOnce() -> &'a str,
) -> &'a str {
    enhanced
        .and_then(plain_image_prompt)
        .unwrap_or_else(fallback)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn selects_plain_text_and_leaves_fallback_to_the_caller() {
        assert_eq!(
            select_raster_prompt(Some("  A forest at dusk  "), || "unused"),
            "A forest at dusk"
        );
        for output in [
            None,
            Some(""),
            Some("<svg/>"),
            Some("&lt;SVG>"),
            Some("```xml"),
            Some("{}"),
        ] {
            assert_eq!(
                select_raster_prompt(output, || "caller fallback"),
                "caller fallback"
            );
        }
    }

    #[test]
    fn preserves_enhancement_routing_arguments() {
        let request = enhancement_request(
            vec![ChatMessage::user("A forest")],
            Some("ollama/local-model".into()),
            true,
        );
        assert_eq!(request.tier, Tier::Primary);
        assert_eq!(request.model.as_deref(), Some("ollama/local-model"));
        assert!(request.local_only);
        assert_eq!(request.messages[0].content, "A forest");
    }
}
