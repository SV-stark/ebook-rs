use crate::Cfi;
use crate::annotations::AnnotationManager;
use crate::archive::EpubArchive;
use crate::deobfuscate::FontDeobfuscator;
use crate::error::EbookError;
use crate::layout::{AssetDeliveryStrategy, RenditionLayout};
use crate::locations::Locations;
use crate::metadata::{ManifestItem, Metadata, PageProgressionDirection, SpineItem};
use crate::nav::{Landmark, NavPoint, PageListItem, parse_nav_xhtml, parse_ncx};
use crate::opf::parse_opf;
use crate::search::{SearchEngine, SearchResult};
use crate::section::Section;
use ahash::AHashMap;
use std::collections::VecDeque;
use std::path::Path;
use std::sync::Arc;

pub type BeforeDisplayHook = Arc<dyn Fn(&mut String, &str) + Send + Sync>;

/// Key for an entry in [`Book`]'s bounded render cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct RenderCacheKey {
    /// Spine index of the section this rendering belongs to.
    pub index: usize,
    /// Value of `Book::layout.allow_scripted_content` when the rendering was produced.
    pub allow_scripted_content: bool,
    /// Asset delivery strategy used when the rendering was produced.
    pub asset_delivery: AssetDeliveryStrategy,
    /// Whether RTL `dir="rtl"` injection was active.
    pub is_rtl: bool,
    /// Number of `before_display_hooks` that were applied.
    pub hook_count: usize,
    /// Length of the section's `raw_html`, so a changed source never hits a stale entry.
    pub source_len: usize,
}

/// Bounded FIFO render cache for processed section HTML.
#[derive(Default, Clone)]
pub(crate) struct RenderCache {
    entries: AHashMap<RenderCacheKey, String>,
    order: VecDeque<RenderCacheKey>,
}

impl RenderCache {
    fn get(&self, key: &RenderCacheKey) -> Option<&String> {
        self.entries.get(key)
    }

