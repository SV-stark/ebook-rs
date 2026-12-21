use serde::{Deserialize, Serialize};

/// A parsed EPUB Canonical Fragment Identifier (CFI).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Cfi {
    pub raw: String,
    pub path: CfiPath,
    pub range_start: Option<CfiPath>,
    pub range_end: Option<CfiPath>,
}

/// DOM Element target resolved from CFI element steps and ID assertions.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CfiDomTarget {
    pub element_id: Option<String>,
    pub css_selector: String,
    pub char_offset: usize,
}

/// A path component inside a CFI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CfiPath {
    pub steps: Vec<CfiStep>,
    pub offset: Option<CfiOffset>,
}

/// A single step in a CFI path (e.g. `/6/4[chap01ref]!`).
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CfiStep {
    pub index: usize,
    pub indirection: bool,
    pub element_id: Option<String>,
}

/// Character or temporal offset at the end of a CFI path.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum CfiOffset {
    Character(usize),
    Temporal(f64),
    Spatial(f64, f64),
}

impl Cfi {
    /// Parse a CFI string representation into a structured `Cfi`.
    pub fn parse(cfi_str: &str) -> Result<Self, crate::error::EbookError> {
        Self::parse_inner(cfi_str).map_err(crate::error::EbookError::InvalidFormat)
    }

    fn parse_inner(cfi_str: &str) -> Result<Self, String> {
        let clean = cfi_str.trim();
        let payload = if clean.starts_with("epubcfi(") && clean.ends_with(')') {
            &clean[8..clean.len() - 1]
        } else {
            clean
        };

        if let Some(parts) = split_cfi_range(payload) {
            // Range CFI: /6/2!/4/2/1, :10, :45
            let parent_str = parts[0];
            let start_str = parts[1];
            let end_str = parts[2];

            let parent_path = parse_single_path(parent_str)?;
            let mut start_path = parse_single_path(start_str)?;
            let mut end_path = parse_single_path(end_str)?;

            // Combine parent steps into range endpoints
            let mut full_start_steps = parent_path.steps.clone();
            full_start_steps.append(&mut start_path.steps);
            let combined_start = CfiPath {
                steps: full_start_steps,
                offset: start_path.offset,
            };

            let mut full_end_steps = parent_path.steps.clone();
            full_end_steps.append(&mut end_path.steps);
            let combined_end = CfiPath {
                steps: full_end_steps,
                offset: end_path.offset,
            };

            Ok(Self {
                raw: cfi_str.to_string(),
                path: combined_start.clone(),
                range_start: Some(combined_start),
                range_end: Some(combined_end),
            })
        } else {
            let path = parse_single_path(payload)?;
            Ok(Self {
                raw: cfi_str.to_string(),
                path,
                range_start: None,
                range_end: None,
            })
        }
    }

    /// Helper constructor: Create a simple CFI pointing to a spine index and character offset.
    /// B5 Fix: Support optional element_id assertion to preserve CFI id assertions on roundtrip.
    pub fn from_spine_index(
        spine_index: usize,
        element_id: Option<&str>,
        char_offset: usize,
    ) -> Self {
        let spine_step_idx = (spine_index + 1) * 2;
        let steps = vec![
            CfiStep {
                index: 6,
                indirection: false,
                element_id: None,
            },
            CfiStep {
                index: spine_step_idx,
                indirection: true,
                element_id: element_id.map(|s| s.to_string()),
            },
            CfiStep {
                index: 4,
                indirection: false,
                element_id: None,
            },
            CfiStep {
                index: 2,
                indirection: false,
                element_id: None,
            },
            CfiStep {
                index: 1,
                indirection: false,
                element_id: None,
            },
        ];

        let id_str = element_id.map(|s| format!("[{}]", s)).unwrap_or_default();
        let raw = format!(
            "epubcfi(/6/{}{}!/4/2/1:{})",
            spine_step_idx, id_str, char_offset
        );
        let path = CfiPath {
            steps: steps.clone(),
            offset: Some(CfiOffset::Character(char_offset)),
        };

        Self {
            raw,
            path,
            range_start: None,
            range_end: None,
        }
    }

