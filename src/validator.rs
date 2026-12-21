use crate::archive::EpubArchive;
use crate::book::Book;
use serde::{Deserialize, Serialize};

/// Severity level for EPUB validation diagnostic items.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum ValidationSeverity {
    Error,
    Warning,
    Info,
}

/// Diagnostic item representing a validation rule check result.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationError {
    pub severity: ValidationSeverity,
    pub code: String,
    pub message: String,
    pub location: Option<String>,
}

/// Complete report returned by the `EpubValidator`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationReport {
    pub is_valid: bool,
    pub errors: Vec<ValidationError>,
    pub errors_count: usize,
    pub warnings_count: usize,
    pub info_count: usize,
}

/// Comprehensive EPUB and eBook structural validator.
pub struct EpubValidator;

impl EpubValidator {
    /// Validate a `Book` instance against EPUB 2 / EPUB 3 structural standards.
    pub fn validate(book: &Book) -> ValidationReport {
        let mut errors = Vec::new();
        let meta = book.metadata();

        // 1. Mandatory OPF Metadata Checks
        if meta.title.trim().is_empty() {
            errors.push(ValidationError {
                severity: ValidationSeverity::Error,
                code: "PKG-001".to_string(),
                message: "dc:title is missing or empty in OPF metadata".to_string(),
                location: Some("metadata.title".to_string()),
            });
        }

        // Severity is left as Warning: this crate also builds `Book`s that never had OPF metadata
        // at all (e.g. `TxtBook::parse`), and the existing contract treats a missing `dc:identifier`
        // as a warning. Raising it to Error would invalidate every one of those. Genuinely
        // malformed OPF is already rejected by the element-level checks further down.
        if meta.identifier.as_deref().unwrap_or("").trim().is_empty() {
            errors.push(ValidationError {
                severity: ValidationSeverity::Warning,
                code: "PKG-002".to_string(),
                message: "dc:identifier is missing or empty in OPF metadata".to_string(),
                location: Some("metadata.identifier".to_string()),
            });
        }

        if meta.language().trim().is_empty() {
            errors.push(ValidationError {
                severity: ValidationSeverity::Warning,
                code: "PKG-003".to_string(),
                message: "dc:language is missing or empty in OPF metadata".to_string(),
                location: Some("metadata.language".to_string()),
            });
        }

        if meta.creator().trim().is_empty() {
            errors.push(ValidationError {
                severity: ValidationSeverity::Info,
                code: "PKG-004".to_string(),
                message: "dc:creator (author) is not specified".to_string(),
                location: Some("metadata.creator".to_string()),
            });
        }

        // 2. Spine & Section Integrity Checks
        if book.spine().is_empty() {
            errors.push(ValidationError {
                severity: ValidationSeverity::Error,
                code: "RSC-001".to_string(),
                message: "Spine contains 0 reading items".to_string(),
                location: Some("spine".to_string()),
            });
        }

        let hydrated_sections = book.all_sections_hydrated();
        if hydrated_sections.is_empty() {
            errors.push(ValidationError {
                severity: ValidationSeverity::Error,
                code: "RSC-002".to_string(),
                message: "Book contains 0 readable content sections".to_string(),
                location: Some("sections".to_string()),
            });
        }

        for (idx, section) in hydrated_sections.iter().enumerate() {
            if section.href.trim().is_empty() {
                errors.push(ValidationError {
                    severity: ValidationSeverity::Error,
                    code: "RSC-003".to_string(),
                    message: format!("Section {} has empty href reference", idx),
                    location: Some(format!("sections[{}]", idx)),
                });
            }

            if section.char_count == 0 && section.raw_html.trim().is_empty() {
                errors.push(ValidationError {
                    severity: ValidationSeverity::Warning,
                    code: "RSC-004".to_string(),
                    message: format!(
                        "Section {} ('{}') has no extracted text or HTML content",
                        idx, section.href
                    ),
                    location: Some(format!("sections[{}]", idx)),
                });
            }
        }

        // 3. Navigation / TOC Link Resolution Checks
        if book.toc().is_empty() {
            errors.push(ValidationError {
                severity: ValidationSeverity::Warning,
                code: "NAV-001".to_string(),
                message: "Table of Contents (NCX / NAV) is empty or missing".to_string(),
                location: Some("toc".to_string()),
            });
        }

        // 4. EPUB 3 Accessibility Metadata Verification
        let a11y = &meta.accessibility;
        if !a11y.is_accessible && a11y.access_modes.is_empty() {
            errors.push(ValidationError {
                severity: ValidationSeverity::Info,
                code: "A11Y-001".to_string(),
                message: "No EPUB 3 accessibility metadata (schema:accessMode) declared"
                    .to_string(),
                location: Some("metadata.accessibility".to_string()),
            });
        }

        // 5. EPUB 3 dcterms:modified & Manifest/XHTML Integrity Checks
        if let Some(ref modified) = meta.modified_date
            && !modified.trim().is_empty()
            && !is_valid_dcterms_modified(modified.trim())
        {
            errors.push(ValidationError {
                severity: ValidationSeverity::Warning,
                code: "PKG-005".to_string(),
                message: format!(
                    "dcterms:modified '{}' does not match CCYY-MM-DDThh:mm:ssZ",
                    modified
                ),
                location: Some("metadata.modified_date".to_string()),
            });
        }

        if !book.manifest().is_empty() && !book.archive.files().is_empty() {
            for item in book.manifest().values() {
                if !item.full_path.is_empty() && !book.archive.contains(&item.full_path) {
                    errors.push(ValidationError {
                        severity: ValidationSeverity::Warning,
                        code: "RSC-005".to_string(),
                        message: format!(
                            "Manifest item '{}' references missing archive file '{}'",
                            item.id, item.full_path
                        ),
                        location: Some(item.full_path.clone()),
                    });
                }
            }
        }

        for (idx, section) in hydrated_sections.iter().enumerate() {
            let trimmed = section.raw_html.trim();
            if (trimmed.starts_with("<?xml")
                || trimmed.contains("xmlns=\"http://www.w3.org/1999/xhtml\""))
                && let Err(e) = crate::dom::parse_xml_document(trimmed)
            {
                errors.push(ValidationError {
                    severity: ValidationSeverity::Warning,
                    code: "RSC-006".to_string(),
                    message: format!("Section {} XHTML well-formedness issue: {}", idx, e),
                    location: Some(format!("sections[{}]", idx)),
                });
            }
        }

        let errors_count = errors
            .iter()
            .filter(|e| e.severity == ValidationSeverity::Error)
            .count();
        let warnings_count = errors
            .iter()
            .filter(|e| e.severity == ValidationSeverity::Warning)
            .count();
        let info_count = errors
            .iter()
            .filter(|e| e.severity == ValidationSeverity::Info)
            .count();

        ValidationReport {
            is_valid: errors_count == 0,
            errors,
            errors_count,
            warnings_count,
            info_count,
        }
    }
}