    fn insert(&mut self, key: RenderCacheKey, value: String) {
        if self.entries.contains_key(&key) {
            self.entries.insert(key, value);
            return;
        }
        while self.entries.len() >= MAX_RENDER_CACHE_ENTRIES {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(key);
        self.entries.insert(key, value);
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

/// Bounded FIFO cache for lazily-hydrated raw section data, preventing repeated
/// decompression of the same spine entry from exhausting `EpubArchive::lazy_budget`.
#[derive(Default, Clone)]
pub(crate) struct HydratedSectionCache {
    entries: AHashMap<usize, Section>,
    order: VecDeque<usize>,
}

impl HydratedSectionCache {
    fn get(&self, index: usize) -> Option<&Section> {
        self.entries.get(&index)
    }

    fn insert(&mut self, index: usize, section: Section) {
        if self.entries.contains_key(&index) {
            self.entries.insert(index, section);
            return;
        }
        while self.entries.len() >= MAX_HYDRATED_CACHE_ENTRIES {
            if let Some(oldest) = self.order.pop_front() {
                self.entries.remove(&oldest);
            } else {
                break;
            }
        }
        self.order.push_back(index);
        self.entries.insert(index, section);
    }

    fn clear(&mut self) {
        self.entries.clear();
        self.order.clear();
    }
}

/// Main Book Core API engine.
pub struct Book {
    pub(crate) archive: EpubArchive,
    pub(crate) opf: crate::opf::OpfPackage,
    pub(crate) toc: Vec<NavPoint>,
    pub(crate) landmarks: Vec<Landmark>,
    pub(crate) page_list: Vec<PageListItem>,
    pub(crate) sections: Vec<Section>,
    pub(crate) locations: Locations,
    pub(crate) annotations: AnnotationManager,
    pub(crate) layout: RenditionLayout,
    pub(crate) font_deobfuscator: FontDeobfuscator,
    /// Optional Readium LCP passphrase supplied at load time (used for per-resource decryption).
    pub(crate) lcp_passphrase: Option<String>,
    /// Parsed Readium LCP license, when the book is (or was) LCP-protected.
    pub(crate) lcp_license: Option<crate::lcp::LcpLicense>,
    pub(crate) lcp_encryption: crate::lcp::LcpEncryptionMap,
    pub(crate) before_display_hooks: Vec<BeforeDisplayHook>,
    pub(crate) media_overlays: AHashMap<String, crate::media_overlay::MediaOverlayPackage>,
    pub(crate) render_cache: parking_lot::Mutex<RenderCache>,
    pub(crate) hydrated_cache: parking_lot::Mutex<HydratedSectionCache>,
}

/// Maximum number of rendered sections retained in [`Book::render_cache`].
const MAX_RENDER_CACHE_ENTRIES: usize = 64;
/// Maximum number of lazily-hydrated sections retained in [`Book::hydrated_cache`].
const MAX_HYDRATED_CACHE_ENTRIES: usize = 128;

impl Clone for Book {
    fn clone(&self) -> Self {
        Self {
            archive: self.archive.clone(),
            opf: self.opf.clone(),
            toc: self.toc.clone(),
            landmarks: self.landmarks.clone(),
            page_list: self.page_list.clone(),
            sections: self.sections.clone(),
            locations: self.locations.clone(),
            annotations: self.annotations.clone(),
            layout: self.layout.clone(),
            font_deobfuscator: self.font_deobfuscator.clone(),
            lcp_passphrase: self.lcp_passphrase.clone(),
            lcp_license: self.lcp_license.clone(),
            lcp_encryption: self.lcp_encryption.clone(),
            before_display_hooks: self.before_display_hooks.clone(),
            media_overlays: self.media_overlays.clone(),
            render_cache: parking_lot::Mutex::new(self.render_cache.lock().clone()),
            hydrated_cache: parking_lot::Mutex::new(self.hydrated_cache.lock().clone()),
        }
    }
}

impl Book {
    /// Load an EPUB, KEPUB, MOBI, AZW3, KFX, FB2, LIT, CBZ, PDF, ODT, DOCX, RTF, HTML, HTMLZ, TXTZ, OEB, ZIP, TCR, TXT, or MD book from a file or OEB directory path.
    pub fn from_file<P: AsRef<Path>>(path: P) -> Result<Self, EbookError> {
        let p = path.as_ref();
        if p.is_dir()
            || p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("opf"))
        {
            return crate::formats::parse_oeb_path(p);
        }
        let bytes = std::fs::read(p).map_err(|e| {
            EbookError::Io(format!("Failed to read ebook file {}: {}", p.display(), e))
        })?;
        let filename = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("Comic Book");
        if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            let ext_l = ext.to_ascii_lowercase();
            match ext_l.as_str() {
                "typ" | "typst" => return crate::formats::parse_typst(&bytes, filename),
                "adoc" | "asciidoc" => return crate::formats::parse_adoc(&bytes, filename),
                "org" => return crate::formats::parse_org(&bytes, filename),
                "rst" => return crate::formats::parse_rst(&bytes, filename),
                "tex" | "latex" => return crate::formats::parse_tex(&bytes, filename),
                _ => {}
            }
        }
        Self::from_bytes_with_title(&bytes, filename)
    }

    /// Open an eBook from a file path with an optional Readium LCP passphrase.
    pub fn from_file_with_passphrase<P: AsRef<Path>>(
        path: P,
        passphrase: &str,
    ) -> Result<Self, EbookError> {
        let p = path.as_ref();
        let bytes = std::fs::read(p).map_err(|e| {
            EbookError::Io(format!("Failed to read ebook file {}: {}", p.display(), e))
        })?;
        let filename = p.file_stem().and_then(|s| s.to_str()).unwrap_or("eBook");
        Self::from_bytes_with_title_and_passphrase(&bytes, filename, Some(passphrase))
    }

    /// Open an EPUB lazily from a file path (sections are hydrated on demand).
    pub fn from_file_lazy<P: AsRef<Path>>(path: P) -> Result<Self, EbookError> {
        let p = path.as_ref();
        let file = std::fs::File::open(p).map_err(|e| {
            EbookError::Io(format!("Failed to open ebook file {}: {}", p.display(), e))
        })?;
        let filename = p.file_stem().and_then(|s| s.to_str()).unwrap_or("eBook");
        let archive = EpubArchive::from_reader(file)?;
        Self::from_archive_lazy(archive, filename)
    }

    /// Open an EPUB, MOBI, AZW3, FB2, LIT, CBZ, PDF, ODT, DOCX, RTF, TXT, or MD ebook from a
    /// in-memory byte slice. Format is detected from magic bytes / container probing.
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EbookError> {
        Self::from_bytes_with_title(bytes, "eBook")
    }

    /// Open an eBook from an in-memory byte slice with a title fallback.
    pub fn from_bytes_with_title(bytes: &[u8], title_fallback: &str) -> Result<Self, EbookError> {
        Self::from_bytes_with_title_and_passphrase(bytes, title_fallback, None)
    }

    /// Open an eBook from an in-memory byte slice with a title fallback and an optional LCP passphrase.
    pub fn from_bytes_with_title_and_passphrase(
        bytes: &[u8],
        title_fallback: &str,
        passphrase: Option<&str>,
    ) -> Result<Self, EbookError> {
        if bytes.starts_with(b"Rar!\x1a\x07\x00")
            || bytes.starts_with(b"Rar!\x1a\x07\x01\x00")
            || bytes.starts_with(b"Rar!\x1a\x07")
        {
            return Err(EbookError::InvalidFormat("CBR (RAR format) is not supported in pure-Rust mode (RARv4/RARv5 detected). Please convert the file to CBZ (ZIP format).".to_string()));
        }
        if bytes.starts_with(b"%PDF-") {
            return crate::pdf::PdfBook::parse(bytes, title_fallback);
        }
        if bytes.starts_with(b"PK\x03\x04")
            && let Ok(archive) = EpubArchive::from_bytes(bytes)
        {
            if archive.contains("META-INF/container.xml") {
                return Self::from_archive_with_passphrase(archive, passphrase);
            } else if archive.contains("word/document.xml") {
                return crate::docx::DocxBook::parse(bytes, title_fallback);
            } else if archive.contains("ppt/presentation.xml") {
                return crate::formats::parse_pptx(&archive, title_fallback);
            } else if archive.contains("content.xml") && archive.contains("meta.xml") {
                return crate::odt::OdtBook::parse(bytes, title_fallback);
            } else if archive.contains("content.xml")
                && let Ok(odt) = crate::odt::OdtBook::parse(bytes, title_fallback)
            {
                return Ok(odt);
            }
            if let Ok(pmlz_book) = crate::formats::parse_pmlz_archive(&archive, title_fallback) {
                return Ok(pmlz_book);
            }
            if let Ok(zip_book) = crate::formats::parse_zip_ebook(&archive, title_fallback) {
                return Ok(zip_book);
            }
            return crate::cbz::CbzBook::from_archive(archive, title_fallback);
        }
        if crate::formats::is_rb_bytes(bytes) {
            return crate::formats::parse_rb(bytes, title_fallback);
        }
        if crate::formats::is_tcr_bytes(bytes) {
            return crate::formats::parse_tcr(bytes, title_fallback);
        }
        if bytes.starts_with(b"{\\rtf") || bytes.starts_with(b"{\\rtf1") {
            return crate::rtf::RtfBook::parse(bytes, title_fallback);
        }
        if crate::kfx::KfxBook::is_kfx(bytes) {
            return crate::kfx::KfxBook::parse(bytes);
        }
        if is_mobi_bytes(bytes) {
            return crate::mobi::MobiBook::parse(bytes);
        }
        if crate::formats::is_pdb_bytes(bytes) {
            return crate::formats::parse_pdb(bytes, title_fallback);
        }
        if bytes.starts_with(b"ITOLITLS") {
            return crate::lit::LitBook::parse(bytes);
        }
        if let Ok(fb2) = crate::fb2::Fb2Book::parse(bytes) {
            return Ok(fb2);
        }
        if crate::formats::is_standalone_html(bytes) {
            return crate::formats::parse_html(bytes, title_fallback);
        }
        if let Ok(text) = std::str::from_utf8(bytes) {
            if crate::formats::is_typst_input(text, title_fallback) {
                return crate::formats::parse_typst(bytes, title_fallback);
            }
            if crate::formats::is_org_input(text, title_fallback) {
                return crate::formats::parse_org(bytes, title_fallback);
            }
            if crate::formats::is_adoc_input(text, title_fallback) {
                return crate::formats::parse_adoc(bytes, title_fallback);
            }
            if crate::formats::is_rst_input(text, title_fallback) {
                return crate::formats::parse_rst(bytes, title_fallback);
            }
            if crate::formats::is_tex_input(text, title_fallback) {
                return crate::formats::parse_tex(bytes, title_fallback);
            }
            let is_md = text.contains("# ")
                || text.contains("## ")
                || text.starts_with("---\n")
                || text.starts_with("+++\n")
                || title_fallback.to_lowercase().ends_with(".md");
            return crate::txt::TxtBook::parse(bytes, title_fallback, is_md);
        }

        Err(EbookError::InvalidFormat(
            "Unsupported or corrupted eBook format".to_string(),
        ))
    }

    /// Open an eBook from any `Read + Seek` stream with a default title.
    pub fn from_reader<R: std::io::Read + std::io::Seek>(reader: R) -> Result<Self, EbookError> {
        Self::from_reader_with_title(reader, "eBook")
    }

    /// Open an eBook from any `Read + Seek` stream with custom title fallback.
    pub fn from_reader_with_title<R: std::io::Read + std::io::Seek>(
        reader: R,
        title_fallback: &str,
    ) -> Result<Self, EbookError> {
        use std::io::Read as _;
        const MAX_STREAM_INPUT_BYTES: u64 = 2 * 1024 * 1024 * 1024;
        let mut bytes = Vec::new();
        reader
            .take(MAX_STREAM_INPUT_BYTES + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| EbookError::Io(format!("Failed to read stream: {}", e)))?;
        if bytes.len() as u64 > MAX_STREAM_INPUT_BYTES {
            return Err(EbookError::InvalidFormat(format!(
                "Stream exceeds maximum {} byte safety limit",
                MAX_STREAM_INPUT_BYTES
            )));
        }
        Self::from_bytes_with_title(&bytes, title_fallback)
    }

    /// Internal builder from an initialized archive, supplying an optional LCP passphrase.
    pub fn from_archive_with_passphrase(
        archive: EpubArchive,
        passphrase: Option<&str>,
    ) -> Result<Self, EbookError> {
        Self::from_archive_internal(archive, false, passphrase)
    }

    /// Open an EPUB archive using lazy section hydration (sections loaded on demand).
    pub fn from_archive_lazy(
        archive: EpubArchive,
        _title_fallback: &str,
    ) -> Result<Self, EbookError> {
        Self::from_archive_internal(archive, true, None)
    }

    /// Open an EPUB archive using lazy section hydration, supplying an optional LCP passphrase.
    pub fn from_archive_lazy_with_passphrase(
        archive: EpubArchive,
        _title_fallback: &str,
        passphrase: Option<&str>,
    ) -> Result<Self, EbookError> {
        Self::from_archive_internal(archive, true, passphrase)
    }

    /// Convenience: open an EPUB from bytes with an LCP passphrase.
    pub fn from_bytes_with_passphrase(
        bytes: &[u8],
        title_fallback: &str,
        passphrase: &str,
    ) -> Result<Self, EbookError> {
        Self::from_bytes_with_title_and_passphrase(bytes, title_fallback, Some(passphrase))
    }

    fn from_archive_internal(
        archive: EpubArchive,
        lazy: bool,
        passphrase: Option<&str>,
    ) -> Result<Self, EbookError> {
        // E8 Fix: Detect DRM encryption (ADEPT / LCP). The license path must be the real
        // archive location (`META-INF/license.lcpl`); a bare `license.lcpl` never matches
        // because `EpubArchive::contains` normalizes without adding a directory prefix.
        let has_rights = archive.contains("META-INF/rights.xml");
        let has_license = archive.contains("META-INF/license.lcpl");
        // Credentials carried on the Book for downstream per-resource decryption.
        let lcp_passphrase: Option<String> = passphrase.map(|s| s.to_string());
        let mut lcp_license: Option<crate::lcp::LcpLicense> = None;

        if has_rights || has_license {
            match passphrase {
                None => {
                    return Err(EbookError::DrmProtected(
                        "DRM protected eBook (ADEPT/LCP). A passphrase is required to read encrypted content.".to_string(),
                    ));
                }
                Some(pp) => {
                    if has_license {
                        let parsed = archive
                            .read_string("META-INF/license.lcpl")
                            .ok()
                            .and_then(|s| crate::lcp::LcpLicense::parse(&s).ok());
                        match parsed {
                            Some(license) => {
                                if let Err(msg) = license.validate_passphrase(pp) {
                                    return Err(EbookError::DrmProtected(msg));
                                }
                                lcp_license = Some(license);
                            }
                            None => {
                                return Err(EbookError::DrmProtected(
                                    "DRM protected eBook (LCP): license could not be read or parsed.".to_string(),
                                ));
                            }
                        }
                    }
                    // ADEPT (rights.xml only): no LCP decryptor exists; keep the gate.
                    if has_rights && !has_license {
                        return Err(EbookError::DrmProtected(
                            "DRM protected eBook (ADEPT). Decryption keys are required to read encrypted content.".to_string(),
                        ));
                    }
                }
            }
        }

        let opf_path = archive.get_opf_path()?;
        let opf_xml = archive.read_string(&opf_path)?;
        let opf = parse_opf(&opf_xml, &opf_path).map_err(EbookError::Xml)?;

        let mut toc = Vec::new();
        let mut landmarks = Vec::new();
        let mut page_list = Vec::new();

        // 1. Try NCX TOC
        if let Some(ncx_item) = opf.manifest.values().find(|i| {
            i.media_type == "application/x-dtbncx+xml" || i.href.ends_with(".ncx") || i.id == "ncx"
        }) && let Ok(ncx_xml) = archive.read_string(&ncx_item.full_path)
            && let Ok(points) = parse_ncx(&ncx_xml, &ncx_item.full_path)
        {
            toc = points;
        }

        // 2. Try NAV XHTML TOC (EPUB 3) & Landmarks & PageList
        if let Some(nav_item) = opf.manifest.values().find(|i| {
            i.properties.contains(&"nav".to_string())
                || i.href.contains("nav.xhtml")
                || i.href.contains("nav.html")
        }) && let Ok(nav_html) = archive.read_string(&nav_item.full_path)
        {
            if let Ok(points) = parse_nav_xhtml(&nav_html, &nav_item.full_path)
                && (toc.is_empty() || !points.is_empty())
            {
                toc = points;
            }
            landmarks = crate::nav::parse_landmarks_with_base(&nav_html, &nav_item.full_path);
            page_list = crate::nav::parse_page_list_with_base(&nav_html, &nav_item.full_path);
        }

        // Parse META-INF/encryption.xml if present
        let enc_xml = archive
            .read_string("META-INF/encryption.xml")
            .unwrap_or_default();
        let font_deobfuscator = FontDeobfuscator::parse_encryption_xml(&enc_xml);
        let lcp_encryption = crate::lcp::LcpEncryptionMap::parse_encryption_xml(&enc_xml);

        // Load spine sections
        let mut sections = Vec::new();
        let mut locations = Locations::default();

        for (idx, spine_item) in opf.spine.iter().enumerate() {
            if let Some(man_item) = opf.manifest.get(&spine_item.idref) {
                if lazy {
                    sections.push(Section {
                        index: idx,
                        idref: spine_item.idref.clone(),
                        href: man_item.href.clone(),
                        full_path: man_item.full_path.clone(),
                        raw_html: String::new(),
                        processed_html: String::new(),
                        plain_text: String::new(),
                        plain_text_lower: String::new(),
                        char_count: 0,
                        viewport_width: None,
                        viewport_height: None,
                    });
                } else {
                    let lcp_html = if let (Some(lic), Some(pp)) = (&lcp_license, &lcp_passphrase)
                        && lcp_encryption.is_encrypted(&man_item.full_path)
                    {
                        archive
                            .read_bytes(&man_item.full_path)
                            .ok()
                            .and_then(|raw| {
                                crate::lcp::LcpDecryptor::decrypt_resource(
                                    &raw,
                                    pp,
                                    lic,
                                    lcp_encryption.is_compressed(&man_item.full_path),
                                )
                                .ok()
                            })
                    } else {
                        None
                    };
                    let section_res = if let Some(decrypted_bytes) = lcp_html {
                        let raw_html =
                            crate::dom::decode_bytes_with_encoding(&decrypted_bytes, None);
                        let plain_text = crate::section::extract_plain_text(&raw_html);
                        let plain_text_lower = plain_text.to_lowercase();
                        let char_count = plain_text.chars().count();
                        let (viewport_width, viewport_height) =
                            crate::section::parse_viewport_meta(&raw_html);
                        Ok(Section {
                            index: idx,
                            idref: spine_item.idref.clone(),
                            href: man_item.href.clone(),
                            full_path: man_item.full_path.clone(),
                            processed_html: raw_html.clone(),
                            raw_html,
                            plain_text,
                            plain_text_lower,
                            char_count,
                            viewport_width,
                            viewport_height,
                        })
                    } else {
                        Section::new(
                            idx,
                            spine_item.idref.clone(),
                            man_item.href.clone(),
                            man_item.full_path.clone(),
                            &archive,
                        )
                    };
                    match section_res {
                        Ok(section) => {
                            locations.add_spine_section(section.index, &section.plain_text);
                            sections.push(section);
                        }
                        Err(_) => {
                            sections.push(Section {
                                index: idx,
                                idref: spine_item.idref.clone(),
                                href: man_item.href.clone(),
                                full_path: man_item.full_path.clone(),
                                raw_html: String::new(),
                                processed_html: String::new(),
                                plain_text: String::new(),
                                plain_text_lower: String::new(),
                                char_count: 0,
                                viewport_width: None,
                                viewport_height: None,
                            });
                        }
                    }
                }
            } else {
                sections.push(Section {
                    index: idx,
                    idref: spine_item.idref.clone(),
                    href: String::new(),
                    full_path: String::new(),
                    raw_html: String::new(),
                    processed_html: String::new(),
                    plain_text: String::new(),
                    plain_text_lower: String::new(),
                    char_count: 0,
                    viewport_width: None,
                    viewport_height: None,
                });
            }
        }

        locations.finalize();

        // Load EPUB 3 Media Overlays (SMIL Sync)
        let mut media_overlays = AHashMap::new();
        for item in opf.manifest.values() {
            if (item.media_type == "application/smil+xml" || item.href.ends_with(".smil"))
                && let Ok(smil_xml) = archive.read_string(&item.full_path)
                && let Ok(pkg) = crate::media_overlay::MediaOverlayPackage::parse_smil(
                    &smil_xml,
                    &item.full_path,
                )
            {
                media_overlays.insert(item.full_path.clone(), pkg);
            }
        }

        let mut layout = RenditionLayout::default();
        if let Some(v) = opf.metadata.meta_properties.get("rendition:layout")
            && v.eq_ignore_ascii_case("pre-paginated")
        {
            layout.layout_mode = crate::layout::LayoutMode::PrePaginated;
        }
        if let Some(v) = opf.metadata.meta_properties.get("rendition:spread") {
            layout.spread_mode = match v.to_ascii_lowercase().as_str() {
                "none" => crate::layout::SpreadMode::None,
                "both" | "landscape" => crate::layout::SpreadMode::Double,
                "portrait" => crate::layout::SpreadMode::Single,
                _ => crate::layout::SpreadMode::Auto,
            };
        }
        if let Some(v) = opf.metadata.meta_properties.get("rendition:flow") {
            layout.flow_mode = match v.to_ascii_lowercase().as_str() {
                "scrolled-doc" | "scrolled-continuous" => crate::layout::FlowMode::Scrolled,
                _ => crate::layout::FlowMode::Paginated,
            };
        }
        if opf.metadata.direction == crate::metadata::PageProgressionDirection::Rtl {
            layout.writing_mode = crate::layout::WritingMode::HorizontalRtl;
        }

        Ok(Self {
            archive,
            opf,
            toc,
            landmarks,
            page_list,
            sections,
            locations,
            annotations: AnnotationManager::new(),
            layout,
            font_deobfuscator,
            lcp_passphrase,
            lcp_license,
            lcp_encryption,
            before_display_hooks: Vec::new(),
            media_overlays,
            render_cache: parking_lot::Mutex::new(RenderCache::default()),
            hydrated_cache: parking_lot::Mutex::new(HydratedSectionCache::default()),
        })
    }

    /// Access reference to underlying `EpubArchive` container.
    pub fn archive(&self) -> &EpubArchive {
        &self.archive
    }

    /// Access mutable reference to underlying `EpubArchive` container.
    pub fn archive_mut(&mut self) -> &mut EpubArchive {
        self.invalidate_render_cache();
        &mut self.archive
    }

    /// Access reference to OPF package document.
    pub fn opf(&self) -> &crate::opf::OpfPackage {
        &self.opf
    }

    /// Access mutable reference to OPF package document. Automatically invalidates render cache.
    pub fn opf_mut(&mut self) -> &mut crate::opf::OpfPackage {
        self.invalidate_render_cache();
        &mut self.opf
    }

    /// Access list of parsed ebook sections.
    pub fn sections(&self) -> &[Section] {
        &self.sections
    }

    /// Access mutable list of parsed ebook sections. Automatically invalidates render cache.
    pub fn sections_mut(&mut self) -> &mut [Section] {
        self.invalidate_render_cache();
        &mut self.sections
    }

    /// Access mutable `Vec` of parsed ebook sections. Automatically invalidates render cache.
    pub fn sections_vec_mut(&mut self) -> &mut Vec<Section> {
        self.invalidate_render_cache();
        &mut self.sections
    }

    /// Access reference to location and CFI index.
    pub fn locations(&self) -> &Locations {
        &self.locations
    }

    /// Access mutable reference to location and CFI index.
    pub fn locations_mut(&mut self) -> &mut Locations {
        &mut self.locations
    }

    /// Access reference to annotations manager.
    pub fn annotations(&self) -> &AnnotationManager {
        &self.annotations
    }

    /// Access mutable reference to annotations manager.
    pub fn annotations_mut(&mut self) -> &mut AnnotationManager {
        &mut self.annotations
    }

    /// Access rendition layout property (Reflowable or Pre-paginated).
    pub fn layout(&self) -> &RenditionLayout {
        &self.layout
    }

    /// Access mutable rendition layout property. Automatically invalidates render cache.
    pub fn layout_mut(&mut self) -> &mut RenditionLayout {
        self.invalidate_render_cache();
        &mut self.layout
    }

    /// Access font deobfuscator.
    pub fn font_deobfuscator(&self) -> &FontDeobfuscator {
        &self.font_deobfuscator
    }

    /// Access parsed Readium LCP license, if present.
    pub fn lcp_license(&self) -> Option<&crate::lcp::LcpLicense> {
        self.lcp_license.as_ref()
    }

    /// Access Readium LCP passphrase supplied at load time, if present.
    pub fn lcp_passphrase(&self) -> Option<&str> {
        self.lcp_passphrase.as_deref()
    }

    /// Access parsed EPUB 3 Media Overlays (SMIL) packages keyed by full path.
    pub fn media_overlays(&self) -> &AHashMap<String, crate::media_overlay::MediaOverlayPackage> {
        &self.media_overlays
    }

    /// Access registered before-display hooks.
    pub fn before_display_hooks(&self) -> &[BeforeDisplayHook] {
        &self.before_display_hooks
    }

    /// Invalidate the section render and lazy hydration caches when layout, hooks, or assets change.
    pub fn invalidate_render_cache(&self) {
        self.render_cache.lock().clear();
        self.hydrated_cache.lock().clear();
    }

    /// Update rendition layout and automatically invalidate stale render cache.
    pub fn set_layout(&mut self, layout: RenditionLayout) {
        self.layout = layout;
        self.invalidate_render_cache();
    }

    /// Register a pre-display HTML transformation hook (Feature 2).
    pub fn register_before_display_hook<F>(&mut self, hook: F)
    where
        F: Fn(&mut String, &str) + Send + Sync + 'static,
    {
        self.before_display_hooks.push(Arc::new(hook));
        self.invalidate_render_cache();
    }

    /// Metadata of the publication.
    pub fn metadata(&self) -> &Metadata {
        &self.opf.metadata
    }

    /// Spine items list.
    pub fn spine(&self) -> &[SpineItem] {
        &self.opf.spine
    }

    /// Manifest map.
    pub fn manifest(&self) -> &AHashMap<String, ManifestItem> {
        &self.opf.manifest
    }

    /// Table of Contents.
    pub fn toc(&self) -> &[NavPoint] {
        &self.toc
    }

    /// Mutable Table of Contents.
    pub fn toc_mut(&mut self) -> &mut Vec<NavPoint> {
        &mut self.toc
    }

    /// Generate AI / RAG document chunks with EPUB CFI citations and heading hierarchy.
    pub fn to_rag_chunks(&self, config: &crate::rag::RagChunkConfig) -> Vec<crate::rag::RagChunk> {
        crate::rag::RagChunker::chunk_book(self, config)
    }

    /// EPUB 3 Landmarks navigation.
    pub fn landmarks(&self) -> &[Landmark] {
        &self.landmarks
    }

    /// EPUB 3 Page List navigation.
    pub fn page_list(&self) -> &[PageListItem] {
        &self.page_list
    }

    /// Compute Adobe Digital Editions (ADE) 1024-byte synthetic page entries across the spine.
    pub fn ade_page_map(&self) -> Vec<crate::locations::AdePageEntry> {
        let lens: Vec<usize> = (0..self.sections.len())
            .map(|idx| self.get_section(idx).map(|s| s.raw_html.len()).unwrap_or(0))
            .collect();
        crate::locations::Locations::ade_pages_from_section_bytes(&lens)
    }

    /// Total number of ADE 1024-byte synthetic pages in this book.
    pub fn ade_page_count(&self) -> usize {
        self.ade_page_map().len()
    }

    /// Render a spine section sanitized against hostile scripts/trackers and styled with
    /// Readium CSS theme & typography settings (preserving MathML and inline SVG).
    pub fn render_sanitized_section(
        &self,
        spine_index: usize,
        sanitize: &crate::sanitizer::SanitizeOptions,
        typography: &crate::sanitizer::TypographySettings,
    ) -> Result<String, EbookError> {
        let sec = self.get_section(spine_index)?;
        Ok(crate::sanitizer::render_section_for_reader(
            &sec.processed_html,
            sanitize,
            typography,
        ))
    }

    /// Retrieve cover image bytes and mime type (E7 Fix: fall back to cover_id in manifest).
    pub fn cover_image(&self) -> Option<(Vec<u8>, &'static str)> {
        let target_href = self.opf.metadata.cover_href.clone().or_else(|| {
            self.opf
                .metadata
                .cover_id
                .as_ref()
                .and_then(|id| self.opf.manifest.get(id).map(|item| item.full_path.clone()))
        });

        if let Some(ref href) = target_href {
            let mime = EpubArchive::get_mime_type(href);
            if mime.starts_with("image/") {
                if let Ok(bytes) = self.archive.read_bytes(href) {
                    return Some((bytes, mime));
                }
            } else if mime == "application/xhtml+xml"
                && let Ok(html) = self.archive.read_string(href)
            {
                let base_dir = if let Some(idx) = href.rfind('/') {
                    &href[..idx]
                } else {
                    ""
                };
                if let Some(img_src) = extract_first_img_src(&html) {
                    let img_path = crate::archive::resolve_relative_path(base_dir, &img_src);
                    if let Ok(bytes) = self.archive.read_bytes(&img_path) {
                        let img_mime = EpubArchive::get_mime_type(&img_path);
                        return Some((bytes, img_mime));
                    }
                }
            }
        }
        None
    }

    /// Retrieve raw resource bytes and MIME type for on-demand HTTP streaming or WASM Blob URL creation.
    /// Automatically applies Readium LCP decryption and IDPF/Adobe font de-obfuscation when needed.
    pub fn get_resource_bytes(&self, path: &str) -> Result<(Vec<u8>, &'static str), EbookError> {
        let clean_path = path.strip_prefix("resource/").unwrap_or(path);
        let bytes = self.read_archive_bytes_decrypted(clean_path)?;
        let mime = EpubArchive::get_mime_type(clean_path);
        Ok((bytes, mime))
    }

    /// Read archive bytes and apply LCP decryption and/or font de-obfuscation if configured.
    pub(crate) fn read_archive_bytes_decrypted(&self, path: &str) -> Result<Vec<u8>, EbookError> {
        let mut bytes = self.archive.read_bytes(path)?;
        if let (Some(lic), Some(pp)) = (&self.lcp_license, &self.lcp_passphrase)
            && self.lcp_encryption.is_encrypted(path)
        {
            bytes = crate::lcp::LcpDecryptor::decrypt_resource(
                &bytes,
                pp,
                lic,
                self.lcp_encryption.is_compressed(path),
            )
            .map_err(EbookError::DrmProtected)?;
        }
        if self.font_deobfuscator.is_encrypted(path)
            && let Some(ref id) = self.opf.metadata.identifier
        {
            self.font_deobfuscator.deobfuscate(path, &mut bytes, id);
        }
        Ok(bytes)
    }

    /// Automatically detects the primary language of the book using `whatlang`.
    /// Falls back to OPF metadata `dc:language` if present, or performs statistical language detection on section text.
    pub fn detect_language(&self) -> Option<String> {
        let meta_lang = self.opf.metadata.language();
        if !meta_lang.trim().is_empty() {
            return Some(meta_lang.to_string());
        }
        for sec in self.get_all_sections_hydrated() {
            if let Some(lang) = sec.detect_language() {
                return Some(lang);
            }
        }
        None
    }

    /// Build a hydrated, JSON-serialized [`BookCacheState`] snapshot.
    fn to_cache_json(&self) -> Result<Vec<u8>, EbookError> {
        // Serialize a *hydrated* snapshot. In lazy mode `archive.files()` holds only the eagerly
        // loaded XML metadata and `sections` are never hydrated, so exporting as-is produced a
        // cache describing a book with no body content and no assets: the restored book had
        // `raw == ""` / `processed == ""` for every section, zero search hits, zero locations and
        // every non-XML asset missing.
        let mut sections = self.get_all_sections_hydrated();
        for sec in &mut sections {
            if sec.processed_html == sec.raw_html {
                sec.processed_html.clear();
            }
        }
        let mut archive_files = self.archive.files().clone();
        // Lazily-decompressed entries live outside `files`; decompress them so the cache is
        // self-contained. A book in lazy mode cannot be exported cheaply, but it can at least be
        // exported *correctly*.
        self.archive.hydrate_into(&mut archive_files)?;
        let cache = BookCacheState {
            opf: self.opf.clone(),
            toc: self.toc.clone(),
            landmarks: self.landmarks.clone(),
            page_list: self.page_list.clone(),
            sections,
            locations: self.locations.clone(),
            layout: self.layout.clone(),
            archive_files,
            annotations: self.annotations.clone(),
            media_overlays: self.media_overlays.clone(),
        };
        serde_json::to_vec(&cache).map_err(|e| {
            EbookError::Custom(format!("Failed to serialize Book state to JSON: {}", e))
        })
    }

    /// Restore a [`Book`] from a bounded streaming JSON reader over [`BookCacheState`].
    fn from_cache_reader<R: std::io::Read>(reader: R) -> Result<Self, EbookError> {
        // Decompress incrementally against an explicit ceiling so a tiny compressed payload of
        // zeros cannot expand to tens of GB, matching the hand-rolled limits used for ZIP entries.
        const MAX_CACHE_DECODED_SIZE: usize = 512 * 1024 * 1024;
        use std::io::Read as _;
        let mut json_bytes = Vec::new();
        let mut limited = reader.take(MAX_CACHE_DECODED_SIZE as u64 + 1);
        limited
            .read_to_end(&mut json_bytes)
            .map_err(|e| EbookError::Io(format!("Cache decompression failed: {}", e)))?;
        if json_bytes.len() > MAX_CACHE_DECODED_SIZE {
            return Err(EbookError::InvalidFormat(format!(
                "State cache exceeds the {} byte decoded-size safety limit",
                MAX_CACHE_DECODED_SIZE
            )));
        }
        let mut cache: BookCacheState = serde_json::from_slice(&json_bytes).map_err(|e| {
            EbookError::CorruptedData(format!("Failed to deserialize Book state from JSON: {}", e))
        })?;

        for sec in &mut cache.sections {
            if sec.processed_html.is_empty() {
                sec.processed_html = sec.raw_html.clone();
            }
        }

        let mut archive = EpubArchive::empty();
        for (path, bytes) in &cache.archive_files {
            archive.insert(path, bytes.clone());
        }
        for sec in &cache.sections {
            // Do not write an empty section body over live data: a section with no source HTML
            // would otherwise insert an empty entry at a path the archive already has.
            if sec.raw_html.is_empty() {
                continue;
            }
            if !archive.files().contains_key(&sec.full_path) {
                archive.insert(&sec.full_path, sec.raw_html.as_bytes().to_vec());
            }
        }

        // B6 Fix: Enforce Readium LCP DRM protection check on restored cache.
        if archive.contains("META-INF/license.lcpl") || archive.contains("META-INF/rights.xml") {
            let parsed = archive
                .read_string("META-INF/license.lcpl")
                .ok()
                .and_then(|s| crate::lcp::LcpLicense::parse(&s).ok());
            let protected = parsed.as_ref().is_some_and(|l| l.encryption.is_some());
            if parsed.is_none() || protected {
                return Err(EbookError::DrmProtected(
                    "Readium LCP protected eBook requires passphrase validation".to_string(),
                ));
            }
        }

        let enc_xml = archive
            .read_string("META-INF/encryption.xml")
            .unwrap_or_default();
        let font_deobfuscator = FontDeobfuscator::parse_encryption_xml(&enc_xml);
        let lcp_encryption = crate::lcp::LcpEncryptionMap::parse_encryption_xml(&enc_xml);

        Ok(Self {
            archive,
            opf: cache.opf,
            toc: cache.toc,
            landmarks: cache.landmarks,
            page_list: cache.page_list,
            sections: cache.sections,
            locations: cache.locations,
            annotations: cache.annotations,
            layout: cache.layout,
            font_deobfuscator,
            lcp_passphrase: None,
            lcp_license: None,
            lcp_encryption,
            before_display_hooks: Vec::new(),
            media_overlays: cache.media_overlays,
            render_cache: parking_lot::Mutex::new(RenderCache::default()),
            hydrated_cache: parking_lot::Mutex::new(HydratedSectionCache::default()),
        })
    }

    /// Compress and serialize the parsed `Book` state into a pure-Rust gzip (`flate2`/`zlib-rs`)
    /// byte buffer (`Vec<u8>`) for fast caching and restoration.
    pub fn export_cache(&self) -> Result<Vec<u8>, EbookError> {
        use std::io::Write as _;
        let json_bytes = self.to_cache_json()?;
        let mut encoder = flate2::write::GzEncoder::new(Vec::new(), flate2::Compression::fast());
        encoder
            .write_all(&json_bytes)
            .map_err(|e| EbookError::Io(format!("Cache compression failed: {}", e)))?;
        encoder
            .finish()
            .map_err(|e| EbookError::Io(format!("Cache compression failed: {}", e)))
    }

    /// Deserialize and restore a `Book` state from a gzip-compressed cache buffer produced by
    /// [`Self::export_cache`].
    pub fn from_cache(cache_bytes: &[u8]) -> Result<Self, EbookError> {
        let decoder = flate2::read::GzDecoder::new(cache_bytes);
        Self::from_cache_reader(decoder)
    }

    /// Compresses and serializes the parsed `Book` state into a `zstd`-compressed byte buffer (`Vec<u8>`).
    /// This enables sub-millisecond instant caching and restoration of parsed books.
    #[cfg(feature = "zstd")]
    #[deprecated(
        since = "0.19.4",
        note = "Use `Book::export_cache` (pure-Rust flate2/zlib-rs) instead; `zstd` is no longer a default feature."
    )]
    pub fn export_zstd_cache(&self) -> Result<Vec<u8>, EbookError> {
        let json_bytes = self.to_cache_json()?;
        zstd::encode_all(&json_bytes[..], 3)
            .map_err(|e| EbookError::Io(format!("Zstd compression failed: {}", e)))
    }

    /// Deserializes and restores a `Book` state from a `zstd`-compressed byte buffer (`&[u8]`).
    #[cfg(feature = "zstd")]
    #[deprecated(
        since = "0.19.4",
        note = "Use `Book::from_cache` (pure-Rust flate2/zlib-rs) instead; `zstd` is no longer a default feature."
    )]
    pub fn from_zstd_cache(zstd_bytes: &[u8]) -> Result<Self, EbookError> {
        let decoder = zstd::Decoder::new(zstd_bytes)
            .map_err(|e| EbookError::Io(format!("Zstd decompression failed: {}", e)))?;
        Self::from_cache_reader(decoder)
    }

    /// Retrieve tokenized TTS words with character range offsets for SpeechSynthesis word synchronization.
    pub fn get_tts_tokens(
        &self,
        index: usize,
    ) -> Result<Vec<crate::section::TtsWordToken>, EbookError> {
        let section = self.get_section(index)?;
        Ok(section.tokenize_tts_words())
    }

    /// Retrieve section HTML annotated with `<span id="tts-w-{index}">` tags for live SpeechSynthesis word-by-word visual highlighting.
    pub fn get_tts_section_html(&self, index: usize) -> Result<String, EbookError> {
        let section = self.get_section(index)?;
        Ok(section.to_tts_annotated_html())
    }

    /// Lazy-load a section by spine index directly from the archive without caching in `self.sections`.
    /// This is ideal for large books (1000+ pages) where eager-loading all sections wastes RAM.
    /// The returned `Section` is fully processed (inlined assets, RTL injection, hooks applied).
    pub fn load_section_lazy(&self, index: usize) -> Result<Section, EbookError> {
        let spine_item =
            self.opf.spine.get(index).ok_or_else(|| {
                EbookError::NotFound(format!("Spine index out of bounds: {}", index))
            })?;
        let man_item = self.opf.manifest.get(&spine_item.idref).ok_or_else(|| {
            EbookError::NotFound(format!(
                "Manifest item not found for idref: {}",
                spine_item.idref
            ))
        })?;
        let mut section = if self.lcp_encryption.is_encrypted(&man_item.full_path) {
            let bytes = self.read_archive_bytes_decrypted(&man_item.full_path)?;
            let raw_html = crate::dom::decode_bytes_with_encoding(&bytes, None);
            let plain_text = crate::section::extract_plain_text(&raw_html);
            let plain_text_lower = plain_text.to_lowercase();
            let char_count = plain_text.chars().count();
            let (viewport_width, viewport_height) = crate::section::parse_viewport_meta(&raw_html);
            Section {
                index,
                idref: spine_item.idref.clone(),
                href: man_item.href.clone(),
                full_path: man_item.full_path.clone(),
                processed_html: raw_html.clone(),
                raw_html,
                plain_text,
                plain_text_lower,
                char_count,
                viewport_width,
                viewport_height,
            }
        } else {
            Section::new(
                index,
                spine_item.idref.clone(),
                man_item.href.clone(),
                man_item.full_path.clone(),
                &self.archive,
            )?
        };
        // Inline assets
        section.processed_html = crate::section::process_section_resources_with_strategy(
            &section.raw_html,
            &section.full_path,
            &self.archive,
            &self.layout.asset_delivery,
        );
        // RTL injection
        if self.opf.metadata.direction == crate::metadata::PageProgressionDirection::Rtl {
            inject_rtl_dir(&mut section.processed_html);
        }
        // Script sanitization
        if !self.layout.allow_scripted_content {
            section.strip_script_content();
        }
        // Apply before_display hooks
        for hook in &self.before_display_hooks {
            hook(&mut section.processed_html, &section.full_path);
        }
        Ok(section)
    }

    /// Retrieve a raw section reference without executing rendering resource inlining hooks.
    pub fn get_section_raw(&self, index: usize) -> Option<&Section> {
        self.sections
            .iter()
            .find(|s| s.index == index)
            .or_else(|| self.sections.get(index))
    }

    /// Hydrate a section from `archive` (decrypting via LCP if configured).
    fn hydrate_section_with_lcp(
        archive: &EpubArchive,
        lcp_encryption: &crate::lcp::LcpEncryptionMap,
        lcp_license: &Option<crate::lcp::LcpLicense>,
        lcp_passphrase: &Option<String>,
        section: &mut Section,
    ) {
        if !section.raw_html.is_empty() || section.full_path.is_empty() {
            return;
        }
        let raw_opt = if let (Some(lic), Some(pp)) = (lcp_license, lcp_passphrase)
            && lcp_encryption.is_encrypted(&section.full_path)
        {
            archive.read_bytes(&section.full_path).ok().and_then(|raw| {
                crate::lcp::LcpDecryptor::decrypt_resource(
                    &raw,
                    pp,
                    lic,
                    lcp_encryption.is_compressed(&section.full_path),
                )
                .ok()
                .map(|bytes| crate::dom::decode_bytes_with_encoding(&bytes, None))
            })
        } else {
            archive.read_string(&section.full_path).ok()
        };
        if let Some(raw) = raw_opt {
            if let (Some(w), Some(h)) = crate::section::parse_viewport_meta(&raw) {
                section.viewport_width = Some(w);
                section.viewport_height = Some(h);
            }
            section.raw_html = raw.clone();
            section.processed_html = raw;
            section.plain_text = crate::section::extract_plain_text(&section.raw_html);
            section.plain_text_lower = section.plain_text.to_lowercase();
            section.char_count = section.plain_text.chars().count();
        }
    }

    /// Hydrate all sections in-place if they were lazily loaded.
    pub fn hydrate_all_sections(&mut self) {
        for section in &mut self.sections {
            Self::hydrate_section_with_lcp(
                &self.archive,
                &self.lcp_encryption,
                &self.lcp_license,
                &self.lcp_passphrase,
                section,
            );
        }
    }

    /// Hydrate a single section using the bounded `hydrated_cache` so repeated lazy reads
    /// do not re-decompress from the archive and exhaust `lazy_budget`.
    fn hydrate_section_data_cached(&self, section: &mut Section) {
        if !section.raw_html.is_empty() || section.full_path.is_empty() {
            return;
        }
        if let Some(cached) = self.hydrated_cache.lock().get(section.index).cloned() {
            section.raw_html = cached.raw_html;
            section.processed_html = cached.processed_html;
            section.plain_text = cached.plain_text;
            section.plain_text_lower = cached.plain_text_lower;
            section.char_count = cached.char_count;
            section.viewport_width = cached.viewport_width;
            section.viewport_height = cached.viewport_height;
            return;
        }
        Self::hydrate_section_with_lcp(
            &self.archive,
            &self.lcp_encryption,
            &self.lcp_license,
            &self.lcp_passphrase,
            section,
        );
        if !section.raw_html.is_empty() {
            self.hydrated_cache
                .lock()
                .insert(section.index, section.clone());
        }
    }

    /// Retrieve all sections with content hydrated on demand (safe for lazy streaming mode).
    pub fn get_all_sections_hydrated(&self) -> Vec<Section> {
        self.sections
            .iter()
            .map(|s| {
                let mut sec = s.clone();
                self.hydrate_section_data_cached(&mut sec);
                sec
            })
            .collect()
    }

    /// Retrieve a section by spine index (applying pre-display hooks and automatic RTL dir="rtl" injection).
    pub fn get_section(&self, index: usize) -> Result<Section, EbookError> {
        let mut section = self
            .sections
            .iter()
            .find(|s| s.index == index)
            .cloned()
            .or_else(|| {
                let sec = self.sections.get(index)?.clone();
                Some(sec)
            })
            .ok_or_else(|| {
                EbookError::NotFound(format!("Section index out of bounds: {}", index))
            })?;
        let effective_index = section.index;

        // On-demand lazy hydration (cached) if raw_html has not yet been loaded
        self.hydrate_section_data_cached(&mut section);

        let is_rtl = self.opf.metadata.direction == PageProgressionDirection::Rtl;
        let cache_key = RenderCacheKey {
            index: effective_index,
            allow_scripted_content: self.layout.allow_scripted_content,
            asset_delivery: self.layout.asset_delivery,
            is_rtl,
            hook_count: self.before_display_hooks.len(),
            source_len: section.raw_html.len(),
        };

        if let Some(cached) = self.render_cache.lock().get(&cache_key) {
            section.processed_html = cached.clone();
            return Ok(section);
        }

        if section.processed_html == section.raw_html && !section.raw_html.is_empty() {
            section.processed_html = crate::section::process_section_resources_with_strategy(
                &section.raw_html,
                &section.full_path,
                &self.archive,
                &self.layout.asset_delivery,
            );
        }

        // F6 Fix: Automatic RTL dir="rtl" injection at render time
        if is_rtl {
            inject_rtl_dir(&mut section.processed_html);
        }

        // Sanitize script content if scripted content is disabled for security
        if !self.layout.allow_scripted_content {
            section.strip_script_content();
        }

        // Apply registered before_display hooks
        for hook in &self.before_display_hooks {
            hook(&mut section.processed_html, &section.full_path);
        }

        // Bounded FIFO render cache.
        {
            let mut cache = self.render_cache.lock();
            cache.insert(cache_key, section.processed_html.clone());
        }

        Ok(section)
    }

    /// Retrieve section by relative href string (E6 Fix: strict path matching).
    pub fn get_section_by_href(&self, href: &str) -> Result<Section, EbookError> {
        let clean = href.trim();
        let target = clean.split('#').next().unwrap_or(clean);

        for section in &self.sections {
            if section.href == target
                || section.full_path == target
                || section.href.ends_with(&format!("/{}", target))
                || section.full_path.ends_with(&format!("/{}", target))
            {
                return self.get_section(section.index);
            }
        }
        Err(EbookError::NotFound(format!(
            "Section not found for href: {}",
            href
        )))
    }

    /// Retrieve section for a given CFI string.
    ///
    /// Only the spine index is consumed; the in-section character offset carried by the CFI is
    /// discarded. Use [`Self::get_section_and_offset_by_cfi`] (or [`Self::resolve_cfi`]) when
    /// restoring an exact reading position.
    pub fn get_section_by_cfi(&self, cfi_str: &str) -> Result<Section, EbookError> {
        let cfi = Cfi::parse(cfi_str).map_err(EbookError::InvalidFormat)?;
        let spine_idx = cfi.spine_index();
        self.get_section(spine_idx)
    }

    /// Retrieve a section together with the in-section character offset carried by a CFI.
    ///
    /// Returns `(section, char_offset)` where `char_offset` is measured against the section's
    /// `plain_text` (the same coordinate space produced by [`Cfi::char_offset`] and consumed by
    /// [`Self::to_readium_locator`]). Enables exact-position restore/scroll without re-parsing
    /// the CFI app-side.
    pub fn get_section_and_offset_by_cfi(
        &self,
        cfi_str: &str,
    ) -> Result<(Section, usize), EbookError> {
        let cfi = Cfi::parse(cfi_str).map_err(EbookError::InvalidFormat)?;
        let spine_idx = cfi.spine_index();
        let offset = cfi.char_offset();
        let section = self.get_section(spine_idx)?;
        Ok((section, offset))
    }

    /// Resolve a CFI into its section, in-section character offset, and DOM target (CSS selector).
    ///
    /// Convenience wrapper combining [`Self::get_section_and_offset_by_cfi`] with
    /// [`Cfi::resolve_dom_path`] so a renderer can anchor highlights/scroll without re-running
    /// CFI parsing or selector construction itself.
    pub fn resolve_cfi(
        &self,
        cfi_str: &str,
        html: &str,
    ) -> Result<(Section, usize, crate::cfi::CfiDomTarget), EbookError> {
        let cfi = Cfi::parse(cfi_str).map_err(EbookError::InvalidFormat)?;
        let (section, offset) = self.get_section_and_offset_by_cfi(cfi_str)?;
        let dom = cfi.resolve_dom_path(html).ok_or_else(|| {
            EbookError::NotFound("CFI could not be resolved to a DOM target".to_string())
        })?;
        Ok((section, offset, dom))
    }

    /// Collect and return the merged, processed book stylesheet (all `<link rel="stylesheet">`
    /// CSS from every section, with `url(...)` resources inlined), as a single CSS string.
    ///
    /// Enables renderers without data-URI / `<link>` support to obtain the book's CSS directly
    /// instead of relying on `processed_html`.
    pub fn get_merged_stylesheet(&self) -> String {
        let sections = self.get_all_sections_hydrated();
        let mut merged = String::new();
        let mut seen_paths = ahash::AHashSet::new();
        for section in &sections {
            let section_dir = if let Some(idx) = section.full_path.rfind('/') {
                &section.full_path[..idx]
            } else {
                ""
            };
            for (_, _, href_val) in crate::section::regex_find_link_css(&section.raw_html) {
                let res_path = crate::archive::resolve_relative_path(section_dir, &href_val);
                if !seen_paths.insert(res_path.clone()) {
                    continue;
                }
                if let Ok(css_text) = self.archive.read_string(&res_path) {
                    let processed =
                        crate::section::process_css_resources(&css_text, &res_path, &self.archive);
                    if !merged.is_empty() {
                        merged.push('\n');
                    }
                    merged.push_str(&processed);
                }
            }
        }
        merged
    }

    /// Perform full-text search across all spine sections (hydrating lazy sections if needed).
    ///
    /// Applies [`crate::search::DEFAULT_MAX_RESULTS`]. Use [`Self::search_limited`] to choose a
    /// different cap.
    pub fn search(&self, query: &str) -> Vec<SearchResult> {
        self.search_limited(query, None)
    }

    /// Full-text search with an explicit cap on returned matches.
    ///
    /// The cap is enforced during the scan, so a highly common query cannot force allocation of
    /// the full (potentially millions strong) match set.
    pub fn search_limited(&self, query: &str, max_results: Option<usize>) -> Vec<SearchResult> {
        self.search_with_options(query, false, max_results)
    }

    /// Full-text search with configurable case sensitivity and result limit.
    pub fn search_with_options(
        &self,
        query: &str,
        case_sensitive: bool,
        max_results: Option<usize>,
    ) -> Vec<SearchResult> {
        let sections = self.get_all_sections_hydrated();
        SearchEngine::search_limited(&sections, query, case_sensitive, max_results)
    }

    /// Look up the EPUB 3 Media Overlay (SMIL) package associated with `spine_index`, if any.
    pub fn media_overlay_for_section(
        &self,
        spine_index: usize,
    ) -> Option<&crate::media_overlay::MediaOverlayPackage> {
        let spine_item = self.opf.spine.get(spine_index)?;
        let man_item = self.opf.manifest.get(&spine_item.idref)?;
        let mo_id = man_item.media_overlay.as_deref()?;
        let mo_item = self.opf.manifest.get(mo_id)?;
        self.media_overlays.get(&mo_item.full_path)
    }

    /// Extract footnotes for `spine_index`, resolving both same-section notes and cross-file endnotes.
    pub fn footnotes_for_section(&self, spine_index: usize) -> Vec<crate::footnote::Footnote> {
        let Ok(section) = self.get_section(spine_index) else {
            return Vec::new();
        };
        let mut notes = crate::footnote::parse_footnotes_from_html(&section.raw_html);
        let section_dir = section
            .full_path
            .rfind('/')
            .map_or("", |idx| &section.full_path[..idx]);

        // Also resolve cross-file noteref links (e.g. href="endnotes.xhtml#fn1")
        let html = &section.raw_html;
        let mut search_idx = 0;
        while let Some(pos) = find_ignore_case(&html[search_idx..], "<a") {
            let abs = search_idx + pos;
            if let Some(after) = html.as_bytes().get(abs + 2)
                && !after.is_ascii_whitespace()
            {
                search_idx = abs + 2;
                continue;
            }
            let Some(close_rel) = html[abs..].find('>') else {
                break;
            };
            let tag = &html[abs..=abs + close_rel];
            let tag_low = tag.to_ascii_lowercase();
            let is_noteref = tag_low.contains("noteref")
                || tag_low.contains("footnote")
                || tag_low.contains("endnote");
            if is_noteref
                && let Some(href) = extract_attr_value_simple(tag, "href")
                && let Some((file_part, target_id)) = href.split_once('#')
                && !file_part.is_empty()
                && !target_id.is_empty()
            {
                let target_path = crate::archive::resolve_relative_path(section_dir, file_part);
                if let Ok(target_doc) = self.archive.read_string(&target_path)
                    && let Some((target_html, target_text)) =
                        crate::footnote::extract_footnote_target(&target_doc, target_id)
                    && !notes
                        .iter()
                        .any(|n| n.target_id == target_id && n.href == href)
                {
                    let label = extract_attr_value_simple(tag, "id")
                        .unwrap_or_else(|| target_id.to_string());
                    notes.push(crate::footnote::Footnote {
                        id: label.clone(),
                        href: href.clone(),
                        target_id: target_id.to_string(),
                        label: target_id.to_string(),
                        html_content: target_html,
                        plain_text: target_text,
                    });
                }
            }
            search_idx = abs + close_rel + 1;
        }
        notes
    }

    /// Build a Readium-style location map from this book's spine sections, without mutating the
    /// book.
    ///
    /// This is the non-mutating counterpart to [`Self::generate_locations`]: it hydrates lazy
    /// sections on a clone, so the returned map reflects fully-rendered plain text while `self`
    /// (including its `locations` field and render cache) is left untouched.
    ///
    /// `chunk_size` is the number of characters per location; the default of 1000 matches
    /// [`Locations::default`].
    ///
    /// # Examples
    /// ```
    /// # use ebook_rs::Book;
    /// # fn demo(book: &Book) -> usize {
    /// let locations = book.locations_from_sections(1000);
    /// locations.total_locations
    /// # }
    /// ```
    pub fn locations_from_sections(&self, chunk_size: usize) -> Locations {
        let sections = self.get_all_sections_hydrated();
        let mut locations = Locations::new(if chunk_size == 0 { 1000 } else { chunk_size });
        for section in &sections {
            locations.add_spine_section(section.index, &section.plain_text);
        }
        locations.finalize();
        locations
    }

    /// Re-generate locations with custom character chunk size (hydrating lazy sections if needed).
    pub fn generate_locations(&mut self, chunk_size: usize) {
        self.locations = self.locations_from_sections(chunk_size);
    }

    /// Generate a Readium-compliant unified Locator object for a spine index and character offset (Readium Locator Model).
    pub fn to_readium_locator(
        &self,
        spine_index: usize,
        char_offset: usize,
    ) -> Result<crate::locations::ReadiumLocator, EbookError> {
        let section = self.get_section(spine_index)?;
        let cfi = Cfi::from_spine_index(spine_index, None, char_offset).to_string();

        let section_char_count = section.char_count.max(1);
        let progression = (char_offset as f64 / section_char_count as f64).clamp(0.0, 1.0);

        let loc_entry = self
            .locations
            .location_from_char_offset(spine_index, char_offset);
        let loc_idx = loc_entry.map(|e| e.location).unwrap_or(1);
        let total_progression = if self.locations.total_characters > 0 {
            self.locations
                .progression_from_char_offset(spine_index, char_offset)
        } else {
            let needs_hydration =
                !self.sections.is_empty() && self.sections.iter().all(|s| s.char_count == 0);
            let sections_owned;
            let sections_slice: &[Section] = if needs_hydration {
                sections_owned = self.get_all_sections_hydrated();
                &sections_owned
            } else {
                &self.sections
            };
            let total_chars: usize = sections_slice.iter().map(|s| s.char_count).sum();
            if total_chars == 0 {
                0.0
            } else {
                let chars_before: usize = sections_slice
                    .iter()
                    .filter(|s| s.index < spine_index)
                    .map(|s| s.char_count)
                    .sum();
                let clamped_off = char_offset.min(section.char_count);
                ((chars_before + clamped_off) as f64 / total_chars as f64).clamp(0.0, 1.0)
            }
        };

        let fragment = find_nearest_element_id_anchor(&section.raw_html, char_offset);
        let fragments = fragment.iter().cloned().collect();

        Ok(crate::locations::ReadiumLocator {
            href: section.href.clone(),
            type_: "application/xhtml+xml".to_string(),
            title: Some(format!("Section {}", spine_index + 1)),
            locations: crate::locations::LocatorLocations {
                cfi: Some(cfi),
                fragment,
                fragments,
                position: Some(loc_idx),
                progression,
                total_progression,
            },
            text: Some(serde_json::json!({
                "highlight": section.plain_text.chars().skip(char_offset).take(100).collect::<String>()
            })),
        })
    }

    /// Resolve a whole-book progression (`0.0..=1.0`) back to `(spine_index, char_offset)`.
    pub fn position_from_progression(
        &self,
        total_progression: f64,
    ) -> Result<(usize, usize), EbookError> {
        if self.sections.is_empty() {
            return Err(EbookError::NotFound("Book has no sections".to_string()));
        }
        if self.locations.total_characters > 0 {
            Ok(self
                .locations
                .position_from_progression(total_progression)
                .unwrap_or((0, 0)))
        } else {
            let temp_locations = self.locations_from_sections(1000);
            Ok(temp_locations
                .position_from_progression(total_progression)
                .unwrap_or((0, 0)))
        }
    }

    /// Resolve a whole-book progression (`0.0..=1.0`) to a [`crate::locations::ReadiumLocator`].
    pub fn locator_from_progression(
        &self,
        total_progression: f64,
    ) -> Result<crate::locations::ReadiumLocator, EbookError> {
        let (spine_index, char_offset) = self.position_from_progression(total_progression)?;
        self.to_readium_locator(spine_index, char_offset)
    }

    /// Estimate total reading time in minutes across the entire book at the given WPM (default 200).
    pub fn book_reading_time_minutes(&self, wpm: Option<u32>) -> f32 {
        let speed = wpm.unwrap_or(200).max(1) as f32;
        let total_words: usize = self
            .get_all_sections_hydrated()
            .iter()
            .map(|s| count_words(&s.plain_text))
            .sum();
        round_tenths(total_words as f32 / speed)
    }

    /// Compute a unified e-reader progress snapshot for a spine index and character offset.
    pub fn book_progress(
        &self,
        spine_index: usize,
        char_offset: usize,
        wpm: Option<u32>,
    ) -> Result<crate::locations::BookProgress, EbookError> {
        let section = self.get_section(spine_index)?;
        let words_per_minute = wpm.unwrap_or(200).max(1);

        let temp_locations;
        let effective_locations = if self.locations.total_characters > 0 {
            &self.locations
        } else {
            temp_locations = self.locations_from_sections(1000);
            &temp_locations
        };

        let clamped_offset = char_offset.min(section.char_count);
        let chapter_progression = if section.char_count == 0 {
            0.0
        } else {
            (clamped_offset as f64 / section.char_count as f64).clamp(0.0, 1.0)
        };
        let book_progression =
            effective_locations.progression_from_char_offset(spine_index, clamped_offset);
        let location = effective_locations
            .location_from_char_offset(spine_index, clamped_offset)
            .map(|e| e.location)
            .unwrap_or(1);
        let total_locations = effective_locations.total_locations.max(1);
        let cfi = Cfi::from_spine_index(spine_index, None, clamped_offset).to_string();

        let nearest_fragment = find_nearest_element_id_anchor(&section.raw_html, clamped_offset);
        let mut fallback_label: Option<String> = None;
        let mut matched_label: Option<String> = None;
        for item in &self.page_list {
            let (item_path, item_frag) = match item.href.split_once('#') {
                Some((p, f)) => (p, Some(f)),
                None => (item.href.as_str(), None),
            };
            if item_path == section.href {
                let label = if item.label.trim().is_empty() {
                    item.page.clone()
                } else {
                    item.label.clone()
                };
                if fallback_label.is_none() {
                    fallback_label = Some(label.clone());
                }
                if let (Some(nf), Some(itf)) = (nearest_fragment.as_deref(), item_frag)
                    && nf == itf
                {
                    matched_label = Some(label);
                    break;
                }
            }
        }
        let page_label = matched_label.or(fallback_label);

        let remaining_byte_offset = section
            .plain_text
            .char_indices()
            .nth(clamped_offset)
            .map(|(b, _)| b)
            .unwrap_or(section.plain_text.len());
        let remaining_slice = &section.plain_text[remaining_byte_offset..];
        let chapter_remaining_words = count_words(remaining_slice);

        let subsequent_words: usize = self
            .get_all_sections_hydrated()
            .iter()
            .filter(|s| s.index > spine_index)
            .map(|s| count_words(&s.plain_text))
            .sum();

        let chapter_time_left_minutes =
            round_tenths(chapter_remaining_words as f32 / words_per_minute as f32);
        let book_time_left_minutes = round_tenths(
            (chapter_remaining_words + subsequent_words) as f32 / words_per_minute as f32,
        );

        Ok(crate::locations::BookProgress {
            spine_index,
            char_offset: clamped_offset,
            chapter_progression,
            book_progression,
            location,
            total_locations,
            page_label,
            cfi,
            chapter_time_left_minutes,
            book_time_left_minutes,
            words_per_minute,
        })
    }

    /// Perform full-text regular expression search across all book sections (hydrating lazy sections if needed).
    pub fn search_regex(
        &self,
        pattern: &str,
    ) -> Result<Vec<crate::search::SearchResult>, EbookError> {
        let sections = self.get_all_sections_hydrated();
        crate::search::SearchEngine::search_regex(&sections, pattern)
    }

    /// Regex search with an explicit cap on returned matches.
    ///
    /// # Errors
    /// Returns an error if `pattern` is not a valid regular expression.
    pub fn search_regex_limited(
        &self,
        pattern: &str,
        max_results: Option<usize>,
    ) -> Result<Vec<crate::search::SearchResult>, EbookError> {
        let sections = self.get_all_sections_hydrated();
        crate::search::SearchEngine::search_regex_limited(&sections, pattern, max_results)
    }

    /// Format search results into a Readium-compliant Search Collection JSON
    /// (`application/vnd.readium.search+json`) with grouped spine `href`s and plain-text
    /// `text.before` / `text.highlight` / `text.after` context.
    pub fn to_readium_search_json(
        &self,
        results: &[crate::search::SearchResult],
        query: &str,
    ) -> Result<String, EbookError> {
        let query_char_len = query.chars().count();
        let mut grouped: std::collections::BTreeMap<usize, Vec<serde_json::Value>> =
            std::collections::BTreeMap::new();

        for r in results {
            let locator = self.to_readium_locator(r.spine_index, r.char_offset)?;
            let section = self.get_section(r.spine_index)?;

            let (before, highlight, after) =
                extract_plain_text_context(&section.plain_text, r.char_offset, query_char_len, 50);

            let loc_json = serde_json::json!({
                "href": locator.href,
                "type": locator.type_,
                "title": locator.title,
                "locations": locator.locations,
                "text": {
                    "before": before,
                    "highlight": highlight,
                    "after": after
                }
            });
            grouped.entry(r.spine_index).or_default().push(loc_json);
        }

        let groups: Vec<serde_json::Value> = grouped
            .into_iter()
            .map(|(spine_idx, locators)| {
                serde_json::json!({
                    "metadata": {
                        "title": format!("Section {}", spine_idx + 1),
                        "numberOfItems": locators.len()
                    },
                    "locators": locators
                })
            })
            .collect();

        let collection = serde_json::json!({
            "@context": "https://readium.org/webpub-manifest/context.jsonld",
            "metadata": {
                "numberOfItems": results.len(),
                "query": query
            },
            "groups": groups
        });

        serde_json::to_string_pretty(&collection).map_err(|e| {
            EbookError::Custom(format!("Failed to serialize Readium Search JSON: {}", e))
        })
    }

    /// Perform structural validation on this Book instance (EpubValidator).
    pub fn validate(&self) -> crate::validator::ValidationReport {
        crate::validator::EpubValidator::validate(self)
    }

    /// Generate stable content & metadata fingerprint for deduplication.
    pub fn fingerprint(&self) -> crate::fingerprint::BookFingerprint {
        crate::fingerprint::FingerprintGenerator::generate(self)
    }

    /// Export BibTeX academic citation for this Book.
    pub fn to_bibtex(&self) -> String {
        crate::citation::CitationExporter::to_bibtex(self.metadata())
    }

    /// Export APA (7th ed.) academic citation for this Book.
    pub fn to_apa(&self) -> String {
        crate::citation::CitationExporter::to_apa(self.metadata())
    }

    /// Export MLA (9th ed.) academic citation for this Book.
    pub fn to_mla(&self) -> String {
        crate::citation::CitationExporter::to_mla(self.metadata())
    }

    /// Export Chicago (17th ed.) academic citation for this Book.
    pub fn to_chicago(&self) -> String {
        crate::citation::CitationExporter::to_chicago(self.metadata())
    }

    /// Extract embedded code blocks and AST nodes using Tree-sitter engine.
    pub fn extract_code_blocks(&self) -> Vec<crate::treesitter::ExtractedCodeBlock> {
        crate::treesitter::TreeSitterEngine::extract_code_blocks(self)
    }

    /// Build an offline X-Ray entity & glossary index with CFI mentions across the book.
    pub fn build_xray(&self, max_entities: usize) -> crate::xray::XRayIndex {
        crate::xray::XRayExtractor::extract(self, max_entities)
    }

    /// Perform deep case-insensitive search across Table of Contents nodes at any depth level.
    pub fn search_toc(&self, query: &str) -> Vec<crate::nav::TocSearchResult> {
        crate::nav::NavPoint::search(&self.toc, query)
    }

    /// Flatten hierarchical Table of Contents into a linear list with depth levels and breadcrumbs.
    pub fn flatten_toc(&self) -> Vec<crate::nav::NavPointFlat> {
        crate::nav::NavPoint::flatten(&self.toc)
    }

    /// Generate side-by-side synthetic 2-page spread HTML for EPUB 3 Fixed-Layout (FXL) and comic books.
    pub fn get_synthetic_spread(
        &self,
        left_spine_index: usize,
        right_spine_index: Option<usize>,
    ) -> Result<crate::layout::SyntheticSpread, EbookError> {
        let left_section = self.get_section(left_spine_index)?;
        let right_section = match right_spine_index {
            Some(idx) => Some(self.get_section(idx)?),
            None => None,
        };

        let width = left_section.viewport_width.unwrap_or(600.0);
        let height = left_section.viewport_height.unwrap_or(800.0);

        use std::fmt::Write;
        let mut html = String::new();
        html.push_str("<div class=\"epub-fxl-spread-container\" style=\"display:flex; flex-direction:row; justify-content:center; align-items:center; width:100%; height:100vh; background-color:#0f1319;\">");

        let _ = write!(
            html,
            "<div class=\"epub-fxl-page page-left\" style=\"width:{width:.1}px; height:{height:.1}px; overflow:hidden; box-shadow: -4px 0 16px rgba(0,0,0,0.5);\">"
        );
        html.push_str(&left_section.processed_html);
        html.push_str("</div>");

        if let Some(right_sec) = right_section {
            let r_width = right_sec.viewport_width.unwrap_or(width);
            let r_height = right_sec.viewport_height.unwrap_or(height);

            let _ = write!(
                html,
                "<div class=\"epub-fxl-page page-right\" style=\"width:{r_width:.1}px; height:{r_height:.1}px; overflow:hidden; box-shadow: 4px 0 16px rgba(0,0,0,0.5);\">"
            );
            html.push_str(&right_sec.processed_html);
            html.push_str("</div>");
        }

        html.push_str("</div>");

        Ok(crate::layout::SyntheticSpread {
            left_index: left_spine_index,
            right_index: right_spine_index,
            combined_html: html,
            width,
            height,
        })
    }

    #[cfg(feature = "mmap")]
    /// Open eBook from a file using memory-mapped I/O (via `memmap2`).
    pub fn from_mmap<P: AsRef<std::path::Path>>(path: P) -> Result<Self, EbookError> {
        let p = path.as_ref();
        if p.is_dir()
            || p.extension()
                .and_then(|e| e.to_str())
                .is_some_and(|e| e.eq_ignore_ascii_case("opf"))
        {
            return crate::formats::parse_oeb_path(p);
        }
        let file = std::fs::File::open(p)
            .map_err(|e| EbookError::Io(format!("Failed to open file for mmap: {}", e)))?;
        // SAFETY: The file handle `file` is opened read-only and memory-mapped
        // solely for immutable byte reading by multi-format eBook parsers.
        // Callers must ensure the underlying file is not truncated concurrently.
        let mmap = unsafe {
            memmap2::Mmap::map(&file)
                .map_err(|e| EbookError::Io(format!("Failed to memory-map file: {}", e)))?
        };
        let filename = p.file_stem().and_then(|s| s.to_str()).unwrap_or("eBook");
        if let Some(ext) = p.extension().and_then(|e| e.to_str()) {
            let ext_l = ext.to_ascii_lowercase();
            match ext_l.as_str() {
                "typ" | "typst" => return crate::formats::parse_typst(&mmap, filename),
                "adoc" | "asciidoc" => return crate::formats::parse_adoc(&mmap, filename),
                "org" => return crate::formats::parse_org(&mmap, filename),
                "rst" => return crate::formats::parse_rst(&mmap, filename),
                "tex" | "latex" => return crate::formats::parse_tex(&mmap, filename),
                _ => {}
            }
        }
        Self::from_bytes_with_title(&mmap, filename)
    }

    /// Export any loaded eBook (EPUB, MOBI, AZW3, FB2, LIT, CBZ, PDF, ODT, TXT, MD) as a clean,
    /// compliant EPUB 3 ZIP archive buffer.
    pub fn export_epub3_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::validator::UniversalEpub3Exporter::export(self).map_err(EbookError::Custom)
    }

    /// Export this loaded eBook as an Amazon KFX (KF10) container byte buffer.
    ///
    /// Symmetric counterpart to [`Self::export_epub3_bytes`]. Produces a clean-room
    /// `CONT`-magic container; it is not a byte-for-byte reproduction of Amazon's KF10
    /// obfuscation, which is undocumented.
    ///
    /// # Examples
    /// ```
    /// # use ebook_rs::{Book, EbookError};
    /// # fn demo(book: &Book) -> Result<Vec<u8>, EbookError> {
    /// let kfx = book.export_kfx_bytes()?;
    /// # Ok(kfx)
    /// # }
    /// ```
    pub fn export_kfx_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::UniversalKfxExporter::export(self).map_err(EbookError::Custom)
    }

    /// Export loaded eBook as a Kobo-instrumented EPUB 3 (`.kepub` / `.kepub.epub`) byte buffer.
    pub fn export_kepub_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_kepub_bytes(self)
    }

    /// Export loaded eBook as clean UTF-8 plain text (`.txt`).
    pub fn export_txt_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_txt_bytes(self)
    }

    /// Export loaded eBook as structured Markdown (`.md`) with YAML frontmatter.
    pub fn export_markdown_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_markdown_bytes(self)
    }

    /// Export loaded eBook as valid FictionBook 2.0 (`.fb2`) XML with base64 `<binary>` images.
    pub fn export_fb2_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_fb2_bytes(self)
    }

    /// Export loaded eBook as a self-contained single-file HTML5 document (`.html`).
    pub fn export_html_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_html_bytes(self)
    }

    /// Export loaded eBook as a Calibre-compatible HTMLZ archive (`.htmlz`).
    pub fn export_htmlz_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_htmlz_bytes(self)
    }

    /// Export loaded eBook as a Calibre-compatible TXTZ archive (`.txtz`).
    pub fn export_txtz_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_txtz_bytes(self)
    }

    /// Export loaded eBook as an unzipped Open eBook (OEB) directory (`content.opf`, chapters, assets).
    pub fn export_oeb_dir<P: AsRef<Path>>(&self, dir_path: P) -> Result<(), EbookError> {
        crate::formats::export_oeb_dir(self, dir_path)
    }

    /// Export loaded eBook as an in-memory Open eBook (OEB) ZIP package.
    pub fn export_oeb_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_oeb_bytes(self)
    }

    /// Export loaded eBook as a generic HTML/CSS/Images `.zip` archive (Calibre ZIP compatible).
    pub fn export_zip_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_zip_bytes(self)
    }

    /// Export loaded eBook as a Psion TCR (`!!8-Bit!!`) compressed `.tcr` file.
    pub fn export_tcr_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_tcr_bytes(self)
    }

    /// Export loaded eBook as a Microsoft Word OOXML (`.docx`) document.
    pub fn export_docx_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_docx_bytes(self)
    }

    /// Export loaded eBook as an OpenDocument Text (`.odt`) document.
    pub fn export_odt_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_odt_bytes(self)
    }

    /// Export loaded eBook as a Rich Text Format (`.rtf`) document.
    pub fn export_rtf_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_rtf_bytes(self)
    }

    /// Export loaded eBook as a Palm Markup Language ZIP (`.pmlz`) archive.
    pub fn export_pmlz_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_pmlz_bytes(self)
    }

    /// Export loaded eBook as a Rocket eBook (`.rb`) binary container.
    pub fn export_rb_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_rb_bytes(self)
    }

    /// Export loaded eBook as Typst (`.typ` / `.typst`) markup.
    pub fn export_typst_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_typst_bytes(self)
    }

    /// Export loaded eBook as AsciiDoc (`.adoc`) markup.
    pub fn export_adoc_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_adoc_bytes(self)
    }

    /// Export loaded eBook as Emacs Org-mode (`.org`) markup.
    pub fn export_org_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_org_bytes(self)
    }

    /// Export loaded eBook as reStructuredText (`.rst`) markup.
    pub fn export_rst_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_rst_bytes(self)
    }

    /// Export loaded eBook as Mobipocket (`.mobi`) binary eBook.
    pub fn export_mobi_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_mobi_bytes(self)
    }

    /// Export loaded eBook as Amazon Kindle KF8 (`.azw3`) binary eBook.
    pub fn export_azw3_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_azw3_bytes(self)
    }

    /// Export loaded eBook as PalmDOC (`.pdb`) binary eBook.
    pub fn export_pdb_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_pdb_bytes(self)
    }

    /// Export loaded eBook as a Microsoft Reader (`.lit`) binary eBook.
    pub fn export_lit_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_lit_bytes(self)
    }

    /// Export loaded eBook as a paginated pure-Rust PDF 1.4 (`.pdf`) document.
    pub fn export_pdf_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_pdf_bytes(self)
    }

    /// Export loaded eBook as LaTeX (`.tex`) markup.
    pub fn export_tex_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_tex_bytes(self)
    }

    /// Export loaded eBook as a Microsoft PowerPoint OOXML (`.pptx`) presentation.
    pub fn export_pptx_bytes(&self) -> Result<Vec<u8>, EbookError> {
        crate::formats::export_pptx_bytes(self)
    }

    /// Return the list of supported output format identifiers accepted by [`Book::export_format_bytes`].
    pub fn supported_output_formats() -> &'static [&'static str] {
        &[
            "epub", "kepub", "kfx", "mobi", "azw3", "pdb", "lit", "pdf", "fb2", "html", "htmlz",
            "txt", "txtz", "md", "oeb", "zip", "tcr", "docx", "odt", "rtf", "pmlz", "rb", "typ",
            "typst", "adoc", "org", "rst", "tex", "pptx",
        ]
    }

    /// Export loaded eBook to any supported output format by extension or format name.
    pub fn export_format_bytes(&self, format: &str) -> Result<Vec<u8>, EbookError> {
        let fmt = format.trim().trim_start_matches('.').to_ascii_lowercase();
        match fmt.as_str() {
            "kepub" | "kepub.epub" => self.export_kepub_bytes(),
            "epub" | "epub3" => self.export_epub3_bytes(),
            "kfx" => self.export_kfx_bytes(),
            "mobi" => self.export_mobi_bytes(),
            "azw3" => self.export_azw3_bytes(),
            "pdb" => self.export_pdb_bytes(),
            "lit" => self.export_lit_bytes(),
            "pdf" => self.export_pdf_bytes(),
            "fb2" => self.export_fb2_bytes(),
            "html" | "htm" | "xhtml" => self.export_html_bytes(),
            "htmlz" => self.export_htmlz_bytes(),
            "txt" => self.export_txt_bytes(),
            "txtz" => self.export_txtz_bytes(),
            "md" | "markdown" => self.export_markdown_bytes(),
            "oeb" => self.export_oeb_bytes(),
            "zip" => self.export_zip_bytes(),
            "tcr" => self.export_tcr_bytes(),
            "docx" => self.export_docx_bytes(),
            "odt" => self.export_odt_bytes(),
            "rtf" => self.export_rtf_bytes(),
            "pmlz" => self.export_pmlz_bytes(),
            "rb" => self.export_rb_bytes(),
            "typ" | "typst" => self.export_typst_bytes(),
            "adoc" | "asciidoc" => self.export_adoc_bytes(),
            "org" => self.export_org_bytes(),
            "rst" => self.export_rst_bytes(),
            "tex" | "latex" => self.export_tex_bytes(),
            "pptx" => self.export_pptx_bytes(),
            _ => Err(EbookError::InvalidFormat(format!(
                "Unsupported output format '{format}'. Supported: {}",
                Self::supported_output_formats().join(", ")
            ))),
        }
    }

    /// Export loaded eBook as a minified, asset-deduplicated, and CSS-purged EPUB 3 archive.
    pub fn export_optimized_epub3_bytes(
        &self,
        options: &crate::optimizer::EpubOptimizerOptions,
    ) -> Result<Vec<u8>, EbookError> {
        let mut cloned = self.clone();
        crate::optimizer::EpubOptimizer::optimize(&mut cloned, options);
        cloned.export_epub3_bytes()
    }

    /// Run a [`crate::pipeline::TransformPipeline`] on a cloned copy and export to `format` with [`ConversionOptions`].
    pub fn export_format_bytes_with_pipeline(
        &self,
        format: &str,
        options: &ConversionOptions,
        pipeline: &crate::pipeline::TransformPipeline,
    ) -> Result<Vec<u8>, EbookError> {
        crate::pipeline::export_with_pipeline(self, format, options, pipeline)
    }

    /// Export loaded eBook to any supported output format with custom [`ConversionOptions`].
    pub fn export_format_bytes_with_options(
        &self,
        format: &str,
        options: &ConversionOptions,
    ) -> Result<Vec<u8>, EbookError> {
        let fmt = format.trim().trim_start_matches('.').to_ascii_lowercase();
        let has_book_overrides = options.title.is_some()
            || options.author.is_some()
            || options.cover_image.is_some()
            || options.extra_css.is_some();

        let working_book;
        let book_ref = if has_book_overrides {
            let mut b = self.clone();
            if let Some(ref t) = options.title {
                b.opf.metadata.title = t.clone();
            }
            if let Some(ref a) = options.author {
                b.opf.metadata.creators = vec![a.clone()];
            }
            if let Some((ref bytes, ref ext)) = options.cover_image {
                let clean_ext = ext.trim().trim_start_matches('.').to_ascii_lowercase();
                let cover_path = format!("OEBPS/cover_override.{clean_ext}");
                b.archive.insert(&cover_path, bytes.clone());
                b.opf.metadata.cover_href = Some(cover_path.clone());
                b.opf.metadata.cover_id = Some("cover_override".to_string());
                b.opf.manifest.insert(
                    "cover_override".to_string(),
                    crate::metadata::ManifestItem {
                        id: "cover_override".to_string(),
                        href: format!("cover_override.{clean_ext}"),
                        full_path: cover_path,
                        media_type: EpubArchive::get_mime_type(&format!("cover.{clean_ext}"))
                            .to_string(),
                        properties: vec!["cover-image".to_string()],
                        fallback: None,
                        media_overlay: None,
                    },
                );
            }
            if let Some(ref css) = options.extra_css {
                let css_path = "OEBPS/extra_override.css";
                b.archive.insert(css_path, css.as_bytes().to_vec());
                let style_tag = format!("<style>{css}</style>");
                b.hydrate_all_sections();
                for sec in &mut b.sections {
                    if let Some(pos) = sec.raw_html.rfind("</head>") {
                        sec.raw_html.insert_str(pos, &style_tag);
                    } else {
                        sec.raw_html = format!("{style_tag}{}", sec.raw_html);
                    }
                    sec.processed_html = sec.raw_html.clone();
                }
                b.invalidate_render_cache();
            }
            working_book = b;
            &working_book
        } else {
            self
        };

        if fmt == "pdf" {
            return crate::formats::export_pdf_bytes_with_options(book_ref, options);
        }
        if (fmt == "epub" || fmt == "epub3") && options.optimize_epub {
            return book_ref
                .export_optimized_epub3_bytes(&crate::optimizer::EpubOptimizerOptions::default());
        }
        book_ref.export_format_bytes(format)
    }
}

