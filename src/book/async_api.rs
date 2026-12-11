//! Non-blocking async eBook loading API.
//! These functions require the `async` feature and a tokio runtime.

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
) -> Result<crate::section::Section, EbookError> {
    tokio::task::spawn_blocking(move || book.load_section_lazy(index))
        .await
        .map_err(|e| EbookError::Custom(format!("Async section load task failed: {}", e)))?
}
