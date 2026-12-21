use crate::error::EbookError;
use ahash::{AHashMap, AHashSet};
use flate2::read::GzDecoder;
use serde::{Deserialize, Serialize};
use std::io::Read;
use std::path::Path;

/// A single dictionary lookup result.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DictionaryEntry {
    pub headword: String,
    pub definition: String,
    pub source: String,
}

/// Pluggable offline dictionary provider trait (StarDict, FreeDict, MDict, SQLite, etc.).
pub trait DictionaryProvider: Send + Sync {
    /// Human-readable dictionary name.
    fn name(&self) -> &str;
    /// Exact (case-insensitive) lookup for `word`.
    fn lookup(&self, word: &str) -> Vec<DictionaryEntry>;
    /// Prefix autocomplete suggestions.
    fn suggest(&self, prefix: &str, limit: usize) -> Vec<String>;
}

/// Registry aggregating multiple offline dictionary providers with inflection fallback.
#[derive(Default)]
pub struct DictionaryRegistry {
    providers: Vec<Box<dyn DictionaryProvider>>,
}

impl DictionaryRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register<P: DictionaryProvider + 'static>(&mut self, provider: P) -> &mut Self {
        self.providers.push(Box::new(provider));
        self
    }

    pub fn len(&self) -> usize {
        self.providers.len()
    }

    pub fn is_empty(&self) -> bool {
        self.providers.is_empty()
    }

    /// Look up `word` across all registered providers, falling back to basic English stems
    /// (`-s`, `-es`, `-ed`, `-ing`) if no exact match is found.
    pub fn lookup_all(&self, word: &str) -> Vec<DictionaryEntry> {
        let mut results = Vec::new();
        for p in &self.providers {
            results.extend(p.lookup(word));
        }
        if !results.is_empty() {
            return results;
        }
        for stem in candidate_stems(word) {
            for p in &self.providers {
                results.extend(p.lookup(&stem));
            }
            if !results.is_empty() {
                break;
            }
        }
        results
    }

    /// Suggest headwords matching `prefix` across all providers.
    pub fn suggest_all(&self, prefix: &str, limit: usize) -> Vec<String> {
        let mut out = Vec::new();
        let mut seen = AHashSet::new();
        for p in &self.providers {
            for s in p.suggest(prefix, limit) {
                if seen.insert(s.to_ascii_lowercase()) {
                    out.push(s);
                    if out.len() >= limit {
                        return out;
                    }
                }
            }
        }
        out
    }
}

fn candidate_stems(word: &str) -> Vec<String> {
    let low = word.trim().to_ascii_lowercase();
    let mut out = Vec::new();
    if let Some(s) = low.strip_suffix("ies")
        && s.len() >= 2
    {
        out.push(format!("{s}y"));
    }
    if let Some(s) = low.strip_suffix("es")
        && s.len() >= 2
    {
        out.push(s.to_string());
    }
    if let Some(s) = low.strip_suffix('s')
        && s.len() >= 2
    {
        out.push(s.to_string());
    }
    if let Some(s) = low.strip_suffix("ed")
        && s.len() >= 2
    {
        out.push(s.to_string());
        out.push(format!("{s}e"));
    }
    if let Some(s) = low.strip_suffix("ing")
        && s.len() >= 2
    {
        out.push(s.to_string());
        out.push(format!("{s}e"));
    }
    out
}

/// Pure-Rust StarDict reader supporting `.ifo`, `.idx` (32-bit and 64-bit offsets),
/// `.dict`, and gzip/dictzip `.dict.dz`.
#[derive(Debug, Clone)]
pub struct StarDictProvider {
    pub bookname: String,
    index: AHashMap<String, Vec<(String, u64, u64)>>,
    ordered_words: Vec<String>,
    dict_bytes: Vec<u8>,
}

impl StarDictProvider {
    /// Load a StarDict dictionary from `dir` given its filename `stem` (`<stem>.ifo`, `<stem>.idx`, `<stem>.dict` or `<stem>.dict.dz`).
    pub fn from_dir(dir: &Path, stem: &str) -> Result<Self, EbookError> {
        let ifo_path = dir.join(format!("{stem}.ifo"));
        let idx_path = dir.join(format!("{stem}.idx"));
        let dz_path = dir.join(format!("{stem}.dict.dz"));
        let dict_path = dir.join(format!("{stem}.dict"));

        let ifo = std::fs::read_to_string(&ifo_path)?;
        let idx = std::fs::read(&idx_path)?;
        let (dict, is_dz) = if dz_path.exists() {
            (std::fs::read(&dz_path)?, true)
        } else {
            (std::fs::read(&dict_path)?, false)
        };
        Self::from_bytes(&ifo, &idx, &dict, is_dz)
    }

