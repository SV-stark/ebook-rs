use crate::archive::EpubArchive;
use crate::book::Book;
use crate::deobfuscate::FontDeobfuscator;
use crate::error::EbookError;
use crate::layout::RenditionLayout;
use crate::metadata::{Metadata, PageProgressionDirection, SpineItem};
use crate::nav::NavPoint;
use crate::opf::OpfPackage;
use crate::section::{Section, extract_plain_text};
use ahash::AHashMap;
use base64::Engine;

/// FictionBook 2 (FB2) XML Parser.
pub struct Fb2Book;

impl Fb2Book {
    /// Parse FB2 raw XML bytes into a `Book` struct.
    pub fn parse(bytes: &[u8]) -> Result<Book, EbookError> {
        let xml = crate::dom::decode_bytes_with_encoding(bytes, None);

        let doc = crate::dom::parse_xml_document(&xml)
            .map_err(|e| EbookError::Xml(format!("FB2 XML parse error: {}", e)))?;

        let root = doc.root_element();
        if !root.has_tag_name("FictionBook") && !xml.contains("<FictionBook") {
            return Err(EbookError::InvalidFormat(
                "Not a valid FictionBook 2 (FB2) document".to_string(),
            ));
        }

        let mut title = "Untitled FB2 Book".to_string();
        let mut creators = Vec::new();
        let mut publisher = None;
        let mut language = None;
        let mut description: Option<String> = None;
        let mut subjects: Vec<String> = Vec::new();
        let mut cover_ref: Option<String> = None;

        // Parse <description> metadata
        for desc in root.descendants() {
            if desc.has_tag_name("title-info") {
                for child in desc.children() {
                    if !child.is_element() {
                        continue;
                    }
                    match child.tag_name().name() {
                        "book-title" => {
                            title = child.text().unwrap_or("").trim().to_string();
                        }
                        "author" => {
                            let mut name_parts = Vec::new();
                            for a in child.children() {
                                if let Some(t) = a.text()
                                    && !t.trim().is_empty()
                                {
                                    name_parts.push(t.trim());
                                }
                            }
                            if !name_parts.is_empty() {
                                creators.push(name_parts.join(" "));
                            }
                        }
                        "lang" => {
                            language = child.text().map(|s| s.trim().to_string());
                        }
                        "genre" => {
                            if let Some(t) = child.text()
                                && !t.trim().is_empty()
                            {
                                subjects.push(t.trim().to_string());
                            }
                        }
                        "annotation" => {
                            let ann = collect_descendant_text(&child);
                            if !ann.trim().is_empty() {
                                description = Some(ann.trim().to_string());
                            }
                        }
                        "coverpage" => {
                            for img in child.descendants() {
                                if img.has_tag_name("image")
                                    && let Some(h) = img
                                        .attribute("href")
                                        .or_else(|| img.attribute("l:href"))
                                        .or_else(|| img.attribute("xlink:href"))
                                        .or_else(|| {
                                            img.attribute(("http://www.w3.org/1999/xlink", "href"))
                                        })
                                {
                                    cover_ref = Some(h.trim_start_matches('#').to_string());
                                    break;
                                }
                            }
                        }
                        "publisher" => {
                            publisher = child.text().map(|s| s.trim().to_string());
                        }
                        _ => {}
                    }
                }
            }
        }

        if creators.is_empty() {
            creators.push("Unknown Author".to_string());
        }

        // Extract <binary> Base64 images into archive and binary_map
        let mut binary_map = AHashMap::new();
        let mut archive = EpubArchive::empty();

        for node in root.descendants() {
            if node.has_tag_name("binary")
                && let Some(id) = node.attribute("id")
            {
                let text_raw = collect_descendant_text(&node);
                let b64_clean = text_raw.replace(['\r', '\n', ' ', '\t'], "");
                let mime = node.attribute("content-type").unwrap_or("image/jpeg");
                let ext = match mime {
                    "image/jpeg" => "jpg",
                    "image/png" => "png",
                    "image/gif" => "gif",
                    "image/webp" => "webp",
                    "image/svg+xml" => "svg",
                    _ => "jpg",
                };

                let clean_id = id.trim_start_matches('#').to_string();
                // `id` is attacker-controlled. `EpubArchive::insert` normalizes the key and
                // silently drops `..` segments, so an id like `../../container.xml` would
                // otherwise overwrite `META-INF/container.xml` in the in-memory index.
                // Reject any id that is not a plain filename.
                if clean_id.is_empty()
                    || clean_id.contains('/')
                    || clean_id.contains('\\')
                    || clean_id.contains("..")
                    || clean_id.starts_with('.')
                {
                    continue;
                }
                let filename = if clean_id.contains('.') {
                    clean_id.clone()
                } else {
                    format!("{}.{}", clean_id, ext)
                };

                let rel_path = format!("images/{}", filename);
                let full_archive_path = format!("OEBPS/{}", rel_path);

                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(&b64_clean) {
                    archive.insert(full_archive_path, bytes);
                    binary_map.insert(clean_id, rel_path);
                }
            }
        }

        // Extract sections from <body> tags
        let mut sections = Vec::new();
        let mut spine = Vec::new();
        let mut toc = Vec::new();
        let mut sec_idx = 0;

        for body in root.descendants() {
            if body.has_tag_name("body") {
                for sec in body.children() {
                    if sec.has_tag_name("section") {
                        let sec_html = convert_fb2_section_to_html(&sec, &binary_map);
                        let idref = format!("fb2_sec_{}", sec_idx);
                        let href = format!("fb2_sec_{}.html", sec_idx);
                        let plain_text = extract_plain_text(&sec_html);
                        let plain_text_lower = plain_text.to_lowercase();
                        let char_count = plain_text.chars().count();

                        sections.push(Section {
                            index: sec_idx,
                            idref: idref.clone(),
                            href: href.clone(),
                            full_path: href.clone(),
                            raw_html: sec_html.clone(),
                            processed_html: sec_html,
                            plain_text,
                            plain_text_lower,
                            char_count,
                            viewport_width: None,
                            viewport_height: None,
                        });

                        spine.push(SpineItem {
                            index: sec_idx,
                            idref,
                            href: href.clone(),
                            linear: true,
                            media_type: "application/xhtml+xml".to_string(),
                            properties: Vec::new(),
                        });

                        let toc_label = sec
                            .children()
                            .find(|c| c.has_tag_name("title"))
                            .map(|t| collect_descendant_text(&t))
                            .map(|s| s.trim().to_string())
                            .filter(|s| !s.is_empty())
                            .unwrap_or_else(|| format!("Chapter {}", sec_idx + 1));

                        toc.push(NavPoint {
                            id: format!("toc_{}", sec_idx),
                            label: toc_label,
                            href: href.clone(),
                            full_path: href,
                            subitems: Vec::new(),
                        });

                        sec_idx += 1;
                    }
                }
            }
        }

        if sections.is_empty() {
            let full_plain = extract_plain_text(&xml);
            let plain_lower = full_plain.to_lowercase();
            let char_count = full_plain.chars().count();

            sections.push(Section {
                index: 0,
                idref: "fb2_sec_0".to_string(),
                href: "fb2_sec_0.html".to_string(),
                full_path: "fb2_sec_0.html".to_string(),
                raw_html: xml.to_string(),
                processed_html: "<p>FB2 Content</p>".to_string(),
                plain_text: full_plain,
                plain_text_lower: plain_lower,
                char_count,
                viewport_width: None,
                viewport_height: None,
            });

            spine.push(SpineItem {
                index: 0,
                idref: "fb2_sec_0".to_string(),
                href: "fb2_sec_0.html".to_string(),
                linear: true,
                media_type: "application/xhtml+xml".to_string(),
                properties: Vec::new(),
            });

            toc.push(NavPoint {
                id: "toc_0".to_string(),
                label: "Section 1".to_string(),
                href: "fb2_sec_0.html".to_string(),
                full_path: "fb2_sec_0.html".to_string(),
                subitems: Vec::new(),
            });
        }

        let cover_href = cover_ref.and_then(|ref_id| {
            binary_map.get(&ref_id).and_then(|uri| {
                let b64_part = uri.split("base64,").nth(1)?;
                let raw = base64::engine::general_purpose::STANDARD
                    .decode(b64_part)
                    .ok()?;
                let ext = if uri.contains("image/png") {
                    "png"
                } else {
                    "jpg"
                };
                let path = format!("images/{ref_id}.{ext}");
                archive.insert(&path, raw);
                Some(path)
            })
        });

        let metadata = Metadata {
            title,
            creators,
            publishers: publisher.map(|p| vec![p]).unwrap_or_default(),
            languages: language
                .map(|l| vec![l])
                .unwrap_or_else(|| vec!["en".to_string()]),
            rights: None,
            description,
            identifier: None,
            pub_date: None,
            modified_date: None,
            subjects,
            cover_id: None,
            cover_href,
            direction: PageProgressionDirection::Ltr,
            meta_properties: AHashMap::new(),
            accessibility: Default::default(),
            ..Default::default()
        };

        let opf = OpfPackage {
            version: "2.0".to_string(),
            opf_path: "content.opf".to_string(),
            opf_dir: "".to_string(),
            metadata,
            manifest: crate::opf::image_manifest_from_archive(&archive),
            spine,
            guide: Vec::new(),
            toc_item_id: None,
            nav_item_id: None,
        };

        let mut book = Book {
            archive,
            opf,
            layout: RenditionLayout::default(),
            toc,
            landmarks: Vec::new(),
            page_list: Vec::new(),
            sections,
            locations: crate::locations::Locations::default(),
            annotations: crate::annotations::AnnotationManager::default(),
            before_display_hooks: Vec::new(),
            font_deobfuscator: FontDeobfuscator::parse_encryption_xml(""),
            lcp_passphrase: None,
            lcp_license: None,
            lcp_encryption: Default::default(),
            media_overlays: AHashMap::new(),
            render_cache: Default::default(),
            hydrated_cache: Default::default(),
        };

        book.generate_locations(1000);
        Ok(book)
    }
}

