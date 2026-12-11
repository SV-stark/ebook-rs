#![cfg(feature = "python")]

use crate::UniversalEpub3Exporter;
use crate::book::Book;
use crate::kfx::writer::UniversalKfxExporter;
use crate::rag::RagChunkConfig;
use crate::section::Section;
use pyo3::exceptions::{PyKeyError, PyRuntimeError, PyValueError};
use pyo3::prelude::*;

/// Python representation of an eBook Chapter Section.
#[pyclass(name = "Section", skip_from_py_object)]
#[derive(Clone)]
pub struct PySection {
    inner: Section,
}

#[pymethods]
impl PySection {
    /// Spine index of the section.
    #[getter]
    pub fn index(&self) -> usize {
        self.inner.index
    }

    /// Relative manifest href path.
    #[getter]
    pub fn href(&self) -> String {
        self.inner.href.clone()
    }

    /// Full path within the eBook archive.
    #[getter]
    pub fn full_path(&self) -> String {
        self.inner.full_path.clone()
    }

    /// Original raw XHTML/HTML markup string.
    #[getter]
    pub fn raw_html(&self) -> String {
        self.inner.raw_html.clone()
    }

    /// Reader-ready processed HTML with asset inlining and layout rules applied.
    #[getter]
    pub fn processed_html(&self) -> String {
        self.inner.processed_html.clone()
    }

    /// Clean plain text content without HTML tags.
    #[getter]
    pub fn plain_text(&self) -> String {
        self.inner.plain_text.clone()
    }
}

/// Python representation of an eBook document.
#[pyclass(name = "Book")]
pub struct PyBook {
    inner: Book,
}

#[pymethods]
impl PyBook {
    /// Open an eBook from a local file path.
    ///
    /// Supports EPUB 2/3, KFX, MOBI, AZW3, FB2, LIT, CBZ, PDF, ODT, TXT, MD.
    #[staticmethod]
    #[allow(clippy::needless_pass_by_value)] // PyO3 requires owned PathBuf for FromPyObject conversion
    pub fn open(py: Python<'_>, path: std::path::PathBuf) -> PyResult<Self> {
        py.detach(|| Book::from_file(&path))
            .map(|book| PyBook { inner: book })
            .map_err(|e| match e {
                crate::EbookError::Io(msg) => pyo3::exceptions::PyOSError::new_err(msg),
                other => PyValueError::new_err(other.to_string()),
            })
    }

