use regex::Regex;
use serde::{Deserialize, Serialize};
use std::sync::LazyLock;

/// Reader color theme preset.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThemeMode {
    #[default]
    Light,
    Dark,
    Sepia,
    HighContrast,
}

impl ThemeMode {
    /// Parse a theme name (`"light"`, `"dark"`, `"sepia"`, `"high_contrast"` / `"high-contrast"`).
    pub fn from_str_lossy(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "dark" | "night" => Self::Dark,
            "sepia" | "warm" => Self::Sepia,
            "high_contrast" | "high-contrast" | "contrast" => Self::HighContrast,
            _ => Self::Light,
        }
    }
}

/// Readium CSS–compatible reader typography & layout settings.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct TypographySettings {
    pub theme: ThemeMode,
    pub font_family: Option<String>,
    pub font_size_pct: u16,
    pub line_height: f32,
    pub margin_px: u16,
    pub column_count: u8,
    pub text_align: Option<String>,
    pub bionic_reading: bool,
    pub open_dyslexic: bool,
}

impl Default for TypographySettings {
    fn default() -> Self {
        Self {
            theme: ThemeMode::Light,
            font_family: None,
            font_size_pct: 100,
            line_height: 1.6,
            margin_px: 32,
            column_count: 1,
            text_align: None,
            bionic_reading: false,
            open_dyslexic: false,
        }
    }
}

/// Configuration for hostile-EPUB XHTML & CSS sanitization.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SanitizeOptions {
    pub strip_scripts: bool,
    pub strip_event_handlers: bool,
    pub block_external_urls: bool,
    pub preserve_mathml: bool,
    pub preserve_svg: bool,
    pub remap_colors_for_theme: Option<ThemeMode>,
}

impl Default for SanitizeOptions {
    fn default() -> Self {
        Self {
            strip_scripts: true,
            strip_event_handlers: true,
            block_external_urls: true,
            preserve_mathml: true,
            preserve_svg: true,
            remap_colors_for_theme: None,
        }
    }
}

static RE_SCRIPT_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<script\b[^>]*>.*?</script>|<script\b[^>]*/?>").unwrap());
static RE_DANGEROUS_BLOCKS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)<iframe\b[^>]*>.*?</iframe>|<object\b[^>]*>.*?</object>|<embed\b[^>]*>.*?</embed>|<form\b[^>]*>.*?</form>|<(?:iframe|object|embed|form)\b[^>]*/?>",
    )
    .unwrap()
});
static RE_STYLE_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)(<style\b[^>]*>)(.*?)(</style>)").unwrap());
static RE_EVENT_HANDLER_DQ: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)\s+on[a-z0-9_-]+\s*=\s*"[^"]*""#).unwrap());
static RE_EVENT_HANDLER_SQ: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)\s+on[a-z0-9_-]+\s*=\s*'[^']*'").unwrap());
static RE_EVENT_HANDLER_UQ: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)\s+on[a-z0-9_-]+\s*=\s*[^\s>]+").unwrap());
static RE_JS_URI_DQ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)\b(href|src|xlink:href|action|poster)\s*=\s*"\s*(?:javascript:|vbscript:|data:text/html)[^"]*""#).unwrap()
});
static RE_JS_URI_SQ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)\b(href|src|xlink:href|action|poster)\s*=\s*'\s*(?:javascript:|vbscript:|data:text/html)[^']*'").unwrap()
});
static RE_EXTERNAL_IMG_LINK_DQ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)(<(?:img|link|source)\b[^>]*?\b(?:src|href)\s*=\s*")https?://[^"]*(")"#)
        .unwrap()
});
static RE_EXTERNAL_IMG_LINK_SQ: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?is)(<(?:img|link|source)\b[^>]*?\b(?:src|href)\s*=\s*')https?://[^']*(')")
        .unwrap()
});
static RE_STYLE_ATTR_DQ: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)(\bstyle\s*=\s*")([^"]*)(")"#).unwrap());
static RE_CSS_COLOR_DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)\b(color|background-color|background)\s*:\s*([^;}{]+?)(!important)?\s*(;|}|$)",
    )
    .unwrap()
});
static RE_MATHML_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<math\b[^>]*>.*?</math>").unwrap());
static RE_SVG_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<svg\b[^>]*>.*?</svg>").unwrap());

