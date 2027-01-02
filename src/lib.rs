//! # `ebook-rs`
//!
//! High-performance, pure-Rust multi-format eBook parsing, conversion, and reader engine
//! supporting EPUB 2/3, KEPUB, KFX, MOBI, AZW3, FB2, LIT, CBZ, PDF, DOCX, ODT, RTF,
//! PPTX, HTML, TXT, Markdown, Typst, AsciiDoc, Org, RST, and LaTeX.
//!
//! ## Quick Start
//!
//! ```no_run
//! use ebook_rs::prelude::*;
//!
//! fn main() -> Result<()> {
//!     let book = Book::from_file("book.epub")?;
//!     println!("Title: {}", book.metadata().title);
//!     println!("Sections: {}", book.sections().len());
//!
//!     for hit in book.search("whale").into_iter().take(5) {
//!         println!("[{}] {}", hit.cfi, hit.snippet);
//!     }
//!     Ok(())
//! }
//! ```
//!
//! ## Opening with Options
//!
//! Use [`Book::options()`] ([`BookOpenOptions`]) when you need an LCP passphrase, lazy section
//! hydration, a fallback title, or memory-mapped I/O:
//!
//! ```no_run
//! use ebook_rs::Book;
//!
//! let book = Book::options()
//!     .passphrase("my-secret")
//!     .enable_lazy()
//!     .open_file("protected.epub")?;
//! # Ok::<(), ebook_rs::EbookError>(())
//! ```
//!
//! ## Feature Flags
//!
//! | Feature | Default | Description |
//! |---|---|---|
//! | `server` | yes | Built-in HTTP reader server, web UI, and `ebook-rs` CLI (`tiny_http`, `url`, `lexopt`) |
//! | `opds` | yes | OPDS 1.2 Atom & OPDS 2.0 JSON catalog client/server |
//! | `parallel` | yes | Parallel section processing via `rayon` |
//! | `mmap` | yes | Memory-mapped file opening via `memmap2` |
//! | `mcp` | yes | Built-in 18-tool Model Context Protocol server |
//! | `ffi` | no | C ABI (`extern "C"`) bindings in `ffi` |
//! | `pdf` | no | PDF input parsing via `unpdf` (pure-Rust PDF output is always enabled) |
//! | `async` | no | Tokio-backed non-blocking loaders in `book::async_api` |
//! | `wasm` | no | `wasm-bindgen` browser bindings |
//! | `python` | no | PyO3 Python extension module |
//! | `uniffi` | no | Mozilla UniFFI mobile bindings |
//! | `mimalloc` | no | `mimalloc` global allocator for the CLI binary (links `libmimalloc-sys`) |

#![cfg_attr(docsrs, feature(doc_cfg))]

pub mod analytics;
pub mod annotations;
pub mod archive;
pub mod book;
pub mod cbz;
pub mod cfi;
pub mod citation;
pub mod deobfuscate;
pub mod dictionary;
pub mod docx;
pub mod dom;
pub mod error;
pub mod fb2;
#[cfg(feature = "ffi")]
pub mod ffi;
pub mod fingerprint;
pub mod footnote;
pub mod formats;
pub mod kfx;
pub mod layout;
pub mod lcp;
pub mod library;
pub mod lit;
pub mod locations;
#[cfg(feature = "mcp")]
pub mod mcp;
pub mod media_overlay;
pub mod metadata;
pub mod mobi;
pub mod nav;
pub mod odt;
#[cfg(feature = "opds")]
pub mod opds;
pub mod opf;
pub mod optimizer;
pub mod paginator;
pub mod pdf;
pub mod pipeline;
pub mod pool;
#[cfg(feature = "python")]
pub mod python;
pub mod rag;
pub mod rtf;
pub mod sample_builder;
pub mod sanitizer;
pub mod search;
pub mod section;
pub mod stream_zip;
pub mod sync;
pub mod treesitter;
pub mod txt;
#[cfg(feature = "uniffi")]
pub mod uniffi_api;
pub mod validator;
#[cfg(feature = "wasm")]
pub mod wasm;
pub mod webpub;
pub mod xray;

#[cfg(feature = "server")]
pub mod server;
#[cfg(feature = "server")]
pub mod web_ui;

#[cfg(feature = "mcp")]
pub use mcp::{
    McpTool, McpToolHandler, McpToolRegistry, process_mcp_request,
    process_mcp_request_with_registry, run_mcp_server, run_mcp_server_with_registry,
};