    /// Extract the 0-based spine item index from this CFI, returning an error if no indirection step `!` is found (B5 Fix).
    pub fn try_spine_index(&self) -> Result<usize, crate::error::EbookError> {
        for step in &self.path.steps {
            if step.indirection && step.index >= 2 {
                return Ok((step.index / 2) - 1);
            }
        }
        Err(crate::error::EbookError::InvalidFormat(
            "CFI missing indirection step ('!')".to_string(),
        ))
    }

    /// Extract the 0-based spine item index from this CFI (defaults to 0 if missing indirection).
    pub fn spine_index(&self) -> usize {
        self.try_spine_index().unwrap_or(0)
    }

    /// Extract character offset.
    pub fn char_offset(&self) -> usize {
        match self.path.offset {
            Some(CfiOffset::Character(off)) => off,
            _ => 0,
        }
    }

    /// Create a canonical Range CFI from two point CFIs (`epubcfi(<parent>,<start>,<end>)`).
    pub fn from_range(start: &Cfi, end: &Cfi) -> Result<Self, crate::error::EbookError> {
        Self::from_range_inner(start, end).map_err(crate::error::EbookError::InvalidFormat)
    }

    fn from_range_inner(start: &Cfi, end: &Cfi) -> Result<Self, String> {
        let s_path = start.range_start.as_ref().unwrap_or(&start.path);
        let e_path = end.range_end.as_ref().unwrap_or(&end.path);
        let (s, e) = if Self::compare_paths(s_path, e_path) == std::cmp::Ordering::Greater {
            (e_path.clone(), s_path.clone())
        } else {
            (s_path.clone(), e_path.clone())
        };

        let mut common_len = 0usize;
        for (a, b) in s.steps.iter().zip(e.steps.iter()) {
            if a.index == b.index && a.indirection == b.indirection {
                common_len += 1;
            } else {
                break;
            }
        }
        if common_len == 0 {
            return Err("Start and end CFIs share no common ancestor steps".to_string());
        }

        let parent_path = CfiPath {
            steps: s.steps[..common_len].to_vec(),
            offset: None,
        };
        let rel_start = CfiPath {
            steps: s.steps[common_len..].to_vec(),
            offset: s.offset.clone(),
        };
        let rel_end = CfiPath {
            steps: e.steps[common_len..].to_vec(),
            offset: e.offset.clone(),
        };
        let raw = format!(
            "epubcfi({},{},{})",
            format_path(&parent_path),
            format_path(&rel_start),
            format_path(&rel_end)
        );
        Ok(Self {
            raw,
            path: s.clone(),
            range_start: Some(s),
            range_end: Some(e),
        })
    }

    /// Helper constructor: Create a range CFI pointing to a spine index and character span.
    pub fn from_spine_range(
        spine_index: usize,
        element_id: Option<&str>,
        start_offset: usize,
        end_offset: usize,
    ) -> Self {
        let start = Self::from_spine_index(spine_index, element_id, start_offset);
        let end = Self::from_spine_index(spine_index, element_id, end_offset);
        Self::from_range(&start, &end).unwrap_or(start)
    }

    /// Map a plain-text character offset in an HTML section back to a canonical CFI.
    pub fn from_plain_text_offset(spine_index: usize, html: &str, char_offset: usize) -> Self {
        let plain_len = crate::section::extract_plain_text(html).chars().count();
        Self::from_spine_index(spine_index, None, char_offset.min(plain_len))
    }

    /// Returns `true` if this CFI represents a range rather than a single point.
    pub fn is_range(&self) -> bool {
        self.range_start.is_some() && self.range_end.is_some()
    }

    /// Return the start endpoint as a point CFI.
    pub fn start_cfi(&self) -> Self {
        let p = self.range_start.as_ref().unwrap_or(&self.path).clone();
        let raw = format!("epubcfi({})", format_path(&p));
        Self {
            raw,
            path: p,
            range_start: None,
            range_end: None,
        }
    }

    /// Return the end endpoint as a point CFI.
    pub fn end_cfi(&self) -> Self {
        let p = self.range_end.as_ref().unwrap_or(&self.path).clone();
        let raw = format!("epubcfi({})", format_path(&p));
        Self {
            raw,
            path: p,
            range_start: None,
            range_end: None,
        }
    }