/// Configuration options for format conversions via [`Book::export_format_bytes_with_options`].
#[derive(Debug, Clone)]
pub struct ConversionOptions {
    pub title: Option<String>,
    pub author: Option<String>,
    pub cover_image: Option<(Vec<u8>, String)>,
    pub extra_css: Option<String>,
    pub pdf_page_width: f32,
    pub pdf_page_height: f32,
    pub pdf_margin: f32,
    pub pdf_font_size: f32,
    pub optimize_epub: bool,
}

impl Default for ConversionOptions {
    fn default() -> Self {
        Self {
            title: None,
            author: None,
            cover_image: None,
            extra_css: None,
            pdf_page_width: 612.0,
            pdf_page_height: 792.0,
            pdf_margin: 54.0,
            pdf_font_size: 11.0,
            optimize_epub: false,
        }
    }
}

impl ConversionOptions {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = Some(title.into());
        self
    }
    pub fn with_author(mut self, author: impl Into<String>) -> Self {
        self.author = Some(author.into());
        self
    }
    pub fn with_cover_image(mut self, bytes: Vec<u8>, ext: impl Into<String>) -> Self {
        self.cover_image = Some((bytes, ext.into()));
        self
    }
    pub fn with_extra_css(mut self, css: impl Into<String>) -> Self {
        self.extra_css = Some(css.into());
        self
    }
    pub fn with_pdf_page_size(mut self, width: f32, height: f32) -> Self {
        self.pdf_page_width = width;
        self.pdf_page_height = height;
        self
    }
    pub fn with_pdf_margin(mut self, margin: f32) -> Self {
        self.pdf_margin = margin;
        self
    }
    pub fn with_pdf_font_size(mut self, font_size: f32) -> Self {
        self.pdf_font_size = font_size;
        self
    }
    pub fn with_optimize_epub(mut self, optimize: bool) -> Self {
        self.optimize_epub = optimize;
        self
    }
}

