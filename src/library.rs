use crate::book::Book;
use crate::cfi::Cfi;
use crate::error::EbookError;
use crate::fingerprint::BookFingerprint;
use ahash::{AHashMap, AHashSet};
use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use serde::{Deserialize, Serialize};
use std::io::{Read, Write};
use std::path::Path;
use std::time::UNIX_EPOCH;

/// Metadata and structural summary for a book stored in [`LibraryIndex`].
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibraryBookEntry {
    pub book_id: String,
    pub path: String,
    pub title: String,
    pub authors: Vec<String>,
    pub language: Option<String>,
    pub series: Option<String>,
    pub series_index: Option<f64>,
    pub subjects: Vec<String>,
    pub section_count: usize,
    pub ade_page_count: usize,
    pub fingerprint: BookFingerprint,
    pub file_size: u64,
    pub modified_unix_ms: u64,
}

/// Summary returned by [`LibraryIndex::scan_dir`].
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct LibraryScanReport {
    pub scanned: usize,
    pub added: usize,
    pub updated: usize,
    pub unchanged: usize,
    pub failed: usize,
}

/// Cross-library search hit with book metadata, section index, CFI, and snippet.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LibrarySearchHit {
    pub book_id: String,
    pub title: String,
    pub path: String,
    pub section_index: usize,
    pub cfi: String,
    pub score: f64,
    pub snippet: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Posting {
    book_id: String,
    section_index: usize,
    char_offset: usize,
    tf: u32,
}

/// Multi-book library catalog with incremental scanning, deduplication, and inverted search.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct LibraryIndex {
    books: AHashMap<String, LibraryBookEntry>,
    postings: AHashMap<String, Vec<Posting>>,
    section_snippets: AHashMap<String, Vec<String>>,
}

impl LibraryIndex {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn len(&self) -> usize {
        self.books.len()
    }

    pub fn is_empty(&self) -> bool {
        self.books.is_empty()
    }

    pub fn books(&self) -> impl Iterator<Item = &LibraryBookEntry> {
        self.books.values()
    }

    pub fn get(&self, book_id: &str) -> Option<&LibraryBookEntry> {
        self.books.get(book_id)
    }

    /// Remove a book and its postings from the index.
    pub fn remove_book(&mut self, book_id: &str) -> bool {
        if self.books.remove(book_id).is_none() {
            return false;
        }
        self.section_snippets.remove(book_id);
        self.postings.retain(|_, list| {
            list.retain(|p| p.book_id != book_id);
            !list.is_empty()
        });
        true
    }

    /// Incrementally scan a directory of eBooks, skipping files whose size & mtime are unchanged.
    pub fn scan_dir(
        &mut self,
        dir: &Path,
        recursive: bool,
    ) -> Result<LibraryScanReport, EbookError> {
        let mut files = Vec::new();
        collect_ebook_files(dir, recursive, 0, &mut files)?;
        let mut report = LibraryScanReport::default();

        for path in files {
            report.scanned += 1;
            let meta = match std::fs::metadata(&path) {
                Ok(m) => m,
                Err(_) => {
                    report.failed += 1;
                    continue;
                }
            };
            let file_size = meta.len();
            let modified_unix_ms = meta
                .modified()
                .ok()
                .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
                .map(|d| d.as_millis() as u64)
                .unwrap_or(0);
            let book_id = path.to_string_lossy().replace('\\', "/");

            if let Some(existing) = self.books.get(&book_id)
                && existing.file_size == file_size
                && existing.modified_unix_ms == modified_unix_ms
            {
                report.unchanged += 1;
                continue;
            }

            let existed = self.books.contains_key(&book_id);
            match Book::from_file(&path) {
                Ok(book) => {
                    self.index_book(&book_id, &book_id, &book, file_size, modified_unix_ms);
                    if existed {
                        report.updated += 1;
                    } else {
                        report.added += 1;
                    }
                }
                Err(_) => report.failed += 1,
            }
        }
        Ok(report)
    }