    /// Compare two [`CfiPath`] values step-by-step, then by terminal offset.
    pub fn compare_paths(a: &CfiPath, b: &CfiPath) -> std::cmp::Ordering {
        for (sa, sb) in a.steps.iter().zip(b.steps.iter()) {
            let ord = sa.index.cmp(&sb.index);
            if ord != std::cmp::Ordering::Equal {
                return ord;
            }
        }
        let len_ord = a.steps.len().cmp(&b.steps.len());
        if len_ord != std::cmp::Ordering::Equal {
            return len_ord;
        }
        match (&a.offset, &b.offset) {
            (None, None) => std::cmp::Ordering::Equal,
            (None, Some(_)) => std::cmp::Ordering::Less,
            (Some(_), None) => std::cmp::Ordering::Greater,
            (Some(CfiOffset::Character(ca)), Some(CfiOffset::Character(cb))) => ca.cmp(cb),
            (Some(CfiOffset::Temporal(ta)), Some(CfiOffset::Temporal(tb))) => ta.total_cmp(tb),
            (Some(CfiOffset::Spatial(x1, y1)), Some(CfiOffset::Spatial(x2, y2))) => {
                x1.total_cmp(x2).then_with(|| y1.total_cmp(y2))
            }
            (Some(oa), Some(ob)) => offset_kind_rank(oa).cmp(&offset_kind_rank(ob)),
        }
    }

    /// Sort a slice of CFIs in canonical reading order.
    pub fn sort_slice(cfis: &mut [Cfi]) {
        cfis.sort_by(|a, b| a.compare(b));
    }

    /// Returns `true` if `other` lies completely within `self` (for range CFIs, `[start, end]`).
    pub fn contains(&self, other: &Cfi) -> bool {
        let a_start = self.range_start.as_ref().unwrap_or(&self.path);
        let a_end = self.range_end.as_ref().unwrap_or(&self.path);
        let b_start = other.range_start.as_ref().unwrap_or(&other.path);
        let b_end = other.range_end.as_ref().unwrap_or(&other.path);
        Self::compare_paths(a_start, b_start) != std::cmp::Ordering::Greater
            && Self::compare_paths(a_end, b_end) != std::cmp::Ordering::Less
    }

    /// Returns `true` if `self` and `other` intersect (share any point or span).
    pub fn overlaps(&self, other: &Cfi) -> bool {
        let a_start = self.range_start.as_ref().unwrap_or(&self.path);
        let a_end = self.range_end.as_ref().unwrap_or(&self.path);
        let b_start = other.range_start.as_ref().unwrap_or(&other.path);
        let b_end = other.range_end.as_ref().unwrap_or(&other.path);
        Self::compare_paths(a_start, b_end) != std::cmp::Ordering::Greater
            && Self::compare_paths(b_start, a_end) != std::cmp::Ordering::Greater
    }

    /// Compare two CFIs step-by-step along their path steps, then by terminal offset.
    pub fn compare(&self, other: &Self) -> std::cmp::Ordering {
        Self::compare_paths(&self.path, &other.path)
    }

