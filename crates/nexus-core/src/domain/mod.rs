pub mod agent;
pub mod approval;
pub mod brain;
pub mod chat;
pub mod mcp;
pub mod project;
pub mod prompt_boundary;
pub mod schedule;
pub mod task;
pub mod usage;

pub(crate) fn ascii_slug(raw: &str) -> String {
    let mut slug = String::with_capacity(raw.len());
    let mut separator_pending = false;
    for ch in raw.chars() {
        if ch.is_ascii_alphanumeric() {
            if separator_pending {
                slug.push('-');
                separator_pending = false;
            }
            slug.push(ch.to_ascii_lowercase());
        } else {
            separator_pending = !slug.is_empty();
        }
    }
    slug
}