/// Universal EPUB 3 Exporter capable of serializing any `Book` (EPUB, MOBI, PDF, FB2, CBZ, TXT, ODT) to a valid EPUB 3 zip buffer.
pub struct UniversalEpub3Exporter;

impl UniversalEpub3Exporter {
    pub fn export(book: &Book) -> Result<Vec<u8>, crate::error::EbookError> {
        Self::export_inner(book).map_err(crate::error::EbookError::Custom)
    }

    fn export_inner(book: &Book) -> Result<Vec<u8>, String> {
        use std::io::Write;
        let mut zip_buf = Vec::new();
        {
            let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut zip_buf));

            // 1. mimetype (uncompressed, first file in ZIP per EPUB spec)
            let options_stored = zip::write::FileOptions::<()>::default()
                .compression_method(zip::CompressionMethod::Stored);
            zip.start_file("mimetype", options_stored)
                .map_err(|e| e.to_string())?;
            zip.write_all(b"application/epub+zip")
                .map_err(|e| e.to_string())?;

            let options_deflate = zip::write::FileOptions::<()>::default()
                .compression_method(zip::CompressionMethod::Deflated);

            // 2. META-INF/container.xml
            zip.start_file("META-INF/container.xml", options_deflate)
                .map_err(|e| e.to_string())?;
            zip.write_all(b"<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n  <rootfiles>\n    <rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n  </rootfiles>\n</container>")
                .map_err(|e| e.to_string())?;

            // 3. Collect archive files, hydrated sections, and build URL map first so nav.xhtml
            // and content.opf have complete, accurate targets and cover/asset metadata.
            let mut archive_files = ahash::AHashMap::new();
            book.archive
                .hydrate_into(&mut archive_files)
                .map_err(|e| e.to_string())?;
            let hydrated_sections = book.all_sections_hydrated();

