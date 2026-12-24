//! Shared multi-image edit target resolution for General Chat and routing.

use std::collections::{BTreeMap, BTreeSet};

use super::chat_service::RecentArtifactSummary;

#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum ImageTargetResolution {
    NoImages,
    Resolved(String),
    Ambiguous(Vec<String>),
}

pub(crate) fn is_thai_text(text: &str) -> bool {
    text.chars().any(|ch| ('\u{0e01}'..='\u{0e5b}').contains(&ch))
}

pub(crate) fn edit_picker_prompt(user_prompt: &str, has_candidates: bool) -> &'static str {
    match (is_thai_text(user_prompt), has_candidates) {
        (true, true) => "เลือกรูปที่ต้องการแก้ไข",
        (true, false) => "แนบรูปที่ต้องการแก้ไข",
        (false, true) => "Select the image you want to edit.",
        (false, false) => "Attach the image you want to edit.",
    }
}

/// Returns eligible edit candidates in newest-first order, collapsing pure 1-to-1
/// single-image edit chains while preserving multi-variant fan-outs.
pub(crate) fn eligible_edit_candidates(
    recent: &[RecentArtifactSummary],
) -> Vec<&RecentArtifactSummary> {
    let mut children_by_parent: BTreeMap<&str, Vec<&RecentArtifactSummary>> = BTreeMap::new();
    let mut count_by_turn: BTreeMap<usize, usize> = BTreeMap::new();
    for item in recent {
        *count_by_turn.entry(item.turns_ago).or_default() += 1;
        if let Some(parent_id) = item.parent_artifact_id.as_deref() {
            children_by_parent.entry(parent_id).or_default().push(item);
        }
    }
    let present_ids: BTreeSet<&str> = recent.iter().map(|item| item.artifact_id.as_str()).collect();
    let superseded: BTreeSet<&str> = children_by_parent
        .into_iter()
        .filter_map(|(parent_id, children)| {
            if !present_ids.contains(parent_id) || children.len() != 1 {
                return None;
            }
            let child = children[0];
            (count_by_turn.get(&child.turns_ago).copied().unwrap_or(0) == 1).then_some(parent_id)
        })
        .collect();

    recent
        .iter()
        .filter(|item| !superseded.contains(item.artifact_id.as_str()))
        .collect()
}

/// Resolves which image artifact should be edited for `user_prompt`.
///
/// Only `explicit_user_target` (from a user clicking a thumbnail or selecting a variant)
/// bypasses multi-image disambiguation; LLM-guessed IDs must never be passed here.
pub(crate) fn resolve_edit_image_target(
    user_prompt: &str,
    recent: &[RecentArtifactSummary],
    explicit_user_target: Option<&str>,
) -> ImageTargetResolution {
    if let Some(target_id) = explicit_user_target
        && recent.iter().any(|item| item.artifact_id == target_id)
    {
        return ImageTargetResolution::Resolved(target_id.to_string());
    }
    if let Some(selected) = recent.iter().find(|item| item.is_active_selection) {
        return ImageTargetResolution::Resolved(selected.artifact_id.clone());
    }

    let eligible = eligible_edit_candidates(recent);
    match eligible.len() {
        0 => ImageTargetResolution::NoImages,
        1 => ImageTargetResolution::Resolved(eligible[0].artifact_id.clone()),
        len => {
            if let Some(idx) = match_recency_or_ordinal(user_prompt, len) {
                return ImageTargetResolution::Resolved(eligible[idx].artifact_id.clone());
            }
            if has_conflicting_recency_or_ordinal(user_prompt, len) {
                return ImageTargetResolution::Ambiguous(
                    eligible.iter().map(|item| item.artifact_id.clone()).collect(),
                );
            }
            if let Some(idx) = match_unique_subject(user_prompt, &eligible) {
                return ImageTargetResolution::Resolved(eligible[idx].artifact_id.clone());
            }
            ImageTargetResolution::Ambiguous(
                eligible.iter().map(|item| item.artifact_id.clone()).collect(),
            )
        }
    }
}

