use crate::archive::resolve_relative_path;
use crate::book::Book;
use crate::dom::{DomNode, EbookDomTree, decode_html_entities};
use crate::kfx::container::{KFX_HEADER_LEN, KFX_MAGIC_CONT, KfxIndexEntry};
use crate::kfx::ion::{IonValue, encode_stream};
use crate::kfx::symbols::*;
use crate::metadata::PageProgressionDirection;
use crate::nav::NavPoint;
use ahash::{AHashMap, AHashSet};
use base64::Engine as _;
use sha1_smol::Sha1;

const YJ_MAX_ID: u32 = 851;
const SYM_NULL_EID: u32 = 348;
const MAX_CONTENT_FRAGMENT_SIZE: usize = 8192;
const ENTY_PREAMBLE: [u8; 21] =
    *b"ENTY\x01\x00\x15\x00\x00\x00\xe0\x01\x00\xea\xd6\x03\x9a\x20\x03\x9b\x20";

/// Universal Amazon KFX Container Exporter capable of serializing any `Book` into valid KFX container bytes.
pub struct UniversalKfxExporter;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum BidiDir {
    Ltr,
    Rtl,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
enum BidiMode {
    Normal,
    Isolate,
    Override,
}

#[derive(Clone, Debug)]
struct InlineStyleSpan {
    start: usize,
    len: usize,
    dir: Option<(BidiDir, BidiMode)>,
    font_family: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct StyleKey {
    dir: Option<BidiDir>,
    mode: BidiMode,
    font_family: Option<String>,
    is_block: bool,
}

#[derive(Clone, Debug)]
struct LinkSpan {
    start: usize,
    len: usize,
    href: String,
}

#[derive(Clone, Debug)]
struct InlineId {
    id: String,
    offset: usize,
}

#[derive(Clone, Debug)]
struct TextBlockData {
    text: String,
    links: Vec<LinkSpan>,
    style_spans: Vec<InlineStyleSpan>,
    dir: Option<BidiDir>,
    font_family: Option<String>,
    inline_ids: Vec<InlineId>,
    ids: Vec<String>,
}

#[derive(Clone, Debug)]
struct CellData {
    text: String,
    links: Vec<LinkSpan>,
    style_spans: Vec<InlineStyleSpan>,
    dir: Option<BidiDir>,
    font_family: Option<String>,
    inline_ids: Vec<InlineId>,
    ids: Vec<String>,
    colspan: i64,
    rowspan: i64,
}

#[derive(Clone, Debug)]
struct RowData {
    cells: Vec<CellData>,
    ids: Vec<String>,
}

#[derive(Clone, Debug)]
struct ImageBlockData {
    res_idx: usize,
    alt: String,
    href: Option<String>,
    ids: Vec<String>,
}

#[derive(Clone, Debug)]
enum ParsedBlock {
    Text(TextBlockData),
    Image(ImageBlockData),
    Table {
        rows: Vec<RowData>,
        ids: Vec<String>,
    },
}

#[derive(Clone, Debug)]
struct ParsedSection {
    full_path: String,
    href: String,
    dir: Option<BidiDir>,
    font_family: Option<String>,
    blocks: Vec<ParsedBlock>,
}

#[derive(Clone, Debug)]
struct EmbeddedImage {
    data: Vec<u8>,
    mime: String,
    format_sym: Option<u32>,
    width: u32,
    height: u32,
}

#[derive(Clone, Debug)]
struct EmbeddedFont {
    data: Vec<u8>,
    family: String,
    style_sym: u32,
    weight_sym: u32,
    location: String,
}

#[derive(Clone, Copy, Debug)]
struct AnchorTarget {
    eid: i64,
    offset: i64,
    is_first_in_sec: bool,
    block_char_len: usize,
}

struct SymbolAlloc {
    symbols: Vec<String>,
    map: AHashMap<String, u32>,
}

impl SymbolAlloc {
    fn new() -> Self {
        Self {
            symbols: Vec::new(),
            map: AHashMap::new(),
        }
    }

    fn alloc(&mut self, name: String) -> u32 {
        if let Some(&id) = self.map.get(&name) {
            return id;
        }
        let id = YJ_MAX_ID + 1 + self.symbols.len() as u32;
        self.symbols.push(name.clone());
        self.map.insert(name, id);
        id
    }

    fn max_id(&self) -> u32 {
        YJ_MAX_ID + self.symbols.len() as u32
    }
}

struct InlineAcc {
    text: String,
    links: Vec<LinkSpan>,
    style_spans: Vec<InlineStyleSpan>,
    inline_ids: Vec<InlineId>,
    char_len: usize,
}

impl InlineAcc {
    fn new() -> Self {
        Self {
            text: String::new(),
            links: Vec::new(),
            style_spans: Vec::new(),
            inline_ids: Vec::new(),
            char_len: 0,
        }
    }

    fn is_empty(&self) -> bool {
        self.text.trim().is_empty() && self.inline_ids.is_empty()
    }

    fn push_text(&mut self, raw: &str, in_pre: bool) {
        let decoded = decode_html_entities(raw);
        if in_pre {
            self.char_len += decoded.chars().count();
            self.text.push_str(&decoded);
            return;
        }
        for ch in decoded.chars() {
            if ch.is_ascii_whitespace() {
                if !self.text.is_empty() && !self.text.ends_with(' ') {
                    self.text.push(' ');
                    self.char_len += 1;
                }
            } else {
                self.text.push(ch);
                self.char_len += 1;
            }
        }
    }

    fn push_newline(&mut self) {
        if !self.text.is_empty() && !self.text.ends_with('\n') {
            self.text.push('\n');
            self.char_len += 1;
        }
    }

    fn record_id(&mut self, id: &str) {
        if !id.is_empty() {
            self.inline_ids.push(InlineId {
                id: id.to_string(),
                offset: self.char_len,
            });
        }
    }

    fn take(
        &mut self,
        pending_ids: &mut Vec<String>,
        block_dir: Option<BidiDir>,
        block_font: Option<&str>,
    ) -> Option<TextBlockData> {
        let trimmed = self.text.trim_end().to_string();
        if trimmed.is_empty() {
            self.text.clear();
            self.links.clear();
            self.style_spans.clear();
            self.inline_ids.clear();
            self.char_len = 0;
            return None;
        }
        let max_chars = trimmed.chars().count();
        let mut links = Vec::new();
        for mut span in std::mem::take(&mut self.links) {
            if span.start < max_chars {
                if span.start + span.len > max_chars {
                    span.len = max_chars - span.start;
                }
                if span.len > 0 {
                    links.push(span);
                }
            }
        }
        let mut style_spans = Vec::new();
        for mut span in std::mem::take(&mut self.style_spans) {
            if span.start < max_chars {
                if span.start + span.len > max_chars {
                    span.len = max_chars - span.start;
                }
                if span.len > 0 {
                    style_spans.push(span);
                }
            }
        }
        style_spans.sort_by(|a, b| a.start.cmp(&b.start).then_with(|| b.len.cmp(&a.len)));
        let mut inline_ids = std::mem::take(&mut self.inline_ids);
        for iid in &mut inline_ids {
            if iid.offset >= max_chars {
                iid.offset = max_chars.saturating_sub(1);
            }
        }
        self.text.clear();
        self.char_len = 0;
        Some(TextBlockData {
            text: trimmed,
            links,
            style_spans,
            dir: block_dir,
            font_family: block_font.map(ToOwned::to_owned),
            inline_ids,
            ids: std::mem::take(pending_ids),
        })
    }
}

struct ImageCollector<'a> {
    book: &'a Book,
    images: Vec<EmbeddedImage>,
    by_key: AHashMap<String, usize>,
}

impl<'a> ImageCollector<'a> {
    fn new(book: &'a Book) -> Self {
        Self {
            book,
            images: Vec::new(),
            by_key: AHashMap::new(),
        }
    }

    fn collect(&mut self, sec_dir: &str, src: &str) -> Option<usize> {
        let raw_src = decode_html_entities(src.trim());
        if raw_src.is_empty() {
            return None;
        }
        if raw_src.starts_with("data:") {
            let key = format!("data:{raw_src}");
            if let Some(&idx) = self.by_key.get(&key) {
                return Some(idx);
            }
            let (mime_hint, data) = decode_data_uri(&raw_src)?;
            return self.insert_image(key, data, mime_hint.as_deref());
        }

        let resolved = resolve_relative_path(sec_dir, &raw_src);
        let key = format!("path:{resolved}");
        if let Some(&idx) = self.by_key.get(&key) {
            return Some(idx);
        }

        let clean_rel = raw_src
            .split('#')
            .next()
            .unwrap_or(&raw_src)
            .split('?')
            .next()
            .unwrap_or(&raw_src)
            .trim_start_matches('/');

        let data = self
            .book
            .archive()
            .read_bytes(&resolved)
            .or_else(|_| self.book.archive().read_bytes(clean_rel))
            .or_else(|_| self.book.archive().read_bytes(&raw_src))
            .ok()?;

        self.insert_image(key, data, Some(&resolved))
    }

    fn insert_image(&mut self, key: String, data: Vec<u8>, hint: Option<&str>) -> Option<usize> {
        if data.is_empty() {
            return None;
        }
        let (mime, format_sym, width, height) = inspect_image(&data, hint)?;
        let idx = self.images.len();
        self.images.push(EmbeddedImage {
            data,
            mime,
            format_sym,
            width,
            height,
        });
        self.by_key.insert(key, idx);
        Some(idx)
    }
}

impl UniversalKfxExporter {
    /// Export any `Book` (EPUB, MOBI, AZW3, PDF, FB2, TXT, MD) to a valid Amazon KFX binary container buffer.
    pub fn export(book: &Book) -> Result<Vec<u8>, crate::error::EbookError> {
        Self::export_inner(book).map_err(crate::error::EbookError::Custom)
    }

