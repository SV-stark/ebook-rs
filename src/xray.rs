use crate::book::Book;
use crate::cfi::Cfi;
use ahash::{AHashMap, AHashSet};
use serde::{Deserialize, Serialize};

/// A single entity occurrence in an eBook with CFI locator and context excerpt.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XRayMention {
    pub spine_index: usize,
    pub char_offset: usize,
    pub cfi: String,
    pub excerpt: String,
}

/// An extracted character, place, or recurring key term for offline X-Ray navigation.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XRayEntity {
    pub name: String,
    pub kind: String,
    pub count: usize,
    pub chapters: Vec<usize>,
    pub first_appearance: XRayMention,
    pub sample_mentions: Vec<XRayMention>,
}

/// Complete offline X-Ray index for a book.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct XRayIndex {
    pub total_entities: usize,
    pub entities: Vec<XRayEntity>,
}

/// Pure-Rust offline X-Ray entity & glossary extractor.
pub struct XRayExtractor;

impl XRayExtractor {
    /// Extract recurring named entities, characters, and multi-word proper-noun phrases with CFI mentions.
    pub fn extract(book: &Book, max_entities: usize) -> XRayIndex {
        let cap = max_entities.clamp(1, 500);
        let mut map: AHashMap<String, Vec<XRayMention>> = AHashMap::new();

        for spine_idx in 0..book.sections.len() {
            let Ok(sec) = book.get_section(spine_idx) else {
                continue;
            };
            collect_section_entities(spine_idx, &sec.plain_text, &mut map);
        }

        let mut entities: Vec<XRayEntity> = map
            .into_iter()
            .filter(|(name, mentions)| {
                let is_multiword = name.contains(' ');
                mentions.len() >= 2 || (is_multiword && !mentions.is_empty())
            })
            .map(|(name, mentions)| {
                let mut chapters = Vec::new();
                let mut seen = AHashSet::new();
                for m in &mentions {
                    if seen.insert(m.spine_index) {
                        chapters.push(m.spine_index);
                    }
                }
                let kind = classify_entity(&name);
                let first_appearance = mentions[0].clone();
                let sample_mentions = mentions.iter().take(5).cloned().collect();
                XRayEntity {
                    name,
                    kind,
                    count: mentions.len(),
                    chapters,
                    first_appearance,
                    sample_mentions,
                }
            })
            .collect();

        entities.sort_by(|a, b| {
            let score_a = a.count * (a.chapters.len().max(1));
            let score_b = b.count * (b.chapters.len().max(1));
            score_b
                .cmp(&score_a)
                .then_with(|| b.count.cmp(&a.count))
                .then_with(|| a.name.cmp(&b.name))
        });
        entities.truncate(cap);

        XRayIndex {
            total_entities: entities.len(),
            entities,
        }
    }
}

fn classify_entity(name: &str) -> String {
    if name.contains(' ') {
        "person_or_concept".to_string()
    } else if name
        .chars()
        .all(|c| c.is_ascii_uppercase() || !c.is_alphabetic())
    {
        "acronym".to_string()
    } else {
        "entity".to_string()
    }
}

