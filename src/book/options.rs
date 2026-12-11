use super::Book;
use crate::archive::EpubArchive;
use crate::error::EbookError;
use std::path::Path;

/// Builder for opening a [`Book`] with custom options (passphrase, lazy hydration,
/// title fallback, or memory-mapped I/O).
///
/// # Example
/// ```no_run
/// use ebook_rs::Book;
///
/// let book = Book::options()
///     .passphrase("my-secret")
///     .lazy(true)
///     .open_file("protected.epub")?;
/// # Ok::<(), ebook_rs::EbookError>(())
/// ```
#[derive(Debug, Clone, Default)]
#[must_use]
pub struct BookOpenOptions {
    passphrase: Option<String>,
    title_fallback: Option<String>,
    lazy: bool,
    #[cfg(feature = "mmap")]
    mmap: bool,
}

impl BookOpenOptions {
    /// Creates a default set of options for opening a [`Book`].
    pub fn new() -> Self {
        Self::default()
    }

    /// Sets an optional Readium LCP passphrase for decrypting protected books.
    pub fn passphrase(mut self, passphrase: impl Into<String>) -> Self {
        self.passphrase = Some(passphrase.into());
        self
    }

    /// Sets a fallback title used when the input format has no embedded title metadata.
    pub fn title_fallback(mut self, title: impl Into<String>) -> Self {
        self.title_fallback = Some(title.into());
        self
    }

    /// Enables lazy section hydration for EPUB archives (sections are decompressed on demand).
    pub fn lazy(mut self, lazy: bool) -> Self {
        self.lazy = lazy;
        self
    }

    /// Enables memory-mapped file I/O when opening from a file path.
    #[cfg(feature = "mmap")]
    pub fn mmap(mut self, mmap: bool) -> Self {
        self.mmap = mmap;
        self
    }

    /// Opens a [`Book`] from a file or OEB directory path using the configured options.
    pub fn open_file<P: AsRef<Path>>(self, path: P) -> Result<Book, EbookError> {
        let p = path.as_ref();
        if self.lazy {
            let file = std::fs::File::open(p).map_err(|e| {
                EbookError::Io(format!("Failed to open ebook file {}: {}", p.display(), e))
            })?;
            let filename = self
                .title_fallback
                .as_deref()
                .or_else(|| p.file_stem().and_then(|s| s.to_str()))
                .unwrap_or("eBook");
            let archive = EpubArchive::from_reader(file)?;
            return Book::from_archive_lazy_with_passphrase(
                archive,
                filename,
                self.passphrase.as_deref(),
            );
        }
        #[cfg(feature = "mmap")]
        if self.mmap {
            return Book::from_mmap(p);
        }
        if let Some(ref pp) = self.passphrase {
            if let Some(ref title) = self.title_fallback {
                let bytes = std::fs::read(p).map_err(|e| {
                    EbookError::Io(format!("Failed to read ebook file {}: {}", p.display(), e))
                })?;
                return Book::from_bytes_with_title_and_passphrase(&bytes, title, Some(pp));
            }
            return Book::from_file_with_passphrase(p, pp);
        }
        if let Some(ref title) = self.title_fallback {
            let bytes = std::fs::read(p).map_err(|e| {
                EbookError::Io(format!("Failed to read ebook file {}: {}", p.display(), e))
            })?;
            return Book::from_bytes_with_title(&bytes, title);
        }
        Book::from_file(p)
    }

    /// Opens a [`Book`] from an in-memory byte slice using the configured options.
    pub fn open_bytes(self, bytes: &[u8]) -> Result<Book, EbookError> {
        let title = self.title_fallback.as_deref().unwrap_or("eBook");
        if self.lazy {
            let archive = EpubArchive::from_bytes(bytes)?;
            return Book::from_archive_lazy_with_passphrase(
                archive,
                title,
                self.passphrase.as_deref(),
            );
        }
        Book::from_bytes_with_title_and_passphrase(bytes, title, self.passphrase.as_deref())
    }

    /// Opens a [`Book`] from a seekable reader using the configured options.
    pub fn open_reader<R: std::io::Read + std::io::Seek>(
        self,
        reader: R,
    ) -> Result<Book, EbookError> {
        let title = self.title_fallback.as_deref().unwrap_or("eBook");
        if self.lazy {
            let archive = EpubArchive::from_reader(reader)?;
            return Book::from_archive_lazy_with_passphrase(
                archive,
                title,
                self.passphrase.as_deref(),
            );
        }
        if self.passphrase.is_some() {
            let mut buf = Vec::new();
            let mut r = reader;
            r.read_to_end(&mut buf)?;
            return Book::from_bytes_with_title_and_passphrase(
                &buf,
                title,
                self.passphrase.as_deref(),
            );
        }
        Book::from_reader_with_title(reader, title)
    }
}

/// Options for customizing eBook format conversion outputs (title, author, cover, CSS, PDF layout).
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