/// Sanitize hostile EPUB XHTML/HTML while preserving MathML (`<math>`) and inline SVG (`<svg>`).
pub fn sanitize_xhtml(html: &str, options: &SanitizeOptions) -> String {
    let mut out = html.to_string();

    if options.strip_scripts {
        out = RE_SCRIPT_BLOCK.replace_all(&out, "").into_owned();
        out = RE_DANGEROUS_BLOCKS.replace_all(&out, "").into_owned();
    }

    if options.strip_event_handlers {
        out = RE_EVENT_HANDLER_DQ.replace_all(&out, "").into_owned();
        out = RE_EVENT_HANDLER_SQ.replace_all(&out, "").into_owned();
        out = RE_EVENT_HANDLER_UQ.replace_all(&out, "").into_owned();
        out = RE_JS_URI_DQ
            .replace_all(&out, "$1=\"#blocked\"")
            .into_owned();
        out = RE_JS_URI_SQ.replace_all(&out, "$1='#blocked'").into_owned();
    }

    if options.block_external_urls {
        out = RE_EXTERNAL_IMG_LINK_DQ
            .replace_all(&out, "${1}about:blank${2}")
            .into_owned();
        out = RE_EXTERNAL_IMG_LINK_SQ
            .replace_all(&out, "${1}about:blank${2}")
            .into_owned();
    }

    if !options.preserve_mathml {
        out = RE_MATHML_BLOCK.replace_all(&out, "").into_owned();
    }
    if !options.preserve_svg {
        out = RE_SVG_BLOCK.replace_all(&out, "").into_owned();
    }

    if let Some(theme) = options.remap_colors_for_theme
        && theme != ThemeMode::Light
    {
        out = RE_STYLE_BLOCK
            .replace_all(&out, |caps: &regex::Captures| {
                let remapped = remap_css_colors_for_theme(&caps[2], theme);
                format!("{}{}{}", &caps[1], remapped, &caps[3])
            })
            .into_owned();
        out = RE_STYLE_ATTR_DQ
            .replace_all(&out, |caps: &regex::Captures| {
                let remapped = remap_css_colors_for_theme(&caps[2], theme);
                format!("{}{}{}", &caps[1], remapped, &caps[3])
            })
            .into_owned();
    }

    out
}

/// Remap hardcoded CSS foreground/background colors so dark/sepia/high-contrast themes stay legible.
pub fn remap_css_colors_for_theme(css: &str, theme: ThemeMode) -> String {
    if theme == ThemeMode::Light {
        return css.to_string();
    }
    let (fg_target, bg_target) = match theme {
        ThemeMode::Light => ("#1a1a1a", "#ffffff"),
        ThemeMode::Dark => ("#e4e4e7", "#141417"),
        ThemeMode::Sepia => ("#3b2f22", "#f4ecd8"),
        ThemeMode::HighContrast => ("#ffffff", "#000000"),
    };

    RE_CSS_COLOR_DECL
        .replace_all(css, |caps: &regex::Captures| {
            let prop = &caps[1];
            let val = caps[2].trim();
            let imp = caps.get(3).map(|m| m.as_str()).unwrap_or("");
            let term = &caps[4];
            let val_low = val.to_ascii_lowercase();

            if val_low == "transparent" || val_low == "inherit" || val_low == "currentcolor" {
                return caps[0].to_string();
            }

            let prop_low = prop.to_ascii_lowercase();
            let is_bg = prop_low == "background" || prop_low == "background-color";
            if is_bg && is_light_color(&val_low) {
                let space_imp = if imp.is_empty() { "" } else { " !important" };
                format!("{prop}: {bg_target}{space_imp}{term}")
            } else if !is_bg && is_dark_color(&val_low) {
                let space_imp = if imp.is_empty() { "" } else { " !important" };
                format!("{prop}: {fg_target}{space_imp}{term}")
            } else {
                caps[0].to_string()
            }
        })
        .into_owned()
}