    /// Resolve IDPF element steps and assertion IDs into CSS DOM selectors and target element IDs (F1 Fix).
    pub fn resolve_dom_path(&self, html: &str) -> Option<CfiDomTarget> {
        let mut element_id = None;
        let mut selectors = Vec::new();

        // Steps before the `!` indirection describe the **OPF package document** (e.g. `/6` is the
        // spine element), not the content document being rendered. Translating them into
        // `*:nth-child()` selectors anchored the chain in the wrong document, so every ID-less
        // CFI the crate itself emits — `epubcfi(/6/2!/4/2/1:42)` — resolved to
        // `*:nth-child(3) > *:nth-child(2) > *:nth-child(1)` and never matched the intended
        // element. Only collect selectors once we are past the indirection.
        let mut in_document = false;
        for step in &self.path.steps {
            if step.indirection {
                in_document = true;
                continue;
            }
            if !in_document {
                continue;
            }
            if let Some(id) = &step.element_id {
                element_id = Some(id.clone());
                selectors.push(format!("#{}", id));
            } else if step.index >= 2 && step.index.is_multiple_of(2) {
                let child_num = step.index / 2;
                selectors.push(format!("*:nth-child({})", child_num));
            }
        }

        // Prune selectors prior to the last ID anchor if present
        if let Some(id_idx) = selectors.iter().rposition(|s| s.starts_with('#')) {
            selectors = selectors[id_idx..].to_vec();
        }

        let css_selector = if selectors.is_empty() {
            "body".to_string()
        } else {
            selectors.join(" > ")
        };

        // Fallback: a CFI carrying `[id]` assertions must resolve to an element that actually
        // exists in the target HTML. Because the loop above already records `element_id` from any
        // step carrying an assertion, this block was only ever reachable via the direct field
        // check below; keep it that way rather than testing an impossible `is_none` state.
        if element_id.is_none() && !self.path.steps.iter().any(|s| s.element_id.is_some()) {
            // No assertions at all: nothing to verify.
        } else if element_id.is_some() {
            // Only trust the recorded id once it is present in the document.
            if let Some(id) = &element_id {
                let id_lower = id.to_ascii_lowercase();
                let present = html
                    .to_ascii_lowercase()
                    .contains(&format!("id=\"{id_lower}\""))
                    || html
                        .to_ascii_lowercase()
                        .contains(&format!("id='{id_lower}'"));
                if !present {
                    element_id = None;
                }
            }
        }

        Some(CfiDomTarget {
            element_id,
            css_selector,
            char_offset: self.char_offset(),
        })
    }

    /// Convert back to formatted `epubcfi(...)` string.
    pub fn to_cfi_string(&self) -> String {
        if let (Some(start), Some(end)) = (&self.range_start, &self.range_end) {
            let mut common_len = 0usize;
            for (a, b) in start.steps.iter().zip(end.steps.iter()) {
                if a.index == b.index && a.indirection == b.indirection {
                    common_len += 1;
                } else {
                    break;
                }
            }
            if common_len > 0 {
                let parent = CfiPath {
                    steps: start.steps[..common_len].to_vec(),
                    offset: None,
                };
                let rel_start = CfiPath {
                    steps: start.steps[common_len..].to_vec(),
                    offset: start.offset.clone(),
                };
                let rel_end = CfiPath {
                    steps: end.steps[common_len..].to_vec(),
                    offset: end.offset.clone(),
                };
                return format!(
                    "epubcfi({},{},{})",
                    format_path(&parent),
                    format_path(&rel_start),
                    format_path(&rel_end)
                );
            }
            format!(
                "epubcfi({},{},{})",
                format_path(&self.path),
                format_path(start),
                format_path(end)
            )
        } else {
            format!("epubcfi({})", format_path(&self.path))
        }
    }
}

fn offset_kind_rank(off: &CfiOffset) -> u8 {
    match off {
        CfiOffset::Character(_) => 0,
        CfiOffset::Temporal(_) => 1,
        CfiOffset::Spatial(_, _) => 2,
    }
}

impl std::fmt::Display for Cfi {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.to_cfi_string())
    }
}