    fn export_inner(book: &Book) -> Result<Vec<u8>, String> {
        let meta = book.metadata();
        let title = if meta.title.trim().is_empty() {
            "Untitled"
        } else {
            meta.title.trim()
        };
        let author = meta
            .creators
            .first()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
            .unwrap_or("Unknown Author");
        let lang = if meta.language().trim().is_empty() {
            "en"
        } else {
            meta.language().trim()
        };

        let (container_id, asin, book_id) = compute_publication_ids(book, title, author, lang);

        // Pass 1: Parse spine sections into structured blocks + embedded images
        let mut img_collector = ImageCollector::new(book);
        let mut parsed_sections: Vec<ParsedSection> = Vec::new();
        let mut raw_sec_indices: Vec<Option<usize>> = Vec::with_capacity(book.spine().len());
        let default_rtl = meta.direction == PageProgressionDirection::Rtl;

        for idx in 0..book.spine().len() {
            let Ok(sec) = book.section(idx) else {
                raw_sec_indices.push(None);
                continue;
            };
            let sec_dir = sec
                .full_path
                .rsplit_once('/')
                .map(|(dir, _)| dir)
                .unwrap_or("");
            let mut blocks = Vec::new();
            let mut doc_dir = None;
            let mut doc_font = None;

            if !sec.raw_html.trim().is_empty() {
                let dom = EbookDomTree::parse(&sec.raw_html);
                let css_rules = collect_section_css_rules(book, sec_dir, &dom.root_nodes);
                let (d, f) = extract_section_dir_and_font(&dom.root_nodes, &css_rules);
                doc_dir = d;
                doc_font = f;
                let mut ancestors: Vec<&DomNode> = Vec::new();
                extract_blocks_from_nodes(
                    &dom.root_nodes,
                    sec_dir,
                    &mut img_collector,
                    &mut blocks,
                    &mut Vec::new(),
                    None,
                    None,
                    None,
                    false,
                    &css_rules,
                    &mut ancestors,
                );
            }

            if blocks.is_empty() && !sec.plain_text.trim().is_empty() {
                for para in sec
                    .plain_text
                    .split('\n')
                    .map(str::trim)
                    .filter(|p| !p.is_empty())
                {
                    blocks.push(ParsedBlock::Text(TextBlockData {
                        text: para.to_string(),
                        links: Vec::new(),
                        style_spans: Vec::new(),
                        dir: None,
                        font_family: doc_font.clone(),
                        inline_ids: Vec::new(),
                        ids: Vec::new(),
                    }));
                }
            }

            if blocks.is_empty() {
                raw_sec_indices.push(None);
            } else {
                let out_idx = parsed_sections.len();
                raw_sec_indices.push(Some(out_idx));
                parsed_sections.push(ParsedSection {
                    full_path: normalize_href_path(&sec.full_path),
                    href: normalize_href_path(&sec.href),
                    dir: doc_dir.or(if default_rtl {
                        Some(BidiDir::Rtl)
                    } else {
                        None
                    }),
                    font_family: doc_font,
                    blocks,
                });
            }
        }

        if parsed_sections.is_empty() {
            parsed_sections.push(ParsedSection {
                full_path: "sec_0.xhtml".to_string(),
                href: "sec_0.xhtml".to_string(),
                dir: if default_rtl {
                    Some(BidiDir::Rtl)
                } else {
                    None
                },
                font_family: None,
                blocks: vec![ParsedBlock::Text(TextBlockData {
                    text: title.to_string(),
                    links: Vec::new(),
                    style_spans: Vec::new(),
                    dir: None,
                    font_family: None,
                    inline_ids: Vec::new(),
                    ids: Vec::new(),
                })],
            });
        }

        // Collect declared cover image (even if not referenced in spine XHTML)
        let cover_manifest_path = meta.cover_href.clone().or_else(|| {
            meta.cover_id
                .as_deref()
                .and_then(|id| book.opf().manifest.get(id))
                .map(|item| item.full_path.clone())
        });
        let cover_res_idx = cover_manifest_path
            .as_deref()
            .and_then(|p| img_collector.collect("", p))
            .or_else(|| {
                book.cover_image().and_then(|(data, mime)| {
                    img_collector.insert_image("cover_image".to_string(), data, Some(mime))
                })
            });

        // Collect any remaining non-spine manifest images deterministically
        let mut manifest_img_paths: Vec<String> = book
            .opf()
            .manifest
            .values()
            .filter(|item| is_image_manifest_item(&item.media_type, &item.full_path))
            .map(|item| item.full_path.clone())
            .collect();
        manifest_img_paths.sort();
        for img_path in manifest_img_paths {
            let _ = img_collector.collect("", &img_path);
        }

        let images = img_collector.images;
        let fonts = collect_embedded_fonts(book);

        // Assign EIDs and build anchor resolution maps
        let mut next_eid: i64 = 1000;
        let mut sec_page_eids: Vec<i64> = Vec::with_capacity(parsed_sections.len());
        let mut block_eids: Vec<Vec<AssignedBlockEids>> = Vec::with_capacity(parsed_sections.len());

        // Anchor lookup maps:
        // - per-section id map: sec_idx -> id -> AnchorTarget
        // - path -> parsed_section index
        let mut per_sec_ids: Vec<AHashMap<String, AnchorTarget>> =
            vec![AHashMap::new(); parsed_sections.len()];
        let mut sec_first_target: Vec<AnchorTarget> = Vec::with_capacity(parsed_sections.len());
        let mut path_to_psec: AHashMap<String, usize> = AHashMap::new();
        let mut basename_to_psec: AHashMap<String, Option<usize>> = AHashMap::new();

        for (p_idx, psec) in parsed_sections.iter().enumerate() {
            let page_eid = next_eid;
            next_eid += 1;
            sec_page_eids.push(page_eid);

            if !psec.full_path.is_empty() {
                path_to_psec.insert(psec.full_path.clone(), p_idx);
                if let Some(base) = psec.full_path.rsplit('/').next() {
                    basename_to_psec
                        .entry(base.to_string())
                        .and_modify(|e| *e = None)
                        .or_insert(Some(p_idx));
                }
            }
            if !psec.href.is_empty() {
                path_to_psec.insert(psec.href.clone(), p_idx);
                if let Some(base) = psec.href.rsplit('/').next() {
                    basename_to_psec
                        .entry(base.to_string())
                        .and_modify(|e| *e = None)
                        .or_insert(Some(p_idx));
                }
            }

            let mut psec_eids = Vec::with_capacity(psec.blocks.len());
            let mut first_target: Option<AnchorTarget> = None;

            for (b_idx, blk) in psec.blocks.iter().enumerate() {
                let is_first = b_idx == 0;
                match blk {
                    ParsedBlock::Text(tb) => {
                        let eid = next_eid;
                        next_eid += 1;
                        let char_len = tb.text.chars().count();
                        let tgt = AnchorTarget {
                            eid,
                            offset: 0,
                            is_first_in_sec: is_first,
                            block_char_len: char_len,
                        };
                        if first_target.is_none() {
                            first_target = Some(tgt);
                        }
                        for id in &tb.ids {
                            per_sec_ids[p_idx].entry(id.clone()).or_insert(tgt);
                        }
                        for iid in &tb.inline_ids {
                            let inline_tgt = AnchorTarget {
                                eid,
                                offset: iid.offset as i64,
                                is_first_in_sec: is_first && iid.offset == 0,
                                block_char_len: char_len,
                            };
                            per_sec_ids[p_idx]
                                .entry(iid.id.clone())
                                .or_insert(inline_tgt);
                        }
                        psec_eids.push(AssignedBlockEids::Single(eid));
                    }
                    ParsedBlock::Image(ib) => {
                        let _ = ib;
                        let eid = next_eid;
                        next_eid += 1;
                        let tgt = AnchorTarget {
                            eid,
                            offset: 0,
                            is_first_in_sec: is_first,
                            block_char_len: 1,
                        };
                        if first_target.is_none() {
                            first_target = Some(tgt);
                        }
                        for id in &ib.ids {
                            per_sec_ids[p_idx].entry(id.clone()).or_insert(tgt);
                        }
                        psec_eids.push(AssignedBlockEids::Single(eid));
                    }
                    ParsedBlock::Table { rows, ids } => {
                        let table_eid = next_eid;
                        next_eid += 1;
                        let table_tgt = AnchorTarget {
                            eid: table_eid,
                            offset: 0,
                            is_first_in_sec: is_first,
                            block_char_len: 1,
                        };
                        if first_target.is_none() {
                            first_target = Some(table_tgt);
                        }
                        for id in ids {
                            per_sec_ids[p_idx].entry(id.clone()).or_insert(table_tgt);
                        }
                        let mut row_eids = Vec::with_capacity(rows.len());
                        for row in rows {
                            let row_eid = next_eid;
                            next_eid += 1;
                            let row_tgt = AnchorTarget {
                                eid: row_eid,
                                offset: 0,
                                is_first_in_sec: false,
                                block_char_len: 1,
                            };
                            for id in &row.ids {
                                per_sec_ids[p_idx].entry(id.clone()).or_insert(row_tgt);
                            }
                            let mut cell_eids = Vec::with_capacity(row.cells.len());
                            for cell in &row.cells {
                                let cell_eid = next_eid;
                                next_eid += 1;
                                let cell_len = cell.text.chars().count();
                                let cell_tgt = AnchorTarget {
                                    eid: cell_eid,
                                    offset: 0,
                                    is_first_in_sec: false,
                                    block_char_len: cell_len,
                                };
                                for id in &cell.ids {
                                    per_sec_ids[p_idx].entry(id.clone()).or_insert(cell_tgt);
                                }
                                for iid in &cell.inline_ids {
                                    let inline_tgt = AnchorTarget {
                                        eid: cell_eid,
                                        offset: iid.offset as i64,
                                        is_first_in_sec: false,
                                        block_char_len: cell_len,
                                    };
                                    per_sec_ids[p_idx]
                                        .entry(iid.id.clone())
                                        .or_insert(inline_tgt);
                                }
                                cell_eids.push(cell_eid);
                            }
                            row_eids.push((row_eid, cell_eids));
                        }
                        psec_eids.push(AssignedBlockEids::Table {
                            table_eid,
                            rows: row_eids,
                        });
                    }
                }
            }

            sec_first_target.push(first_target.unwrap_or(AnchorTarget {
                eid: page_eid,
                offset: 0,
                is_first_in_sec: true,
                block_char_len: 0,
            }));
            block_eids.push(psec_eids);
        }

        // Map original spine indices that were skipped to nearest non-empty parsed section
        let fallback_psec = |orig_idx: usize| -> usize {
            if let Some(Some(p)) = raw_sec_indices.get(orig_idx) {
                return *p;
            }
            for &opt in raw_sec_indices.iter().skip(orig_idx) {
                if let Some(p) = opt {
                    return p;
                }
            }
            0
        };
        let _ = fallback_psec;

        // Allocate symbols strictly for referenced entities
        let mut sym_alloc = SymbolAlloc::new();

        let mut sec_syms: Vec<(u32, u32)> = Vec::with_capacity(parsed_sections.len());
        for i in 0..parsed_sections.len() {
            let sec_s = sym_alloc.alloc(format!("c{i}"));
            let story_s = sym_alloc.alloc(format!("l{i}"));
            sec_syms.push((sec_s, story_s));
        }

        let mut img_syms: Vec<(u32, u32, String)> = Vec::with_capacity(images.len());
        for i in 0..images.len() {
            let e_sym = sym_alloc.alloc(format!("e{i}"));
            let rsrc_name = format!("resource/rsrc{i}");
            let rsrc_sym = sym_alloc.alloc(rsrc_name.clone());
            img_syms.push((e_sym, rsrc_sym, rsrc_name));
        }

        let mut font_syms: Vec<(u32, u32)> = Vec::with_capacity(fonts.len());
        for (i, font) in fonts.iter().enumerate() {
            let f_sym = sym_alloc.alloc(format!("f{i}"));
            let rsrc_sym = sym_alloc.alloc(font.location.clone());
            font_syms.push((f_sym, rsrc_sym));
        }

        let mut style_map: AHashMap<StyleKey, u32> = AHashMap::new();
        let mut style_list: Vec<(StyleKey, u32)> = Vec::new();
        let mut get_or_alloc_style = |key: StyleKey, sym_alloc: &mut SymbolAlloc| -> u32 {
            if let Some(&sym) = style_map.get(&key) {
                return sym;
            }
            let idx = style_list.len();
            let sym = sym_alloc.alloc(format!("s{idx}"));
            style_map.insert(key.clone(), sym);
            style_list.push((key, sym));
            sym
        };

        // Link & Anchor resolver
        let mut anchor_entities: Vec<(u32, IonValue)> = Vec::new();
        let mut ext_anchor_cache: AHashMap<String, u32> = AHashMap::new();
        let mut int_anchor_cache: AHashMap<(i64, i64), u32> = AHashMap::new();
        let mut next_anchor_idx: usize = 0;

        let mut alloc_anchor_sym = |sym_alloc: &mut SymbolAlloc| -> u32 {
            let name = if next_anchor_idx < 1_000_000 {
                format!("a{next_anchor_idx}")
            } else {
                format!("a{:X}", next_anchor_idx)
            };
            next_anchor_idx += 1;
            sym_alloc.alloc(name)
        };

        let resolve_href_target = |from_psec: usize, href: &str| -> Option<ResolvedHref> {
            let trimmed = href.trim();
            if trimmed.is_empty() {
                return None;
            }
            let lower = trimmed.to_ascii_lowercase();
            if lower.starts_with("http://")
                || lower.starts_with("https://")
                || lower.starts_with("mailto:")
                || lower.starts_with("ftp://")
                || lower.starts_with("tel:")
            {
                return Some(ResolvedHref::External(trimmed.to_string()));
            }
            if lower.starts_with("javascript:") || lower.starts_with("data:") {
                return None;
            }

            let (path_part, frag_part) = match trimmed.split_once('#') {
                Some((p, f)) => (p, Some(f)),
                None => (trimmed, None),
            };

            let target_psec = if path_part.is_empty() {
                Some(from_psec)
            } else {
                let from_dir = parsed_sections[from_psec]
                    .full_path
                    .rsplit_once('/')
                    .map(|(d, _)| d)
                    .unwrap_or("");
                let resolved = normalize_href_path(&resolve_relative_path(from_dir, path_part));
                let clean_direct = normalize_href_path(path_part);
                path_to_psec
                    .get(&resolved)
                    .copied()
                    .or_else(|| path_to_psec.get(&clean_direct).copied())
                    .or_else(|| {
                        let base = resolved.rsplit('/').next().unwrap_or(&resolved);
                        basename_to_psec.get(base).and_then(|opt| *opt)
                    })
            }?;

            if let Some(frag) = frag_part.filter(|f| !f.is_empty())
                && let Some(&tgt) = per_sec_ids[target_psec].get(frag)
            {
                // KFX Input strips #id if it lands at offset 0 of the very first visible
                // element in a section. Nudging an explicit #fragment target to offset 1
                // (when the block has >= 2 chars) keeps the fragment anchor intact.
                let offset = if tgt.is_first_in_sec && tgt.offset == 0 && tgt.block_char_len >= 2 {
                    1
                } else {
                    tgt.offset
                };
                return Some(ResolvedHref::Internal(tgt.eid, offset));
            }

            let tgt = sec_first_target[target_psec];
            Some(ResolvedHref::Internal(tgt.eid, tgt.offset))
        };

        let mut get_or_create_anchor =
            |from_psec: usize, href: &str, sym_alloc: &mut SymbolAlloc| -> Option<u32> {
                match resolve_href_target(from_psec, href)? {
                    ResolvedHref::External(uri) => {
                        if let Some(&sym) = ext_anchor_cache.get(&uri) {
                            return Some(sym);
                        }
                        let a_sym = alloc_anchor_sym(sym_alloc);
                        anchor_entities.push((
                            a_sym,
                            IonValue::Struct(vec![
                                (180, IonValue::Symbol(u64::from(a_sym))),
                                (186, IonValue::String(uri.clone())),
                            ]),
                        ));
                        ext_anchor_cache.insert(uri, a_sym);
                        Some(a_sym)
                    }
                    ResolvedHref::Internal(eid, offset) => {
                        if let Some(&sym) = int_anchor_cache.get(&(eid, offset)) {
                            return Some(sym);
                        }
                        let a_sym = alloc_anchor_sym(sym_alloc);
                        anchor_entities.push((
                            a_sym,
                            IonValue::Struct(vec![
                                (180, IonValue::Symbol(u64::from(a_sym))),
                                (
                                    183,
                                    IonValue::Struct(vec![
                                        (155, IonValue::Int(eid)),
                                        (143, IonValue::Int(offset)),
                                    ]),
                                ),
                            ]),
                        ));
                        int_anchor_cache.insert((eid, offset), a_sym);
                        Some(a_sym)
                    }
                }
            };

        // Build TOC nav_units ($389 book_navigation)
        let resolve_toc_target = |nav: &NavPoint| -> (i64, i64) {
            let candidates = [nav.full_path.as_str(), nav.href.as_str()];
            for cand in candidates {
                let trimmed = cand.trim();
                if trimmed.is_empty() {
                    continue;
                }
                let (path_part, frag_part) = match trimmed.split_once('#') {
                    Some((p, f)) => (p, Some(f)),
                    None => (trimmed, None),
                };
                let norm = normalize_href_path(path_part);
                let target_psec = path_to_psec.get(&norm).copied().or_else(|| {
                    let base = norm.rsplit('/').next().unwrap_or(&norm);
                    basename_to_psec.get(base).and_then(|opt| *opt)
                });
                if let Some(p_idx) = target_psec {
                    if let Some(frag) = frag_part.filter(|f| !f.is_empty())
                        && let Some(&tgt) = per_sec_ids[p_idx].get(frag)
                    {
                        return (tgt.eid, tgt.offset);
                    }
                    let tgt = sec_first_target[p_idx];
                    return (tgt.eid, tgt.offset);
                }
            }
            let first = sec_first_target[0];
            (first.eid, first.offset)
        };

        let toc_units = build_toc_nav_units(book.toc(), &resolve_toc_target);
        let nav_containers = if toc_units.is_empty() {
            Vec::new()
        } else {
            let n0_sym = sym_alloc.alloc("n0".to_string());
            vec![IonValue::Annotated(
                vec![391],
                Box::new(IonValue::Struct(vec![
                    (235, IonValue::Symbol(212)),
                    (239, IonValue::Symbol(u64::from(n0_sym))),
                    (247, IonValue::List(toc_units)),
                ])),
            )]
        };

        // Build sections, storylines, chunked $145 content fragments, and position maps
        let mut content_chunks: Vec<(u32, Vec<String>)> = Vec::new();
        let mut curr_content_sym: Option<u32> = None;
        let mut curr_content_strings: Vec<String> = Vec::new();
        let mut curr_content_bytes: usize = 0;
        let mut next_content_idx: usize = 0;

        let mut push_content_string = |s: String, sym_alloc: &mut SymbolAlloc| -> (u32, i64) {
            if curr_content_sym.is_none()
                || (!curr_content_strings.is_empty()
                    && curr_content_bytes >= MAX_CONTENT_FRAGMENT_SIZE)
            {
                if let Some(old_sym) = curr_content_sym.take() {
                    content_chunks.push((old_sym, std::mem::take(&mut curr_content_strings)));
                    curr_content_bytes = 0;
                }
                let c_sym = sym_alloc.alloc(format!("content_{next_content_idx}"));
                next_content_idx += 1;
                curr_content_sym = Some(c_sym);
            }
            let c_sym = curr_content_sym.unwrap();
            let idx = curr_content_strings.len() as i64;
            curr_content_bytes += s.len();
            curr_content_strings.push(s);
            (c_sym, idx)
        };

        let mut sec_pos_map = Vec::new();
        let mut pos_id_map = Vec::new();
        let mut loc_items = Vec::new();
        let mut running_pid: i64 = 0;

        let mut section_entities: Vec<(u32, IonValue)> = Vec::with_capacity(parsed_sections.len());
        let mut storyline_entities: Vec<(u32, IonValue)> =
            Vec::with_capacity(parsed_sections.len());

        for (p_idx, psec) in parsed_sections.iter().enumerate() {
            let (sec_s, story_s) = sec_syms[p_idx];
            let sec_page_eid = sec_page_eids[p_idx];

            let mut contains_ids = vec![IonValue::Int(sec_page_eid)];
            pos_id_map.push(IonValue::Struct(vec![
                (184, IonValue::Int(running_pid)),
                (185, IonValue::Int(sec_page_eid)),
            ]));
            running_pid += 1;

            let mut story_blocks = Vec::with_capacity(psec.blocks.len());

            for (b_idx, blk) in psec.blocks.iter().enumerate() {
                match (blk, &block_eids[p_idx][b_idx]) {
                    (ParsedBlock::Text(tb), AssignedBlockEids::Single(blk_eid)) => {
                        let blk_eid = *blk_eid;
                        contains_ids.push(IonValue::Int(blk_eid));
                        pos_id_map.push(IonValue::Struct(vec![
                            (184, IonValue::Int(running_pid)),
                            (185, IonValue::Int(blk_eid)),
                        ]));
                        loc_items.push(IonValue::Struct(vec![
                            (155, IonValue::Int(blk_eid)),
                            (143, IonValue::Int(0)),
                        ]));
                        running_pid += tb.text.chars().count().max(1) as i64;

                        let (c_sym, c_idx) = push_content_string(tb.text.clone(), &mut sym_alloc);
                        let mut style_events = build_style_events(
                            p_idx,
                            &tb.links,
                            &mut sym_alloc,
                            &mut get_or_create_anchor,
                        );
                        for sp in &tb.style_spans {
                            if sp.len > 0 && (sp.dir.is_some() || sp.font_family.is_some()) {
                                let (dir, mode) = match sp.dir {
                                    Some((d, m)) => (Some(d), m),
                                    None => (None, BidiMode::Normal),
                                };
                                let sp_sym = get_or_alloc_style(
                                    StyleKey {
                                        dir,
                                        mode,
                                        font_family: sp.font_family.clone(),
                                        is_block: false,
                                    },
                                    &mut sym_alloc,
                                );
                                style_events.push(IonValue::Struct(vec![
                                    (143, IonValue::Int(sp.start as i64)),
                                    (144, IonValue::Int(sp.len as i64)),
                                    (157, IonValue::Symbol(u64::from(sp_sym))),
                                ]));
                            }
                        }
                        let blk_style_sym = get_or_alloc_style(
                            StyleKey {
                                dir: tb.dir,
                                mode: BidiMode::Normal,
                                font_family: tb.font_family.clone(),
                                is_block: true,
                            },
                            &mut sym_alloc,
                        );
                        let mut fields = vec![
                            (155, IonValue::Int(blk_eid)),
                            (157, IonValue::Symbol(u64::from(blk_style_sym))),
                            (159, IonValue::Symbol(269)),
                            (
                                145,
                                IonValue::Struct(vec![
                                    (4, IonValue::Symbol(u64::from(c_sym))),
                                    (403, IonValue::Int(c_idx)),
                                ]),
                            ),
                        ];
                        if !style_events.is_empty() {
                            fields.push((142, IonValue::List(style_events)));
                        }
                        story_blocks.push(IonValue::Struct(fields));
                    }
                    (ParsedBlock::Image(ib), AssignedBlockEids::Single(blk_eid)) => {
                        let blk_eid = *blk_eid;
                        contains_ids.push(IonValue::Int(blk_eid));
                        pos_id_map.push(IonValue::Struct(vec![
                            (184, IonValue::Int(running_pid)),
                            (185, IonValue::Int(blk_eid)),
                        ]));
                        loc_items.push(IonValue::Struct(vec![
                            (155, IonValue::Int(blk_eid)),
                            (143, IonValue::Int(0)),
                        ]));
                        running_pid += 1;

                        let (e_sym, _, _) = img_syms[ib.res_idx];
                        let mut fields = vec![
                            (155, IonValue::Int(blk_eid)),
                            (159, IonValue::Symbol(271)),
                            (175, IonValue::Symbol(u64::from(e_sym))),
                        ];
                        if !ib.alt.is_empty() {
                            fields.push((584, IonValue::String(ib.alt.clone())));
                        }
                        if let Some(href) = &ib.href
                            && let Some(a_sym) = get_or_create_anchor(p_idx, href, &mut sym_alloc)
                        {
                            fields.push((179, IonValue::Symbol(u64::from(a_sym))));
                        }
                        story_blocks.push(IonValue::Struct(fields));
                    }
                    (
                        ParsedBlock::Table { rows, .. },
                        AssignedBlockEids::Table {
                            table_eid,
                            rows: row_eids,
                        },
                    ) => {
                        let table_eid = *table_eid;
                        contains_ids.push(IonValue::Int(table_eid));
                        pos_id_map.push(IonValue::Struct(vec![
                            (184, IonValue::Int(running_pid)),
                            (185, IonValue::Int(table_eid)),
                        ]));
                        loc_items.push(IonValue::Struct(vec![
                            (155, IonValue::Int(table_eid)),
                            (143, IonValue::Int(0)),
                        ]));
                        running_pid += 1;

                        let mut row_vals = Vec::with_capacity(rows.len());
                        for (r_idx, row) in rows.iter().enumerate() {
                            let (row_eid, cell_eids) = &row_eids[r_idx];
                            let row_eid = *row_eid;
                            contains_ids.push(IonValue::Int(row_eid));
                            pos_id_map.push(IonValue::Struct(vec![
                                (184, IonValue::Int(running_pid)),
                                (185, IonValue::Int(row_eid)),
                            ]));
                            loc_items.push(IonValue::Struct(vec![
                                (155, IonValue::Int(row_eid)),
                                (143, IonValue::Int(0)),
                            ]));
                            running_pid += 1;

                            let mut cell_vals = Vec::with_capacity(row.cells.len());
                            for (c_idx, cell) in row.cells.iter().enumerate() {
                                let cell_eid = cell_eids[c_idx];
                                contains_ids.push(IonValue::Int(cell_eid));
                                pos_id_map.push(IonValue::Struct(vec![
                                    (184, IonValue::Int(running_pid)),
                                    (185, IonValue::Int(cell_eid)),
                                ]));
                                loc_items.push(IonValue::Struct(vec![
                                    (155, IonValue::Int(cell_eid)),
                                    (143, IonValue::Int(0)),
                                ]));
                                running_pid += cell.text.chars().count().max(1) as i64;

                                let cell_style_sym = get_or_alloc_style(
                                    StyleKey {
                                        dir: cell.dir,
                                        mode: BidiMode::Normal,
                                        font_family: cell.font_family.clone(),
                                        is_block: true,
                                    },
                                    &mut sym_alloc,
                                );
                                let mut c_fields = vec![
                                    (155, IonValue::Int(cell_eid)),
                                    (157, IonValue::Symbol(u64::from(cell_style_sym))),
                                    (159, IonValue::Symbol(269)),
                                ];
                                if cell.colspan > 1 {
                                    c_fields.push((148, IonValue::Int(cell.colspan)));
                                }
                                if cell.rowspan > 1 {
                                    c_fields.push((149, IonValue::Int(cell.rowspan)));
                                }
                                if !cell.text.is_empty() {
                                    let (c_sym, s_idx) =
                                        push_content_string(cell.text.clone(), &mut sym_alloc);
                                    c_fields.push((
                                        145,
                                        IonValue::Struct(vec![
                                            (4, IonValue::Symbol(u64::from(c_sym))),
                                            (403, IonValue::Int(s_idx)),
                                        ]),
                                    ));
                                    let mut style_events = build_style_events(
                                        p_idx,
                                        &cell.links,
                                        &mut sym_alloc,
                                        &mut get_or_create_anchor,
                                    );
                                    for sp in &cell.style_spans {
                                        if sp.len > 0
                                            && (sp.dir.is_some() || sp.font_family.is_some())
                                        {
                                            let (dir, mode) = match sp.dir {
                                                Some((d, m)) => (Some(d), m),
                                                None => (None, BidiMode::Normal),
                                            };
                                            let sp_sym = get_or_alloc_style(
                                                StyleKey {
                                                    dir,
                                                    mode,
                                                    font_family: sp.font_family.clone(),
                                                    is_block: false,
                                                },
                                                &mut sym_alloc,
                                            );
                                            style_events.push(IonValue::Struct(vec![
                                                (143, IonValue::Int(sp.start as i64)),
                                                (144, IonValue::Int(sp.len as i64)),
                                                (157, IonValue::Symbol(u64::from(sp_sym))),
                                            ]));
                                        }
                                    }
                                    if !style_events.is_empty() {
                                        c_fields.push((142, IonValue::List(style_events)));
                                    }
                                }
                                cell_vals.push(IonValue::Struct(c_fields));
                            }
                            row_vals.push(IonValue::Struct(vec![
                                (155, IonValue::Int(row_eid)),
                                (159, IonValue::Symbol(279)),
                                (146, IonValue::List(cell_vals)),
                            ]));
                        }
                        story_blocks.push(IonValue::Struct(vec![
                            (155, IonValue::Int(table_eid)),
                            (159, IonValue::Symbol(278)),
                            (146, IonValue::List(row_vals)),
                        ]));
                    }
                    _ => unreachable!("mismatched block and EID assignment"),
                }
            }

            sec_pos_map.push(IonValue::Struct(vec![
                (181, IonValue::List(contains_ids)),
                (174, IonValue::Symbol(u64::from(sec_s))),
            ]));

            let mut page_tpl_fields = vec![
                (155, IonValue::Int(sec_page_eid)),
                (176, IonValue::Symbol(u64::from(story_s))),
                (159, IonValue::Symbol(269)),
            ];
            if psec.dir.is_some() || psec.font_family.is_some() {
                let sec_style_sym = get_or_alloc_style(
                    StyleKey {
                        dir: psec.dir,
                        mode: BidiMode::Normal,
                        font_family: psec.font_family.clone(),
                        is_block: false,
                    },
                    &mut sym_alloc,
                );
                page_tpl_fields.push((157, IonValue::Symbol(u64::from(sec_style_sym))));
            }
            section_entities.push((
                sec_s,
                IonValue::Struct(vec![
                    (174, IonValue::Symbol(u64::from(sec_s))),
                    (141, IonValue::List(vec![IonValue::Struct(page_tpl_fields)])),
                ]),
            ));

            storyline_entities.push((
                story_s,
                IonValue::Struct(vec![
                    (176, IonValue::Symbol(u64::from(story_s))),
                    (146, IonValue::List(story_blocks)),
                ]),
            ));
        }

        if let Some(last_sym) = curr_content_sym.take() {
            content_chunks.push((last_sym, curr_content_strings));
        }

        pos_id_map.push(IonValue::Struct(vec![
            (184, IonValue::Int(running_pid)),
            (185, IonValue::Int(0)),
        ]));

        let max_sym_id = sym_alloc.max_id();

        let mut entries: Vec<KfxIndexEntry> = Vec::new();
        let mut payload: Vec<u8> = Vec::new();

        // 1. $585 content_features
        let make_feature = |ns: &str, key: &str, maj: i64| {
            IonValue::Struct(vec![
                (586, IonValue::String(ns.to_string())),
                (492, IonValue::String(key.to_string())),
                (
                    589,
                    IonValue::Struct(vec![(
                        5,
                        IonValue::Struct(vec![(587, IonValue::Int(maj)), (588, IonValue::Int(0))]),
                    )]),
                ),
            ])
        };
        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            SYM_CONTENT_FEATURES,
            IonValue::Struct(vec![(
                590,
                IonValue::List(vec![
                    make_feature("com.amazon.yjconversion", "reflow-style", 1),
                    make_feature("SDK.Marker", "CanonicalFormat", 1),
                ]),
            )]),
        );