    /// Index (or re-index) an in-memory `Book` under `book_id`.
    pub fn index_book(
        &mut self,
        book_id: impl Into<String>,
        path: impl Into<String>,
        book: &Book,
        file_size: u64,
        modified_unix_ms: u64,
    ) {
        let book_id = book_id.into();
        self.remove_book(&book_id);

        let meta = book.metadata();
        let entry = LibraryBookEntry {
            book_id: book_id.clone(),
            path: path.into(),
            title: meta.title.clone(),
            authors: meta.creators.clone(),
            language: meta.languages.first().cloned(),
            series: meta.series.clone(),
            series_index: meta.series_index,
            subjects: meta.subjects.clone(),
            section_count: book.sections.len(),
            ade_page_count: book.ade_page_count(),
            fingerprint: book.fingerprint(),
            file_size,
            modified_unix_ms,
        };
        self.books.insert(book_id.clone(), entry);

        let mut snippets = Vec::with_capacity(book.sections.len());
        // Index title and author tokens at section 0 so title/author queries also match.
        let mut header_tokens: AHashMap<String, u32> = AHashMap::new();
        for tok in meta
            .title
            .split(|c: char| !c.is_alphanumeric())
            .chain(
                meta.creators
                    .iter()
                    .flat_map(|a| a.split(|c: char| !c.is_alphanumeric())),
            )
            .filter(|s| s.len() >= 2)
        {
            *header_tokens.entry(tok.to_ascii_lowercase()).or_insert(0) += 2;
        }
        for (term, tf) in header_tokens {
            self.postings.entry(term).or_default().push(Posting {
                book_id: book_id.clone(),
                section_index: 0,
                char_offset: 0,
                tf,
            });
        }

        for sec_idx in 0..book.sections.len() {
            let text = book
                .get_section(sec_idx)
                .map(|s| s.plain_text.clone())
                .unwrap_or_default();
            snippets.push(text.clone());

            let mut term_counts: AHashMap<String, (usize, u32)> = AHashMap::new();
            let mut word_start: Option<(usize, usize)> = None;
            for (char_pos, (b_idx, ch)) in text.char_indices().enumerate() {
                if ch.is_alphanumeric() {
                    if word_start.is_none() {
                        word_start = Some((b_idx, char_pos));
                    }
                } else if let Some((sb, sc)) = word_start.take() {
                    let tok = text[sb..b_idx].to_ascii_lowercase();
                    if tok.len() >= 2 {
                        let e = term_counts.entry(tok).or_insert((sc, 0));
                        e.1 += 1;
                    }
                }
            }
            if let Some((sb, sc)) = word_start {
                let tok = text[sb..].to_ascii_lowercase();
                if tok.len() >= 2 {
                    let e = term_counts.entry(tok).or_insert((sc, 0));
                    e.1 += 1;
                }
            }

            for (term, (first_off, tf)) in term_counts {
                self.postings.entry(term).or_default().push(Posting {
                    book_id: book_id.clone(),
                    section_index: sec_idx,
                    char_offset: first_off,
                    tf,
                });
            }
        }
        self.section_snippets.insert(book_id, snippets);
    }

    /// Search across all indexed books using the inverted token index.
    pub fn search(&self, query: &str, limit: usize) -> Vec<LibrarySearchHit> {
        let terms: Vec<String> = query
            .split(|c: char| !c.is_alphanumeric())
            .filter(|s| s.len() >= 2)
            .map(|s| s.to_ascii_lowercase())
            .collect();
        if terms.is_empty() || limit == 0 {
            return Vec::new();
        }

        let total_docs = self.books.len().max(1) as f64;
        let mut scores: AHashMap<(String, usize), (f64, usize)> = AHashMap::new();

        for term in &terms {
            let Some(postings) = self.postings.get(term) else {
                continue;
            };
            let df = postings
                .iter()
                .map(|p| p.book_id.as_str())
                .collect::<AHashSet<_>>()
                .len()
                .max(1) as f64;
            let idf = ((total_docs - df + 0.5) / (df + 0.5) + 1.0).ln().max(0.1);
            for p in postings {
                let tf_weight = 1.0 + (p.tf as f64).ln();
                let entry = scores
                    .entry((p.book_id.clone(), p.section_index))
                    .or_insert((0.0, p.char_offset));
                entry.0 += tf_weight * idf;
                entry.1 = entry.1.min(p.char_offset);
            }
        }

        let mut hits: Vec<LibrarySearchHit> = scores
            .into_iter()
            .filter_map(|((book_id, section_index), (score, char_offset))| {
                let book = self.books.get(&book_id)?;
                let snippet = self
                    .section_snippets
                    .get(&book_id)
                    .and_then(|v| v.get(section_index))
                    .map(|txt| make_snippet(txt, char_offset))
                    .unwrap_or_default();
                let cfi = Cfi::from_spine_index(section_index, None, char_offset).to_string();
                Some(LibrarySearchHit {
                    book_id,
                    title: book.title.clone(),
                    path: book.path.clone(),
                    section_index,
                    cfi,
                    score,
                    snippet,
                })
            })
            .collect();

        hits.sort_by(|a, b| {
            b.score
                .total_cmp(&a.score)
                .then_with(|| a.title.cmp(&b.title))
        });
        hits.truncate(limit);
        hits
    }