fn parse_single_path(s: &str) -> Result<CfiPath, String> {
    let mut steps = Vec::new();
    let mut offset = None;

    let mut chars = s.chars().peekable();
    let mut current_num = String::new();
    let mut indirection;

    while let Some(&ch) = chars.peek() {
        if ch == '/' {
            chars.next();
            current_num.clear();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_digit() {
                    current_num.push(c);
                    chars.next();
                } else {
                    break;
                }
            }

            if !current_num.is_empty() {
                let idx: usize = current_num.parse().unwrap_or(0);

                // Check for element_id assertion [id]
                let mut element_id = None;
                if let Some(&'[') = chars.peek() {
                    chars.next();
                    let mut id_str = String::new();
                    let mut escaped = false;
                    while let Some(&c) = chars.peek() {
                        if escaped {
                            id_str.push(c);
                            chars.next();
                            escaped = false;
                            continue;
                        }
                        if c == '^' {
                            escaped = true;
                            chars.next();
                            continue;
                        }
                        if c == ']' {
                            chars.next();
                            break;
                        }
                        id_str.push(c);
                        chars.next();
                    }
                    element_id = Some(id_str);
                }

                // Check for indirection !
                if let Some(&'!') = chars.peek() {
                    indirection = true;
                    chars.next();
                } else {
                    indirection = false;
                }

                steps.push(CfiStep {
                    index: idx,
                    indirection,
                    element_id,
                });
            }
        } else if ch == ':' {
            chars.next();
            let mut off_num = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_digit() {
                    off_num.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            if let Ok(off) = off_num.parse::<usize>() {
                offset = Some(CfiOffset::Character(off));
            }
        } else if ch == '~' {
            chars.next();
            let mut num = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_digit() || c == '.' {
                    num.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            if let Ok(secs) = num.parse::<f64>() {
                offset = Some(CfiOffset::Temporal(secs));
            }
        } else if ch == '@' {
            chars.next();
            let mut x_str = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_digit() || c == '.' {
                    x_str.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            if chars.peek() == Some(&':') {
                chars.next();
            }
            let mut y_str = String::new();
            while let Some(&c) = chars.peek() {
                if c.is_ascii_digit() || c == '.' {
                    y_str.push(c);
                    chars.next();
                } else {
                    break;
                }
            }
            if let (Ok(x), Ok(y)) = (x_str.parse::<f64>(), y_str.parse::<f64>()) {
                offset = Some(CfiOffset::Spatial(x, y));
            }
        } else {
            chars.next();
        }
    }

    Ok(CfiPath { steps, offset })
}

fn split_cfi_range(payload: &str) -> Option<Vec<&str>> {
    let mut parts = Vec::new();
    let mut in_bracket = false;
    let mut escaped = false;
    let mut last_idx = 0;

    for (idx, c) in payload.char_indices() {
        if escaped {
            escaped = false;
            continue;
        }
        match c {
            '^' => escaped = true,
            '[' => in_bracket = true,
            ']' => in_bracket = false,
            ',' if !in_bracket => {
                parts.push(&payload[last_idx..idx]);
                last_idx = idx + 1;
            }
            _ => {}
        }
    }
    if parts.is_empty() {
        None
    } else {
        parts.push(&payload[last_idx..]);
        if parts.len() >= 3 { Some(parts) } else { None }
    }
}

fn format_path(path: &CfiPath) -> String {
    use std::fmt::Write as _;
    let mut out = String::new();
    for step in &path.steps {
        let _ = write!(out, "/{}", step.index);
        if let Some(ref id) = step.element_id {
            out.push('[');
            for c in id.chars() {
                if matches!(c, '^' | '[' | ']' | '(' | ')' | ',' | ';' | '!') {
                    out.push('^');
                }
                out.push(c);
            }
            out.push(']');
        }
        if step.indirection {
            out.push('!');
        }
    }
    match path.offset {
        Some(CfiOffset::Character(off)) => {
            let _ = write!(out, ":{off}");
        }
        Some(CfiOffset::Temporal(t)) => {
            let _ = write!(out, "~{t}");
        }
        Some(CfiOffset::Spatial(x, y)) => {
            let _ = write!(out, "@{x}:{y}");
        }
        None => {}
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_cfi_parsing_and_formatting() {
        let cfi_str = "epubcfi(/6/4[chap01ref]!/4/2/10/1:42)";
        let cfi = Cfi::parse(cfi_str).unwrap();

        assert_eq!(cfi.spine_index(), 1);
        assert_eq!(cfi.char_offset(), 42);
        assert_eq!(cfi.to_string(), cfi_str);
    }

    #[test]
    fn test_cfi_with_comma_in_id() {
        let cfi_str = "epubcfi(/6/4[chap01,heading]!/4/2:10)";
        let cfi = Cfi::parse(cfi_str).expect("CFI with comma in ID should parse as single path");
        assert_eq!(cfi.spine_index(), 1);
        assert_eq!(cfi.char_offset(), 10);
        assert!(cfi.range_start.is_none());
    }
}
