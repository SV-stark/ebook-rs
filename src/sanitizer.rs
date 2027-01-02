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
        r#"(?is)<(?:iframe|object|embed|form|applet|template|foreignobject)\b[^>]*>.*?</(?:iframe|object|embed|form|applet|template|foreignobject)>|<(?:iframe|object|embed|form|applet|template|foreignobject|base|animate|set)\b[^>]*/?>|<meta\b[^>]*http-equiv\s*=\s*(?:"refresh"|'refresh'|refresh)[^>]*/?>"#,
    )
    .unwrap()
});
static RE_STYLE_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)(<style\b[^>]*>)(.*?)(</style>)").unwrap());
static RE_STYLE_ATTR_DQ: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)(\bstyle\s*=\s*")([^"]*)(")"#).unwrap());
static RE_CSS_COLOR_DECL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
        r"(?is)\b(color|background-color|background)\s*:\s*([^;}{]+?)(!important)?\s*(;|}|$)",
    )
    .unwrap()
});
static RE_CSS_EXTERNAL_URL: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?is)url\(\s*['"]?\s*(?:https?:)?//[^)'"]*\s*['"]?\s*\)"#).unwrap()
});
static RE_CSS_IMPORT: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)@import\b[^;]*(?:;|$)").unwrap());
static RE_CSS_JS: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r#"(?is)(?:expression\s*\(|javascript:|vbscript:)"#).unwrap());
static RE_MATHML_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<math\b[^>]*>.*?</math>").unwrap());
static RE_SVG_BLOCK: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?is)<svg\b[^>]*>.*?</svg>").unwrap());