        // 2. $490 book_metadata
        let kv_str = |k: &str, v: &str| {
            IonValue::Struct(vec![
                (492, IonValue::String(k.to_string())),
                (307, IonValue::String(v.to_string())),
            ])
        };
        let kv_bool = |k: &str, v: bool| {
            IonValue::Struct(vec![
                (492, IonValue::String(k.to_string())),
                (307, IonValue::Bool(v)),
            ])
        };
        let mut title_meta = vec![
            kv_str("ASIN", &asin),
            kv_str("asset_id", &container_id),
            kv_str("author", author),
            kv_str("book_id", &book_id),
            kv_str("cde_content_type", "PDOC"),
            kv_str("content_id", &asin),
            kv_bool("is_sample", false),
            kv_str("language", lang),
            kv_bool("override_kindle_font", false),
            kv_str("title", title),
        ];
        if let Some(cov_idx) = cover_res_idx {
            title_meta.push(kv_str("cover_image", &format!("e{cov_idx}")));
        }
        if let Some(pub_name) = meta
            .publishers
            .first()
            .map(|s| s.trim())
            .filter(|s| !s.is_empty())
        {
            title_meta.push(kv_str("publisher", pub_name));
        }
        if let Some(desc) = meta
            .description
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
        {
            title_meta.push(kv_str("description", desc));
        }

        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            SYM_BOOK_METADATA,
            IonValue::Struct(vec![(
                491,
                IonValue::List(vec![
                    IonValue::Struct(vec![
                        (495, IonValue::String("kindle_audit_metadata".to_string())),
                        (
                            258,
                            IonValue::List(vec![
                                kv_str("file_creator", "KPR"),
                                kv_str("creator_version", "3.80.0"),
                            ]),
                        ),
                    ]),
                    IonValue::Struct(vec![
                        (495, IonValue::String("kindle_title_metadata".to_string())),
                        (258, IonValue::List(title_meta)),
                    ]),
                    IonValue::Struct(vec![
                        (495, IonValue::String("kindle_ebook_metadata".to_string())),
                        (
                            258,
                            IonValue::List(vec![
                                kv_str("selection", "enabled"),
                                kv_str("nested_span", "enabled"),
                            ]),
                        ),
                    ]),
                    IonValue::Struct(vec![
                        (
                            495,
                            IonValue::String("kindle_capability_metadata".to_string()),
                        ),
                        (258, IonValue::List(Vec::new())),
                    ]),
                ]),
            )]),
        );

