use crate::archive::EpubArchive;
use crate::book::{Book, ConversionOptions};
use crate::dom::xml_escape;
use crate::error::EbookError;
use crate::metadata::ManifestItem;
use crate::sanitizer::{SanitizeOptions, sanitize_xhtml};
use crate::section::extract_plain_text;
use regex::Regex;
use std::sync::LazyLock;

/// Programmable transform hook executed between book parsing and format export.
pub trait BookTransform: Send + Sync {
    /// Human-readable transform name.
    fn name(&self) -> &str;
    /// Mutate `book` in-place (sections, metadata, cover, etc.).
    fn transform(&self, book: &mut Book) -> Result<(), EbookError>;
}

/// Ordered pipeline of [`BookTransform`] stages applied before export.
#[derive(Default)]
pub struct TransformPipeline {
    transforms: Vec<Box<dyn BookTransform>>,
}

impl TransformPipeline {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn add<T: BookTransform + 'static>(&mut self, transform: T) -> &mut Self {
        self.transforms.push(Box::new(transform));
        self
    }

    pub fn len(&self) -> usize {
        self.transforms.len()
    }

    pub fn is_empty(&self) -> bool {
        self.transforms.is_empty()
    }

    /// Execute all registered transforms sequentially against `book`.
    pub fn run(&self, book: &mut Book) -> Result<(), EbookError> {
        for t in &self.transforms {
            t.transform(book)?;
        }
        Ok(())
    }
}

/// Converts straight ASCII quotes, `--`, and `...` into typographic curly quotes, em-dashes, and ellipses
/// outside HTML tags, `<pre>`, `<code>`, `<script>`, `<style>`, `<svg>`, and `<math>`.
pub struct SmartTypographyTransform;

impl BookTransform for SmartTypographyTransform {
    fn name(&self) -> &str {
        "smart_typography"
    }

    fn transform(&self, book: &mut Book) -> Result<(), EbookError> {
        for sec in &mut book.sections {
            sec.raw_html = apply_smart_typography_html(&sec.raw_html);
            sec.processed_html = apply_smart_typography_html(&sec.processed_html);
            sec.plain_text = extract_plain_text(&sec.processed_html);
            sec.plain_text_lower = sec.plain_text.to_lowercase();
            sec.char_count = sec.plain_text.chars().count();
        }
        Ok(())
    }
}

fn apply_smart_typography_html(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + 64);
    let mut idx = 0usize;
    let mut skip_depth = 0usize;
    while idx < html.len() {
        if let Some(lt) = html[idx..].find('<') {
            let text = &html[idx..idx + lt];
            if !text.is_empty() {
                if skip_depth == 0 {
                    out.push_str(&apply_smart_typography_text(text));
                } else {
                    out.push_str(text);
                }
            }
            let tag_start = idx + lt;
            if let Some(gt) = html[tag_start..].find('>') {
                let tag = &html[tag_start..=tag_start + gt];
                let low = tag.to_ascii_lowercase();
                if ["<script", "<style", "<code", "<pre", "<svg", "<math"]
                    .iter()
                    .any(|p| low.starts_with(p))
                    && !low.trim_end().ends_with("/>")
                {
                    skip_depth += 1;
                } else if ["</script", "</style", "</code", "</pre", "</svg", "</math"]
                    .iter()
                    .any(|p| low.starts_with(p))
                {
                    skip_depth = skip_depth.saturating_sub(1);
                }
                out.push_str(tag);
                idx = tag_start + gt + 1;
            } else {
                out.push_str(&html[tag_start..]);
                break;
            }
        } else {
            let rest = &html[idx..];
            if skip_depth == 0 {
                out.push_str(&apply_smart_typography_text(rest));
            } else {
                out.push_str(rest);
            }
            break;
        }
    }
    out
}

fn apply_smart_typography_text(text: &str) -> String {
    let s = text.replace("...", "\u{2026}").replace("--", "\u{2014}");
    let mut out = String::with_capacity(s.len());
    let chars: Vec<char> = s.chars().collect();
    for (i, &ch) in chars.iter().enumerate() {
        let prev = if i > 0 { Some(chars[i - 1]) } else { None };
        if ch == '"' {
            let open =
                prev.is_none_or(|p| p.is_whitespace() || matches!(p, '(' | '[' | '{' | '\u{2014}'));
            out.push(if open { '\u{201C}' } else { '\u{201D}' });
        } else if ch == '\'' {
            let open =
                prev.is_none_or(|p| p.is_whitespace() || matches!(p, '(' | '[' | '{' | '\u{2014}'));
            out.push(if open { '\u{2018}' } else { '\u{2019}' });
        } else {
            out.push(ch);
        }
    }
    out
}

/// Applies a compiled regex replacement across every section's HTML and updates plain text.
pub struct RegexReplaceTransform {
    label: String,
    regex: Regex,
    replacement: String,
}