fn is_stopword(w: &str) -> bool {
    matches!(
        w.to_ascii_lowercase().as_str(),
        "the"
            | "this"
            | "that"
            | "these"
            | "those"
            | "there"
            | "here"
            | "when"
            | "where"
            | "while"
            | "what"
            | "which"
            | "who"
            | "whom"
            | "whose"
            | "why"
            | "how"
            | "and"
            | "but"
            | "for"
            | "nor"
            | "not"
            | "yet"
            | "with"
            | "from"
            | "into"
            | "onto"
            | "upon"
            | "about"
            | "after"
            | "before"
            | "during"
            | "until"
            | "chapter"
            | "section"
            | "part"
            | "book"
            | "volume"
            | "page"
            | "figure"
            | "table"
            | "note"
            | "one"
            | "two"
            | "three"
            | "four"
            | "five"
            | "first"
            | "second"
            | "third"
            | "however"
            | "therefore"
            | "moreover"
            | "furthermore"
            | "meanwhile"
            | "although"
            | "because"
            | "since"
            | "though"
            | "unless"
            | "once"
            | "some"
            | "many"
            | "most"
            | "each"
            | "every"
            | "all"
            | "both"
            | "such"
            | "only"
            | "also"
            | "even"
            | "just"
            | "still"
            | "then"
            | "now"
            | "yes"
            | "no"
            | "she"
            | "he"
            | "they"
            | "we"
            | "you"
            | "his"
            | "her"
            | "their"
            | "our"
            | "its"
            | "monday"
            | "tuesday"
            | "wednesday"
            | "thursday"
            | "friday"
            | "saturday"
            | "sunday"
            | "january"
            | "february"
            | "march"
            | "april"
            | "may"
            | "june"
            | "july"
            | "august"
            | "september"
            | "october"
            | "november"
            | "december"
    )
}

fn collect_section_entities(
    spine_index: usize,
    plain_text: &str,
    map: &mut AHashMap<String, Vec<XRayMention>>,
) {
    // Tokenize into (byte_start, byte_end, char_offset, word)
    let mut tokens: Vec<(usize, usize, usize, &str)> = Vec::new();
    let mut tok_start: Option<(usize, usize)> = None;

    for (char_pos, (b_idx, ch)) in plain_text.char_indices().enumerate() {
        if ch.is_alphanumeric() || ch == '-' || ch == '\'' {
            if tok_start.is_none() {
                tok_start = Some((b_idx, char_pos));
            }
        } else if let Some((sb, sc)) = tok_start.take() {
            tokens.push((sb, b_idx, sc, &plain_text[sb..b_idx]));
        }
    }
    if let Some((sb, sc)) = tok_start {
        tokens.push((sb, plain_text.len(), sc, &plain_text[sb..]));
    }

    let mut i = 0usize;
    while i < tokens.len() {
        let (sb, eb, sc, w) = tokens[i];
        let trimmed = w.trim_matches(|c: char| !c.is_alphanumeric());
        let first_upper = trimmed.chars().next().is_some_and(|c| c.is_uppercase());
        if trimmed.len() >= 2 && first_upper && !is_stopword(trimmed) {
            // Try merging up to 3 consecutive capitalized tokens (e.g. "Paul Atreides", "Rust Programming")
            let mut end_idx = i;
            let mut phrase = trimmed.to_string();
            let mut end_byte = eb;
            while end_idx + 1 < tokens.len() && end_idx - i < 2 {
                let (nsb, neb, _, nw) = tokens[end_idx + 1];
                let between = &plain_text[end_byte..nsb];
                let ntrimmed = nw.trim_matches(|c: char| !c.is_alphanumeric());
                if between.chars().all(|c| c == ' ' || c == '\t')
                    && !between.is_empty()
                    && ntrimmed.len() >= 2
                    && ntrimmed.chars().next().is_some_and(|c| c.is_uppercase())
                    && !is_stopword(ntrimmed)
                {
                    phrase.push(' ');
                    phrase.push_str(ntrimmed);
                    end_byte = neb;
                    end_idx += 1;
                } else {
                    break;
                }
            }

            let excerpt = extract_excerpt(plain_text, sb, end_byte);
            let cfi = Cfi::from_spine_index(spine_index, None, sc).to_string();
            map.entry(phrase).or_default().push(XRayMention {
                spine_index,
                char_offset: sc,
                cfi,
                excerpt,
            });
            i = end_idx + 1;
        } else {
            i += 1;
        }
    }
}

fn extract_excerpt(text: &str, start_byte: usize, end_byte: usize) -> String {
    let mut left = start_byte.saturating_sub(40);
    while left > 0 && !text.is_char_boundary(left) {
        left -= 1;
    }
    let mut right = (end_byte + 40).min(text.len());
    while right < text.len() && !text.is_char_boundary(right) {
        right += 1;
    }
    text[left..right]
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}