            let mut url_map: ahash::AHashMap<String, String> = ahash::AHashMap::new();
            let mut spine_source_paths: std::collections::HashSet<String> =
                std::collections::HashSet::new();
            for (idx, sec) in book.spine().iter().enumerate() {
                if !sec.href.is_empty() {
                    let norm = crate::archive::normalize_path(&sec.href).to_ascii_lowercase();
                    url_map.insert(norm.clone(), format!("sec_{idx}.xhtml"));
                    spine_source_paths.insert(norm);
                }
            }
            for (idx, sec) in hydrated_sections.iter().enumerate() {
                if !sec.full_path.is_empty() {
                    let norm = crate::archive::normalize_path(&sec.full_path).to_ascii_lowercase();
                    url_map.insert(norm.clone(), format!("sec_{idx}.xhtml"));
                    spine_source_paths.insert(norm);
                }
            }

            let mut seen_manifest_hrefs = std::collections::HashSet::new();
            seen_manifest_hrefs.insert("nav.xhtml".to_string());
            for idx in 0..book.spine().len() {
                seen_manifest_hrefs.insert(format!("sec_{idx}.xhtml"));
            }

            struct AssetEntry {
                id: String,
                rel_href: String,
                zip_path: String,
                mime: &'static str,
                is_cover: bool,
                bytes: Vec<u8>,
            }
            let mut assets: Vec<AssetEntry> = Vec::new();
            let cover_href_norm = book
                .metadata()
                .cover_href
                .as_deref()
                .map(|p| crate::archive::normalize_path(p).to_ascii_lowercase());
            let cover_id_manifest_norm = book
                .metadata()
                .cover_id
                .as_deref()
                .and_then(|id| book.manifest().get(id))
                .map(|m| crate::archive::normalize_path(&m.full_path).to_ascii_lowercase());

            for (path, bytes) in &archive_files {
                let path_str = path.as_str();
                let norm_orig = crate::archive::normalize_path(path_str).to_ascii_lowercase();
                if is_skipped_archive_asset(path_str) || spine_source_paths.contains(&norm_orig) {
                    continue;
                }
                let rel_href = if path_str.to_ascii_lowercase().starts_with("oebps/") {
                    &path[6..]
                } else {
                    path.as_str()
                };
                if !seen_manifest_hrefs.insert(rel_href.to_lowercase()) {
                    continue;
                }
                url_map.insert(norm_orig.clone(), rel_href.to_string());
                let zip_path = if path_str.to_ascii_lowercase().starts_with("oebps/") {
                    path_str.to_string()
                } else {
                    format!("OEBPS/{}", path_str)
                };
                let is_cover = cover_href_norm.as_deref() == Some(norm_orig.as_str())
                    || cover_id_manifest_norm.as_deref() == Some(norm_orig.as_str());
                let mime = EpubArchive::mime_type(path_str);
                assets.push(AssetEntry {
                    id: format!("asset_{}", assets.len()),
                    rel_href: rel_href.to_string(),
                    zip_path,
                    mime,
                    is_cover,
                    bytes: bytes.clone(),
                });
            }

            // 4. OEBPS/nav.xhtml (preserve real book.toc(), landmarks, and page-list)
            zip.start_file("OEBPS/nav.xhtml", options_deflate)
                .map_err(|e| e.to_string())?;
            let mut nav_html = String::from(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\" xmlns:epub=\"http://www.idpf.org/2007/ops\">\n<head><title>TOC</title></head>\n<body>\n<nav epub:type=\"toc\" id=\"toc\"><h1>Table of Contents</h1>",
            );
            use std::fmt::Write as _;
            if !book.toc().is_empty() {
                render_toc_ol(book.toc(), &mut nav_html, &url_map, &hydrated_sections, 0);
            } else {
                nav_html.push_str("<ol>");
                for (idx, _) in book.spine().iter().enumerate() {
                    let _ = write!(
                        nav_html,
                        "<li><a href=\"sec_{}.xhtml\">Section {}</a></li>",
                        idx,
                        idx + 1
                    );
                }
                nav_html.push_str("</ol>");
            }
            nav_html.push_str("</nav>\n");
            if !book.landmarks().is_empty() {
                nav_html.push_str("<nav epub:type=\"landmarks\" hidden=\"hidden\"><ol>");
                for lm in book.landmarks() {
                    let mapped = remap_nav_href(&lm.href, &url_map, &hydrated_sections);
                    let _ = write!(
                        nav_html,
                        "<li><a epub:type=\"{}\" href=\"{}\">{}</a></li>",
                        crate::dom::xml_escape(&lm.epub_type),
                        crate::dom::xml_escape(&mapped),
                        crate::dom::xml_escape(&lm.label)
                    );
                }
                nav_html.push_str("</ol></nav>\n");
            }
            if !book.page_list().is_empty() {
                nav_html.push_str("<nav epub:type=\"page-list\" hidden=\"hidden\"><ol>");
                for pg in book.page_list() {
                    let mapped = remap_nav_href(&pg.href, &url_map, &hydrated_sections);
                    let _ = write!(
                        nav_html,
                        "<li><a href=\"{}\">{}</a></li>",
                        crate::dom::xml_escape(&mapped),
                        crate::dom::xml_escape(&pg.label)
                    );
                }
                nav_html.push_str("</ol></nav>\n");
            }
            nav_html.push_str("</body>\n</html>");
            zip.write_all(nav_html.as_bytes())
                .map_err(|e| e.to_string())?;