fn inject_rtl_dir(html: &mut String) {
    let low = html.to_ascii_lowercase();
    if low.contains("dir=\"rtl\"") || low.contains("dir='rtl'") || low.contains("dir=\"ltr\"") {
        return;
    }
    if let Some(pos) = low.find("<html") {
        html.insert_str(pos + 5, " dir=\"rtl\"");
    } else if let Some(pos) = low.find("<body") {
        html.insert_str(pos + 5, " dir=\"rtl\"");
    }
}

fn extract_attr_value_simple(tag: &str, attr: &str) -> Option<String> {
    let low = tag.to_ascii_lowercase();
    for quote in ['"', '\''] {
        for prefix in [' ', '\n', '\r', '\t'] {
            let pat = format!("{prefix}{attr}={quote}");
            if let Some(pos) = low.find(&pat) {
                let val_start = pos + pat.len();
                if let Some(end) = tag[val_start..].find(quote) {
                    return Some(tag[val_start..val_start + end].to_string());
                }
            }
        }
    }
    None
}

fn is_mobi_bytes(bytes: &[u8]) -> bool {
    if bytes.len() < 68 {
        return false;
    }
    let type_creator = &bytes[60..68];
    type_creator == b"BOOKMOBI"
        || type_creator == b"TEXtRECD"
        || &bytes[60..64] == b"BOOK"
        || &bytes[64..68] == b"MOBI"
}