    /// Load an eBook from an in-memory byte slice.
    #[staticmethod]
    pub fn from_bytes(py: Python<'_>, bytes: &[u8]) -> PyResult<Self> {
        py.detach(|| Book::from_bytes(bytes))
            .map(|book| PyBook { inner: book })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    /// Publication title.
    #[getter]
    pub fn title(&self) -> String {
        self.inner.metadata().title.clone()
    }

    /// Authors / creators list.
    #[getter]
    pub fn authors(&self) -> Vec<String> {
        self.inner.metadata().creators.clone()
    }

    /// Languages list (BCP-47 tags).
    #[getter]
    pub fn languages(&self) -> Vec<String> {
        self.inner.metadata().languages.clone()
    }

    /// Description / summary of the book.
    #[getter]
    pub fn description(&self) -> Option<String> {
        self.inner.metadata().description.clone()
    }

    /// Total number of readable chapter sections.
    #[getter]
    pub fn section_count(&self) -> usize {
        self.inner.sections.len()
    }

    /// Retrieve cover image bytes and MIME type, if present.
    pub fn cover_image(&self, py: Python<'_>) -> Option<(Vec<u8>, String)> {
        py.detach(|| self.inner.cover_image().map(|(b, m)| (b, m.to_string())))
    }

    /// Retrieve raw resource bytes and MIME type by archive path.
    pub fn get_resource_bytes(&self, py: Python<'_>, path: &str) -> PyResult<(Vec<u8>, String)> {
        let p = path.to_string();
        py.detach(|| self.inner.get_resource_bytes(&p))
            .map(|(b, m)| (b, m.to_string()))
            .map_err(|e| PyKeyError::new_err(e.to_string()))
    }

    /// Retrieve processed Section object by 0-based spine index.
    pub fn get_section(&self, py: Python<'_>, index: usize) -> PyResult<PySection> {
        py.detach(|| self.inner.get_section(index))
            .map(|section| PySection { inner: section })
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    /// Retrieve rendered HTML section content by 0-based spine index.
    pub fn get_section_html(&self, py: Python<'_>, index: usize) -> PyResult<String> {
        py.detach(|| self.inner.get_section(index))
            .map(|section| section.processed_html)
            .map_err(|e| PyValueError::new_err(e.to_string()))
    }

    /// Retrieve Section by manifest href path.
    pub fn get_section_by_href(&self, py: Python<'_>, href: &str) -> PyResult<PySection> {
        let index = self
            .inner
            .sections
            .iter()
            .position(|s| s.href == href || s.full_path == href)
            .ok_or_else(|| PyKeyError::new_err(format!("Section href not found: {}", href)))?;
        self.get_section(py, index)
    }

    /// Generate AI / RAG document chunks with CFI citation anchors as JSON.
    #[pyo3(signature = (max_tokens=None, overlap_tokens=None))]
    pub fn to_rag_chunks_json(
        &self,
        py: Python<'_>,
        max_tokens: Option<usize>,
        overlap_tokens: Option<usize>,
    ) -> PyResult<String> {
        let config = RagChunkConfig {
            max_tokens: max_tokens.unwrap_or(512),
            overlap_tokens: overlap_tokens.unwrap_or(64),
            preserve_headings: true,
            ..Default::default()
        }
        // Python callers are untrusted: clamp before `RagChunker` multiplies `max_tokens * 4`
        // (the release profile sets `overflow-checks = true`, so that would be a hard panic).
        .sanitized();
        let chunks = py.detach(|| self.inner.to_rag_chunks(&config));
        serde_json::to_string(&chunks).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Export publication as Readium WebPub Manifest JSON.
    pub fn to_webpub_manifest_json(&self) -> PyResult<String> {
        serde_json::to_string(&self.inner.to_webpub_manifest())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Export publication metadata as JSON.
    pub fn metadata_json(&self) -> PyResult<String> {
        serde_json::to_string(self.inner.metadata())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Export publication Table of Contents as JSON.
    pub fn toc_json(&self) -> PyResult<String> {
        serde_json::to_string(self.inner.toc()).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Export character-chunk Locations index as JSON.
    pub fn locations_json(&self) -> PyResult<String> {
        serde_json::to_string(self.inner.locations())
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Generate a Readium-compliant unified Locator as JSON for a spine index and character offset.
    pub fn to_readium_locator_json(
        &self,
        spine_index: usize,
        char_offset: usize,
    ) -> PyResult<String> {
        let locator = self
            .inner
            .to_readium_locator(spine_index, char_offset)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serde_json::to_string(&locator).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Get unified e-reader progress snapshot as JSON.
    #[pyo3(signature = (spine_index, char_offset, wpm=None))]
    pub fn book_progress_json(
        &self,
        spine_index: usize,
        char_offset: usize,
        wpm: Option<u32>,
    ) -> PyResult<String> {
        let progress = self
            .inner
            .book_progress(spine_index, char_offset, wpm)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serde_json::to_string(&progress).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Reverse-lookup a Readium Locator as JSON from a whole-book progression (0.0..=1.0).
    pub fn locator_from_progression_json(&self, total_progression: f64) -> PyResult<String> {
        let locator = self
            .inner
            .locator_from_progression(total_progression)
            .map_err(|e| PyValueError::new_err(e.to_string()))?;
        serde_json::to_string(&locator).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Export book as a W3C-valid EPUB 3 ZIP archive buffer.
    pub fn export_epub3_bytes(&self, py: Python<'_>) -> PyResult<Vec<u8>> {
        py.detach(|| UniversalEpub3Exporter::export(&self.inner))
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Export book as an Amazon KFX binary container buffer.
    pub fn export_kfx_bytes(&self, py: Python<'_>) -> PyResult<Vec<u8>> {
        py.detach(|| UniversalKfxExporter::export(&self.inner))
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Export this book to any supported output format by name/extension
    /// (epub, kepub, kfx, fb2, html, htmlz, txt, txtz, md, oeb, zip, tcr, docx, odt, rtf, pmlz, rb, typst, adoc, org, rst).
    pub fn export_format_bytes(&self, py: Python<'_>, format: &str) -> PyResult<Vec<u8>> {
        let fmt = format.to_string();
        py.detach(|| self.inner.export_format_bytes(&fmt))
            .map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }

    /// Enable 2-Page Manga Spread mode (Right-to-Left reading progression).
    pub fn enable_manga_mode(&mut self) {
        crate::cbz::CbzBook::enable_manga_mode(&mut self.inner);
    }

    /// Pre-fetch adjacent comic page images into memory for zero-latency rendering.
    #[pyo3(signature = (current_index=0, window=3))]
    pub fn prefetch_comic_pages(
        &self,
        current_index: usize,
        window: usize,
    ) -> Vec<(usize, String, Vec<u8>)> {
        crate::cbz::CbzBook::prefetch_page_images(&self.inner, current_index, window)
    }

    /// Search full-text content of the book for a query string.
    ///
    /// The result count is capped (see [`SearchEngine::DEFAULT_MAX_RESULTS`]) so a broad query
    /// cannot build an unbounded result set across the FFI boundary.
    pub fn search(&self, py: Python<'_>, query: &str) -> PyResult<String> {
        let q = query.to_string();
        let results = py.detach(|| self.inner.search(&q));
        serde_json::to_string(&results).map_err(|e| PyRuntimeError::new_err(e.to_string()))
    }
}

/// PyO3 Module entry point for Python `import ebook_rs`.
#[pymodule]
fn ebook_rs(_py: Python, m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_class::<PySection>()?;
    m.add_class::<PyBook>()?;
    Ok(())
}