fn contains_ascii_phrase(haystack_lower: &str, phrase: &str) -> bool {
    let bytes = haystack_lower.as_bytes();
    let p_len = phrase.len();
    for (idx, _) in haystack_lower.match_indices(phrase) {
        let before_ok = idx == 0 || !bytes[idx - 1].is_ascii_alphanumeric();
        let after_idx = idx + p_len;
        let after_ok = after_idx == bytes.len() || !bytes[after_idx].is_ascii_alphanumeric();
        if before_ok && after_ok {
            return true;
        }
    }
    false
}

fn contains_thai_digit_ordinal(haystack: &str, prefix: &str, digit: char) -> bool {
    for (idx, _) in haystack.match_indices(prefix) {
        let rest = &haystack[idx + prefix.len()..];
        let trimmed = rest.strip_prefix(' ').unwrap_or(rest);
        if let Some(after_digit) = trimmed.strip_prefix(digit)
            && !after_digit.starts_with(|c: char| c.is_ascii_digit())
        {
            return true;
        }
    }
    false
}

fn matched_ordinal_indices(prompt: &str, len: usize) -> BTreeSet<usize> {
    let lower = prompt.to_lowercase();
    let mut hits = BTreeSet::new();

    let latest_thai = [
        "รูปล่าสุด",
        "ภาพล่าสุด",
        "อันล่าสุด",
        "รูปเมื่อกี้",
        "ภาพเมื่อกี้",
        "อันเมื่อกี้",
        "รูปสุดท้าย",
        "ภาพสุดท้าย",
        "อันสุดท้าย",
    ];
    let latest_en = [
        "latest image",
        "latest picture",
        "latest photo",
        "latest one",
        "most recent",
        "newest image",
        "newest picture",
        "newest one",
        "last image",
        "last picture",
        "last one",
    ];
    if latest_thai.iter().any(|p| prompt.contains(p))
        || latest_en.iter().any(|p| contains_ascii_phrase(&lower, p))
    {
        hits.insert(0);
    }

    let first_thai = [
        "รูปแรก",
        "ภาพแรก",
        "อันแรก",
        "รูปที่หนึ่ง",
        "ภาพที่หนึ่ง",
        "อันที่หนึ่ง",
    ];
    let first_en = [
        "first image",
        "first picture",
        "first photo",
        "first one",
        "1st image",
        "1st one",
        "image 1",
        "picture 1",
    ];
    let thai_prefixes = ["รูปที่", "ภาพที่", "อันที่"];
    if first_thai.iter().any(|p| prompt.contains(p))
        || thai_prefixes
            .iter()
            .any(|pre| contains_thai_digit_ordinal(prompt, pre, '1'))
        || first_en.iter().any(|p| contains_ascii_phrase(&lower, p))
    {
        hits.insert(len - 1);
    }

    if len >= 2 {
        let second_thai = [
            "รูปที่สอง",
            "ภาพที่สอง",
            "อันที่สอง",
            "รูปสอง",
            "ภาพสอง",
        ];
        let second_en = [
            "second image",
            "second picture",
            "second photo",
            "second one",
            "2nd image",
            "2nd one",
            "image 2",
            "picture 2",
        ];
        if second_thai.iter().any(|p| prompt.contains(p))
            || thai_prefixes
                .iter()
                .any(|pre| contains_thai_digit_ordinal(prompt, pre, '2'))
            || second_en.iter().any(|p| contains_ascii_phrase(&lower, p))
        {
            hits.insert(len - 2);
        }
    }

    if len >= 3 {
        let third_thai = ["รูปที่สาม", "ภาพที่สาม", "อันที่สาม"];
        let third_en = [
            "third image",
            "third picture",
            "third photo",
            "third one",
            "3rd image",
            "3rd one",
            "image 3",
            "picture 3",
        ];
        if third_thai.iter().any(|p| prompt.contains(p))
            || thai_prefixes
                .iter()
                .any(|pre| contains_thai_digit_ordinal(prompt, pre, '3'))
            || third_en.iter().any(|p| contains_ascii_phrase(&lower, p))
        {
            hits.insert(len - 3);
        }
    }

    hits
}