fn starts_with_ignore_case(s: &str, prefix: &str) -> bool {
    if s.len() < prefix.len() || !s.is_char_boundary(prefix.len()) {
        return false;
    }
    s[..prefix.len()].eq_ignore_ascii_case(prefix)
}

fn find_ignore_case(s: &str, pat: &str) -> Option<usize> {
    if pat.is_empty() {
        return Some(0);
    }
    if s.len() < pat.len() {
        return None;
    }
    for i in 0..=s.len() - pat.len() {
        if s.is_char_boundary(i)
            && let Some(sub) = s.get(i..i + pat.len())
            && sub.eq_ignore_ascii_case(pat)
        {
            return Some(i);
        }
    }
    None
}

fn extract_first_img_src(html: &str) -> Option<String> {
    let mut i = 0;
    while i < html.len() {
        let is_img = starts_with_ignore_case(&html[i..], "<img");
        let is_svg_image = starts_with_ignore_case(&html[i..], "<image");
        if is_img || is_svg_image {
            let tag_end = crate::section::find_tag_end(html, i).unwrap_or(html.len());
            let rem = &html[i..tag_end];
            let attr_prefixes: &[&str] = if is_img {
                &["src=\"", "src='"]
            } else {
                &["xlink:href=\"", "xlink:href='", "href=\"", "href='"]
            };
            let mut j = 0;
            while j < rem.len() {
                for prefix in attr_prefixes {
                    if starts_with_ignore_case(&rem[j..], prefix) {
                        let quote = prefix.as_bytes()[prefix.len() - 1] as char;
                        let val_start = j + prefix.len();
                        if let Some(end_idx) = rem[val_start..].find(quote) {
                            return Some(rem[val_start..val_start + end_idx].to_string());
                        }
                    }
                }
                if let Some(ch) = rem[j..].chars().next() {
                    j += ch.len_utf8();
                } else {
                    break;
                }
            }
            i = tag_end;
            continue;
        }
        if let Some(ch) = html[i..].chars().next() {
            i += ch.len_utf8();
        } else {
            break;
        }
    }
    None
}