impl RegexReplaceTransform {
    pub fn new(
        label: impl Into<String>,
        pattern: &str,
        replacement: impl Into<String>,
    ) -> Result<Self, EbookError> {
        let regex = Regex::new(pattern)
            .map_err(|e| EbookError::Custom(format!("Invalid transform regex: {e}")))?;
        Ok(Self {
            label: label.into(),
            regex,
            replacement: replacement.into(),
        })
    }
}

impl BookTransform for RegexReplaceTransform {
    fn name(&self) -> &str {
        &self.label
    }

    fn transform(&self, book: &mut Book) -> Result<(), EbookError> {
        for sec in &mut book.sections {
            sec.raw_html = self
                .regex
                .replace_all(&sec.raw_html, self.replacement.as_str())
                .into_owned();
            sec.processed_html = self
                .regex
                .replace_all(&sec.processed_html, self.replacement.as_str())
                .into_owned();
            sec.plain_text = extract_plain_text(&sec.processed_html);
            sec.plain_text_lower = sec.plain_text.to_lowercase();
            sec.char_count = sec.plain_text.chars().count();
        }
        Ok(())
    }
}

static RE_EMPTY_P: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<p\b[^>]*>(?:\s|&nbsp;|&#160;|<br\s*/?>)*</p>").unwrap());

/// Strips empty `<p></p>` / `<p>&nbsp;</p>` spacer paragraphs from sections.
pub struct StripEmptyParagraphsTransform;

impl BookTransform for StripEmptyParagraphsTransform {
    fn name(&self) -> &str {
        "strip_empty_paragraphs"
    }

    fn transform(&self, book: &mut Book) -> Result<(), EbookError> {
        for sec in &mut book.sections {
            sec.raw_html = RE_EMPTY_P.replace_all(&sec.raw_html, "").into_owned();
            sec.processed_html = RE_EMPTY_P.replace_all(&sec.processed_html, "").into_owned();
        }
        Ok(())
    }
}

/// Sanitizes every section using [`SanitizeOptions`], preserving MathML and inline SVG.
#[derive(Default)]
pub struct SanitizeTransform {
    pub options: SanitizeOptions,
}

impl BookTransform for SanitizeTransform {
    fn name(&self) -> &str {
        "sanitize_xhtml"
    }

    fn transform(&self, book: &mut Book) -> Result<(), EbookError> {
        for sec in &mut book.sections {
            sec.raw_html = sanitize_xhtml(&sec.raw_html, &self.options);
            sec.processed_html = sanitize_xhtml(&sec.processed_html, &self.options);
        }
        Ok(())
    }
}

/// Generates a clean SVG title/author cover image when the book has no cover image.
pub struct AutoCoverTransform;

impl BookTransform for AutoCoverTransform {
    fn name(&self) -> &str {
        "auto_cover"
    }

    fn transform(&self, book: &mut Book) -> Result<(), EbookError> {
        if book.cover_image().is_some() {
            return Ok(());
        }
        let title = if book.opf.metadata.title.trim().is_empty() {
            "Untitled"
        } else {
            book.opf.metadata.title.trim()
        };
        let author = book
            .opf
            .metadata
            .creators
            .first()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown Author");
        let svg = format!(
            "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
             <svg xmlns=\"http://www.w3.org/2000/svg\" viewBox=\"0 0 600 900\" width=\"600\" height=\"900\">\
             <rect width=\"600\" height=\"900\" fill=\"#1e293b\"/>\
             <rect x=\"36\" y=\"36\" width=\"528\" height=\"828\" fill=\"none\" stroke=\"#94a3b8\" stroke-width=\"2\"/>\
             <text x=\"300\" y=\"360\" text-anchor=\"middle\" fill=\"#f8fafc\" font-family=\"Georgia, serif\" font-size=\"36\" font-weight=\"bold\">{}</text>\
             <text x=\"300\" y=\"440\" text-anchor=\"middle\" fill=\"#cbd5e1\" font-family=\"sans-serif\" font-size=\"22\">{}</text>\
             </svg>",
            xml_escape(title),
            xml_escape(author)
        );
        let cover_path = "OEBPS/auto_cover.svg".to_string();
        book.archive.insert(&cover_path, svg.into_bytes());
        book.opf.metadata.cover_href = Some(cover_path.clone());
        book.opf.metadata.cover_id = Some("auto_cover".to_string());
        book.opf.manifest.insert(
            "auto_cover".to_string(),
            ManifestItem {
                id: "auto_cover".to_string(),
                href: "auto_cover.svg".to_string(),
                full_path: cover_path,
                media_type: EpubArchive::get_mime_type("auto_cover.svg").to_string(),
                properties: vec!["cover-image".to_string()],
                fallback: None,
                media_overlay: None,
            },
        );
        Ok(())
    }
}

/// Export helper combining `TransformPipeline` and `ConversionOptions`.
pub fn export_with_pipeline(
    book: &Book,
    format: &str,
    options: &ConversionOptions,
    pipeline: &TransformPipeline,
) -> Result<Vec<u8>, EbookError> {
    let mut working = book.clone();
    pipeline.run(&mut working)?;
    working.export_format_bytes_with_options(format, options)
}