            // 5. OEBPS/content.opf (full metadata, cover-image property, linear="no")
            zip.start_file("OEBPS/content.opf", options_deflate)
                .map_err(|e| e.to_string())?;
            let meta = book.metadata();
            let lang = if meta.language().is_empty() {
                "en"
            } else {
                meta.language()
            };
            let identifier = meta
                .identifier
                .as_deref()
                .filter(|s| !s.trim().is_empty())
                .unwrap_or("urn:uuid:ebook-rs-export");
            let mut opf_xml = format!(
                "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<package xmlns=\"http://www.idpf.org/2007/opf\" version=\"3.0\" unique-identifier=\"uid\">\n  <metadata xmlns:dc=\"http://purl.org/dc/elements/1.1/\">\n    <dc:title>{}</dc:title>\n    <dc:identifier id=\"uid\">{}</dc:identifier>\n    <dc:language>{}</dc:language>\n",
                crate::dom::xml_escape(&meta.title),
                crate::dom::xml_escape(identifier),
                crate::dom::xml_escape(lang)
            );
            for creator in &meta.creators {
                let _ = writeln!(
                    opf_xml,
                    "    <dc:creator>{}</dc:creator>",
                    crate::dom::xml_escape(creator)
                );
            }
            for contributor in &meta.contributors {
                let _ = writeln!(
                    opf_xml,
                    "    <dc:contributor>{}</dc:contributor>",
                    crate::dom::xml_escape(contributor)
                );
            }
            for publisher in &meta.publishers {
                let _ = writeln!(
                    opf_xml,
                    "    <dc:publisher>{}</dc:publisher>",
                    crate::dom::xml_escape(publisher)
                );
            }
            for subject in &meta.subjects {
                let _ = writeln!(
                    opf_xml,
                    "    <dc:subject>{}</dc:subject>",
                    crate::dom::xml_escape(subject)
                );
            }
            if let Some(ref desc) = meta.description
                && !desc.trim().is_empty()
            {
                let _ = writeln!(
                    opf_xml,
                    "    <dc:description>{}</dc:description>",
                    crate::dom::xml_escape(desc)
                );
            }
            if let Some(ref date) = meta.pub_date
                && !date.trim().is_empty()
            {
                let _ = writeln!(
                    opf_xml,
                    "    <dc:date>{}</dc:date>",
                    crate::dom::xml_escape(date)
                );
            }
            if let Some(ref rights) = meta.rights
                && !rights.trim().is_empty()
            {
                let _ = writeln!(
                    opf_xml,
                    "    <dc:rights>{}</dc:rights>",
                    crate::dom::xml_escape(rights)
                );
            }
            if let Some(ref series) = meta.series
                && !series.trim().is_empty()
            {
                let _ = writeln!(
                    opf_xml,
                    "    <meta property=\"belongs-to-collection\">{}</meta>",
                    crate::dom::xml_escape(series)
                );
            }
            if let Some(idx) = meta.series_index {
                let _ = writeln!(
                    opf_xml,
                    "    <meta property=\"group-position\">{}</meta>",
                    idx
                );
            }
            for mode in &meta.accessibility.access_modes {
                let _ = writeln!(
                    opf_xml,
                    "    <meta property=\"schema:accessMode\">{}</meta>",
                    crate::dom::xml_escape(mode)
                );
            }
            for feat in &meta.accessibility.accessibility_features {
                let _ = writeln!(
                    opf_xml,
                    "    <meta property=\"schema:accessibilityFeature\">{}</meta>",
                    crate::dom::xml_escape(feat)
                );
            }
            for haz in &meta.accessibility.accessibility_hazards {
                let _ = writeln!(
                    opf_xml,
                    "    <meta property=\"schema:accessibilityHazard\">{}</meta>",
                    crate::dom::xml_escape(haz)
                );
            }
            if let Some(ref summary) = meta.accessibility.accessibility_summary {
                let _ = writeln!(
                    opf_xml,
                    "    <meta property=\"schema:accessibilitySummary\">{}</meta>",
                    crate::dom::xml_escape(summary)
                );
            }
            let modified_ts = format_dcterms_modified(meta.modified_date.as_deref());
            let _ = writeln!(
                opf_xml,
                "    <meta property=\"dcterms:modified\">{}</meta>",
                crate::dom::xml_escape(&modified_ts)
            );
            opf_xml.push_str("  </metadata>\n  <manifest>\n    <item id=\"nav\" href=\"nav.xhtml\" media-type=\"application/xhtml+xml\" properties=\"nav\"/>\n");