fn collect_descendant_text(node: &roxmltree::Node) -> String {
    let mut buf = String::new();
    for descendant in node.descendants() {
        if descendant.is_text()
            && let Some(t) = descendant.text()
        {
            buf.push_str(t);
        }
    }
    buf
}

/// Maximum element nesting depth the FB2 -> HTML renderer will descend.
///
/// `roxmltree` imposes no nesting limit (`nodes_limit` defaults to `u32::MAX`), so a ~30 KB
/// file of nested `<section>` elements is enough to exhaust the 2 MB stack of a
/// `std::thread::spawn` worker. A stack overflow is a SIGSEGV: it cannot be caught by
/// `catch_unwind` and takes the whole process down. Past the limit we render the remaining
/// subtree's text instead of recursing, so no content is lost.
const MAX_FB2_DEPTH: usize = 64;

fn convert_fb2_section_to_html(
    sec: &roxmltree::Node,
    binary_map: &AHashMap<String, String>,
) -> String {
    let mut html = String::from("<div>");
    convert_fb2_children_to_html(sec, binary_map, &mut html, 0);
    html.push_str("</div>");
    html
}

fn convert_fb2_children_to_html(
    parent: &roxmltree::Node,
    binary_map: &AHashMap<String, String>,
    html: &mut String,
    depth: usize,
) {
    for node in parent.children() {
        if !node.is_element() {
            continue;
        }
        // Depth guard applied before any arm so that *every* recursive path (including the
        // explicit <section>/<poem>/<stanza>/<epigraph>/<cite> containers) is bounded, not
        // just the fallback arm.
        if depth >= MAX_FB2_DEPTH {
            let text = collect_descendant_text(&node);
            let trimmed = text.trim();
            if !trimmed.is_empty() {
                html.push_str(&format!("<p>{}</p>", xml_escape(trimmed)));
            }
            continue;
        }
        match node.tag_name().name() {
            "title" => {
                let text = collect_descendant_text(&node);
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    html.push_str(&format!("<h2>{}</h2>", xml_escape(trimmed)));
                }
            }
            "subtitle" => {
                let text = collect_descendant_text(&node);
                let trimmed = text.trim();
                if !trimmed.is_empty() {
                    html.push_str(&format!("<h3>{}</h3>", xml_escape(trimmed)));
                }
            }
            "p" => {
                let inner = render_fb2_inline(&node, binary_map);
                let trimmed = inner.trim();
                if !trimmed.is_empty() {
                    html.push_str(&format!("<p>{}</p>", trimmed));
                }
            }
            "v" => {
                let inner = render_fb2_inline(&node, binary_map);
                let trimmed = inner.trim();
                if !trimmed.is_empty() {
                    html.push_str(&format!("<p class=\"verse\">{}</p>", trimmed));
                }
            }
            "table" => {
                html.push_str("<table>");
                for row in node.children().filter(|c| c.has_tag_name("tr")) {
                    html.push_str("<tr>");
                    for cell in row
                        .children()
                        .filter(|c| c.has_tag_name("td") || c.has_tag_name("th"))
                    {
                        let tag = cell.tag_name().name();
                        let inner = render_fb2_inline(&cell, binary_map);
                        html.push_str(&format!("<{tag}>{inner}</{tag}>"));
                    }
                    html.push_str("</tr>");
                }
                html.push_str("</table>");
            }
            "empty-line" => {
                html.push_str("<br/>");
            }
            "section" => {
                html.push_str("<section>");
                convert_fb2_children_to_html(&node, binary_map, html, depth + 1);
                html.push_str("</section>");
            }
            "poem" => {
                html.push_str("<div class=\"poem\">");
                convert_fb2_children_to_html(&node, binary_map, html, depth + 1);
                html.push_str("</div>");
            }
            "stanza" => {
                html.push_str("<div class=\"stanza\">");
                convert_fb2_children_to_html(&node, binary_map, html, depth + 1);
                html.push_str("</div>");
            }
            "epigraph" | "cite" => {
                html.push_str("<blockquote>");
                convert_fb2_children_to_html(&node, binary_map, html, depth + 1);
                html.push_str("</blockquote>");
            }
            "image" => {
                let href_opt = node
                    .attribute("href")
                    .or_else(|| node.attribute("l:href"))
                    .or_else(|| node.attribute("xlink:href"))
                    .or_else(|| node.attribute(("http://www.w3.org/1999/xlink", "href")));

                if let Some(href) = href_opt {
                    let key = href.trim_start_matches('#');
                    let data_uri = binary_map
                        .get(key)
                        .or_else(|| binary_map.get(&format!("#{}", key)))
                        .or_else(|| binary_map.get(href));
                    if let Some(uri) = data_uri {
                        let escaped_uri = uri
                            .replace('&', "&amp;")
                            .replace('<', "&lt;")
                            .replace('>', "&gt;")
                            .replace('"', "&quot;");
                        html.push_str(&format!("<img src=\"{}\"/>", escaped_uri));
                    }
                }
            }
            _ => {
                // Fallback: render any child elements or descendant text so content is never lost
                convert_fb2_children_to_html(&node, binary_map, html, depth + 1);
            }
        }
    }
}

