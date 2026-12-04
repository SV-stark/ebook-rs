use crate::archive::{DecompressionBudget, EpubArchive};
use crate::book::Book;
use crate::deobfuscate::FontDeobfuscator;
use crate::error::EbookError;
use crate::layout::RenditionLayout;
use crate::metadata::{Metadata, PageProgressionDirection, SpineItem};
use crate::nav::NavPoint;
use crate::opf::OpfPackage;
use crate::section::Section;
use ahash::AHashMap;
use std::io::Read;

/// OpenDocument Text (.odt) document parser engine.
pub struct OdtBook;

impl OdtBook {
    /// Parse OpenDocument Text (.odt) archive bytes into a `Book` instance.
    pub fn parse(bytes: &[u8], title_fallback: &str) -> Result<Book, EbookError> {
        let reader = std::io::Cursor::new(bytes);
        let mut archive = zip::ZipArchive::new(reader)
            .map_err(|e| EbookError::Zip(format!("Failed to open ODT ZIP archive: {}", e)))?;

        let mut content_xml = String::new();
        const MAX_ODT_XML_SIZE: u64 = 64 * 1024 * 1024;
        if let Ok(mut file) = archive.by_name("content.xml") {
            file.by_ref()
                .take(MAX_ODT_XML_SIZE)
                .read_to_string(&mut content_xml)
                .map_err(|e| EbookError::Io(format!("Failed to read content.xml in ODT: {}", e)))?;
        } else {
            return Err(EbookError::InvalidFormat(
                "ODT archive missing content.xml".to_string(),
            ));
        }

        let mut title = title_fallback.to_string();
        let mut creator = String::new();

        let mut epub_archive = EpubArchive::empty();
        // Entry-count and *actual-bytes* caps. The central-directory sizes are attacker
        // controlled, so charging real decompressed bytes is what actually bounds memory.
        const MAX_ODT_ENTRIES: usize = 50_000;
        const MAX_ODT_MEDIA_TOTAL: u64 = 256 * 1024 * 1024;
        const MAX_ODT_MEDIA_SINGLE: u64 = 64 * 1024 * 1024;
        let entry_count = archive.len();
        if entry_count > MAX_ODT_ENTRIES {
            return Err(EbookError::InvalidFormat(format!(
                "ODT archive exceeds maximum entry limit ({} > {})",
                entry_count, MAX_ODT_ENTRIES
            )));
        }
        let mut budget = DecompressionBudget::new(MAX_ODT_MEDIA_TOTAL, MAX_ODT_MEDIA_SINGLE);
        for i in 0..entry_count {
            if let Ok(mut file) = archive.by_index(i) {
                let name = crate::archive::zip_entry_name(&file);
                if name.starts_with("Pictures/") && !name.ends_with('/') {
                    // Reject entry names that escape the archive root once normalized.
                    let norm = crate::archive::normalize_path(&name);
                    if norm != name.trim_start_matches('/') {
                        continue;
                    }
                    let mut img_data = Vec::new();
                    if budget.read_capped(&mut file, &mut img_data).is_ok() {
                        epub_archive.insert(&name, img_data);
                    }
                }
            }
        }

        if let Ok(mut file) = archive.by_name("meta.xml") {
            let mut meta_xml = String::new();
            if file
                .by_ref()
                .take(MAX_ODT_XML_SIZE)
                .read_to_string(&mut meta_xml)
                .is_ok()
                && let Ok(doc) = crate::dom::parse_xml_document(&meta_xml)
            {
                for node in doc.descendants() {
                    if node.is_element() {
                        if node.tag_name().name() == "title" {
                            if let Some(t) = node.text()
                                && !t.trim().is_empty()
                            {
                                title = t.trim().to_string();
                            }
                        } else if (node.tag_name().name() == "initial-creator"
                            || node.tag_name().name() == "creator")
                            && let Some(c) = node.text()
                            && !c.trim().is_empty()
                        {
                            creator = c.trim().to_string();
                        }
                    }
                }
            }
        }

        let doc = crate::dom::parse_xml_document(&content_xml)
            .map_err(|e| format!("Failed to parse ODT content.xml XML: {}", e))?;

        let mut sections = Vec::new();
        let mut spine = Vec::new();
        let mut toc = Vec::new();
        let mut current_html = String::new();
        let mut current_text = String::new();
        let mut section_index = 0;
        let mut current_heading = String::new();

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

        fn render_odt_inline(node: &roxmltree::Node) -> String {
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
                    "a" => {
                        let href = child
                            .attributes()
                            .find(|a| a.name() == "href" || a.name().ends_with(":href"))
                            .map(|a| a.value())
                            .unwrap_or("#");
                        out.push_str(&format!(
                            "<a href=\"{}\">{}</a>",
                            xml_escape(href),
                            render_odt_inline(&child)
                        ));
                    }
                    "s" => out.push(' '),
                    "tab" => out.push('\t'),
                    "line-break" => out.push_str("<br/>"),
                    _ => out.push_str(&render_odt_inline(&child)),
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

        for node in doc.descendants() {
            if node.is_element() {
                let tag_name = node.tag_name().name();
                if tag_name == "h" {
                    let text_raw = collect_descendant_text(&node);
                    let h_text = text_raw.trim();
                    if !h_text.is_empty() {
                        if title == title_fallback && current_heading.is_empty() {
                            title = h_text.to_string();
                        }

                        if !current_text.is_empty() {
                            let sec_href = format!("section_{}.html", section_index);
                            let full_html =
                                format!("<div class=\"odt-content\">\n{}\n</div>", current_html);

                            let char_count = current_text.chars().count();
                            let plain_text_lower = current_text.to_lowercase();

                            sections.push(Section {
                                index: section_index,
                                idref: format!("sec_{}", section_index),
                                href: sec_href.clone(),
                                full_path: sec_href.clone(),
                                raw_html: full_html.clone(),
                                processed_html: full_html,
                                plain_text: current_text.clone(),
                                plain_text_lower,
                                char_count,
                                viewport_width: None,
                                viewport_height: None,
                            });

                            spine.push(SpineItem {
                                idref: format!("sec_{}", section_index),
                                linear: true,
                                properties: Vec::new(),
                                index: section_index,
                                href: sec_href,
                                media_type: "application/xhtml+xml".to_string(),
                            });

                            section_index += 1;
                            current_html.clear();
                            current_text.clear();
                        }

                        let level: u8 = node
                            .attribute((
                                "urn:oasis:names:tc:opendocument:xmlns:text:1.0",
                                "outline-level",
                            ))
                            .or_else(|| node.attribute("text:outline-level"))
                            .or_else(|| node.attribute("outline-level"))
                            .and_then(|v| v.parse().ok())
                            .unwrap_or(2)
                            .clamp(2, 6);
                        current_heading = h_text.to_string();
                        current_html
                            .push_str(&format!("<h{level}>{}</h{level}>\n", xml_escape(h_text)));
                        current_text.push_str(h_text);
                        current_text.push('\n');

                        let href = format!("section_{}.html", section_index);
                        toc.push(NavPoint {
                            id: format!("nav_{}", toc.len() + 1),
                            label: h_text.to_string(),
                            href: href.clone(),
                            full_path: href,
                            subitems: Vec::new(),
                        });
                    }
                } else if tag_name == "p" {
                    if node
                        .ancestors()
                        .any(|a| a.tag_name().name() == "table" || a.tag_name().name() == "list")
                    {
                        continue;
                    }
                    let inner_html = render_odt_inline(&node);
                    let text_raw = collect_descendant_text(&node);
                    let p_text = text_raw.trim();
                    if !inner_html.trim().is_empty() {
                        current_html.push_str(&format!("<p>{}</p>\n", inner_html.trim()));
                        current_text.push_str(p_text);
                        current_text.push('\n');
                    }
                    // Extract any embedded images inside this paragraph
                    for desc in node.descendants() {
                        if desc.tag_name().name() == "image" {
                            for attr in desc.attributes() {
                                if attr.name() == "href" || attr.name().ends_with(":href") {
                                    let href_val = attr.value();
                                    current_html.push_str(&format!(
                                        "<div class=\"odt-image\"><img src=\"{}\" alt=\"Embedded Image\" /></div>\n",
                                        xml_escape(href_val)
                                    ));
                                }
                            }
                        }
                    }
                } else if tag_name == "list"
                    && !node.ancestors().any(|a| a.tag_name().name() == "list")
                {
                    current_html.push_str("<ul>\n");
                    for item in node
                        .descendants()
                        .filter(|d| d.tag_name().name() == "list-item")
                    {
                        let txt = collect_descendant_text(&item);
                        let trimmed = txt.trim();
                        if !trimmed.is_empty() {
                            current_html.push_str(&format!("  <li>{}</li>\n", xml_escape(trimmed)));
                            current_text.push_str(trimmed);
                            current_text.push('\n');
                        }
                    }
                    current_html.push_str("</ul>\n");
                } else if tag_name == "table"
                    && !node.ancestors().any(|a| a.tag_name().name() == "table")
                {
                    current_html.push_str("<table>\n");
                    for row in node
                        .children()
                        .filter(|c| c.tag_name().name() == "table-row")
                    {
                        current_html.push_str("  <tr>");
                        for cell in row
                            .children()
                            .filter(|c| c.tag_name().name() == "table-cell")
                        {
                            let txt = collect_descendant_text(&cell);
                            let trimmed = txt.trim();
                            current_html.push_str(&format!("<td>{}</td>", xml_escape(trimmed)));
                            if !trimmed.is_empty() {
                                current_text.push_str(trimmed);
                                current_text.push(' ');
                            }
                        }
                        current_html.push_str("</tr>\n");
                        current_text.push('\n');
                    }
                    current_html.push_str("</table>\n");
                } else if tag_name == "image" {
                    // Standalone image outside paragraph or heading
                    let in_p_or_h = node
                        .ancestors()
                        .any(|a| a.tag_name().name() == "p" || a.tag_name().name() == "h");
                    if !in_p_or_h {
                        for attr in node.attributes() {
                            if attr.name() == "href" || attr.name().ends_with(":href") {
                                let href_val = attr.value();
                                current_html.push_str(&format!(
                                    "<div class=\"odt-image\"><img src=\"{}\" alt=\"Embedded Image\" /></div>\n",
                                    xml_escape(href_val)
                                ));
                            }
                        }
                    }
                }
            }
        }

        if !current_text.is_empty() || sections.is_empty() {
            let sec_href = format!("section_{}.html", section_index);
            let full_html = format!("<div class=\"odt-content\">\n{}\n</div>", current_html);

            let char_count = current_text.chars().count();
            let plain_text_lower = current_text.to_lowercase();

            sections.push(Section {
                index: section_index,
                idref: format!("sec_{}", section_index),
                href: sec_href.clone(),
                full_path: sec_href.clone(),
                raw_html: full_html.clone(),
                processed_html: full_html,
                plain_text: current_text,
                plain_text_lower,
                char_count,
                viewport_width: None,
                viewport_height: None,
            });

            spine.push(SpineItem {
                idref: format!("sec_{}", section_index),
                linear: true,
                properties: Vec::new(),
                index: section_index,
                href: sec_href,
                media_type: "application/xhtml+xml".to_string(),
            });
        }

        let mut creators = Vec::new();
        if !creator.is_empty() {
            creators.push(creator);
        }

        let metadata = Metadata {
            title,
            creators,
            publishers: Vec::new(),
            languages: vec!["en".to_string()],
            rights: None,
            description: Some("OpenDocument Text".to_string()),
            identifier: None,
            pub_date: None,
            modified_date: None,
            subjects: vec!["Document".to_string()],
            cover_id: None,
            cover_href: None,
            direction: PageProgressionDirection::Ltr,
            meta_properties: AHashMap::new(),
            accessibility: Default::default(),
            ..Default::default()
        };

        let opf = OpfPackage {
            version: "3.0".to_string(),
            opf_path: "content.opf".to_string(),
            opf_dir: "".to_string(),
            metadata,
            manifest: AHashMap::new(),
            spine,
            guide: Vec::new(),
            toc_item_id: None,
            nav_item_id: None,
        };

        let mut book = Book {
            archive: epub_archive,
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