fn find_nearest_element_id_anchor(html: &str, char_offset: usize) -> Option<String> {
    let max_byte_offset = html
        .char_indices()
        .nth(char_offset)
        .map(|(i, _)| i)
        .unwrap_or_else(|| html.len());

    let mut search_idx = 0;
    let mut last_id: Option<String> = None;

    while search_idx < html.len() {
        if let Some(idx) = find_ignore_case(&html[search_idx..], " id=\"") {
            let abs_idx = search_idx + idx + 5;
            if abs_idx > max_byte_offset {
                break;
            }
            if let Some(end_quote) = html[abs_idx..].find('"') {
                let id_val = &html[abs_idx..abs_idx + end_quote];
                if !id_val.trim().is_empty() {
                    last_id = Some(id_val.to_string());
                }
                search_idx = abs_idx + end_quote + 1;
            } else {
                break;
            }
        } else {
            break;
        }
    }

    if last_id.is_none()
        && let Some(idx) = find_ignore_case(html, " id=\"")
    {
        let abs_idx = idx + 5;
        if let Some(end_quote) = html[abs_idx..].find('"') {
            let id_val = &html[abs_idx..abs_idx + end_quote];
            if !id_val.trim().is_empty() {
                return Some(id_val.to_string());
            }
        }
    }

    last_id
}