        let sec_sym_list: Vec<IonValue> = sec_syms
            .iter()
            .map(|(sec_s, _)| IonValue::Symbol(u64::from(*sec_s)))
            .collect();
        let reading_orders = IonValue::List(vec![IonValue::Struct(vec![
            (178, IonValue::Symbol(351)),
            (170, IonValue::List(sec_sym_list)),
        ])]);

        // 3. $258 metadata
        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            SYM_METADATA_RECORD,
            IonValue::Struct(vec![(169, reading_orders.clone())]),
        );

        // 4. $538 document_data
        let direction_sym = if meta.direction == PageProgressionDirection::Rtl {
            375u64
        } else {
            376u64
        };
        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            SYM_DOCUMENT_DATA,
            IonValue::Struct(vec![
                (560, IonValue::Symbol(557)),
                (192, IonValue::Symbol(direction_sym)),
                (112, IonValue::Symbol(383)),
                (
                    16,
                    IonValue::Struct(vec![
                        (307, IonValue::Decimal(vec![0x80, 0x01])),
                        (306, IonValue::Symbol(308)),
                    ]),
                ),
                (436, IonValue::Symbol(441)),
                (8, IonValue::Int(i64::from(max_sym_id))),
                (
                    42,
                    IonValue::Struct(vec![
                        (307, IonValue::Decimal(vec![0xC1, 0x0C])),
                        (306, IonValue::Symbol(308)),
                    ]),
                ),
                (477, IonValue::Symbol(56)),
                (169, reading_orders),
            ]),
        );

        // 5. $389 book_navigation
        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            SYM_NAVIGATION_TOC,
            IonValue::List(vec![IonValue::Struct(vec![
                (178, IonValue::Symbol(351)),
                (392, IonValue::List(nav_containers)),
            ])]),
        );

        // 6. Sections ($260), Storylines ($259), Content ($145)
        for (sec_s, val) in section_entities {
            push_ion_entity(&mut entries, &mut payload, sec_s, SYM_SECTION_BLOCK, val);
        }
        for (story_s, val) in storyline_entities {
            push_ion_entity(
                &mut entries,
                &mut payload,
                story_s,
                SYM_STORYLINE_FRAGMENT,
                val,
            );
        }
        for (c_sym, strings) in &content_chunks {
            push_ion_entity(
                &mut entries,
                &mut payload,
                *c_sym,
                SYM_CONTENT_BODY,
                IonValue::Struct(vec![
                    (4, IonValue::Symbol(u64::from(*c_sym))),
                    (
                        146,
                        IonValue::List(strings.iter().cloned().map(IonValue::String).collect()),
                    ),
                ]),
            );
        }

        // 7. Embedded images ($164 external_resource & $417 bcRawMedia)
        for (i, img) in images.iter().enumerate() {
            let (e_sym, rsrc_sym, rsrc_name) = &img_syms[i];
            let mut ext_fields = Vec::new();
            if let Some(fmt_sym) = img.format_sym {
                ext_fields.push((161, IonValue::Symbol(u64::from(fmt_sym))));
            }
            ext_fields.push((162, IonValue::String(img.mime.clone())));
            ext_fields.push((165, IonValue::String(rsrc_name.clone())));
            ext_fields.push((175, IonValue::Symbol(u64::from(*e_sym))));
            if img.width > 0 && img.height > 0 {
                ext_fields.push((422, IonValue::Int(i64::from(img.width))));
                ext_fields.push((423, IonValue::Int(i64::from(img.height))));
            }
            push_ion_entity(
                &mut entries,
                &mut payload,
                *e_sym,
                164,
                IonValue::Struct(ext_fields),
            );
            push_raw_entity(&mut entries, &mut payload, *rsrc_sym, 417, &img.data);
        }

        // 7b. Embedded fonts ($262 font & $418 bcRawFont)
        for (i, font) in fonts.iter().enumerate() {
            let (f_sym, rsrc_sym) = font_syms[i];
            push_ion_entity(
                &mut entries,
                &mut payload,
                f_sym,
                262,
                IonValue::Struct(vec![
                    (11, IonValue::String(font.family.clone())),
                    (12, IonValue::Symbol(u64::from(font.style_sym))),
                    (13, IonValue::Symbol(u64::from(font.weight_sym))),
                    (165, IonValue::String(font.location.clone())),
                ]),
            );
            push_raw_entity(&mut entries, &mut payload, rsrc_sym, 418, &font.data);
        }

        // 8. Anchors ($266)
        for (a_sym, val) in &anchor_entities {
            push_ion_entity(&mut entries, &mut payload, *a_sym, 266, val.clone());
        }

        // 9. $157 style
        for (key, style_sym) in &style_list {
            let mut s_fields = Vec::new();
            if key.is_block && key.dir.is_none() {
                s_fields.push((
                    42,
                    IonValue::Struct(vec![
                        (307, IonValue::Decimal(vec![0x80, 0x01])),
                        (306, IonValue::Symbol(310)),
                    ]),
                ));
            }
            s_fields.push((173, IonValue::Symbol(u64::from(*style_sym))));
            if let Some(dir) = key.dir {
                let dir_val = match dir {
                    BidiDir::Rtl => 375u64,
                    BidiDir::Ltr => 376u64,
                };
                s_fields.push((682, IonValue::Symbol(dir_val)));
                match key.mode {
                    BidiMode::Normal => {}
                    BidiMode::Isolate => s_fields.push((674, IonValue::Symbol(676))),
                    BidiMode::Override => s_fields.push((674, IonValue::Symbol(677))),
                }
            }
            if let Some(ff) = &key.font_family {
                s_fields.push((11, IonValue::String(ff.clone())));
            }
            push_ion_entity(
                &mut entries,
                &mut payload,
                *style_sym,
                157,
                IonValue::Struct(s_fields),
            );
        }

        // 10. $264 section_position_id_map, $265 position_id_map, $550 location_map, $395 resource_path
        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            264,
            IonValue::List(sec_pos_map),
        );
        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            265,
            IonValue::List(pos_id_map),
        );
        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            550,
            IonValue::List(vec![IonValue::Struct(vec![(
                182,
                IonValue::List(loc_items),
            )])]),
        );
        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            395,
            IonValue::Struct(vec![(247, IonValue::List(Vec::new()))]),
        );

        // 11. $419 container_entity_map
        let mut all_custom_eids = Vec::new();
        for (sec_s, story_s) in &sec_syms {
            all_custom_eids.push(IonValue::Symbol(u64::from(*sec_s)));
            all_custom_eids.push(IonValue::Symbol(u64::from(*story_s)));
        }
        for (c_sym, _) in &content_chunks {
            all_custom_eids.push(IonValue::Symbol(u64::from(*c_sym)));
        }
        for (e_sym, rsrc_sym, _) in &img_syms {
            all_custom_eids.push(IonValue::Symbol(u64::from(*e_sym)));
            all_custom_eids.push(IonValue::Symbol(u64::from(*rsrc_sym)));
        }
        for &(f_sym, rsrc_sym) in &font_syms {
            all_custom_eids.push(IonValue::Symbol(u64::from(f_sym)));
            all_custom_eids.push(IonValue::Symbol(u64::from(rsrc_sym)));
        }
        for (a_sym, _) in &anchor_entities {
            all_custom_eids.push(IonValue::Symbol(u64::from(*a_sym)));
        }
        for &(_, style_sym) in &style_list {
            all_custom_eids.push(IonValue::Symbol(u64::from(style_sym)));
        }

        push_ion_entity(
            &mut entries,
            &mut payload,
            SYM_NULL_EID,
            419,
            IonValue::Struct(vec![(
                252,
                IonValue::List(vec![IonValue::Struct(vec![
                    (155, IonValue::String(container_id.clone())),
                    (181, IonValue::List(all_custom_eids)),
                ])]),
            )]),
        );

        // Build header components: index_table, doc_symbol, format_capabilities, container_info, kfxgen_info
        let index_table_offset = KFX_HEADER_LEN;
        let index_table_length = entries.len() * 24;

        let doc_symbol_bytes = encode_stream(&[IonValue::Annotated(
            vec![3],
            Box::new(IonValue::Struct(vec![
                (8, IonValue::Int(i64::from(max_sym_id))),
                (
                    6,
                    IonValue::List(vec![IonValue::Struct(vec![
                        (4, IonValue::String("YJ_symbols".to_string())),
                        (5, IonValue::Int(10)),
                        (8, IonValue::Int(i64::from(YJ_MAX_ID))),
                    ])]),
                ),
                (
                    7,
                    IonValue::List(
                        sym_alloc
                            .symbols
                            .into_iter()
                            .map(IonValue::String)
                            .collect(),
                    ),
                ),
            ])),
        )]);

        let fcap_bytes = encode_stream(&[IonValue::Annotated(
            vec![593],
            Box::new(IonValue::List(vec![IonValue::Struct(vec![
                (492, IonValue::String("kfxgen.textBlock".to_string())),
                (5, IonValue::Int(1)),
            ])])),
        )]);

        let doc_symbol_offset = index_table_offset + index_table_length;
        let doc_symbol_length = doc_symbol_bytes.len();
        let fcap_offset = doc_symbol_offset + doc_symbol_length;
        let fcap_length = fcap_bytes.len();
        let info_offset = fcap_offset + fcap_length;

        let info_bytes = encode_stream(&[IonValue::Struct(vec![
            (409, IonValue::String(container_id.clone())),
            (410, IonValue::Int(0)),
            (411, IonValue::Int(0)),
            (
                SYM_INDEX_TABLE_OFFSET as u64,
                IonValue::Int(index_table_offset as i64),
            ),
            (
                SYM_INDEX_TABLE_LENGTH as u64,
                IonValue::Int(index_table_length as i64),
            ),
            (
                SYM_DOC_SYMBOL_OFFSET as u64,
                IonValue::Int(doc_symbol_offset as i64),
            ),
            (
                SYM_DOC_SYMBOL_LENGTH as u64,
                IonValue::Int(doc_symbol_length as i64),
            ),
            (412, IonValue::Int(4096)),
            (594, IonValue::Int(fcap_offset as i64)),
            (595, IonValue::Int(fcap_length as i64)),
        ])]);

        let mut sha1 = Sha1::new();
        sha1.update(&payload);
        let payload_sha1_hex = sha1.digest().to_string();
        let kfxgen_trailer = format!(
            "[{{key:\"kfxgen_package_version\",value:\"\"}},{{key:\"kfxgen_application_version\",value:\"ebook-rs\"}},{{key:\"kfxgen_payload_sha1\",value:\"{payload_sha1_hex}\"}},{{key:\"kfxgen_acr\",value:\"{container_id}\"}}]"
        );

        let header_len = info_offset + info_bytes.len() + kfxgen_trailer.len();
        let mut out = Vec::with_capacity(header_len + payload.len());
        out.extend_from_slice(KFX_MAGIC_CONT);
        out.extend_from_slice(&2u16.to_le_bytes());
        out.extend_from_slice(&(header_len as u32).to_le_bytes());
        out.extend_from_slice(&(info_offset as u32).to_le_bytes());
        out.extend_from_slice(&(info_bytes.len() as u32).to_le_bytes());

        for entry in &entries {
            out.extend_from_slice(&entry.entity_id.to_le_bytes());
            out.extend_from_slice(&entry.type_id.to_le_bytes());
            out.extend_from_slice(&entry.offset.to_le_bytes());
            out.extend_from_slice(&entry.length.to_le_bytes());
        }

        out.extend_from_slice(&doc_symbol_bytes);
        out.extend_from_slice(&fcap_bytes);
        out.extend_from_slice(&info_bytes);
        out.extend_from_slice(kfxgen_trailer.as_bytes());
        debug_assert_eq!(out.len(), header_len);
        out.extend_from_slice(&payload);

        Ok(out)
    }
}

enum AssignedBlockEids {
    Single(i64),
    Table {
        table_eid: i64,
        rows: Vec<(i64, Vec<i64>)>,
    },
}

enum ResolvedHref {
    External(String),
    Internal(i64, i64),
}

fn build_style_events(
    from_psec: usize,
    links: &[LinkSpan],
    sym_alloc: &mut SymbolAlloc,
    get_or_create_anchor: &mut impl FnMut(usize, &str, &mut SymbolAlloc) -> Option<u32>,
) -> Vec<IonValue> {
    let mut events = Vec::new();
    for link in links {
        if link.len == 0 {
            continue;
        }
        if let Some(a_sym) = get_or_create_anchor(from_psec, &link.href, sym_alloc) {
            events.push(IonValue::Struct(vec![
                (143, IonValue::Int(link.start as i64)),
                (144, IonValue::Int(link.len as i64)),
                (179, IonValue::Symbol(u64::from(a_sym))),
            ]));
        }
    }
    events
}

fn build_toc_nav_units(
    points: &[NavPoint],
    resolve_target: &impl Fn(&NavPoint) -> (i64, i64),
) -> Vec<IonValue> {
    let mut out = Vec::new();
    for pt in points {
        let label = pt.label.trim();
        let label = if label.is_empty() {
            "Section".to_string()
        } else {
            label.to_string()
        };
        let (eid, offset) = resolve_target(pt);
        let mut fields = vec![
            (241, IonValue::Struct(vec![(244, IonValue::String(label))])),
            (
                246,
                IonValue::Struct(vec![
                    (155, IonValue::Int(eid)),
                    (143, IonValue::Int(offset)),
                ]),
            ),
        ];
        if !pt.subitems.is_empty() {
            let children = build_toc_nav_units(&pt.subitems, resolve_target);
            if !children.is_empty() {
                fields.push((247, IonValue::List(children)));
            }
        }
        out.push(IonValue::Annotated(
            vec![393],
            Box::new(IonValue::Struct(fields)),
        ));
    }
    out
}

