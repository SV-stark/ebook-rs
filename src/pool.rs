use crate::book::Book;
use crate::error::EbookError;
use crate::stream_zip::{ZipEntryLocation, ZipHeaderReader};
use ahash::AHashMap;
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::{Duration, Instant};

/// Pluggable byte-range reader for local files, memory buffers, or cloud object stores (S3/R2/GCS).
pub trait ByteSource: Send + Sync {
    /// Total byte length of the underlying resource.
    fn len(&self) -> Result<u64, EbookError>;

    /// Returns `true` if the source is empty.
    fn is_empty(&self) -> Result<bool, EbookError> {
        Ok(self.len()? == 0)
    }

    /// Read up to `len` bytes starting at `offset`.
    fn read_range(&self, offset: u64, len: usize) -> Result<Vec<u8>, EbookError>;

    /// Read the entire byte stream into memory.
    fn read_all(&self) -> Result<Vec<u8>, EbookError> {
        let total = self.len()?;
        let cap = usize::try_from(total)
            .map_err(|_| EbookError::Io("ByteSource exceeds addressable memory".to_string()))?;
        self.read_range(0, cap)
    }
}

/// In-memory [`ByteSource`] backed by `Arc<[u8]>`.
#[derive(Debug, Clone)]
pub struct MemoryByteSource {
    data: Arc<[u8]>,
}

impl MemoryByteSource {
    pub fn new(data: impl Into<Arc<[u8]>>) -> Self {
        Self { data: data.into() }
    }
}

impl ByteSource for MemoryByteSource {
    fn len(&self) -> Result<u64, EbookError> {
        Ok(self.data.len() as u64)
    }

    fn read_range(&self, offset: u64, len: usize) -> Result<Vec<u8>, EbookError> {
        let start = (offset as usize).min(self.data.len());
        let end = start.saturating_add(len).min(self.data.len());
        Ok(self.data[start..end].to_vec())
    }
}

/// Local filesystem [`ByteSource`] using seek + range reads.
#[derive(Debug, Clone)]
pub struct FileByteSource {
    path: PathBuf,
}

impl FileByteSource {
    pub fn new(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }
}

impl ByteSource for FileByteSource {
    fn len(&self) -> Result<u64, EbookError> {
        Ok(std::fs::metadata(&self.path)?.len())
    }

    fn read_range(&self, offset: u64, len: usize) -> Result<Vec<u8>, EbookError> {
        let mut f = File::open(&self.path)?;
        let file_len = f.metadata()?.len();
        if offset >= file_len || len == 0 {
            return Ok(Vec::new());
        }
        f.seek(SeekFrom::Start(offset))?;
        let to_read = (len as u64).min(file_len - offset) as usize;
        let mut buf = vec![0u8; to_read];
        f.read_exact(&mut buf)?;
        Ok(buf)
    }
}

/// Callback-based [`ByteSource`] for S3, Cloudflare R2, GCS, or HTTP Range backends.
pub struct CallbackByteSource<F>
where
    F: Fn(u64, usize) -> Result<Vec<u8>, EbookError> + Send + Sync,
{
    total_len: u64,
    reader: F,
}

impl<F> CallbackByteSource<F>
where
    F: Fn(u64, usize) -> Result<Vec<u8>, EbookError> + Send + Sync,
{
    pub fn new(total_len: u64, reader: F) -> Self {
        Self { total_len, reader }
    }
}

impl<F> ByteSource for CallbackByteSource<F>
where
    F: Fn(u64, usize) -> Result<Vec<u8>, EbookError> + Send + Sync,
{
    fn len(&self) -> Result<u64, EbookError> {
        Ok(self.total_len)
    }

    fn read_range(&self, offset: u64, len: usize) -> Result<Vec<u8>, EbookError> {
        (self.reader)(offset, len)
    }
}

/// Fetch and parse a ZIP/EPUB central directory from any [`ByteSource`] using a single tail range read (<= 64 KiB).
pub fn read_zip_central_directory(
    source: &dyn ByteSource,
) -> Result<Vec<ZipEntryLocation>, EbookError> {
    let total = source.len()?;
    let tail_len = total.min(65_536) as usize;
    let offset = total.saturating_sub(tail_len as u64);
    let tail = source.read_range(offset, tail_len)?;
    ZipHeaderReader::parse_central_directory(&tail)
}

/// Configuration for [`BookPool`].
#[derive(Debug, Clone, Copy)]
pub struct BookPoolConfig {
    /// Maximum number of concurrent cached books.
    pub max_entries: usize,
    /// Soft memory budget across cached books in bytes.
    pub max_bytes: usize,
    /// Optional idle TTL after which unused entries are evicted.
    pub idle_ttl: Option<Duration>,
}

impl Default for BookPoolConfig {
    fn default() -> Self {
        Self {
            max_entries: 64,
            max_bytes: 512 * 1024 * 1024,
            idle_ttl: Some(Duration::from_secs(1800)),
        }
    }
}

/// Telemetry counters for [`BookPool`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct BookPoolStats {
    pub entries: usize,
    pub estimated_bytes: usize,
    pub hits: u64,
    pub misses: u64,
    pub evictions: u64,
}

struct PoolEntry {
    book: Arc<Book>,
    estimated_bytes: usize,
    last_used: Instant,
}

struct PoolInner {
    entries: AHashMap<String, PoolEntry>,
    lru: VecDeque<String>,
    total_bytes: usize,
    hits: u64,
    misses: u64,
    evictions: u64,
}

/// Thread-safe, memory-budgeted LRU pool of parsed `Arc<Book>` handles for multi-user backends.
pub struct BookPool {
    config: BookPoolConfig,
    inner: Mutex<PoolInner>,
}