            for (idx, _) in book.spine().iter().enumerate() {
                let _ = writeln!(
                    opf_xml,
                    "    <item id=\"sec_{idx}\" href=\"sec_{idx}.xhtml\" media-type=\"application/xhtml+xml\"/>"
                );
            }
            for asset in &assets {
                let props_attr = if asset.is_cover {
                    " properties=\"cover-image\""
                } else {
                    ""
                };
                let _ = writeln!(
                    opf_xml,
                    "    <item id=\"{}\" href=\"{}\" media-type=\"{}\"{}/>",
                    asset.id,
                    crate::dom::xml_escape(&asset.rel_href),
                    asset.mime,
                    props_attr
                );
            }

            let spine_dir_attr = match meta.direction {
                crate::metadata::PageProgressionDirection::Rtl => {
                    " page-progression-direction=\"rtl\""
                }
                _ => "",
            };
            let _ = writeln!(opf_xml, "  </manifest>\n  <spine{spine_dir_attr}>");
            for (idx, item) in book.spine().iter().enumerate() {
                let linear_attr = if item.linear { "" } else { " linear=\"no\"" };
                let _ = writeln!(opf_xml, "    <itemref idref=\"sec_{idx}\"{linear_attr}/>");
            }
            opf_xml.push_str("  </spine>\n</package>");
            zip.write_all(opf_xml.as_bytes())
                .map_err(|e| e.to_string())?;

            // 6. Write section XHTML documents & asset files into ZIP archive
            let mut seen_zip_paths = std::collections::HashSet::new();
            seen_zip_paths.insert("mimetype".to_string());
            seen_zip_paths.insert("meta-inf/container.xml".to_string());
            seen_zip_paths.insert("oebps/nav.xhtml".to_string());
            seen_zip_paths.insert("oebps/content.opf".to_string());
            for idx in 0..hydrated_sections.len() {
                seen_zip_paths.insert(format!("oebps/sec_{idx}.xhtml"));
            }

            for (idx, sec) in hydrated_sections.iter().enumerate() {
                let html_body = if !sec.raw_html.is_empty() {
                    &sec.raw_html
                } else {
                    &sec.processed_html
                };
                let trimmed = html_body.trim();
                let doc_xhtml = if trimmed.contains("<html") || trimmed.contains("<body") {
                    ensure_xhtml_preamble(trimmed)
                } else {
                    format!(
                        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n<html xmlns=\"http://www.w3.org/1999/xhtml\">\n<head><title>Section {}</title></head>\n<body>{}</body>\n</html>",
                        idx + 1,
                        trimmed
                    )
                };
                let rewritten = rewrite_section_relative_urls(&doc_xhtml, &sec.full_path, &url_map);
                zip.start_file(format!("OEBPS/sec_{}.xhtml", idx), options_deflate)
                    .map_err(|e| e.to_string())?;
                zip.write_all(rewritten.as_bytes())
                    .map_err(|e| e.to_string())?;
            }

            for asset in assets {
                if !seen_zip_paths.insert(asset.zip_path.to_lowercase()) {
                    continue;
                }
                zip.start_file(&asset.zip_path, options_deflate)
                    .map_err(|e| e.to_string())?;
                zip.write_all(&asset.bytes).map_err(|e| e.to_string())?;
            }