fn compute_publication_ids(
    book: &Book,
    title: &str,
    author: &str,
    lang: &str,
) -> (String, String, String) {
    let meta = book.metadata();
    let feed = |sha: &mut Sha1, domain: &[u8]| {
        sha.update(domain);
        if let Some(id) = &meta.identifier {
            sha.update(id.as_bytes());
        }
        sha.update(b"\x00");
        sha.update(title.as_bytes());
        sha.update(b"\x00");
        sha.update(author.as_bytes());
        sha.update(b"\x00");
        sha.update(lang.as_bytes());
        sha.update(b"\x00");
        for c in &meta.creators {
            sha.update(c.as_bytes());
            sha.update(b"\x01");
        }
        for p in &meta.publishers {
            sha.update(p.as_bytes());
            sha.update(b"\x01");
        }
        sha.update(match meta.direction {
            PageProgressionDirection::Rtl => b"rtl",
            PageProgressionDirection::Ltr => b"ltr",
            PageProgressionDirection::Default => b"def",
        });
        for idx in 0..book.spine().len() {
            if let Ok(sec) = book.section(idx) {
                sha.update(sec.full_path.as_bytes());
                sha.update(b"\x02");
                sha.update(sec.raw_html.as_bytes());
                sha.update(b"\x02");
                sha.update(sec.plain_text.as_bytes());
                sha.update(b"\x03");
            }
        }
    };

    let mut s1 = Sha1::new();
    feed(&mut s1, b"ebook-rs-kfx-id-v1-a:");
    let h1 = s1.digest().to_string();

    let mut s2 = Sha1::new();
    feed(&mut s2, b"ebook-rs-kfx-id-v1-b:");
    let h2 = s2.digest().to_string();

    let hex_lower = format!("{h1}{h2}");
    let hex_upper = hex_lower.to_ascii_uppercase();

    let asin = format!("B0{}", &hex_upper[..30]);
    let container_id = format!("CR!{}", &hex_upper[30..58]);
    let book_id = format!("ebookrs_{}", &hex_lower[..24]);
    (container_id, asin, book_id)
}

fn normalize_href_path(path: &str) -> String {
    let no_frag = path.split('#').next().unwrap_or(path);
    let no_query = no_frag.split('?').next().unwrap_or(no_frag);
    let slash_norm = no_query.replace('\\', "/");
    let mut parts: Vec<&str> = Vec::new();
    for seg in slash_norm.split('/') {
        match seg {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            other => parts.push(other),
        }
    }
    parts.join("/")
}

fn push_ion_entity(
    entries: &mut Vec<KfxIndexEntry>,
    payload: &mut Vec<u8>,
    entity_id: u32,
    type_id: u32,
    val: IonValue,
) {
    let ion_bytes = encode_stream(&[val]);
    let offset = payload.len() as u64;
    let length = (ENTY_PREAMBLE.len() + ion_bytes.len()) as u64;
    payload.extend_from_slice(&ENTY_PREAMBLE);
    payload.extend_from_slice(&ion_bytes);
    entries.push(KfxIndexEntry {
        entity_id,
        type_id,
        offset,
        length,
    });
}

fn push_raw_entity(
    entries: &mut Vec<KfxIndexEntry>,
    payload: &mut Vec<u8>,
    entity_id: u32,
    type_id: u32,
    raw_bytes: &[u8],
) {
    let offset = payload.len() as u64;
    let length = (ENTY_PREAMBLE.len() + raw_bytes.len()) as u64;
    payload.extend_from_slice(&ENTY_PREAMBLE);
    payload.extend_from_slice(raw_bytes);
    entries.push(KfxIndexEntry {
        entity_id,
        type_id,
        offset,
        length,
    });
}

fn is_skipped_tag(tag: &str) -> bool {
    matches!(
        tag,
        "head" | "script" | "style" | "noscript" | "title" | "meta" | "link" | "template"
    )
}

fn is_block_tag(tag: &str) -> bool {
    matches!(
        tag,
        "p" | "h1"
            | "h2"
            | "h3"
            | "h4"
            | "h5"
            | "h6"
            | "div"
            | "section"
            | "article"
            | "aside"
            | "header"
            | "footer"
            | "main"
            | "nav"
            | "blockquote"
            | "pre"
            | "figure"
            | "figcaption"
            | "li"
            | "dt"
            | "dd"
            | "address"
            | "center"
            | "ul"
            | "ol"
            | "dl"
            | "body"
            | "html"
    )
}

fn get_attr_ci<'a>(
    attrs: &'a ahash::AHashMap<compact_str::CompactString, compact_str::CompactString>,
    key: &str,
) -> Option<&'a str> {
    if let Some(v) = attrs.get(key) {
        return Some(v.as_str());
    }
    attrs
        .iter()
        .find(|(k, _)| k.eq_ignore_ascii_case(key))
        .map(|(_, v)| v.as_str())
}

fn push_elem_ids(
    attrs: &ahash::AHashMap<compact_str::CompactString, compact_str::CompactString>,
    pending_ids: &mut Vec<String>,
) {
    for key in ["id", "name"] {
        if let Some(val) = get_attr_ci(attrs, key) {
            let decoded = decode_html_entities(val.trim());
            if !decoded.is_empty() && !pending_ids.contains(&decoded) {
                pending_ids.push(decoded);
            }
        }
    }
}

fn parse_bidi_dir(val: &str) -> Option<BidiDir> {
    match val.trim().to_ascii_lowercase().as_str() {
        "rtl" => Some(BidiDir::Rtl),
        "ltr" => Some(BidiDir::Ltr),
        _ => None,
    }
}

fn extract_section_dir_and_font(
    nodes: &[DomNode],
    css_rules: &[FontFamilyRule],
) -> (Option<BidiDir>, Option<String>) {
    let mut ancestors: Vec<&DomNode> = Vec::new();
    let mut html_dir = None;
    let mut body_dir = None;
    let mut html_font: Option<String> = None;
    let mut body_font: Option<String> = None;

    for node in nodes {
        if let DomNode::Element {
            tag_name,
            attributes,
            children,
        } = node
        {
            let tag = tag_name.to_ascii_lowercase();
            if tag == "html" {
                html_dir = get_attr_ci(attributes, "dir").and_then(parse_bidi_dir);
                html_font = resolve_element_font_family(node, &ancestors, css_rules, None);
                ancestors.push(node);
                for child in children {
                    if let DomNode::Element {
                        tag_name: c_tag,
                        attributes: c_attrs,
                        ..
                    } = child
                        && c_tag.eq_ignore_ascii_case("body")
                    {
                        body_dir = get_attr_ci(c_attrs, "dir").and_then(parse_bidi_dir);
                        body_font = resolve_element_font_family(
                            child,
                            &ancestors,
                            css_rules,
                            html_font.as_deref(),
                        );
                    }
                }
                ancestors.pop();
            } else if tag == "body" {
                body_dir = get_attr_ci(attributes, "dir").and_then(parse_bidi_dir);
                body_font = resolve_element_font_family(node, &ancestors, css_rules, None);
            }
        }
    }
    (body_dir.or(html_dir), body_font.or(html_font))
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal KFX block extractor carries mutable output and ID/resource registries"
)]
fn extract_blocks_from_nodes<'a>(
    nodes: &'a [DomNode],
    sec_dir: &str,
    img_collector: &mut ImageCollector<'_>,
    blocks: &mut Vec<ParsedBlock>,
    pending_ids: &mut Vec<String>,
    active_href: Option<&str>,
    block_dir: Option<BidiDir>,
    block_font: Option<&str>,
    in_pre: bool,
    css_rules: &[FontFamilyRule],
    ancestors: &mut Vec<&'a DomNode>,
) {
    let mut acc = InlineAcc::new();
    walk_nodes_into(
        nodes,
        sec_dir,
        img_collector,
        blocks,
        &mut acc,
        pending_ids,
        active_href,
        block_dir,
        block_font,
        block_font,
        in_pre,
        css_rules,
        ancestors,
    );
    if !acc.is_empty()
        && let Some(tb) = acc.take(pending_ids, block_dir, block_font)
    {
        blocks.push(ParsedBlock::Text(tb));
    }
}

#[expect(
    clippy::too_many_arguments,
    reason = "internal KFX tree walker carries mutable output and ID/resource registries"
)]
fn walk_nodes_into<'a>(
    nodes: &'a [DomNode],
    sec_dir: &str,
    img_collector: &mut ImageCollector<'_>,
    blocks: &mut Vec<ParsedBlock>,
    acc: &mut InlineAcc,
    pending_ids: &mut Vec<String>,
    active_href: Option<&str>,
    block_dir: Option<BidiDir>,
    block_font: Option<&str>,
    inline_font: Option<&str>,
    in_pre: bool,
    css_rules: &[FontFamilyRule],
    ancestors: &mut Vec<&'a DomNode>,
) {
    for node in nodes {
        match node {
            DomNode::Comment(_) => {}
            DomNode::Text(t) => {
                acc.push_text(t, in_pre);
            }
            DomNode::Element {
                tag_name,
                attributes,
                children,
            } => {
                let tag = tag_name.to_ascii_lowercase();
                if is_skipped_tag(&tag) {
                    continue;
                }

                if tag == "img" || tag == "image" {
                    if !acc.is_empty()
                        && let Some(tb) = acc.take(pending_ids, block_dir, block_font)
                    {
                        blocks.push(ParsedBlock::Text(tb));
                    }
                    push_elem_ids(attributes, pending_ids);
                    let src = get_attr_ci(attributes, "src")
                        .or_else(|| get_attr_ci(attributes, "xlink:href"))
                        .or_else(|| get_attr_ci(attributes, "href"));
                    if let Some(src_val) = src
                        && let Some(res_idx) = img_collector.collect(sec_dir, src_val)
                    {
                        let alt = get_attr_ci(attributes, "alt")
                            .map(|a| decode_html_entities(a.trim()))
                            .unwrap_or_default();
                        blocks.push(ParsedBlock::Image(ImageBlockData {
                            res_idx,
                            alt,
                            href: active_href.map(ToOwned::to_owned),
                            ids: std::mem::take(pending_ids),
                        }));
                    }
                    continue;
                }

                if tag == "video"
                    && let Some(poster) = get_attr_ci(attributes, "poster")
                {
                    let _ = img_collector.collect(sec_dir, poster);
                }

                if tag == "table" {
                    if !acc.is_empty()
                        && let Some(tb) = acc.take(pending_ids, block_dir, block_font)
                    {
                        blocks.push(ParsedBlock::Text(tb));
                    }
                    push_elem_ids(attributes, pending_ids);
                    let table_ids = std::mem::take(pending_ids);
                    let table_dir = get_attr_ci(attributes, "dir")
                        .and_then(parse_bidi_dir)
                        .or(block_dir);
                    let table_font =
                        resolve_element_font_family(node, ancestors, css_rules, block_font);
                    let mut rows = Vec::new();
                    ancestors.push(node);
                    collect_table_rows(
                        children,
                        &mut rows,
                        table_dir,
                        table_font.as_deref(),
                        css_rules,
                        ancestors,
                    );
                    ancestors.pop();
                    if !rows.is_empty() {
                        blocks.push(ParsedBlock::Table {
                            rows,
                            ids: table_ids,
                        });
                    }
                    continue;
                }

                if tag == "br" {
                    if !acc.is_empty() {
                        acc.push_newline();
                    }
                    continue;
                }

                if is_block_tag(&tag) {
                    if !acc.is_empty()
                        && let Some(tb) = acc.take(pending_ids, block_dir, block_font)
                    {
                        blocks.push(ParsedBlock::Text(tb));
                    }
                    push_elem_ids(attributes, pending_ids);
                    let child_pre = in_pre || tag == "pre";
                    let child_dir = get_attr_ci(attributes, "dir")
                        .and_then(parse_bidi_dir)
                        .or(block_dir);
                    let child_font =
                        resolve_element_font_family(node, ancestors, css_rules, block_font);
                    ancestors.push(node);
                    extract_blocks_from_nodes(
                        children,
                        sec_dir,
                        img_collector,
                        blocks,
                        pending_ids,
                        active_href,
                        child_dir,
                        child_font.as_deref(),
                        child_pre,
                        css_rules,
                        ancestors,
                    );
                    ancestors.pop();
                    continue;
                }

                // Inline element (a, span, bdi, bdo, em, strong, svg, etc.)
                for key in ["id", "name"] {
                    if let Some(val) = get_attr_ci(attributes, key) {
                        let decoded = decode_html_entities(val.trim());
                        if !decoded.is_empty() {
                            if acc.is_empty() {
                                if !pending_ids.contains(&decoded) {
                                    pending_ids.push(decoded);
                                }
                            } else {
                                acc.record_id(&decoded);
                            }
                        }
                    }
                }

                let inline_dir = get_attr_ci(attributes, "dir").and_then(parse_bidi_dir);
                let bidi_mode = match tag.as_str() {
                    "bdo" => BidiMode::Override,
                    "bdi" => BidiMode::Isolate,
                    _ => BidiMode::Normal,
                };
                let elem_font =
                    resolve_element_font_family(node, ancestors, css_rules, inline_font);
                let span_font = if elem_font.as_deref() != inline_font {
                    elem_font.clone()
                } else {
                    None
                };
                let link_href = if tag == "a" {
                    get_attr_ci(attributes, "href")
                        .map(|h| decode_html_entities(h.trim()))
                        .filter(|h| !h.is_empty())
                } else {
                    None
                };

                let child_href = link_href.as_deref().or(active_href);
                let start = acc.char_len;
                ancestors.push(node);
                walk_nodes_into(
                    children,
                    sec_dir,
                    img_collector,
                    blocks,
                    acc,
                    pending_ids,
                    child_href,
                    block_dir,
                    block_font,
                    elem_font.as_deref(),
                    in_pre,
                    css_rules,
                    ancestors,
                );
                ancestors.pop();
                let end = acc.char_len;
                if end > start {
                    if let Some(href) = link_href {
                        acc.links.push(LinkSpan {
                            start,
                            len: end - start,
                            href,
                        });
                    }
                    if inline_dir.is_some() || span_font.is_some() {
                        acc.style_spans.push(InlineStyleSpan {
                            start,
                            len: end - start,
                            dir: inline_dir.map(|d| (d, bidi_mode)),
                            font_family: span_font,
                        });
                    }
                }
            }
        }
    }
}