fn count_words(text: &str) -> usize {
    text.split_whitespace()
        .map(|w| w.trim_matches(|c: char| !c.is_alphanumeric()))
        .filter(|w| !w.is_empty())
        .count()
}

fn round_tenths(val: f32) -> f32 {
    (val * 10.0).round() / 10.0
}

fn extract_plain_text_context(
    plain_text: &str,
    char_offset: usize,
    highlight_chars: usize,
    window: usize,
) -> (String, String, String) {
    let total_chars = plain_text.chars().count();
    let start_char = char_offset.min(total_chars);
    let end_char = start_char.saturating_add(highlight_chars).min(total_chars);
    let before_start_char = start_char.saturating_sub(window);
    let after_end_char = end_char.saturating_add(window).min(total_chars);

    let byte_at = |c_idx: usize| -> usize {
        if c_idx >= total_chars {
            plain_text.len()
        } else {
            plain_text
                .char_indices()
                .nth(c_idx)
                .map(|(b, _)| b)
                .unwrap_or(plain_text.len())
        }
    };

    let b0 = byte_at(before_start_char);
    let b1 = byte_at(start_char);
    let b2 = byte_at(end_char);
    let b3 = byte_at(after_end_char);

    (
        plain_text[b0..b1].to_string(),
        plain_text[b1..b2].to_string(),
        plain_text[b2..b3].to_string(),
    )
}