    /// Construct a `StarDictProvider` directly from raw `.ifo`, `.idx`, and `.dict`/`.dict.dz` bytes.
    pub fn from_bytes(
        ifo_text: &str,
        idx_bytes: &[u8],
        dict_raw: &[u8],
        is_gzipped: bool,
    ) -> Result<Self, EbookError> {
        let mut bookname = "StarDict".to_string();
        let mut idxoffsetbits: u8 = 32;
        for line in ifo_text.lines() {
            if let Some((k, v)) = line.split_once('=') {
                match k.trim() {
                    "bookname" => bookname = v.trim().to_string(),
                    "idxoffsetbits" => {
                        idxoffsetbits = v.trim().parse::<u8>().unwrap_or(32);
                    }
                    _ => {}
                }
            }
        }

        let dict_bytes = if is_gzipped {
            let mut decoder = GzDecoder::new(dict_raw);
            let mut out = Vec::new();
            decoder.read_to_end(&mut out)?;
            out
        } else {
            dict_raw.to_vec()
        };

        let mut index: AHashMap<String, Vec<(String, u64, u64)>> = AHashMap::new();
        let mut ordered_words = Vec::new();
        let mut pos = 0usize;
        let off_bytes = if idxoffsetbits == 64 { 8 } else { 4 };

        while pos < idx_bytes.len() {
            let Some(nul_rel) = idx_bytes[pos..].iter().position(|&b| b == 0) else {
                break;
            };
            let word = String::from_utf8_lossy(&idx_bytes[pos..pos + nul_rel]).to_string();
            pos += nul_rel + 1;
            if pos + off_bytes + 4 > idx_bytes.len() {
                break;
            }
            let offset = if off_bytes == 8 {
                u64::from_be_bytes(idx_bytes[pos..pos + 8].try_into().unwrap_or([0; 8]))
            } else {
                u32::from_be_bytes(idx_bytes[pos..pos + 4].try_into().unwrap_or([0; 4])) as u64
            };
            pos += off_bytes;
            let size =
                u32::from_be_bytes(idx_bytes[pos..pos + 4].try_into().unwrap_or([0; 4])) as u64;
            pos += 4;

            ordered_words.push(word.clone());
            index
                .entry(word.to_ascii_lowercase())
                .or_default()
                .push((word, offset, size));
        }

        Ok(Self {
            bookname,
            index,
            ordered_words,
            dict_bytes,
        })
    }
}

impl DictionaryProvider for StarDictProvider {
    fn name(&self) -> &str {
        &self.bookname
    }

    fn lookup(&self, word: &str) -> Vec<DictionaryEntry> {
        let key = word.trim().to_ascii_lowercase();
        let Some(entries) = self.index.get(&key) else {
            return Vec::new();
        };
        entries
            .iter()
            .filter_map(|(headword, off, len)| {
                let start = *off as usize;
                let end = start.saturating_add(*len as usize);
                let slice = self.dict_bytes.get(start..end)?;
                Some(DictionaryEntry {
                    headword: headword.clone(),
                    definition: String::from_utf8_lossy(slice).trim().to_string(),
                    source: self.bookname.clone(),
                })
            })
            .collect()
    }

    fn suggest(&self, prefix: &str, limit: usize) -> Vec<String> {
        let p = prefix.trim().to_ascii_lowercase();
        self.ordered_words
            .iter()
            .filter(|w| w.to_ascii_lowercase().starts_with(&p))
            .take(limit)
            .cloned()
            .collect()
    }
}

/// Pure-Rust FreeDict TEI XML dictionary reader.
#[derive(Debug, Clone)]
pub struct FreeDictProvider {
    pub dict_name: String,
    entries: AHashMap<String, Vec<(String, String)>>,
    ordered_words: Vec<String>,
}

impl FreeDictProvider {
    /// Parse a FreeDict TEI XML document (`<entry><form><orth>...</orth></form><sense>...</sense></entry>`).
    pub fn from_tei_xml(dict_name: impl Into<String>, xml: &str) -> Result<Self, EbookError> {
        let doc = roxmltree::Document::parse(xml)
            .map_err(|e| EbookError::Xml(format!("Invalid FreeDict TEI XML: {e}")))?;
        let mut entries: AHashMap<String, Vec<(String, String)>> = AHashMap::new();
        let mut ordered_words = Vec::new();

        for node in doc.descendants() {
            if node.tag_name().name() != "entry" {
                continue;
            }
            let orth = node
                .descendants()
                .find(|n| n.tag_name().name() == "orth")
                .and_then(|n| n.text())
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let Some(headword) = orth else {
                continue;
            };
            let mut defs = Vec::new();
            for sense in node
                .descendants()
                .filter(|n| n.tag_name().name() == "sense")
            {
                let text: String = sense
                    .descendants()
                    .filter_map(|n| n.text())
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .collect::<Vec<_>>()
                    .join("; ");
                if !text.is_empty() {
                    defs.push(text);
                }
            }
            if !defs.is_empty() {
                ordered_words.push(headword.to_string());
                entries
                    .entry(headword.to_ascii_lowercase())
                    .or_default()
                    .push((headword.to_string(), defs.join(" | ")));
            }
        }

        Ok(Self {
            dict_name: dict_name.into(),
            entries,
            ordered_words,
        })
    }