            zip.finish().map_err(|e| e.to_string())?;
        }

        Ok(zip_buf)
    }
}

fn remap_nav_href(
    href: &str,
    url_map: &ahash::AHashMap<String, String>,
    sections: &[crate::section::Section],
) -> String {
    if href.trim().is_empty() {
        return String::new();
    }
    let (path_part, anchor) = match href.split_once('#') {
        Some((p, a)) => (p, format!("#{a}")),
        None => (href, String::new()),
    };
    let norm = crate::archive::normalize_path(path_part).to_ascii_lowercase();
    if let Some(mapped) = url_map.get(&norm) {
        return format!("{mapped}{anchor}");
    }
    for sec in sections {
        let sec_norm = crate::archive::normalize_path(&sec.full_path).to_ascii_lowercase();
        if !sec_norm.is_empty()
            && (sec_norm == norm || sec_norm.ends_with(&norm) || norm.ends_with(&sec_norm))
        {
            return format!("sec_{}.xhtml{anchor}", sec.index);
        }
    }
    format!("sec_0.xhtml{anchor}")
}

fn render_toc_ol(
    pts: &[crate::nav::NavPoint],
    out: &mut String,
    url_map: &ahash::AHashMap<String, String>,
    sections: &[crate::section::Section],
    depth: usize,
) {
    use std::fmt::Write as _;
    if depth > 32 || pts.is_empty() {
        return;
    }
    out.push_str("<ol>");
    for pt in pts {
        out.push_str("<li>");
        if pt.href.trim().is_empty() {
            let _ = write!(out, "<span>{}</span>", crate::dom::xml_escape(&pt.label));
        } else {
            let mapped = remap_nav_href(&pt.href, url_map, sections);
            let _ = write!(
                out,
                "<a href=\"{}\">{}</a>",
                crate::dom::xml_escape(&mapped),
                crate::dom::xml_escape(&pt.label)
            );
        }
        if !pt.subitems.is_empty() {
            render_toc_ol(&pt.subitems, out, url_map, sections, depth + 1);
        }
        out.push_str("</li>");
    }
    out.push_str("</ol>");
}

/// Ensure an XHTML document has exactly one UTF-8 XML declaration and one DOCTYPE.
fn ensure_xhtml_preamble(trimmed: &str) -> String {
    let after_xml = if trimmed.starts_with("<?xml") {
        if let Some(end) = trimmed.find("?>") {
            trimmed[end + 2..].trim_start()
        } else {
            trimmed
        }
    } else {
        trimmed
    };
    let has_doctype = after_xml.len() >= 9 && after_xml[..9].eq_ignore_ascii_case("<!doctype");
    if has_doctype {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n{after_xml}")
    } else {
        format!("<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n<!DOCTYPE html>\n{after_xml}")
    }
}

/// Returns true for source archive entries that are regenerated or would collide with
/// the exporter's fixed container, package, navigation, or section paths.
fn is_skipped_archive_asset(path: &str) -> bool {
    let low = path.to_ascii_lowercase();
    let trimmed = low.strip_prefix("oebps/").unwrap_or(&low);
    let is_generated_sec = trimmed
        .strip_prefix("sec_")
        .and_then(|s| s.strip_suffix(".xhtml"))
        .is_some_and(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()));
    low.ends_with(".opf")
        || low.ends_with(".ncx")
        || low == "mimetype"
        || low == "meta-inf/container.xml"
        || low == "oebps/nav.xhtml"
        || low == "nav.xhtml"
        || is_generated_sec
}

fn is_valid_dcterms_modified(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 20
        && b[0..4].iter().all(u8::is_ascii_digit)
        && b[4] == b'-'
        && b[5..7].iter().all(u8::is_ascii_digit)
        && b[7] == b'-'
        && b[8..10].iter().all(u8::is_ascii_digit)
        && b[10] == b'T'
        && b[11..13].iter().all(u8::is_ascii_digit)
        && b[13] == b':'
        && b[14..16].iter().all(u8::is_ascii_digit)
        && b[16] == b':'
        && b[17..19].iter().all(u8::is_ascii_digit)
        && b[19] == b'Z'
}

