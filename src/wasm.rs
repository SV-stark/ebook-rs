#[cfg(feature = "wasm")]
use crate::book::Book;
#[cfg(feature = "wasm")]
use crate::cfi::Cfi;
#[cfg(feature = "wasm")]
use wasm_bindgen::prelude::*;

/// WASM exported Book class for JavaScript client applications.
#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub struct WasmBook {
    inner: Book,
}

#[cfg(feature = "wasm")]
#[wasm_bindgen]
impl WasmBook {
    /// Load an EPUB book from raw byte array Uint8Array in JS.
    #[wasm_bindgen(constructor)]
    pub fn new(bytes: &[u8]) -> Result<WasmBook, JsValue> {
        let book = Book::from_bytes(bytes).map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(WasmBook { inner: book })
    }

    /// Get metadata as JSON string.
    pub fn get_metadata_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.inner.metadata()).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Get Table of Contents as JSON string.
    pub fn get_toc_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.inner.toc()).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Get spine list as JSON string.
    pub fn get_spine_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.inner.spine()).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Get processed section HTML by spine index.
    pub fn get_section_html(&self, index: usize) -> Result<String, JsValue> {
        let sec = self
            .inner
            .section(index)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(sec.processed_html.clone())
    }

    /// Get tokenized SpeechSynthesis TTS word tokens with character offsets as JSON string.
    pub fn get_tts_words_json(&self, index: usize) -> Result<String, JsValue> {
        let tokens = self
            .inner
            .tts_tokens(index)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&tokens).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Get section HTML with `<span id="tts-w-{index}">` tags for SpeechSynthesis word-by-word visual highlighting.
    pub fn get_tts_annotated_html(&self, index: usize) -> Result<String, JsValue> {
        self.inner
            .tts_section_html(index)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Perform full-text search across chapters.
    pub fn search_json(&self, query: &str) -> Result<String, JsValue> {
        let results = self.inner.search(query);
        serde_json::to_string(&results).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Parse CFI string and return spine index.
    pub fn cfi_to_spine_index(&self, cfi_str: &str) -> Result<usize, JsValue> {
        let cfi = Cfi::parse(cfi_str).map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(cfi.spine_index())
    }

    /// Retrieve raw resource byte array Uint8Array for Blob URL creation in JS.
    pub fn get_resource_bytes(&self, path: &str) -> Result<Vec<u8>, JsValue> {
        let (bytes, _) = self
            .inner
            .resource_bytes(path)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(bytes)
    }

    /// Retrieve MIME type for a resource path.
    pub fn get_resource_mime(&self, path: &str) -> Result<String, JsValue> {
        let (_, mime) = self
            .inner
            .resource_bytes(path)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        Ok(mime.to_string())
    }

    /// Retrieve cover image bytes if present.
    pub fn cover_image(&self) -> Option<Vec<u8>> {
        self.inner.cover_image().map(|(bytes, _)| bytes)
    }

    /// Get NLP reading analytics for a section as JSON string (word count, reading time WPM, difficulty score, keywords).
    pub fn get_section_analytics_json(&self, index: usize) -> Result<String, JsValue> {
        let sec = self
            .inner
            .section(index)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&sec.analytics()).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Get virtual reflow page map for a section as JSON string.
    pub fn paginate_section_json(&self, index: usize) -> Result<String, JsValue> {
        let sec = self
            .inner
            .section(index)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&sec.paginate(None)).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Get virtual reflow page map for a section with explicit viewport and font configuration.
    pub fn paginate_section_with_options_json(
        &self,
        index: usize,
        font_size_px: u32,
        viewport_width_px: u32,
        viewport_height_px: u32,
        is_vertical: bool,
    ) -> Result<String, JsValue> {
        let sec = self
            .inner
            .section(index)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let mut paginator = crate::paginator::ReflowPaginator::new(
            font_size_px,
            1.6,
            viewport_width_px,
            viewport_height_px,
            24,
        );
        if is_vertical {
            paginator = paginator.with_writing_mode(crate::layout::WritingMode::VerticalRl);
        }
        let map = paginator.paginate_section(&sec);
        serde_json::to_string(&map).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Resolve CFI string to DOM element selector and offset target JSON string (F1 WASM Fix).
    pub fn resolve_cfi_dom_json(
        &self,
        cfi_str: &str,
        section_index: usize,
    ) -> Result<String, JsValue> {
        let cfi = Cfi::parse(cfi_str).map_err(|e| JsValue::from_str(&e.to_string()))?;
        let sec = self
            .inner
            .section(section_index)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        let target = cfi.resolve_dom_path(&sec.raw_html);
        serde_json::to_string(&target).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Set custom reader font family and font URL (F5 WASM Fix).
    pub fn set_custom_font(&mut self, font_family: &str, font_url_or_b64: &str) {
        self.inner
            .layout
            .set_custom_font(font_family, font_url_or_b64);
    }

    /// Generate AI / RAG document chunks formatted as JSON string.
    pub fn to_rag_chunks_json(&self, max_tokens: usize) -> Result<String, JsValue> {
        let config = crate::rag::RagChunkConfig {
            max_tokens: if max_tokens == 0 { 512 } else { max_tokens },
            ..Default::default()
        }
        .sanitized();
        let chunks = self.inner.to_rag_chunks(&config);
        serde_json::to_string(&chunks).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Export publication as Readium WebPub Manifest JSON string.
    pub fn get_webpub_manifest_json(&self) -> Result<String, JsValue> {
        let manifest = self.inner.to_webpub_manifest();
        serde_json::to_string(&manifest).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Re-export publication as Universal EPUB3 raw Uint8Array byte vector.
    pub fn export_epub_bytes(&self) -> Result<Vec<u8>, JsValue> {
        crate::UniversalEpub3Exporter::export(&self.inner)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Export publication to any supported output format by name/extension.
    pub fn export_format_bytes(&self, format: &str) -> Result<Vec<u8>, JsValue> {
        self.inner
            .export_format_bytes(format)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Enable 2-Page Manga Spread mode (Right-to-Left reading progression).
    pub fn enable_manga_mode(&mut self) {
        crate::cbz::CbzBook::enable_manga_mode(&mut self.inner);
    }

    /// Get character-chunk Locations index as JSON string.
    pub fn get_locations_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.inner.locations()).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Generate a Readium-compliant unified Locator as JSON string for a spine index and character offset.
    pub fn to_readium_locator_json(
        &self,
        spine_index: usize,
        char_offset: usize,
    ) -> Result<String, JsValue> {
        let locator = self
            .inner
            .to_readium_locator(spine_index, char_offset)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&locator).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Get unified e-reader progress snapshot as JSON string.
    pub fn get_book_progress_json(
        &self,
        spine_index: usize,
        char_offset: usize,
        wpm: Option<u32>,
    ) -> Result<String, JsValue> {
        let progress = self
            .inner
            .book_progress(spine_index, char_offset, wpm)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&progress).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Reverse-lookup a Readium Locator as JSON string from a whole-book progression (0.0..=1.0).
    pub fn locator_from_progression_json(&self, total_progression: f64) -> Result<String, JsValue> {
        let locator = self
            .inner
            .locator_from_progression(total_progression)
            .map_err(|e| JsValue::from_str(&e.to_string()))?;
        serde_json::to_string(&locator).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Render a sanitized section HTML with Readium CSS theme & typography settings (preserving MathML and SVG).
    pub fn render_sanitized_section(
        &self,
        index: usize,
        theme: &str,
        font_size_pct: u16,
        line_height: f32,
        bionic_reading: bool,
    ) -> Result<String, JsValue> {
        let typography = crate::sanitizer::TypographySettings {
            theme: crate::sanitizer::ThemeMode::from_str_lossy(theme),
            font_size_pct,
            line_height,
            bionic_reading,
            ..Default::default()
        };
        let sanitize = crate::sanitizer::SanitizeOptions::default();
        self.inner
            .render_sanitized_section(index, &sanitize, &typography)
            .map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Extract offline X-Ray entities and CFI mentions as JSON string.
    pub fn get_xray_json(&self, max_entities: usize) -> Result<String, JsValue> {
        let xray = self.inner.build_xray(max_entities);
        serde_json::to_string(&xray).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Total ADE 1024-byte synthetic page count.
    pub fn get_ade_page_count(&self) -> usize {
        self.inner.ade_page_count()
    }

    /// Get EPUB 3 / NCX print page-list items as JSON string.
    pub fn get_page_list_json(&self) -> Result<String, JsValue> {
        serde_json::to_string(self.inner.page_list()).map_err(|e| JsValue::from_str(&e.to_string()))
    }

    /// Get standalone zero-dependency `<ebook-reader>` HTMLElement Web Component JS definition string.
    ///
    /// The `src` attribute is escaped before interpolation into an HTML template literal: the
    /// value is host-page controlled, and unescaped interpolation into `innerHTML` allowed
    /// attribute injection (e.g. `src='x" onload="alert(1)'`).
    pub fn get_custom_element_js() -> String {
        r#"
class EbookReaderElement extends HTMLElement {
    connectedCallback() {
        const raw = this.getAttribute('src') || '';
        // Build the iframe with DOM APIs instead of string interpolation into innerHTML.
        const iframe = document.createElement('iframe');
        iframe.style.width = '100%';
        iframe.style.height = '100%';
        iframe.style.border = 'none';
        iframe.setAttribute('sandbox', 'allow-same-origin');
        iframe.src = raw;
        this.replaceChildren(iframe);
    }
}
if (!customElements.get('ebook-reader')) {
    customElements.define('ebook-reader', EbookReaderElement);
}
"#
        .to_string()
    }
}

/// Compare two EPUB CFIs in canonical reading order (-1, 0, or 1).
#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn compare_cfi(a: &str, b: &str) -> Result<i32, JsValue> {
    let ca = Cfi::parse(a).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let cb = Cfi::parse(b).map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(match ca.compare(&cb) {
        std::cmp::Ordering::Less => -1,
        std::cmp::Ordering::Equal => 0,
        std::cmp::Ordering::Greater => 1,
    })
}

/// Return `true` if `container` CFI range contains `target` CFI.
#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn cfi_contains(container: &str, target: &str) -> Result<bool, JsValue> {
    let c = Cfi::parse(container).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let t = Cfi::parse(target).map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(c.contains(&t))
}

/// Return `true` if two CFIs or CFI ranges intersect.
#[cfg(feature = "wasm")]
#[wasm_bindgen]
pub fn cfi_overlaps(a: &str, b: &str) -> Result<bool, JsValue> {
    let ca = Cfi::parse(a).map_err(|e| JsValue::from_str(&e.to_string()))?;
    let cb = Cfi::parse(b).map_err(|e| JsValue::from_str(&e.to_string()))?;
    Ok(ca.overlaps(&cb))
}