impl BookPool {
    pub fn new(config: BookPoolConfig) -> Self {
        Self {
            config: BookPoolConfig {
                max_entries: config.max_entries.max(1),
                max_bytes: config.max_bytes.max(1024),
                idle_ttl: config.idle_ttl,
            },
            inner: Mutex::new(PoolInner {
                entries: AHashMap::new(),
                lru: VecDeque::new(),
                total_bytes: 0,
                hits: 0,
                misses: 0,
                evictions: 0,
            }),
        }
    }

    /// Return a cached book handle if present and not expired.
    pub fn get(&self, key: &str) -> Option<Arc<Book>> {
        let mut inner = self.inner.lock();
        self.evict_expired_locked(&mut inner);
        if let Some(entry) = inner.entries.get_mut(key) {
            entry.last_used = Instant::now();
            let book = Arc::clone(&entry.book);
            Self::touch_lru(&mut inner.lru, key);
            inner.hits += 1;
            Some(book)
        } else {
            inner.misses += 1;
            None
        }
    }

    /// Return a cached book for `path`, or load it from disk (`Book::from_file_lazy`).
    pub fn get_or_load_file(&self, key: &str, path: &Path) -> Result<Arc<Book>, EbookError> {
        self.get_or_load_with(key, || Book::from_file_lazy(path))
    }

    /// Return a cached book for `key`, or load it using `loader`.
    pub fn get_or_load_with<F>(&self, key: &str, loader: F) -> Result<Arc<Book>, EbookError>
    where
        F: FnOnce() -> Result<Book, EbookError>,
    {
        {
            let mut inner = self.inner.lock();
            self.evict_expired_locked(&mut inner);
            if let Some(entry) = inner.entries.get_mut(key) {
                entry.last_used = Instant::now();
                let book = Arc::clone(&entry.book);
                Self::touch_lru(&mut inner.lru, key);
                inner.hits += 1;
                return Ok(book);
            }
            inner.misses += 1;
        }

        let book = Arc::new(loader()?);
        let est = estimate_book_bytes(&book);

        let mut inner = self.inner.lock();
        if let Some(existing) = inner.entries.get_mut(key) {
            existing.last_used = Instant::now();
            let b = Arc::clone(&existing.book);
            Self::touch_lru(&mut inner.lru, key);
            return Ok(b);
        }

        while !inner.lru.is_empty()
            && (inner.entries.len() >= self.config.max_entries
                || inner.total_bytes.saturating_add(est) > self.config.max_bytes)
        {
            self.evict_oldest_locked(&mut inner);
        }

        inner.total_bytes = inner.total_bytes.saturating_add(est);
        inner.entries.insert(
            key.to_string(),
            PoolEntry {
                book: Arc::clone(&book),
                estimated_bytes: est,
                last_used: Instant::now(),
            },
        );
        inner.lru.push_back(key.to_string());
        Ok(book)
    }

    /// Remove a specific key from the pool.
    pub fn invalidate(&self, key: &str) -> bool {
        let mut inner = self.inner.lock();
        if let Some(removed) = inner.entries.remove(key) {
            inner.total_bytes = inner.total_bytes.saturating_sub(removed.estimated_bytes);
            inner.lru.retain(|k| k != key);
            true
        } else {
            false
        }
    }

    /// Evict all entries whose idle time exceeds `idle_ttl`. Returns the number evicted.
    pub fn evict_expired(&self) -> usize {
        let mut inner = self.inner.lock();
        self.evict_expired_locked(&mut inner)
    }

    /// Clear all cached entries.
    pub fn clear(&self) {
        let mut inner = self.inner.lock();
        inner.entries.clear();
        inner.lru.clear();
        inner.total_bytes = 0;
    }

    /// Snapshot current pool statistics.
    pub fn stats(&self) -> BookPoolStats {
        let inner = self.inner.lock();
        BookPoolStats {
            entries: inner.entries.len(),
            estimated_bytes: inner.total_bytes,
            hits: inner.hits,
            misses: inner.misses,
            evictions: inner.evictions,
        }
    }

    fn touch_lru(lru: &mut VecDeque<String>, key: &str) {
        if let Some(pos) = lru.iter().position(|k| k == key) {
            lru.remove(pos);
        }
        lru.push_back(key.to_string());
    }

    fn evict_oldest_locked(&self, inner: &mut PoolInner) {
        if let Some(oldest_key) = inner.lru.pop_front()
            && let Some(removed) = inner.entries.remove(&oldest_key)
        {
            inner.total_bytes = inner.total_bytes.saturating_sub(removed.estimated_bytes);
            inner.evictions += 1;
        }
    }

    fn evict_expired_locked(&self, inner: &mut PoolInner) -> usize {
        let Some(ttl) = self.config.idle_ttl else {
            return 0;
        };
        let now = Instant::now();
        let expired: Vec<String> = inner
            .entries
            .iter()
            .filter(|(_, v)| now.duration_since(v.last_used) >= ttl)
            .map(|(k, _)| k.clone())
            .collect();
        let count = expired.len();
        for k in expired {
            if let Some(removed) = inner.entries.remove(&k) {
                inner.total_bytes = inner.total_bytes.saturating_sub(removed.estimated_bytes);
                inner.lru.retain(|x| x != &k);
                inner.evictions += 1;
            }
        }
        count
    }
}

fn estimate_book_bytes(book: &Book) -> usize {
    let sec_bytes: usize = book
        .sections
        .iter()
        .map(|s| s.raw_html.len() + s.processed_html.len() + s.plain_text.len() * 2)
        .sum();
    sec_bytes
        .saturating_add(book.locations.total_characters)
        .max(64 * 1024)
}