    /// Group books sharing identical content fingerprints (for deduplication).
    pub fn duplicates(&self) -> Vec<Vec<&LibraryBookEntry>> {
        let mut groups: AHashMap<&str, Vec<&LibraryBookEntry>> = AHashMap::new();
        for entry in self.books.values() {
            groups
                .entry(entry.fingerprint.content_hash.as_str())
                .or_default()
                .push(entry);
        }
        groups.into_values().filter(|g| g.len() > 1).collect()
    }

    pub fn filter_by_author(&self, author_query: &str) -> Vec<&LibraryBookEntry> {
        let q = author_query.to_ascii_lowercase();
        self.books
            .values()
            .filter(|b| {
                b.authors
                    .iter()
                    .any(|a| a.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn filter_by_series(&self, series_query: &str) -> Vec<&LibraryBookEntry> {
        let q = series_query.to_ascii_lowercase();
        self.books
            .values()
            .filter(|b| {
                b.series
                    .as_deref()
                    .is_some_and(|s| s.to_ascii_lowercase().contains(&q))
            })
            .collect()
    }

    pub fn filter_by_language(&self, lang: &str) -> Vec<&LibraryBookEntry> {
        let q = lang.to_ascii_lowercase();
        self.books
            .values()
            .filter(|b| {
                b.language
                    .as_deref()
                    .is_some_and(|l| l.to_ascii_lowercase() == q)
            })
            .collect()
    }

    /// Serialize the index to gzip-compressed JSON bytes for fast persistence.
    pub fn to_bytes(&self) -> Result<Vec<u8>, EbookError> {
        let json = serde_json::to_vec(self)
            .map_err(|e| EbookError::Custom(format!("Failed to serialize LibraryIndex: {e}")))?;
        let mut enc = GzEncoder::new(Vec::new(), Compression::fast());
        enc.write_all(&json)?;
        Ok(enc.finish()?)
    }

    /// Restore a [`LibraryIndex`] from gzip-compressed JSON bytes produced by [`LibraryIndex::to_bytes`].
    pub fn from_bytes(bytes: &[u8]) -> Result<Self, EbookError> {
        let mut dec = GzDecoder::new(bytes);
        let mut json = Vec::new();
        dec.read_to_end(&mut json)?;
        serde_json::from_slice(&json)
            .map_err(|e| EbookError::Custom(format!("Failed to deserialize LibraryIndex: {e}")))
    }
}

fn make_snippet(text: &str, char_offset: usize) -> String {
    let start_char = char_offset.saturating_sub(40);
    let snippet: String = text.chars().skip(start_char).take(140).collect();
    snippet.split_whitespace().collect::<Vec<_>>().join(" ")
}

fn collect_ebook_files(
    dir: &Path,
    recursive: bool,
    depth: usize,
    out: &mut Vec<std::path::PathBuf>,
) -> Result<(), EbookError> {
    if depth > 12 {
        return Ok(());
    }
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        let path = entry.path();
        let meta = std::fs::symlink_metadata(&path)?;
        if meta.file_type().is_symlink() {
            continue;
        }
        if meta.is_dir() {
            if recursive {
                collect_ebook_files(&path, recursive, depth + 1, out)?;
            }
            continue;
        }
        let ext = path
            .extension()
            .and_then(|e| e.to_str())
            .unwrap_or("")
            .to_ascii_lowercase();
        if matches!(
            ext.as_str(),
            "epub" | "kepub" | "kfx" | "mobi" | "azw3" | "fb2" | "pdf" | "docx" | "odt" | "md"
        ) {
            out.push(path);
        }
    }
    Ok(())
}