fn render_fb2_inline(node: &roxmltree::Node, binary_map: &AHashMap<String, String>) -> String {
    let mut out = String::new();
    for child in node.children() {
        if child.is_text() {
            if let Some(t) = child.text() {
                out.push_str(&xml_escape(t));
            }
            continue;
        }
        if !child.is_element() {
            continue;
        }
        match child.tag_name().name() {
            "emphasis" => {
                out.push_str("<em>");
                out.push_str(&render_fb2_inline(&child, binary_map));
                out.push_str("</em>");
            }
            "strong" => {
                out.push_str("<strong>");
                out.push_str(&render_fb2_inline(&child, binary_map));
                out.push_str("</strong>");
            }
            "sup" | "sub" | "code" => {
                let tag = child.tag_name().name();
                out.push_str(&format!("<{tag}>"));
                out.push_str(&render_fb2_inline(&child, binary_map));
                out.push_str(&format!("</{tag}>"));
            }
            "strikethrough" => {
                out.push_str("<del>");
                out.push_str(&render_fb2_inline(&child, binary_map));
                out.push_str("</del>");
            }
            "a" => {
                let href = child
                    .attribute("href")
                    .or_else(|| child.attribute("l:href"))
                    .or_else(|| child.attribute("xlink:href"))
                    .or_else(|| child.attribute(("http://www.w3.org/1999/xlink", "href")))
                    .unwrap_or("#");
                out.push_str(&format!("<a href=\"{}\">", xml_escape(href)));
                out.push_str(&render_fb2_inline(&child, binary_map));
                out.push_str("</a>");
            }
            "image" => {
                if let Some(href) = child
                    .attribute("href")
                    .or_else(|| child.attribute("l:href"))
                    .or_else(|| child.attribute("xlink:href"))
                    .or_else(|| child.attribute(("http://www.w3.org/1999/xlink", "href")))
                {
                    let key = href.trim_start_matches('#');
                    if let Some(uri) = binary_map
                        .get(key)
                        .or_else(|| binary_map.get(&format!("#{key}")))
                        .or_else(|| binary_map.get(href))
                    {
                        out.push_str(&format!("<img src=\"{}\"/>", xml_escape(uri)));
                    }
                }
            }
            _ => out.push_str(&render_fb2_inline(&child, binary_map)),
        }
    }
    out
}

fn xml_escape(input: &str) -> String {
    input
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&apos;")
}