fn collect_table_rows<'a>(
    nodes: &'a [DomNode],
    rows: &mut Vec<RowData>,
    inherited_dir: Option<BidiDir>,
    inherited_font: Option<&str>,
    css_rules: &[FontFamilyRule],
    ancestors: &mut Vec<&'a DomNode>,
) {
    for node in nodes {
        let DomNode::Element {
            tag_name,
            attributes,
            children,
        } = node
        else {
            continue;
        };
        let tag = tag_name.to_ascii_lowercase();
        if tag == "tr" {
            let mut row_ids = Vec::new();
            push_elem_ids(attributes, &mut row_ids);
            let row_dir = get_attr_ci(attributes, "dir")
                .and_then(parse_bidi_dir)
                .or(inherited_dir);
            let row_font = resolve_element_font_family(node, ancestors, css_rules, inherited_font);
            let mut cells = Vec::new();
            ancestors.push(node);
            for cell_node in children {
                let DomNode::Element {
                    tag_name: c_tag_name,
                    attributes: c_attrs,
                    children: c_children,
                } = cell_node
                else {
                    continue;
                };
                let c_tag = c_tag_name.to_ascii_lowercase();
                if c_tag != "td" && c_tag != "th" {
                    continue;
                }
                let mut cell_ids = Vec::new();
                push_elem_ids(c_attrs, &mut cell_ids);
                let cell_dir = get_attr_ci(c_attrs, "dir")
                    .and_then(parse_bidi_dir)
                    .or(row_dir);
                let cell_font = resolve_element_font_family(
                    cell_node,
                    ancestors,
                    css_rules,
                    row_font.as_deref(),
                );
                let colspan = get_attr_ci(c_attrs, "colspan")
                    .and_then(|v| v.trim().parse::<i64>().ok())
                    .filter(|&n| n > 1)
                    .unwrap_or(1);
                let rowspan = get_attr_ci(c_attrs, "rowspan")
                    .and_then(|v| v.trim().parse::<i64>().ok())
                    .filter(|&n| n > 1)
                    .unwrap_or(1);

                let mut acc = InlineAcc::new();
                ancestors.push(cell_node);
                collect_cell_inline(
                    c_children,
                    &mut acc,
                    &mut cell_ids,
                    cell_font.as_deref(),
                    css_rules,
                    ancestors,
                );
                ancestors.pop();
                let (text, links, style_spans, inline_ids) =
                    match acc.take(&mut cell_ids, cell_dir, cell_font.as_deref()) {
                        Some(tb) => (tb.text, tb.links, tb.style_spans, tb.inline_ids),
                        None => (String::new(), Vec::new(), Vec::new(), Vec::new()),
                    };
                cells.push(CellData {
                    text,
                    links,
                    style_spans,
                    dir: cell_dir,
                    font_family: cell_font,
                    inline_ids,
                    ids: cell_ids,
                    colspan,
                    rowspan,
                });
            }
            ancestors.pop();
            if !cells.is_empty() {
                rows.push(RowData {
                    cells,
                    ids: row_ids,
                });
            }
        } else if matches!(
            tag.as_str(),
            "thead" | "tbody" | "tfoot" | "colgroup" | "caption"
        ) {
            let group_dir = get_attr_ci(attributes, "dir")
                .and_then(parse_bidi_dir)
                .or(inherited_dir);
            let group_font =
                resolve_element_font_family(node, ancestors, css_rules, inherited_font);
            ancestors.push(node);
            collect_table_rows(
                children,
                rows,
                group_dir,
                group_font.as_deref(),
                css_rules,
                ancestors,
            );
            ancestors.pop();
        }
    }
}

fn collect_cell_inline<'a>(
    nodes: &'a [DomNode],
    acc: &mut InlineAcc,
    cell_ids: &mut Vec<String>,
    inline_font: Option<&str>,
    css_rules: &[FontFamilyRule],
    ancestors: &mut Vec<&'a DomNode>,
) {
    for node in nodes {
        match node {
            DomNode::Comment(_) => {}
            DomNode::Text(t) => acc.push_text(t, false),
            DomNode::Element {
                tag_name,
                attributes,
                children,
            } => {
                let tag = tag_name.to_ascii_lowercase();
                if is_skipped_tag(&tag) {
                    continue;
                }
                for key in ["id", "name"] {
                    if let Some(val) = get_attr_ci(attributes, key) {
                        let decoded = decode_html_entities(val.trim());
                        if !decoded.is_empty() {
                            if acc.is_empty() {
                                if !cell_ids.contains(&decoded) {
                                    cell_ids.push(decoded);
                                }
                            } else {
                                acc.record_id(&decoded);
                            }
                        }
                    }
                }
                if tag == "br" {
                    acc.push_newline();
                    continue;
                }
                if is_block_tag(&tag) && !acc.is_empty() {
                    acc.push_newline();
                }
                let inline_dir = get_attr_ci(attributes, "dir").and_then(parse_bidi_dir);
                let bidi_mode = match tag.as_str() {
                    "bdo" => BidiMode::Override,
                    "bdi" => BidiMode::Isolate,
                    _ => BidiMode::Normal,
                };
                let elem_font =
                    resolve_element_font_family(node, ancestors, css_rules, inline_font);
                let span_font = if elem_font.as_deref() != inline_font {
                    elem_font.clone()
                } else {
                    None
                };
                let link_href = if tag == "a" {
                    get_attr_ci(attributes, "href")
                        .map(|h| decode_html_entities(h.trim()))
                        .filter(|h| !h.is_empty())
                } else {
                    None
                };
                let start = acc.char_len;
                ancestors.push(node);
                collect_cell_inline(
                    children,
                    acc,
                    cell_ids,
                    elem_font.as_deref(),
                    css_rules,
                    ancestors,
                );
                ancestors.pop();
                let end = acc.char_len;
                if end > start {
                    if let Some(href) = link_href {
                        acc.links.push(LinkSpan {
                            start,
                            len: end - start,
                            href,
                        });
                    }
                    if inline_dir.is_some() || span_font.is_some() {
                        acc.style_spans.push(InlineStyleSpan {
                            start,
                            len: end - start,
                            dir: inline_dir.map(|d| (d, bidi_mode)),
                            font_family: span_font,
                        });
                    }
                }
            }
        }
    }
}

fn decode_data_uri(uri: &str) -> Option<(Option<String>, Vec<u8>)> {
    let rest = uri.strip_prefix("data:")?;
    let (meta, payload) = rest.split_once(',')?;
    let mime = meta
        .split(';')
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(ToOwned::to_owned);
    if meta
        .split(';')
        .any(|p| p.trim().eq_ignore_ascii_case("base64"))
    {
        let cleaned: String = payload
            .chars()
            .filter(|c| !c.is_ascii_whitespace())
            .collect();
        let bytes = base64::engine::general_purpose::STANDARD
            .decode(cleaned)
            .ok()?;
        Some((mime, bytes))
    } else {
        let decoded = percent_encoding::percent_decode_str(payload).collect::<Vec<u8>>();
        Some((mime, decoded))
    }
}

fn inspect_image(data: &[u8], hint: Option<&str>) -> Option<(String, Option<u32>, u32, u32)> {
    if data.starts_with(b"\x89PNG\r\n\x1a\n") {
        let (w, h) = parse_png_dims(data).unwrap_or((0, 0));
        return Some(("image/png".to_string(), Some(284), w, h));
    }
    if data.len() >= 3 && data[0] == 0xFF && data[1] == 0xD8 && data[2] == 0xFF {
        let (w, h) = parse_jpeg_dims(data).unwrap_or((0, 0));
        return Some(("image/jpeg".to_string(), Some(285), w, h));
    }
    if data.starts_with(b"GIF87a") || data.starts_with(b"GIF89a") {
        let (w, h) = if data.len() >= 10 {
            (
                u32::from(u16::from_le_bytes([data[6], data[7]])),
                u32::from(u16::from_le_bytes([data[8], data[9]])),
            )
        } else {
            (0, 0)
        };
        return Some(("image/gif".to_string(), Some(286), w, h));
    }
    if data.starts_with(b"BM") && data.len() >= 26 {
        let w = i32::from_le_bytes([data[18], data[19], data[20], data[21]]).unsigned_abs();
        let h = i32::from_le_bytes([data[22], data[23], data[24], data[25]]).unsigned_abs();
        return Some(("image/bmp".to_string(), Some(599), w, h));
    }
    if data.len() >= 12 && &data[..4] == b"RIFF" && &data[8..12] == b"WEBP" {
        return Some(("image/webp".to_string(), None, 0, 0));
    }
    let hint_lower = hint.unwrap_or("").to_ascii_lowercase();
    if hint_lower.ends_with(".svg") || hint_lower.contains("image/svg") {
        return Some(("image/svg+xml".to_string(), Some(287), 0, 0));
    }
    if let Ok(text) = std::str::from_utf8(&data[..data.len().min(512)])
        && (text.contains("<svg") || text.contains("http://www.w3.org/2000/svg"))
    {
        return Some(("image/svg+xml".to_string(), Some(287), 0, 0));
    }
    None
}

fn parse_png_dims(data: &[u8]) -> Option<(u32, u32)> {
    if data.len() < 24 || &data[12..16] != b"IHDR" {
        return None;
    }
    let w = u32::from_be_bytes([data[16], data[17], data[18], data[19]]);
    let h = u32::from_be_bytes([data[20], data[21], data[22], data[23]]);
    Some((w, h))
}

fn parse_jpeg_dims(data: &[u8]) -> Option<(u32, u32)> {
    let mut i = 2usize;
    while i + 4 <= data.len() {
        if data[i] != 0xFF {
            i += 1;
            continue;
        }
        while i < data.len() && data[i] == 0xFF {
            i += 1;
        }
        if i >= data.len() {
            break;
        }
        let marker = data[i];
        i += 1;
        if marker == 0xD9 || marker == 0xDA {
            break;
        }
        if marker == 0x00 || marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if i + 2 > data.len() {
            break;
        }
        let seg_len = u16::from_be_bytes([data[i], data[i + 1]]) as usize;
        if seg_len < 2 || i + seg_len > data.len() {
            break;
        }
        let is_sof = matches!(
            marker,
            0xC0..=0xC3 | 0xC5..=0xC7 | 0xC9..=0xCB | 0xCD..=0xCF
        );
        if is_sof && i + 7 < data.len() {
            let h = u32::from(u16::from_be_bytes([data[i + 3], data[i + 4]]));
            let w = u32::from(u16::from_be_bytes([data[i + 5], data[i + 6]]));
            return Some((w, h));
        }
        i += seg_len;
    }
    None
}

