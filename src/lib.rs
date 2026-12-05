pub mod analytics;
pub mod annotations;
pub mod archive;
pub mod book;
pub mod cbz;
pub mod cfi;
pub mod citation;
pub mod deobfuscate;
pub mod docx;
pub mod dom;
pub mod error;
pub mod fb2;
pub mod ffi;
pub mod fingerprint;
pub mod footnote;
pub mod formats;
pub mod kfx;
pub mod layout;
pub mod lcp;
pub mod lit;
pub mod locations;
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
#[cfg(feature = "python")]
pub mod python;
pub mod rag;
pub mod rtf;
pub mod sample_builder;
pub mod search;
pub mod section;
pub mod stream_zip;
pub mod treesitter;
pub mod txt;
pub mod uniffi_api;
pub mod validator;
pub mod wasm;
pub mod webpub;

#[cfg(feature = "server")]
pub mod server;
#[cfg(feature = "server")]
pub mod web_ui;

pub use mcp::{
    McpTool, McpToolHandler, McpToolRegistry, process_mcp_request,
    process_mcp_request_with_registry, run_mcp_server, run_mcp_server_with_registry,
};

pub use analytics::ReadingAnalytics;
pub use annotations::{Annotation, AnnotationManager, AnnotationType};
pub use archive::{EpubArchive, HttpRangeRequest};
pub use book::{Book, ConversionOptions, RenderCacheKey};
pub use cbz::CbzBook;
pub use cfi::{Cfi, CfiDomTarget, CfiOffset, CfiPath, CfiStep};
pub use citation::{CitationExporter, CitationStyle};
pub use deobfuscate::FontDeobfuscator;
pub use docx::DocxBook;
pub use dom::{
    DomNode, EbookDomTree, decode_bytes_with_encoding, decode_html_entities,
    sanitize_and_repair_xml,
};
pub use error::EbookError;
pub use fb2::Fb2Book;
pub use fingerprint::{BookFingerprint, FingerprintGenerator};
pub use footnote::Footnote;
pub use kfx::{KFX_MAGIC_CONT, KfxBook, UniversalKfxExporter};
pub use layout::{
    AssetDeliveryStrategy, FlowMode, LayoutMode, RenditionLayout, SpreadMode, SyntheticSpread,
    Theme, ViewportManagerConfig, WritingMode,
};
pub use lcp::{LcpDecryptor, LcpLicense, LcpRights, LcpUser};
pub use lit::LitBook;
pub use locations::{BookProgress, LocationEntry, Locations, LocatorLocations, ReadiumLocator};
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
pub use rag::{RagChunk, RagChunkConfig, RagChunker};
pub use rtf::RtfBook;
pub use sample_builder::generate_sample_epub;
pub use search::{SearchEngine, SearchResult};
pub use section::{Section, TtsWordToken, inline_stylesheet_rules};
pub use stream_zip::{ZipEntryLocation, ZipHeaderReader};
pub use treesitter::{ExtractedCodeBlock, SyntaxHighlightEngine, SyntaxNodeInfo, TreeSitterEngine};
pub use txt::TxtBook;
pub use uniffi_api::{UniBook, UniSearchResult, UniSectionSummary};
pub use validator::{
    EpubValidator, UniversalEpub3Exporter, ValidationError, ValidationReport, ValidationSeverity,
};
pub use webpub::{WebpubLink, WebpubManifest, WebpubMetadata};

#[cfg(feature = "server")]
pub use server::ReaderServer;

#[cfg(feature = "wasm")]
pub use wasm::WasmBook;

#[cfg(feature = "uniffi")]
uniffi::setup_scaffolding!();