pub use analytics::ReadingAnalytics;
pub use annotations::{Annotation, AnnotationManager, AnnotationType};
pub use archive::{EpubArchive, HttpRangeRequest, resolve_relative_path};
pub use book::{
    Book, BookOpenOptions, BookSummary, ConversionOptions, ReaderViewOptions, RenderCacheKey,
    RenderedSectionView, ResourcePayload,
};
pub use cbz::CbzBook;
pub use cfi::{Cfi, CfiDomTarget, CfiOffset, CfiPath, CfiStep};
pub use citation::{CitationExporter, CitationStyle};
pub use deobfuscate::FontDeobfuscator;
pub use dictionary::{
    CallbackDictionaryProvider, DictionaryEntry, DictionaryProvider, DictionaryRegistry,
    FreeDictProvider, MDictHeader, MDictProvider, StarDictProvider,
};
pub use docx::DocxBook;
pub use dom::{
    DomNode, EbookDomTree, MathNode, decode_bytes_with_encoding, decode_html_entities,
    parse_mathml, sanitize_and_repair_xml,
};
pub use error::{EbookError, Result};
pub use fb2::Fb2Book;
pub use fingerprint::{BookFingerprint, FingerprintGenerator};
pub use footnote::Footnote;
pub use kfx::{KFX_MAGIC_CONT, KfxBook, UniversalKfxExporter};
pub use layout::{
    AssetDeliveryStrategy, FlowMode, LayoutMode, RenditionLayout, SpreadMode, SyntheticSpread,
    Theme, ViewportManagerConfig, WritingMode,
};
pub use lcp::{LcpDecryptor, LcpLicense, LcpRights, LcpUser};
pub use library::{LibraryBookEntry, LibraryIndex, LibraryScanReport, LibrarySearchHit};
pub use lit::LitBook;
pub use locations::{
    AdePageEntry, BookProgress, LocationEntry, Locations, LocatorLocations, ReadiumLocator,
};
pub use media_overlay::{
    MediaOverlayPackage, MediaOverlayParallel, MediaOverlaySequence, SmilAudioClip, SmilClock,
    SmilTextRef,
};
pub use metadata::{
    AccessibilityMetadata, GuideItem, ManifestItem, Metadata, PageProgressionDirection, SpineItem,
};
pub use mobi::{MobiBook, decompress_palmdoc};
pub use nav::{Landmark, NavPoint, NavPointFlat, PageListItem, TocSearchResult};
pub use odt::OdtBook;
#[cfg(feature = "opds")]
pub use opds::{OpdsEntry, OpdsFeed, OpdsLink};
pub use optimizer::{EpubOptimizer, EpubOptimizerOptions, OptimizationReport};
pub use paginator::{PageRange, ReflowPaginator, SectionPageMap};
pub use pdf::PdfBook;
pub use pipeline::{
    AutoCoverTransform, BookTransform, RegexReplaceTransform, SanitizeTransform,
    SmartTypographyTransform, StripEmptyParagraphsTransform, TransformPipeline,
};
pub use pool::{
    BookPool, BookPoolConfig, BookPoolStats, ByteSource, CallbackByteSource, FileByteSource,
    MemoryByteSource, read_zip_central_directory,
};
pub use rag::{RagChunk, RagChunkConfig, RagChunker};
pub use rtf::RtfBook;
pub use sample_builder::generate_sample_epub;
pub use sanitizer::{
    SanitizeOptions, ThemeMode, TypographySettings, generate_readium_css,
    remap_css_colors_for_theme, render_section_for_reader, sanitize_xhtml,
    transform_bionic_reading,
};
pub use search::{CaseSensitivity, SearchEngine, SearchResult};
pub use section::{Section, TtsWordToken, inline_stylesheet_rules};
pub use stream_zip::{ZipEntryLocation, ZipHeaderReader};
pub use sync::{KoreaderProgress, ReadingPosition, ReadingSession, SyncState, SyncedAnnotation};
pub use treesitter::{ExtractedCodeBlock, SyntaxHighlightEngine, SyntaxNodeInfo, TreeSitterEngine};
pub use txt::TxtBook;
#[cfg(feature = "uniffi")]
pub use uniffi_api::{UniBook, UniSearchResult, UniSectionSummary};
pub use validator::{
    EpubValidator, UniversalEpub3Exporter, ValidationError, ValidationReport, ValidationSeverity,
};
pub use webpub::{WebpubLink, WebpubManifest, WebpubMetadata};
pub use xray::{XRayEntity, XRayExtractor, XRayIndex, XRayMention};

#[cfg(feature = "server")]
pub use server::ReaderServer;

#[cfg(feature = "wasm")]
pub use wasm::WasmBook;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();

/// Convenient re-exports for common `ebook-rs` workflows.
pub mod prelude {
    pub use crate::book::{Book, BookOpenOptions, ConversionOptions};
    pub use crate::error::{EbookError, Result};
    pub use crate::layout::{RenditionLayout, Theme};
    pub use crate::metadata::Metadata;
    pub use crate::search::SearchResult;
    pub use crate::section::Section;
}