fn is_image_manifest_item(media_type: &str, full_path: &str) -> bool {
    let mt = media_type.trim().to_ascii_lowercase();
    if mt.starts_with("image/") {
        return true;
    }
    let lower = full_path.to_ascii_lowercase();
    [".jpg", ".jpeg", ".png", ".gif", ".webp", ".svg", ".bmp"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn is_font_manifest_item(media_type: &str, full_path: &str) -> bool {
    let mt = media_type.trim().to_ascii_lowercase();
    if mt.starts_with("font/")
        || mt.starts_with("application/font")
        || mt.starts_with("application/x-font")
        || mt == "application/vnd.ms-opentype"
    {
        return true;
    }
    let lower = full_path.to_ascii_lowercase();
    [".otf", ".ttf", ".woff", ".woff2"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn parse_font_style_sym(val: &str) -> u32 {
    match val.trim().to_ascii_lowercase().as_str() {
        "italic" => 382,
        "oblique" => 381,
        _ => 350,
    }
}

fn parse_font_weight_sym(val: &str) -> u32 {
    match val.trim().to_ascii_lowercase().as_str() {
        "bold" | "700" => 361,
        "100" => 355,
        "200" => 356,
        "300" => 357,
        "500" => 359,
        "600" => 360,
        "800" => 362,
        "900" => 363,
        _ => 350,
    }
}

fn parse_font_faces(css: &str, css_dir: &str, out: &mut AHashMap<String, (String, u32, u32)>) {
    let lower = css.to_ascii_lowercase();
    let mut pos = 0usize;
    while let Some(rel) = lower[pos..].find("@font-face") {
        let start = pos + rel;
        let Some(brace_rel) = css[start..].find('{') else {
            break;
        };
        let body_start = start + brace_rel + 1;
        let Some(end_rel) = css[body_start..].find('}') else {
            break;
        };
        let block = &css[body_start..body_start + end_rel];
        pos = body_start + end_rel + 1;

        let mut family: Option<String> = None;
        let mut style_sym = 350u32;
        let mut weight_sym = 350u32;
        let mut urls: Vec<String> = Vec::new();

        for decl in block.split(';') {
            let Some((prop, val)) = decl.split_once(':') else {
                continue;
            };
            let prop_l = prop.trim().to_ascii_lowercase();
            let val_t = val.trim();
            match prop_l.as_str() {
                "font-family" => {
                    let clean = val_t.trim_matches(|c| c == '"' || c == '\'' || c == ' ');
                    if !clean.is_empty() {
                        family = Some(clean.to_string());
                    }
                }
                "font-style" => {
                    style_sym = parse_font_style_sym(val_t);
                }
                "font-weight" => {
                    weight_sym = parse_font_weight_sym(val_t);
                }
                "src" => {
                    let mut s_pos = 0usize;
                    let val_l = val_t.to_ascii_lowercase();
                    while let Some(u_rel) = val_l[s_pos..].find("url(") {
                        let u_start = s_pos + u_rel + 4;
                        let Some(u_end_rel) = val_t[u_start..].find(')') else {
                            break;
                        };
                        let raw_u = val_t[u_start..u_start + u_end_rel]
                            .trim()
                            .trim_matches(|c| c == '"' || c == '\'');
                        if !raw_u.is_empty() && !raw_u.starts_with("data:") {
                            let resolved =
                                normalize_href_path(&resolve_relative_path(css_dir, raw_u));
                            urls.push(resolved);
                        }
                        s_pos = u_start + u_end_rel + 1;
                    }
                }
                _ => {}
            }
        }

        if let Some(fam) = family {
            for u in urls {
                out.entry(u)
                    .or_insert_with(|| (fam.clone(), style_sym, weight_sym));
            }
        }
    }
}

fn infer_font_meta_from_filename(filename: &str) -> (String, u32, u32) {
    let stem = filename
        .rsplit_once('.')
        .map(|(s, _)| s)
        .unwrap_or(filename);
    let lower = stem.to_ascii_lowercase();
    let style_sym = if lower.contains("italic") {
        382
    } else if lower.contains("oblique") {
        381
    } else {
        350
    };
    let weight_sym = if lower.contains("bold") { 361 } else { 350 };
    let family = stem
        .split(['-', '_'])
        .next()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .unwrap_or(stem)
        .to_string();
    (family, style_sym, weight_sym)
}

fn collect_embedded_fonts(book: &Book) -> Vec<EmbeddedFont> {
    let mut face_map: AHashMap<String, (String, u32, u32)> = AHashMap::new();
    let mut css_paths: Vec<String> = book
        .opf()
        .manifest
        .values()
        .filter(|item| {
            item.media_type.eq_ignore_ascii_case("text/css")
                || item.full_path.to_ascii_lowercase().ends_with(".css")
        })
        .map(|item| item.full_path.clone())
        .collect();
    css_paths.sort();

    for css_path in css_paths {
        if let Ok(bytes) = book.archive().read_bytes(&css_path)
            && let Ok(css_str) = std::str::from_utf8(&bytes)
        {
            let css_dir = css_path.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
            parse_font_faces(css_str, css_dir, &mut face_map);
        }
    }

    let mut font_paths: Vec<String> = book
        .opf()
        .manifest
        .values()
        .filter(|item| is_font_manifest_item(&item.media_type, &item.full_path))
        .map(|item| item.full_path.clone())
        .collect();
    font_paths.sort();
    font_paths.dedup();

    let mut out = Vec::new();
    for (i, full_path) in font_paths.into_iter().enumerate() {
        let Ok(data) = book.archive().read_bytes(&full_path) else {
            continue;
        };
        if data.is_empty() {
            continue;
        }
        let norm_path = normalize_href_path(&full_path);
        let filename = norm_path.rsplit('/').next().unwrap_or("font.otf");
        let (family, style_sym, weight_sym) = face_map
            .get(&norm_path)
            .cloned()
            .unwrap_or_else(|| infer_font_meta_from_filename(filename));
        let location = format!("resource/font{i}_{filename}");
        out.push(EmbeddedFont {
            data,
            family,
            style_sym,
            weight_sym,
            location,
        });
    }
    out
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum FontFamilyDecl {
    Value(String),
    Inherit,
    Reset,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CssCombinator {
    Descendant,
    Child,
}

#[derive(Clone, Debug)]
enum CssAttrOp {
    Exists,
    Equals(String),
    WordContains(String),
    DashMatch(String),
}

#[derive(Clone, Debug)]
struct CssCompound {
    tag: Option<String>,
    id: Option<String>,
    classes: Vec<String>,
    attrs: Vec<(String, CssAttrOp)>,
    require_root: bool,
}

#[derive(Clone, Debug)]
struct CssSelector {
    parts: Vec<(Option<CssCombinator>, CssCompound)>,
    specificity: (u32, u32, u32),
}

#[derive(Clone, Debug)]
struct FontFamilyRule {
    selector: CssSelector,
    decl: FontFamilyDecl,
    important: bool,
    order: usize,
}

fn is_applicable_css_media(media: &str) -> bool {
    let trimmed = media.trim();
    if trimmed.is_empty() {
        return true;
    }
    for query in trimmed.split(',') {
        let q = query.trim().to_ascii_lowercase();
        if q.is_empty() {
            continue;
        }
        let first = q
            .split_whitespace()
            .find(|&tok| tok != "only")
            .unwrap_or("");
        if first == "not"
            || first == "all"
            || first == "screen"
            || first.starts_with('(')
            || first.starts_with("amzn-")
        {
            return true;
        }
    }
    false
}

fn collect_section_css_rules(book: &Book, sec_dir: &str, nodes: &[DomNode]) -> Vec<FontFamilyRule> {
    let mut rules = Vec::new();
    let mut visited: AHashSet<String> = AHashSet::new();
    collect_section_css_nodes(book, sec_dir, nodes, &mut visited, &mut rules);
    rules
}

fn collect_section_css_nodes(
    book: &Book,
    sec_dir: &str,
    nodes: &[DomNode],
    visited: &mut AHashSet<String>,
    rules: &mut Vec<FontFamilyRule>,
) {
    for node in nodes {
        let DomNode::Element {
            tag_name,
            attributes,
            children,
        } = node
        else {
            continue;
        };
        let tag = tag_name.to_ascii_lowercase();
        if tag == "link" {
            let rel = get_attr_ci(attributes, "rel").unwrap_or("");
            let has_stylesheet = rel
                .split_whitespace()
                .any(|t| t.eq_ignore_ascii_case("stylesheet"));
            let is_alternate = rel
                .split_whitespace()
                .any(|t| t.eq_ignore_ascii_case("alternate"));
            if has_stylesheet && !is_alternate {
                let media = get_attr_ci(attributes, "media").unwrap_or("");
                if is_applicable_css_media(media)
                    && let Some(href) = get_attr_ci(attributes, "href")
                {
                    let decoded_href = decode_html_entities(href.trim());
                    if !decoded_href.is_empty() {
                        load_css_href(book, sec_dir, &decoded_href, visited, rules);
                    }
                }
            }
        } else if tag == "style" {
            let media = get_attr_ci(attributes, "media").unwrap_or("");
            if is_applicable_css_media(media) {
                let mut css_text = String::new();
                for child in children {
                    if let DomNode::Text(t) = child {
                        css_text.push_str(t);
                        css_text.push('\n');
                    }
                }
                if !css_text.trim().is_empty() {
                    parse_css_font_rules(book, &css_text, sec_dir, visited, rules);
                }
            }
        } else if !matches!(tag.as_str(), "script" | "noscript" | "template") {
            collect_section_css_nodes(book, sec_dir, children, visited, rules);
        }
    }
}

fn load_css_href(
    book: &Book,
    base_dir: &str,
    raw_href: &str,
    visited: &mut AHashSet<String>,
    rules: &mut Vec<FontFamilyRule>,
) {
    let trimmed = raw_href.trim();
    if trimmed.is_empty()
        || trimmed.starts_with("http://")
        || trimmed.starts_with("https://")
        || trimmed.starts_with("data:")
    {
        return;
    }
    let resolved = normalize_href_path(&resolve_relative_path(base_dir, trimmed));
    if !visited.insert(resolved.clone()) {
        return;
    }
    let clean_rel = trimmed
        .split('#')
        .next()
        .unwrap_or(trimmed)
        .split('?')
        .next()
        .unwrap_or(trimmed)
        .trim_start_matches('/');
    let Ok(bytes) = book
        .archive()
        .read_bytes(&resolved)
        .or_else(|_| book.archive().read_bytes(clean_rel))
        .or_else(|_| book.archive().read_bytes(trimmed))
    else {
        return;
    };
    if let Ok(css_str) = std::str::from_utf8(&bytes) {
        let css_dir = resolved.rsplit_once('/').map(|(d, _)| d).unwrap_or("");
        parse_css_font_rules(book, css_str, css_dir, visited, rules);
    }
}

fn strip_css_comments(css: &str) -> String {
    let bytes = css.as_bytes();
    let mut out = String::with_capacity(css.len());
    let mut i = 0usize;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                let ch_len = css[i..].chars().next().map_or(1, char::len_utf8);
                out.push_str(&css[i..i + ch_len]);
                i += ch_len;
                let next_len = css[i..].chars().next().map_or(1, char::len_utf8);
                out.push_str(&css[i..i + next_len]);
                i += next_len;
                continue;
            }
            if b == q {
                quote = None;
            }
            let ch_len = css[i..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&css[i..i + ch_len]);
            i += ch_len;
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
            out.push(b as char);
            i += 1;
        } else if b == b'/' && i + 1 < bytes.len() && bytes[i + 1] == b'*' {
            i += 2;
            while i + 1 < bytes.len() && !(bytes[i] == b'*' && bytes[i + 1] == b'/') {
                i += 1;
            }
            if i + 1 < bytes.len() {
                i += 2;
            } else {
                i = bytes.len();
            }
            out.push(' ');
        } else {
            let ch_len = css[i..].chars().next().map_or(1, char::len_utf8);
            out.push_str(&css[i..i + ch_len]);
            i += ch_len;
        }
    }
    out
}

fn find_matching_brace(s: &str, open_idx: usize) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut depth = 0usize;
    let mut i = open_idx;
    let mut quote: Option<u8> = None;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'{' => depth += 1,
                b'}' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 {
                        return Some(i);
                    }
                }
                _ => {}
            }
        }
        i += 1;
    }
    None
}

fn find_unquoted_char(s: &str, start: usize, needle: u8) -> Option<usize> {
    let bytes = s.as_bytes();
    let mut i = start;
    let mut quote: Option<u8> = None;
    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else if b == b'"' || b == b'\'' {
            quote = Some(b);
        } else if b == needle {
            return Some(i);
        }
        i += 1;
    }
    None
}

fn parse_import_statement(stmt: &str) -> Option<(String, String)> {
    let s = stmt.trim();
    if s.is_empty() {
        return None;
    }
    let lower = s.to_ascii_lowercase();
    if lower.starts_with("url(") {
        let end = find_unquoted_char(s, 4, b')')?;
        let url = s[4..end]
            .trim()
            .trim_matches(|c| c == '"' || c == '\'')
            .to_string();
        let media = s[end + 1..].trim().to_string();
        return (!url.is_empty()).then_some((url, media));
    }
    let first = s.as_bytes()[0];
    if first == b'"' || first == b'\'' {
        let bytes = s.as_bytes();
        let mut i = 1usize;
        while i < bytes.len() {
            if bytes[i] == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if bytes[i] == first {
                let url = s[1..i].trim().to_string();
                let media = s[i + 1..].trim().to_string();
                return (!url.is_empty()).then_some((url, media));
            }
            i += 1;
        }
    }
    None
}

fn parse_css_font_rules(
    book: &Book,
    raw_css: &str,
    css_dir: &str,
    visited: &mut AHashSet<String>,
    rules: &mut Vec<FontFamilyRule>,
) {
    let css = strip_css_comments(raw_css);
    let bytes = css.as_bytes();
    let mut pos = 0usize;

    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }

        if bytes[pos] == b'@' {
            let name_start = pos + 1;
            let mut name_end = name_start;
            while name_end < bytes.len()
                && (bytes[name_end].is_ascii_alphanumeric() || bytes[name_end] == b'-')
            {
                name_end += 1;
            }
            let at_name = css[name_start..name_end].to_ascii_lowercase();
            let semi = find_unquoted_char(&css, name_end, b';');
            let brace = find_unquoted_char(&css, name_end, b'{');

            match (semi, brace) {
                (Some(s_idx), None) => {
                    if at_name == "import"
                        && let Some((href, media)) = parse_import_statement(&css[name_end..s_idx])
                        && is_applicable_css_media(&media)
                    {
                        load_css_href(book, css_dir, &href, visited, rules);
                    }
                    pos = s_idx + 1;
                }
                (Some(s_idx), Some(b_idx)) if s_idx < b_idx => {
                    if at_name == "import"
                        && let Some((href, media)) = parse_import_statement(&css[name_end..s_idx])
                        && is_applicable_css_media(&media)
                    {
                        load_css_href(book, css_dir, &href, visited, rules);
                    }
                    pos = s_idx + 1;
                }
                (_, Some(b_idx)) => {
                    let Some(close_idx) = find_matching_brace(&css, b_idx) else {
                        break;
                    };
                    if at_name == "media" {
                        let query = css[name_end..b_idx].trim();
                        if is_applicable_css_media(query) {
                            parse_css_font_rules(
                                book,
                                &css[b_idx + 1..close_idx],
                                css_dir,
                                visited,
                                rules,
                            );
                        }
                    } else if at_name == "supports" {
                        parse_css_font_rules(
                            book,
                            &css[b_idx + 1..close_idx],
                            css_dir,
                            visited,
                            rules,
                        );
                    }
                    pos = close_idx + 1;
                }
                (None, None) => break,
            }
            continue;
        }

        let Some(open_brace) = find_unquoted_char(&css, pos, b'{') else {
            break;
        };
        let Some(close_brace) = find_matching_brace(&css, open_brace) else {
            break;
        };
        let sel_text = css[pos..open_brace].trim();
        let decl_text = &css[open_brace + 1..close_brace];
        pos = close_brace + 1;

        if sel_text.is_empty() {
            continue;
        }
        if let Some((decl, important)) = extract_font_family_from_decls(decl_text) {
            for sel_str in split_css_top_level(sel_text, b',') {
                if let Some(selector) = parse_css_selector(sel_str) {
                    let order = rules.len();
                    rules.push(FontFamilyRule {
                        selector,
                        decl: decl.clone(),
                        important,
                        order,
                    });
                }
            }
        }
    }
}

fn split_css_top_level(s: &str, delim: u8) -> Vec<&str> {
    let bytes = s.as_bytes();
    let mut out = Vec::new();
    let mut start = 0usize;
    let mut i = 0usize;
    let mut quote: Option<u8> = None;
    let mut paren_depth = 0usize;
    let mut bracket_depth = 0usize;

    while i < bytes.len() {
        let b = bytes[i];
        if let Some(q) = quote {
            if b == b'\\' && i + 1 < bytes.len() {
                i += 2;
                continue;
            }
            if b == q {
                quote = None;
            }
        } else {
            match b {
                b'"' | b'\'' => quote = Some(b),
                b'(' => paren_depth += 1,
                b')' => paren_depth = paren_depth.saturating_sub(1),
                b'[' => bracket_depth += 1,
                b']' => bracket_depth = bracket_depth.saturating_sub(1),
                _ if b == delim && paren_depth == 0 && bracket_depth == 0 => {
                    out.push(s[start..i].trim());
                    start = i + 1;
                }
                _ => {}
            }
        }
        i += 1;
    }
    if start <= s.len() {
        let tail = s[start..].trim();
        if !tail.is_empty() {
            out.push(tail);
        }
    }
    out
}

fn strip_important(val: &str) -> (&str, bool) {
    let trimmed = val.trim();
    let lower = trimmed.to_ascii_lowercase();
    if let Some(idx) = lower.rfind("!important") {
        let after = trimmed[idx + "!important".len()..].trim();
        if after.is_empty() {
            return (trimmed[..idx].trim(), true);
        }
    }
    (trimmed, false)
}