    /// Load a FreeDict `.tei` file from disk.
    pub fn from_file(path: &Path) -> Result<Self, EbookError> {
        let xml = std::fs::read_to_string(path)?;
        let name = path
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("FreeDict");
        Self::from_tei_xml(name, &xml)
    }
}

impl DictionaryProvider for FreeDictProvider {
    fn name(&self) -> &str {
        &self.dict_name
    }

    fn lookup(&self, word: &str) -> Vec<DictionaryEntry> {
        let key = word.trim().to_ascii_lowercase();
        let Some(list) = self.entries.get(&key) else {
            return Vec::new();
        };
        list.iter()
            .map(|(headword, def)| DictionaryEntry {
                headword: headword.clone(),
                definition: def.clone(),
                source: self.dict_name.clone(),
            })
            .collect()
    }

    fn suggest(&self, prefix: &str, limit: usize) -> Vec<String> {
        let p = prefix.trim().to_ascii_lowercase();
        self.ordered_words
            .iter()
            .filter(|w| w.to_ascii_lowercase().starts_with(&p))
            .take(limit)
            .cloned()
            .collect()
    }
}

/// Parsed MDict (`.mdx`) UTF-16LE XML header metadata.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MDictHeader {
    pub title: String,
    pub encoding: String,
    pub engine_version: String,
    pub description: String,
}

/// Helper for MDict `.mdx` header inspection and custom MDict/SQLite provider hooks.
pub struct MDictProvider;

impl MDictProvider {
    /// Parse the 4-byte length-prefixed UTF-16LE XML header of an MDict `.mdx` file.
    pub fn parse_header(bytes: &[u8]) -> Result<MDictHeader, EbookError> {
        if bytes.len() < 8 {
            return Err(EbookError::InvalidFormat(
                "MDict file too small for header".to_string(),
            ));
        }
        let header_byte_len = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]) as usize;
        if 4 + header_byte_len > bytes.len() || header_byte_len < 2 {
            return Err(EbookError::InvalidFormat(
                "Invalid MDict header length".to_string(),
            ));
        }
        let header_slice = &bytes[4..4 + header_byte_len];
        let (cow, _, _) = encoding_rs::UTF_16LE.decode(header_slice);
        let xml = cow.trim_end_matches('\0').trim();
        let doc = roxmltree::Document::parse(xml)
            .map_err(|e| EbookError::Xml(format!("Invalid MDict header XML: {e}")))?;
        let root = doc.root_element();
        Ok(MDictHeader {
            title: root.attribute("Title").unwrap_or("MDict").to_string(),
            encoding: root.attribute("Encoding").unwrap_or("UTF-8").to_string(),
            engine_version: root
                .attribute("GeneratedByEngineVersion")
                .unwrap_or("2.0")
                .to_string(),
            description: root.attribute("Description").unwrap_or("").to_string(),
        })
    }
}

/// Callback-based [`DictionaryProvider`] hook for plugging in external MDict, SQLite, or REST dictionaries.
pub struct CallbackDictionaryProvider<F>
where
    F: Fn(&str) -> Vec<DictionaryEntry> + Send + Sync,
{
    name: String,
    lookup_fn: F,
}

impl<F> CallbackDictionaryProvider<F>
where
    F: Fn(&str) -> Vec<DictionaryEntry> + Send + Sync,
{
    pub fn new(name: impl Into<String>, lookup_fn: F) -> Self {
        Self {
            name: name.into(),
            lookup_fn,
        }
    }
}

impl<F> DictionaryProvider for CallbackDictionaryProvider<F>
where
    F: Fn(&str) -> Vec<DictionaryEntry> + Send + Sync,
{
    fn name(&self) -> &str {
        &self.name
    }

    fn lookup(&self, word: &str) -> Vec<DictionaryEntry> {
        (self.lookup_fn)(word)
    }

    fn suggest(&self, _prefix: &str, _limit: usize) -> Vec<String> {
        Vec::new()
    }
}