fn decode_basic_html_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut i = 0;
    let bytes = input.as_bytes();
    while i < bytes.len() {
        if bytes[i] == b'&'
            && let Some(semi_rel) = input[i..].find(';')
            && semi_rel <= 12
        {
            let ent = &input[i + 1..i + semi_rel];
            let decoded =
                if let Some(hex) = ent.strip_prefix("#x").or_else(|| ent.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16).ok().and_then(char::from_u32)
                } else if let Some(dec) = ent.strip_prefix('#') {
                    dec.parse::<u32>().ok().and_then(char::from_u32)
                } else {
                    match ent.to_ascii_lowercase().as_str() {
                        "tab" => Some('\t'),
                        "newline" => Some('\n'),
                        "colon" => Some(':'),
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "quot" => Some('"'),
                        "apos" => Some('\''),
                        _ => None,
                    }
                };
            if let Some(ch) = decoded {
                out.push(ch);
                i += semi_rel + 1;
                continue;
            }
        }
        let ch = input[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

fn is_dangerous_uri(raw: &str) -> bool {
    let decoded = decode_basic_html_entities(raw);
    let compact: String = decoded
        .chars()
        .filter(|c| !c.is_control() && !c.is_whitespace())
        .collect::<String>()
        .to_ascii_lowercase();
    compact.starts_with("javascript:")
        || compact.starts_with("vbscript:")
        || compact.starts_with("data:text/html")
        || compact.starts_with("data:image/svg+xml")
        || compact.starts_with("data:application/xhtml+xml")
}

fn is_external_uri(raw: &str) -> bool {
    let trimmed = decode_basic_html_entities(raw);
    let t = trimmed.trim().to_ascii_lowercase();
    t.starts_with("http://") || t.starts_with("https://") || t.starts_with("//")
}

/// Structurally sanitize attributes on every HTML/SVG opening tag without corrupting quoted values.
fn sanitize_tag_attributes(html: &str, options: &SanitizeOptions) -> String {
    let mut out = String::with_capacity(html.len());
    let mut i = 0;
    let bytes = html.as_bytes();
    while i < bytes.len() {
        let Some(lt_rel) = html[i..].find('<') else {
            out.push_str(&html[i..]);
            break;
        };
        let lt = i + lt_rel;
        out.push_str(&html[i..lt]);
        // Skip comments verbatim
        if html[lt..].starts_with("<!--") {
            if let Some(end_rel) = html[lt..].find("-->") {
                let end = lt + end_rel + 3;
                out.push_str(&html[lt..end]);
                i = end;
            } else {
                out.push_str(&html[lt..]);
                break;
            }
            continue;
        }
        // Skip closing tags, declarations, processing instructions
        if html[lt..].starts_with("</")
            || html[lt..].starts_with("<!")
            || html[lt..].starts_with("<?")
        {
            if let Some(gt_rel) = html[lt..].find('>') {
                let end = lt + gt_rel + 1;
                out.push_str(&html[lt..end]);
                i = end;
            } else {
                out.push_str(&html[lt..]);
                break;
            }
            continue;
        }
        // Parse tag header respecting quoted attribute values
        let mut p = lt + 1;
        let mut quote: Option<u8> = None;
        while p < bytes.len() {
            let b = bytes[p];
            if let Some(q) = quote {
                if b == q {
                    quote = None;
                }
            } else if b == b'"' || b == b'\'' {
                quote = Some(b);
            } else if b == b'>' {
                break;
            }
            p += 1;
        }
        if p >= bytes.len() {
            out.push_str(&html[lt..]);
            break;
        }
        let tag_inner = &html[lt + 1..p];
        let self_close = tag_inner.trim_end().ends_with('/');
        let inner = if self_close {
            tag_inner.trim_end().trim_end_matches('/')
        } else {
            tag_inner
        };
        // Tag name stops at whitespace or '/'
        let name_end = inner
            .find(|c: char| c.is_whitespace() || c == '/')
            .unwrap_or(inner.len());
        let tag_name = &inner[..name_end];
        let tag_low = tag_name.to_ascii_lowercase();
        let rest = &inner[name_end..];

        out.push('<');
        out.push_str(tag_name);

        let rb = rest.as_bytes();
        let mut j = 0;
        while j < rb.len() {
            while j < rb.len() && (rb[j].is_ascii_whitespace() || rb[j] == b'/') {
                j += 1;
            }
            if j >= rb.len() {
                break;
            }
            let attr_start = j;
            while j < rb.len() && !rb[j].is_ascii_whitespace() && rb[j] != b'=' && rb[j] != b'/' {
                j += 1;
            }
            let attr_name = &rest[attr_start..j];
            let attr_low = attr_name.to_ascii_lowercase();
            while j < rb.len() && rb[j].is_ascii_whitespace() {
                j += 1;
            }
            let (has_val, raw_val, quote_char) = if j < rb.len() && rb[j] == b'=' {
                j += 1;
                while j < rb.len() && rb[j].is_ascii_whitespace() {
                    j += 1;
                }
                if j < rb.len() && (rb[j] == b'"' || rb[j] == b'\'') {
                    let q = rb[j];
                    j += 1;
                    let vstart = j;
                    while j < rb.len() && rb[j] != q {
                        j += 1;
                    }
                    let val = &rest[vstart..j];
                    if j < rb.len() {
                        j += 1;
                    }
                    (true, val, q as char)
                } else {
                    let vstart = j;
                    while j < rb.len() && !rb[j].is_ascii_whitespace() {
                        j += 1;
                    }
                    (true, &rest[vstart..j], '"')
                }
            } else {
                (false, "", '"')
            };

            if options.strip_event_handlers && attr_low.starts_with("on") {
                continue;
            }
            if options.strip_event_handlers && attr_low == "srcdoc" {
                continue;
            }

            let is_uri_attr = matches!(
                attr_low.as_str(),
                "href"
                    | "src"
                    | "xlink:href"
                    | "action"
                    | "formaction"
                    | "poster"
                    | "data"
                    | "background"
            );
            let mut final_val = raw_val.to_string();
            if has_val && options.strip_event_handlers && is_uri_attr && is_dangerous_uri(raw_val) {
                final_val = "#blocked".to_string();
            } else if has_val
                && options.block_external_urls
                && (is_uri_attr || attr_low == "srcset")
                && (matches!(
                    tag_low.as_str(),
                    "img"
                        | "link"
                        | "source"
                        | "image"
                        | "use"
                        | "video"
                        | "audio"
                        | "script"
                        | "body"
                ) || attr_low == "background"
                    || attr_low == "srcset")
            {
                if attr_low == "srcset" {
                    let filtered: Vec<&str> = raw_val
                        .split(',')
                        .map(str::trim)
                        .filter(|part| {
                            let url = part.split_whitespace().next().unwrap_or("");
                            !is_external_uri(url)
                        })
                        .collect();
                    final_val = filtered.join(", ");
                } else if is_external_uri(raw_val) {
                    final_val = "about:blank".to_string();
                }
            }

            out.push(' ');
            out.push_str(attr_name);
            if has_val {
                out.push('=');
                out.push(quote_char);
                out.push_str(&final_val);
                out.push(quote_char);
            }
        }

        if self_close {
            out.push_str(" />");
        } else {
            out.push('>');
        }
        i = p + 1;
    }
    out
}

/// Sanitize hostile EPUB XHTML/HTML while preserving MathML (`<math>`) and inline SVG (`<svg>`).
pub fn sanitize_xhtml(html: &str, options: &SanitizeOptions) -> String {
    let mut out = html.to_string();

    if options.strip_scripts {
        // Loop until fixed point so nested tags like <scr<script></script>ipt> cannot reassemble.
        for _ in 0..10 {
            let next = RE_SCRIPT_BLOCK.replace_all(&out, "");
            let next2 = RE_DANGEROUS_BLOCKS.replace_all(&next, "");
            if next2.len() == out.len() {
                break;
            }
            out = next2.into_owned();
        }
    }

    if options.strip_event_handlers || options.block_external_urls {
        out = sanitize_tag_attributes(&out, options);
    }

    if options.block_external_urls || options.strip_scripts {
        out = RE_STYLE_BLOCK
            .replace_all(&out, |caps: &regex::Captures| {
                let mut css = caps[2].to_string();
                if options.block_external_urls {
                    css = RE_CSS_IMPORT.replace_all(&css, "").into_owned();
                    css = RE_CSS_EXTERNAL_URL
                        .replace_all(&css, "url(about:blank)")
                        .into_owned();
                }
                if options.strip_scripts {
                    css = RE_CSS_JS.replace_all(&css, "blocked").into_owned();
                }
                format!("{}{}{}", &caps[1], css, &caps[3])
            })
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

fn parse_rgb_luminance(val_low: &str) -> Option<f32> {
    let inner = val_low
        .strip_prefix("rgb(")
        .or_else(|| val_low.strip_prefix("rgba("))?
        .strip_suffix(')')?;
    let mut parts = inner.split(',').map(str::trim);
    let r = parts.next()?.parse::<u8>().ok()?;
    let g = parts.next()?.parse::<u8>().ok()?;
    let b = parts.next()?.parse::<u8>().ok()?;
    Some((0.2126 * r as f32 + 0.7152 * g as f32 + 0.0722 * b as f32) / 255.0)
}

fn is_dark_color(val_low: &str) -> bool {
    matches!(
        val_low,
        "black" | "#000" | "#000000" | "#111" | "#111111" | "#222" | "#222222" | "#333" | "#333333"
    ) || parse_hex_luminance(val_low).is_some_and(|lum| lum < 0.25)
        || parse_rgb_luminance(val_low).is_some_and(|lum| lum < 0.25)
}

fn is_light_color(val_low: &str) -> bool {
    matches!(
        val_low,
        "white" | "#fff" | "#ffffff" | "#f8f8f8" | "#fafafa" | "#eee" | "#eeeeee" | "ivory"
    ) || parse_hex_luminance(val_low).is_some_and(|lum| lum > 0.72)
        || parse_rgb_luminance(val_low).is_some_and(|lum| lum > 0.72)
}

fn parse_hex_luminance(val_low: &str) -> Option<f32> {
    let hex = val_low.strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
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
        .any(|p| {
            tag_low.starts_with(p)
                && tag_low
                    .as_bytes()
                    .get(p.len())
                    .is_some_and(|b| b.is_ascii_whitespace() || *b == b'>')
        })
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

fn sanitize_css_ident_value(raw: &str) -> String {
    raw.chars()
        .filter(|c| !matches!(c, '<' | '>' | '{' | '}' | ';' | '\\' | '\0'))
        .collect()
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
        let cleaned = sanitize_css_ident_value(f);
        if cleaned.trim().is_empty() {
            "system-ui, -apple-system, Georgia, serif".to_string()
        } else {
            cleaned
        }
    } else {
        "system-ui, -apple-system, Georgia, serif".to_string()
    };

    let font_pct = settings.font_size_pct.clamp(50, 400);
    let line_height = if settings.line_height.is_finite() {
        settings.line_height.clamp(1.0, 3.0)
    } else {
        1.6
    };
    let cols = settings.column_count.clamp(1, 4);
    let align_css = settings
        .text_align
        .as_deref()
        .and_then(|a| match a.trim().to_ascii_lowercase().as_str() {
            "left" | "right" | "center" | "justify" | "start" | "end" => Some(format!(
                "text-align: {} !important;",
                a.trim().to_ascii_lowercase()
            )),
            _ => None,
        })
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