fn is_dark_color(val_low: &str) -> bool {
    matches!(
        val_low,
        "black" | "#000" | "#000000" | "#111" | "#111111" | "#222" | "#222222" | "#333" | "#333333"
    ) || parse_hex_luminance(val_low).is_some_and(|lum| lum < 0.25)
        || val_low.starts_with("rgb(0,")
        || val_low.starts_with("rgb(1")
        || val_low.starts_with("rgb(2")
}

fn is_light_color(val_low: &str) -> bool {
    matches!(
        val_low,
        "white" | "#fff" | "#ffffff" | "#f8f8f8" | "#fafafa" | "#eee" | "#eeeeee" | "ivory"
    ) || parse_hex_luminance(val_low).is_some_and(|lum| lum > 0.72)
}

fn parse_hex_luminance(val_low: &str) -> Option<f32> {
    let hex = val_low.strip_prefix('#')?;
    let (r, g, b) = if hex.len() == 3 {
        let r = u8::from_str_radix(&hex[0..1], 16).ok()? * 17;
        let g = u8::from_str_radix(&hex[1..2], 16).ok()? * 17;
        let b = u8::from_str_radix(&hex[2..3], 16).ok()? * 17;
        (r, g, b)
    } else if hex.len() == 6 {
        let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
        let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
        let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
        (r, g, b)
    } else {
        return None;
    };
    Some((0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0)
}

/// Apply Bionic Reading fixation emphasis (`<b class="ebook-bionic">...</b>`) to HTML text nodes,
/// skipping `<script>`, `<style>`, `<code>`, `<pre>`, `<svg>`, and `<math>` subtrees.
pub fn transform_bionic_reading(html: &str) -> String {
    let mut out = String::with_capacity(html.len() + html.len() / 4);
    let mut idx = 0usize;
    let mut skip_depth: usize = 0;

    while idx < html.len() {
        if let Some(lt_rel) = html[idx..].find('<') {
            let text = &html[idx..idx + lt_rel];
            if !text.is_empty() {
                if skip_depth == 0 {
                    append_bionic_text(text, &mut out);
                } else {
                    out.push_str(text);
                }
            }
            let tag_start = idx + lt_rel;
            if let Some(gt_rel) = html[tag_start..].find('>') {
                let tag = &html[tag_start..=tag_start + gt_rel];
                let tag_low = tag.to_ascii_lowercase();
                if is_bionic_skip_open(&tag_low) && !tag_low.trim_end().ends_with("/>") {
                    skip_depth += 1;
                } else if is_bionic_skip_close(&tag_low) {
                    skip_depth = skip_depth.saturating_sub(1);
                }
                out.push_str(tag);
                idx = tag_start + gt_rel + 1;
            } else {
                out.push_str(&html[tag_start..]);
                break;
            }
        } else {
            let rest = &html[idx..];
            if skip_depth == 0 {
                append_bionic_text(rest, &mut out);
            } else {
                out.push_str(rest);
            }
            break;
        }
    }
    out
}

fn is_bionic_skip_open(tag_low: &str) -> bool {
    ["<script", "<style", "<code", "<pre", "<svg", "<math"]
        .iter()
        .any(|p| {
            tag_low.starts_with(p)
                && tag_low
                    .as_bytes()
                    .get(p.len())
                    .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>')
        })
}

fn is_bionic_skip_close(tag_low: &str) -> bool {
    ["</script", "</style", "</code", "</pre", "</svg", "</math"]
        .iter()
        .any(|p| tag_low.starts_with(p))
}

fn append_bionic_text(text: &str, out: &mut String) {
    let mut chars = text.char_indices().peekable();
    while let Some(&(start, ch)) = chars.peek() {
        if ch == '&' {
            // Preserve HTML entity verbatim
            let mut end = text.len();
            let mut found_semi = false;
            for (pos, c) in chars.by_ref() {
                if c == ';' {
                    end = pos + c.len_utf8();
                    found_semi = true;
                    break;
                }
                if c.is_whitespace() || c == '<' {
                    end = pos;
                    break;
                }
            }
            let _ = found_semi;
            out.push_str(&text[start..end]);
            continue;
        }
        if ch.is_alphabetic() {
            let mut end = start + ch.len_utf8();
            let mut char_count = 0usize;
            while let Some(&(pos, c)) = chars.peek() {
                if c.is_alphanumeric() {
                    end = pos + c.len_utf8();
                    char_count += 1;
                    chars.next();
                } else {
                    break;
                }
            }
            let word = &text[start..end];
            if char_count <= 1 {
                out.push_str(word);
            } else {
                let prefix_chars = (char_count as f32 * 0.45).ceil() as usize;
                let prefix_chars = prefix_chars.clamp(1, char_count.saturating_sub(1).max(1));
                let split_byte = word
                    .char_indices()
                    .nth(prefix_chars)
                    .map(|(b, _)| b)
                    .unwrap_or(word.len());
                out.push_str("<b class=\"ebook-bionic\">");
                out.push_str(&word[..split_byte]);
                out.push_str("</b>");
                out.push_str(&word[split_byte..]);
            }
        } else {
            out.push(ch);
            chars.next();
        }
    }
}

/// Generate Readium CSS–compatible stylesheet rules for theme, typography, and layout settings.
pub fn generate_readium_css(settings: &TypographySettings) -> String {
    let (bg, fg, link) = match settings.theme {
        ThemeMode::Light => ("#ffffff", "#1a1a1a", "#0969da"),
        ThemeMode::Dark => ("#141417", "#e4e4e7", "#79c0ff"),
        ThemeMode::Sepia => ("#f4ecd8", "#3b2f22", "#8b4513"),
        ThemeMode::HighContrast => ("#000000", "#ffffff", "#ffff00"),
    };

    let font_stack = if settings.open_dyslexic {
        "'OpenDyslexic', 'Comic Sans MS', sans-serif".to_string()
    } else if let Some(ref f) = settings.font_family {
        f.clone()
    } else {
        "system-ui, -apple-system, Georgia, serif".to_string()
    };

    let font_pct = settings.font_size_pct.clamp(50, 400);
    let line_height = settings.line_height.clamp(1.0, 3.0);
    let cols = settings.column_count.clamp(1, 4);
    let align_css = settings
        .text_align
        .as_deref()
        .map(|a| format!("text-align: {a} !important;"))
        .unwrap_or_default();

    format!(
        ":root {{ --USER__backgroundColor: {bg}; --USER__textColor: {fg}; --USER__fontSize: {font_pct}%; --USER__lineHeight: {line_height}; }}\n\
         html, body {{ background-color: {bg} !important; color: {fg} !important; font-family: {font_stack}; font-size: {font_pct}%; line-height: {line_height}; margin: 0; padding: {margin}px; {align_css} }}\n\
         body {{ column-count: {cols}; column-gap: 2.5em; }}\n\
         a {{ color: {link}; }}\n\
         img, svg, math {{ max-width: 100%; height: auto; }}\n\
         .ebook-bionic {{ font-weight: 700; }}",
        margin = settings.margin_px
    )
}

/// Sanitize a section's XHTML, apply optional Bionic Reading, and inject Readium CSS theme styles.
pub fn render_section_for_reader(
    html: &str,
    sanitize: &SanitizeOptions,
    typography: &TypographySettings,
) -> String {
    let mut effective_sanitize = sanitize.clone();
    if effective_sanitize.remap_colors_for_theme.is_none() && typography.theme != ThemeMode::Light {
        effective_sanitize.remap_colors_for_theme = Some(typography.theme);
    }

    let mut clean = sanitize_xhtml(html, &effective_sanitize);
    if typography.bionic_reading {
        clean = transform_bionic_reading(&clean);
    }
    let css = generate_readium_css(typography);
    let style_tag = format!("<style data-ebook-rs-theme=\"true\">{css}</style>");

    if let Some(head_end) = clean.to_ascii_lowercase().find("</head>") {
        let mut out = String::with_capacity(clean.len() + style_tag.len());
        out.push_str(&clean[..head_end]);
        out.push_str(&style_tag);
        out.push_str(&clean[head_end..]);
        out
    } else {
        format!("{style_tag}{clean}")
    }
}