fn match_recency_or_ordinal(prompt: &str, len: usize) -> Option<usize> {
    let hits = matched_ordinal_indices(prompt, len);
    (hits.len() == 1).then(|| *hits.iter().next().unwrap_or(&0))
}

fn has_conflicting_recency_or_ordinal(prompt: &str, len: usize) -> bool {
    matched_ordinal_indices(prompt, len).len() > 1
}

// Longest-first so compound edit verbs are stripped before shorter roots.
const THAI_BOILERPLATE: &[&str] = &[
    "เปลี่ยนสี",
    "ปรับแต่ง",
    "ในภาพนี้",
    "ในรูปนี้",
    "ให้หน่อย",
    "อยากให้",
    "เปลี่ยน",
    "ปรับสี",
    "แก้ไข",
    "ทำเป็น",
    "ทำให้",
    "ให้เป็น",
    "เป็นสี",
    "ภาพนี้",
    "รูปนี้",
    "อันนี้",
    "ได้ไหม",
    "ได้มั้ย",
    "กรุณา",
    "ขอรูป",
    "ขอภาพ",
    "วาดรูป",
    "วาดภาพ",
    "สร้างรูป",
    "สร้างภาพ",
    "มินิมอล",
    "ไอคอน",
    "สไตล์",
    "หน่อย",
    "ช่วย",
    "ปรับ",
    "เป็น",
    "แบบ",
    "แก้",
    "วาด",
    "สร้าง",
    "ภาพ",
    "รูป",
    "อัน",
    "ให้",
    "ของ",
    "ที่",
    "และ",
    "กับ",
    "ด้วย",
    "ขึ้น",
    "ลง",
    "ขอ",
];

const EN_STOPWORDS: &[&str] = &[
    "the",
    "this",
    "that",
    "these",
    "those",
    "and",
    "for",
    "with",
    "into",
    "from",
    "make",
    "change",
    "edit",
    "recolor",
    "turn",
    "color",
    "colour",
    "image",
    "picture",
    "photo",
    "icon",
    "style",
    "minimal",
    "minimalist",
    "draw",
    "create",
    "generate",
    "please",
    "can",
    "you",
    "one",
];

fn strip_boilerplate(text: &str) -> String {
    let mut cleaned = text.to_lowercase();
    for phrase in THAI_BOILERPLATE {
        if cleaned.contains(phrase) {
            cleaned = cleaned.replace(phrase, " ");
        }
    }
    cleaned
}

struct NormalizedCorpus {
    ascii_words: BTreeSet<String>,
    non_ascii_chunks: Vec<String>,
}

fn normalize_corpus(text: &str) -> NormalizedCorpus {
    let cleaned = strip_boilerplate(text);
    let mut ascii_words = BTreeSet::new();
    let mut non_ascii_chunks = Vec::new();
    let mut cur_ascii = String::new();
    let mut cur_non_ascii = String::new();

    let flush_ascii = |buf: &mut String, out: &mut BTreeSet<String>| {
        if buf.len() >= 3 && !EN_STOPWORDS.contains(&buf.as_str()) {
            out.insert(std::mem::take(buf));
        } else {
            buf.clear();
        }
    };
    let flush_non_ascii = |buf: &mut String, out: &mut Vec<String>| {
        if buf.chars().count() >= 3 {
            out.push(std::mem::take(buf));
        } else {
            buf.clear();
        }
    };

    for ch in cleaned.chars() {
        if ch.is_ascii_alphanumeric() {
            flush_non_ascii(&mut cur_non_ascii, &mut non_ascii_chunks);
            cur_ascii.push(ch);
        } else if !ch.is_whitespace() && ch.is_alphanumeric() {
            flush_ascii(&mut cur_ascii, &mut ascii_words);
            cur_non_ascii.push(ch);
        } else {
            flush_ascii(&mut cur_ascii, &mut ascii_words);
            flush_non_ascii(&mut cur_non_ascii, &mut non_ascii_chunks);
        }
    }
    flush_ascii(&mut cur_ascii, &mut ascii_words);
    flush_non_ascii(&mut cur_non_ascii, &mut non_ascii_chunks);

    NormalizedCorpus {
        ascii_words,
        non_ascii_chunks,
    }
}