/// Serializable cache representation of a `Book` state for `zstd` compressed state caching.
#[derive(serde::Serialize, serde::Deserialize)]
pub struct BookCacheState {
    pub opf: crate::opf::OpfPackage,
    pub toc: Vec<NavPoint>,
    pub landmarks: Vec<Landmark>,
    pub page_list: Vec<PageListItem>,
    pub sections: Vec<Section>,
    pub locations: Locations,
    pub layout: RenditionLayout,
    pub archive_files: AHashMap<String, Vec<u8>>,
    pub annotations: AnnotationManager,
    pub media_overlays: AHashMap<String, crate::media_overlay::MediaOverlayPackage>,
}

// ─── Async API (requires `async` feature + tokio) ──────────────────────────

/// Non-blocking async eBook loading API.
/// These functions require the `async` feature and a tokio runtime.
#[cfg(feature = "async")]
pub mod async_api {
    use super::Book;
    use crate::error::EbookError;
    use std::path::Path;

    /// Asynchronously load an eBook from a filesystem path.
    /// Uses `tokio::fs::read` for non-blocking I/O — ideal for async server handlers.
    ///
    /// # Example
    /// ```ignore
    /// let book = ebook_rs::book::async_api::from_file_async("book.epub").await?;
    /// ```
    pub async fn from_file_async<P: AsRef<Path>>(path: P) -> Result<Book, EbookError> {
        let p = path.as_ref();
        let bytes = tokio::fs::read(p)
            .await
            .map_err(|e| EbookError::Io(format!("Async read failed for {}: {}", p.display(), e)))?;
        let filename = p
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("eBook")
            .to_string();
        tokio::task::spawn_blocking(move || Book::from_bytes_with_title(&bytes, &filename))
            .await
            .map_err(|e| EbookError::Custom(format!("Async book parse task failed: {}", e)))?
    }

    /// Asynchronously load an eBook by reading bytes via any async reader.
    /// Returns a parsed `Book` or a descriptive error.
    pub async fn from_bytes_async(bytes: Vec<u8>) -> Result<Book, EbookError> {
        tokio::task::spawn_blocking(move || Book::from_bytes(&bytes))
            .await
            .map_err(|e| EbookError::Custom(format!("Async book parse task failed: {}", e)))?
    }

    /// Asynchronously lazy-load a section by index.
    /// Parses and processes one section without blocking the async runtime.
    pub async fn load_section_lazy_async(
        book: std::sync::Arc<Book>,
        index: usize,
    ) -> Result<super::super::section::Section, EbookError> {
        tokio::task::spawn_blocking(move || book.load_section_lazy(index))
            .await
            .map_err(|e| EbookError::Custom(format!("Async section load task failed: {}", e)))?
    }
}