/// Return a valid EPUB 3 `dcterms:modified` UTC timestamp (`CCYY-MM-DDThh:mm:ssZ`).
pub(crate) fn format_dcterms_modified(existing: Option<&str>) -> String {
    if let Some(ts) = existing
        .map(str::trim)
        .filter(|s| is_valid_dcterms_modified(s))
    {
        return ts.to_string();
    }

    #[cfg(not(target_arch = "wasm32"))]
    {
        if let Ok(dur) = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH) {
            let secs = dur.as_secs() as i64;
            let days = secs.div_euclid(86_400);
            let rem = secs.rem_euclid(86_400);
            let hour = rem / 3600;
            let minute = (rem % 3600) / 60;
            let second = rem % 60;

            // Howard Hinnant's civil-from-days algorithm
            let z = days + 719_468;
            let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
            let doe = z - era * 146_097;
            let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
            let y = yoe + era * 400;
            let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
            let mp = (5 * doy + 2) / 153;
            let d = doy - (153 * mp + 2) / 5 + 1;
            let m = if mp < 10 { mp + 3 } else { mp - 9 };
            let year = y + if m <= 2 { 1 } else { 0 };
            return format!("{year:04}-{m:02}-{d:02}T{hour:02}:{minute:02}:{second:02}Z");
        }
    }

    "2026-01-01T00:00:00Z".to_string()
}

/// Rewrite local `href`, `src`, `xlink:href`, and `poster` attributes in a section relocated to
/// `OEBPS/sec_{idx}.xhtml` so they resolve to the corresponding paths under `OEBPS/`.
fn rewrite_section_relative_urls(
    html: &str,
    section_full_path: &str,
    url_map: &ahash::AHashMap<String, String>,
) -> String {
    if url_map.is_empty() {
        return html.to_string();
    }
    let section_dir = section_full_path
        .rsplit_once('/')
        .map(|(dir, _)| dir)
        .unwrap_or("");

    let mut out = String::with_capacity(html.len());
    let bytes = html.as_bytes();
    let mut i = 0;

    while i < bytes.len() {
        // Match attribute names only when preceded by ASCII whitespace.
        let attr_len = if i > 0 && bytes[i - 1].is_ascii_whitespace() {
            let rest = &bytes[i..];
            if rest.len() >= 5 && rest[..5].eq_ignore_ascii_case(b"href=") {
                Some(5)
            } else if rest.len() >= 4 && rest[..4].eq_ignore_ascii_case(b"src=") {
                Some(4)
            } else if rest.len() >= 11 && rest[..11].eq_ignore_ascii_case(b"xlink:href=") {
                Some(11)
            } else if rest.len() >= 7 && rest[..7].eq_ignore_ascii_case(b"poster=") {
                Some(7)
            } else {
                None
            }
        } else {
            None
        };

        if let Some(alen) = attr_len {
            let after_eq = i + alen;
            if after_eq < bytes.len() && (bytes[after_eq] == b'"' || bytes[after_eq] == b'\'') {
                let quote = bytes[after_eq];
                if let Some(rel_end) = bytes[after_eq + 1..].iter().position(|&b| b == quote) {
                    let val_start = after_eq + 1;
                    let val_end = val_start + rel_end;
                    let val = &html[val_start..val_end];
                    let rewritten = rewrite_single_url(val, section_dir, url_map);
                    out.push_str(&html[i..val_start]);
                    out.push_str(&rewritten);
                    out.push(quote as char);
                    i = val_end + 1;
                    continue;
                }
            }
        }

        let ch = html[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }

    out
}

fn rewrite_single_url(
    raw: &str,
    section_dir: &str,
    url_map: &ahash::AHashMap<String, String>,
) -> String {
    let trimmed = raw.trim();
    if trimmed.is_empty()
        || trimmed.starts_with('#')
        || trimmed.starts_with("//")
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("mailto:")
        || trimmed.starts_with("tel:")
        || trimmed.starts_with("data:")
        || trimmed.starts_with("javascript:")
    {
        return raw.to_string();
    }

    let split_idx = trimmed.find(['#', '?']).unwrap_or(trimmed.len());
    let (path_part, suffix) = trimmed.split_at(split_idx);
    if path_part.is_empty() {
        return raw.to_string();
    }

    let resolved =
        crate::archive::resolve_relative_path(section_dir, path_part).to_ascii_lowercase();
    if let Some(mapped) = url_map.get(&resolved) {
        return format!("{mapped}{suffix}");
    }

    raw.to_string()
}