fn maximal_shared_substrings(query_chunk: &str, candidate_chunks: &[String]) -> Vec<String> {
    let q_chars: Vec<char> = query_chunk.chars().collect();
    let q_len = q_chars.len();
    if q_len < 3 {
        return Vec::new();
    }
    let mut maximal: Vec<String> = Vec::new();
    for len in (3..=q_len).rev() {
        for start in 0..=(q_len - len) {
            let sub: String = q_chars[start..start + len].iter().collect();
            if candidate_chunks.iter().any(|c| c.contains(&sub))
                && !maximal.iter().any(|existing| existing.contains(&sub))
            {
                maximal.push(sub);
            }
        }
    }
    maximal
}

fn match_unique_subject(user_prompt: &str, eligible: &[&RecentArtifactSummary]) -> Option<usize> {
    let query = normalize_corpus(user_prompt);
    let corpora: Vec<NormalizedCorpus> = eligible
        .iter()
        .map(|item| {
            let combined = if item.lineage_prompts.is_empty() {
                item.prompt_summary.clone()
            } else {
                item.lineage_prompts.join(" ")
            };
            normalize_corpus(&combined)
        })
        .collect();

    let mut matched_candidates = BTreeSet::new();

    for word in &query.ascii_words {
        let mut hits = corpora
            .iter()
            .enumerate()
            .filter_map(|(idx, c)| c.ascii_words.contains(word).then_some(idx));
        if let Some(first) = hits.next()
            && hits.next().is_none()
        {
            matched_candidates.insert(first);
        }
    }

    for chunk in &query.non_ascii_chunks {
        for (idx, corpus) in corpora.iter().enumerate() {
            let shared = maximal_shared_substrings(chunk, &corpus.non_ascii_chunks);
            let has_exclusive = shared.iter().any(|sub| {
                corpora
                    .iter()
                    .enumerate()
                    .all(|(other_idx, other)| {
                        other_idx == idx
                            || !other.non_ascii_chunks.iter().any(|c| c.contains(sub.as_str()))
                    })
            });
            if has_exclusive {
                matched_candidates.insert(idx);
            }
        }
    }

    (matched_candidates.len() == 1).then(|| *matched_candidates.iter().next().unwrap_or(&0))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn artifact(
        id: &str,
        parent: Option<&str>,
        turns_ago: usize,
        prompts: &[&str],
    ) -> RecentArtifactSummary {
        RecentArtifactSummary {
            artifact_id: id.into(),
            file_path: format!("{id}.png"),
            agent_id: "general-chat".into(),
            agent_name: "general-chat".into(),
            prompt_summary: prompts.first().copied().unwrap_or_default().into(),
            parent_artifact_id: parent.map(str::to_owned),
            lineage_prompts: prompts.iter().map(|s| (*s).to_owned()).collect(),
            turns_ago,
            is_active_selection: false,
        }
    }

    #[test]
    fn collapses_single_image_edit_chains_and_keeps_distinct_subjects() {
        let recent = vec![
            artifact("art-hourglass", None, 0, &["วาดไอคอนนาฬิกาทรายมินิมอล"]),
            artifact(
                "art-compass-mint",
                Some("art-compass"),
                1,
                &["เปลี่ยนเข็มทิศในภาพนี้เป็นสีเขียวมิ้นต์", "วาดไอคอนเข็มทิศมินิมอล"],
            ),
            artifact("art-compass", None, 2, &["วาดไอคอนเข็มทิศมินิมอล"]),
        ];
        let eligible = eligible_edit_candidates(&recent);
        let ids: Vec<&str> = eligible.iter().map(|item| item.artifact_id.as_str()).collect();
        assert_eq!(ids, vec!["art-hourglass", "art-compass-mint"]);
    }

    #[test]
    fn preserves_multi_variant_parents_for_picker() {
        let recent = vec![
            artifact("v1", Some("source"), 0, &["softer"]),
            artifact("v2", Some("source"), 0, &["softer"]),
            artifact("source", None, 1, &["omen"]),
        ];
        let eligible = eligible_edit_candidates(&recent);
        assert_eq!(eligible.len(), 3);
        assert_eq!(eligible.last().unwrap().artifact_id, "source");
    }

    #[test]
    fn disambiguates_by_recency_ordinal_and_unique_thai_or_english_subject() {
        let recent = vec![
            artifact("art-hourglass", None, 0, &["Minimal hourglass icon"]),
            artifact(
                "art-compass-mint",
                Some("art-compass"),
                1,
                &["เปลี่ยนเข็มทิศในภาพนี้เป็นสีเขียวมิ้นต์", "วาดไอคอนเข็มทิศมินิมอล"],
            ),
            artifact("art-compass", None, 2, &["วาดไอคอนเข็มทิศมินิมอล"]),
        ];

        assert_eq!(
            resolve_edit_image_target("เปลี่ยนสีไอคอนเป็นสีทอง", &recent, None),
            ImageTargetResolution::Ambiguous(vec!["art-hourglass".into(), "art-compass-mint".into()])
        );
        assert_eq!(
            resolve_edit_image_target("เปลี่ยนเข็มทิศเป็นสีทอง", &recent, None),
            ImageTargetResolution::Resolved("art-compass-mint".into())
        );
        assert_eq!(
            resolve_edit_image_target("change the hourglass to gold", &recent, None),
            ImageTargetResolution::Resolved("art-hourglass".into())
        );
        assert_eq!(
            resolve_edit_image_target("เปลี่ยนรูปล่าสุดเป็นสีทอง", &recent, None),
            ImageTargetResolution::Resolved("art-hourglass".into())
        );
        assert_eq!(
            resolve_edit_image_target("เปลี่ยนรูปแรกเป็นสีทอง", &recent, None),
            ImageTargetResolution::Resolved("art-compass-mint".into())
        );
        assert_eq!(
            resolve_edit_image_target("edit the latest image to gold", &recent, None),
            ImageTargetResolution::Resolved("art-hourglass".into())
        );
        assert_eq!(
            resolve_edit_image_target("เปลี่ยนรูปแรกและรูปล่าสุดเป็นสีทอง", &recent, None),
            ImageTargetResolution::Ambiguous(vec!["art-hourglass".into(), "art-compass-mint".into()])
        );
        assert_eq!(
            resolve_edit_image_target("เปลี่ยนสีไอคอนเป็นสีทอง", &recent, Some("art-compass-mint")),
            ImageTargetResolution::Resolved("art-compass-mint".into())
        );
    }

    #[test]
    fn maximal_shared_substring_distinguishes_thai_shared_prefix() {
        let recent = vec![
            artifact("art-archer", None, 0, &["นักธนูพิกเซล"]),
            artifact("art-mage", None, 1, &["นักเวทพิกเซล"]),
        ];
        assert_eq!(
            resolve_edit_image_target("เปลี่ยนชุดนักเวทเป็นสีแดง", &recent, None),
            ImageTargetResolution::Resolved("art-mage".into())
        );
        assert_eq!(
            resolve_edit_image_target("เปลี่ยนสีตัวละครเป็นสีแดง", &recent, None),
            ImageTargetResolution::Ambiguous(vec!["art-archer".into(), "art-mage".into()])
        );
    }
}