fn extract_font_family_from_decls(decls: &str) -> Option<(FontFamilyDecl, bool)> {
    let mut best: Option<(FontFamilyDecl, bool)> = None;
    for decl in split_css_top_level(decls, b';') {
        let Some((prop, raw_val)) = decl.split_once(':') else {
            continue;
        };
        let prop_l = prop.trim().to_ascii_lowercase();
        let (val_no_imp, important) = strip_important(raw_val);
        let parsed = match prop_l.as_str() {
            "font-family" => normalize_font_family_value(val_no_imp),
            "font" => {
                extract_family_from_font_shorthand(val_no_imp).and_then(normalize_font_family_value)
            }
            _ => None,
        };
        if let Some(ff) = parsed {
            let replace = match &best {
                None => true,
                Some((_, prev_imp)) => important || !*prev_imp,
            };
            if replace {
                best = Some((ff, important));
            }
        }
    }
    best
}

fn extract_family_from_font_shorthand(val: &str) -> Option<&str> {
    let trimmed = val.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if matches!(lower.as_str(), "inherit" | "initial" | "unset" | "revert") {
        return Some(trimmed);
    }
    let bytes = trimmed.as_bytes();
    let mut i = 0usize;
    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        let tok_start = i;
        while i < bytes.len() && !bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        let tok = &trimmed[tok_start..i];
        let size_part = tok.split('/').next().unwrap_or(tok);
        let size_l = size_part.to_ascii_lowercase();
        let is_size = size_part
            .as_bytes()
            .first()
            .is_some_and(|b| b.is_ascii_digit() || *b == b'.')
            || matches!(
                size_l.as_str(),
                "xx-small"
                    | "x-small"
                    | "small"
                    | "medium"
                    | "large"
                    | "x-large"
                    | "xx-large"
                    | "smaller"
                    | "larger"
            );
        if is_size {
            let rest = trimmed[i..].trim();
            if !rest.is_empty() {
                return Some(rest);
            }
            return None;
        }
    }
    None
}

fn normalize_font_family_value(raw: &str) -> Option<FontFamilyDecl> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let lower = trimmed.to_ascii_lowercase();
    if lower == "inherit" {
        return Some(FontFamilyDecl::Inherit);
    }
    if matches!(lower.as_str(), "initial" | "unset" | "revert") {
        return Some(FontFamilyDecl::Reset);
    }

    let mut families = Vec::new();
    for part in split_css_top_level(trimmed, b',') {
        let p = part.trim();
        let unquoted = if (p.starts_with('"') && p.ends_with('"') && p.len() >= 2)
            || (p.starts_with('\'') && p.ends_with('\'') && p.len() >= 2)
        {
            p[1..p.len() - 1].trim()
        } else {
            p
        };
        if unquoted.is_empty() {
            continue;
        }
        families.push(unquoted.to_string());
    }
    if families.is_empty() {
        None
    } else {
        Some(FontFamilyDecl::Value(families.join(", ")))
    }
}

fn parse_css_selector(raw: &str) -> Option<CssSelector> {
    let s = raw.trim();
    if s.is_empty() {
        return None;
    }
    let bytes = s.as_bytes();
    let mut parts: Vec<(Option<CssCombinator>, CssCompound)> = Vec::new();
    let mut i = 0usize;
    let mut pending_comb: Option<CssCombinator> = None;

    while i < bytes.len() {
        while i < bytes.len() && bytes[i].is_ascii_whitespace() {
            i += 1;
        }
        if i >= bytes.len() {
            break;
        }
        if bytes[i] == b'>' {
            if parts.is_empty() || pending_comb == Some(CssCombinator::Child) {
                return None;
            }
            pending_comb = Some(CssCombinator::Child);
            i += 1;
            continue;
        }
        if bytes[i] == b'+' || bytes[i] == b'~' {
            return None;
        }

        let comp_start = i;
        let mut quote: Option<u8> = None;
        let mut bracket_depth = 0usize;
        let mut paren_depth = 0usize;
        while i < bytes.len() {
            let b = bytes[i];
            if let Some(q) = quote {
                if b == b'\\' && i + 1 < bytes.len() {
                    i += 2;
                    continue;
                }
                if b == q {
                    quote = None;
                }
            } else {
                match b {
                    b'"' | b'\'' => quote = Some(b),
                    b'[' => bracket_depth += 1,
                    b']' => bracket_depth = bracket_depth.saturating_sub(1),
                    b'(' => paren_depth += 1,
                    b')' => paren_depth = paren_depth.saturating_sub(1),
                    b'>' | b'+' | b'~' if bracket_depth == 0 && paren_depth == 0 => break,
                    _ if b.is_ascii_whitespace() && bracket_depth == 0 && paren_depth == 0 => {
                        break;
                    }
                    _ => {}
                }
            }
            i += 1;
        }

        let comp_str = &s[comp_start..i];
        let compound = parse_css_compound(comp_str)?;
        let comb = if parts.is_empty() {
            None
        } else {
            Some(pending_comb.take().unwrap_or(CssCombinator::Descendant))
        };
        parts.push((comb, compound));
    }

    if parts.is_empty() || pending_comb.is_some() {
        return None;
    }

    let mut id_count = 0u32;
    let mut class_count = 0u32;
    let mut tag_count = 0u32;
    for (_, c) in &parts {
        if c.id.is_some() {
            id_count += 1;
        }
        class_count += c.classes.len() as u32 + c.attrs.len() as u32;
        if c.require_root {
            class_count += 1;
        }
        if c.tag.is_some() {
            tag_count += 1;
        }
    }

    Some(CssSelector {
        parts,
        specificity: (id_count, class_count, tag_count),
    })
}

fn parse_css_compound(s: &str) -> Option<CssCompound> {
    let mut comp = CssCompound {
        tag: None,
        id: None,
        classes: Vec::new(),
        attrs: Vec::new(),
        require_root: false,
    };
    let chars: Vec<char> = s.chars().collect();
    let mut i = 0usize;
    let mut matched_anything = false;

    if i < chars.len() && chars[i] == '*' {
        matched_anything = true;
        i += 1;
    } else if i < chars.len() && !matches!(chars[i], '#' | '.' | '[' | ':') {
        let mut name = String::new();
        while i < chars.len() && (chars[i].is_alphanumeric() || matches!(chars[i], '-' | '_' | '|'))
        {
            name.push(chars[i]);
            i += 1;
        }
        if name.is_empty() {
            return None;
        }
        let local = name.rsplit_once('|').map(|(_, l)| l).unwrap_or(&name);
        if local != "*" {
            comp.tag = Some(local.to_ascii_lowercase());
        }
        matched_anything = true;
    }

    while i < chars.len() {
        match chars[i] {
            '#' => {
                i += 1;
                let mut name = String::new();
                while i < chars.len()
                    && (chars[i].is_alphanumeric() || matches!(chars[i], '-' | '_'))
                {
                    name.push(chars[i]);
                    i += 1;
                }
                if name.is_empty() {
                    return None;
                }
                comp.id = Some(name);
                matched_anything = true;
            }
            '.' => {
                i += 1;
                let mut name = String::new();
                while i < chars.len()
                    && (chars[i].is_alphanumeric() || matches!(chars[i], '-' | '_'))
                {
                    name.push(chars[i]);
                    i += 1;
                }
                if name.is_empty() {
                    return None;
                }
                comp.classes.push(name);
                matched_anything = true;
            }
            '[' => {
                i += 1;
                let start = i;
                let mut quote: Option<char> = None;
                while i < chars.len() {
                    let ch = chars[i];
                    if let Some(q) = quote {
                        if ch == '\\' && i + 1 < chars.len() {
                            i += 2;
                            continue;
                        }
                        if ch == q {
                            quote = None;
                        }
                    } else if ch == '"' || ch == '\'' {
                        quote = Some(ch);
                    } else if ch == ']' {
                        break;
                    }
                    i += 1;
                }
                if i >= chars.len() {
                    return None;
                }
                let inner: String = chars[start..i].iter().collect();
                i += 1;
                let inner = inner.trim();
                if let Some(eq_pos) = inner.find('=') {
                    let (raw_attr, op_prefix) =
                        if eq_pos > 0 && matches!(inner.as_bytes()[eq_pos - 1], b'~' | b'|') {
                            (&inner[..eq_pos - 1], Some(inner.as_bytes()[eq_pos - 1]))
                        } else {
                            (&inner[..eq_pos], None)
                        };
                    let attr = raw_attr.trim().replace('|', ":").to_ascii_lowercase();
                    let val = inner[eq_pos + 1..]
                        .trim()
                        .trim_matches(|c| c == '"' || c == '\'')
                        .to_string();
                    let op = match op_prefix {
                        Some(b'~') => CssAttrOp::WordContains(val),
                        Some(b'|') => CssAttrOp::DashMatch(val),
                        _ => CssAttrOp::Equals(val),
                    };
                    comp.attrs.push((attr, op));
                } else {
                    let attr = inner.replace('|', ":").to_ascii_lowercase();
                    comp.attrs.push((attr, CssAttrOp::Exists));
                }
                matched_anything = true;
            }
            ':' => {
                i += 1;
                let is_double = i < chars.len() && chars[i] == ':';
                if is_double {
                    return None;
                }
                let mut name = String::new();
                while i < chars.len() && (chars[i].is_alphanumeric() || chars[i] == '-') {
                    name.push(chars[i]);
                    i += 1;
                }
                if i < chars.len() && chars[i] == '(' {
                    let mut depth = 1usize;
                    i += 1;
                    while i < chars.len() && depth > 0 {
                        if chars[i] == '(' {
                            depth += 1;
                        } else if chars[i] == ')' {
                            depth -= 1;
                        }
                        i += 1;
                    }
                }
                let pseudo = name.to_ascii_lowercase();
                if matches!(
                    pseudo.as_str(),
                    "before"
                        | "after"
                        | "first-line"
                        | "first-letter"
                        | "hover"
                        | "active"
                        | "focus"
                        | "visited"
                ) {
                    return None;
                }
                if pseudo == "root" {
                    comp.require_root = true;
                }
                matched_anything = true;
            }
            _ => return None,
        }
    }

    matched_anything.then_some(comp)
}

fn compound_matches_node(node: &DomNode, comp: &CssCompound) -> bool {
    let DomNode::Element {
        tag_name,
        attributes,
        ..
    } = node
    else {
        return false;
    };
    if comp.require_root && !tag_name.eq_ignore_ascii_case("html") {
        return false;
    }
    if let Some(tag) = &comp.tag
        && !tag_name.eq_ignore_ascii_case(tag)
    {
        return false;
    }
    if let Some(id) = &comp.id {
        match get_attr_ci(attributes, "id") {
            Some(v) if v.trim() == id => {}
            _ => return false,
        }
    }
    if !comp.classes.is_empty() {
        let Some(class_attr) = get_attr_ci(attributes, "class") else {
            return false;
        };
        for cls in &comp.classes {
            if !class_attr.split_whitespace().any(|c| c == cls) {
                return false;
            }
        }
    }
    for (attr, op) in &comp.attrs {
        let val = get_attr_ci(attributes, attr).or_else(|| {
            attr.rsplit_once(':')
                .and_then(|(_, local)| get_attr_ci(attributes, local))
        });
        let Some(actual) = val else {
            return false;
        };
        match op {
            CssAttrOp::Exists => {}
            CssAttrOp::Equals(expected) => {
                if actual != expected {
                    return false;
                }
            }
            CssAttrOp::WordContains(expected) => {
                if !actual.split_whitespace().any(|w| w == expected) {
                    return false;
                }
            }
            CssAttrOp::DashMatch(expected) => {
                let is_match = actual == expected
                    || (actual.starts_with(expected.as_str())
                        && actual.as_bytes().get(expected.len()) == Some(&b'-'));
                if !is_match {
                    return false;
                }
            }
        }
    }
    true
}

fn selector_matches_node(node: &DomNode, ancestors: &[&DomNode], sel: &CssSelector) -> bool {
    let n = sel.parts.len();
    if n == 0 || !compound_matches_node(node, &sel.parts[n - 1].1) {
        return false;
    }
    let mut anc = ancestors;
    for idx in (1..n).rev() {
        let comb = sel.parts[idx].0.unwrap_or(CssCombinator::Descendant);
        let parent_comp = &sel.parts[idx - 1].1;
        match comb {
            CssCombinator::Child => {
                let Some(&parent) = anc.last() else {
                    return false;
                };
                if !compound_matches_node(parent, parent_comp) {
                    return false;
                }
                anc = &anc[..anc.len() - 1];
            }
            CssCombinator::Descendant => {
                let mut found = None;
                for k in (0..anc.len()).rev() {
                    if compound_matches_node(anc[k], parent_comp) {
                        found = Some(k);
                        break;
                    }
                }
                let Some(k) = found else {
                    return false;
                };
                anc = &anc[..k];
            }
        }
    }
    true
}

type CascadeKey = (bool, bool, (u32, u32, u32), usize);

fn resolve_element_font_family(
    node: &DomNode,
    ancestors: &[&DomNode],
    css_rules: &[FontFamilyRule],
    inherited: Option<&str>,
) -> Option<String> {
    let mut best_key: Option<CascadeKey> = None;
    let mut best_decl: Option<FontFamilyDecl> = None;

    for rule in css_rules {
        if selector_matches_node(node, ancestors, &rule.selector) {
            let key = (rule.important, false, rule.selector.specificity, rule.order);
            if best_key.is_none_or(|prev| key >= prev) {
                best_key = Some(key);
                best_decl = Some(rule.decl.clone());
            }
        }
    }

    if let DomNode::Element { attributes, .. } = node
        && let Some(style_attr) = get_attr_ci(attributes, "style")
    {
        let decoded = decode_html_entities(style_attr);
        if let Some((decl, important)) = extract_font_family_from_decls(&decoded) {
            let key = (important, true, (0, 0, 0), usize::MAX);
            if best_key.is_none_or(|prev| key >= prev) {
                best_decl = Some(decl);
            }
        }
    }

    match best_decl {
        Some(FontFamilyDecl::Value(v)) => Some(v),
        Some(FontFamilyDecl::Reset) => None,
        Some(FontFamilyDecl::Inherit) | None => inherited.map(ToOwned::to_owned),
    }
}
