use crate::book::Book;
use crate::rag::RagChunkConfig;
use std::ffi::{CStr, CString};
use std::os::raw::c_char;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::ptr;
use std::sync::Arc;

use ahash::{AHashMap, AHashSet};
use parking_lot::Mutex;
use std::sync::LazyLock;

static LIVE_BOOKS: LazyLock<Mutex<AHashMap<usize, Arc<Book>>>> =
    LazyLock::new(|| Mutex::new(AHashMap::new()));
static LIVE_STRINGS: LazyLock<Mutex<AHashSet<usize>>> =
    LazyLock::new(|| Mutex::new(AHashSet::new()));
static LIVE_BUFFERS: LazyLock<Mutex<AHashMap<usize, usize>>> =
    LazyLock::new(|| Mutex::new(AHashMap::new()));

thread_local! {
    static LAST_ERROR: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) };
}

fn set_last_error(msg: impl Into<String>) {
    LAST_ERROR.with(|slot| {
        *slot.borrow_mut() = Some(msg.into());
    });
}

/// Retrieve and clear the last error message from a C FFI call (or NULL if none).
/// Caller must free returned string using `ebook_rs_string_free`.
#[cfg_attr(not(target_arch = "wasm32"), unsafe(no_mangle))]
pub extern "C" fn ebook_rs_last_error() -> *mut c_char {
    let err = LAST_ERROR.with(|slot| slot.borrow_mut().take());
    match err {
        Some(msg) => alloc_c_string(msg),
        None => ptr::null_mut(),
    }
}

/// C-compatible opaque handle to a `Book` instance.
pub type CBookHandle = *mut Book;

/// Load an eBook from raw memory bytes.
/// Returns NULL on error or an opaque pointer handle on success.
/// Must be freed with `ebook_rs_book_free`.
///
/// # Safety
/// The caller must ensure `bytes_ptr` points to a valid buffer of `bytes_len` length.
/// Returned handles are thread-safe for concurrent read access across multiple threads.
// SAFETY: Caller must ensure `bytes_ptr` points to `bytes_len` readable bytes.
#[cfg_attr(not(target_arch = "wasm32"), unsafe(no_mangle))]
pub unsafe extern "C" fn ebook_rs_book_from_bytes(
    bytes_ptr: *const u8,
    bytes_len: usize,
) -> CBookHandle {
    if bytes_ptr.is_null() || bytes_len == 0 {
        set_last_error("Null or empty input buffer");
        return ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `bytes_ptr` is valid for `bytes_len` bytes.
        unsafe {
            let slice = std::slice::from_raw_parts(bytes_ptr, bytes_len);
            match Book::from_bytes(slice) {
                Ok(book) => {
                    let arc = Arc::new(book);
                    let raw = Arc::into_raw(arc.clone()) as *mut Book;
                    LIVE_BOOKS.lock().insert(raw as usize, arc);
                    raw
                }
                Err(e) => {
                    set_last_error(e.to_string());
                    ptr::null_mut()
                }
            }
        }
    }));
    res.unwrap_or_else(|_| {
        set_last_error("Panic inside ebook_rs_book_from_bytes");
        ptr::null_mut()
    })
}

/// Load an eBook from a NUL-terminated UTF-8 filesystem path.
/// Returns NULL on error (inspectable via `ebook_rs_last_error`).
///
/// # Safety
/// `path_ptr` must be a valid NUL-terminated C string.
// SAFETY: Caller must ensure `path_ptr` is NULL or a valid NUL-terminated UTF-8 C string.
#[cfg_attr(not(target_arch = "wasm32"), unsafe(no_mangle))]
pub unsafe extern "C" fn ebook_rs_book_from_file(path_ptr: *const c_char) -> CBookHandle {
    if path_ptr.is_null() {
        set_last_error("Null path pointer");
        return ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `path_ptr` is a valid NUL-terminated C string.
        let Ok(c_path) = (unsafe { CStr::from_ptr(path_ptr) }).to_str() else {
            set_last_error("Invalid UTF-8 path");
            return ptr::null_mut();
        };
        match Book::from_file(c_path) {
            Ok(book) => {
                let arc = Arc::new(book);
                let raw = Arc::into_raw(arc.clone()) as *mut Book;
                LIVE_BOOKS.lock().insert(raw as usize, arc);
                raw
            }
            Err(e) => {
                set_last_error(e.to_string());
                ptr::null_mut()
            }
        }
    }));
    res.unwrap_or_else(|_| {
        set_last_error("Panic inside ebook_rs_book_from_file");
        ptr::null_mut()
    })
}

/// Return the number of spine sections in the book (0 if handle is invalid).
///
/// # Safety
/// `handle` must be a valid handle created by `ebook_rs_book_from_*`.
// SAFETY: Caller must pass a handle returned by `ebook_rs_book_from_*` (or NULL).
#[cfg_attr(not(target_arch = "wasm32"), unsafe(no_mangle))]
pub unsafe extern "C" fn ebook_rs_section_count(handle: CBookHandle) -> usize {
    get_live_book(handle).map_or(0, |b| b.sections().len())
}

/// Retrieve cover image bytes. Writes byte length to `*out_len` and returns a heap buffer
/// that must be freed with `ebook_rs_bytes_free(ptr, len)`, or NULL if no cover exists.
///
/// # Safety
/// `handle` must be valid and `out_len` must be non-null.
// SAFETY: Caller must pass a valid book handle and a writable non-null `out_len` pointer.
#[cfg_attr(not(target_arch = "wasm32"), unsafe(no_mangle))]
pub unsafe extern "C" fn ebook_rs_get_cover(handle: CBookHandle, out_len: *mut usize) -> *mut u8 {
    if out_len.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees `out_len` is a valid writable pointer.
    unsafe { *out_len = 0 };
    let res = catch_unwind(AssertUnwindSafe(|| {
        let Some(book) = get_live_book(handle) else {
            return ptr::null_mut();
        };
        let Some((bytes, _)) = book.cover_image() else {
            return ptr::null_mut();
        };
        let mut boxed = bytes.into_boxed_slice();
        let len = boxed.len();
        let ptr = boxed.as_mut_ptr();
        std::mem::forget(boxed);
        if len > 0 {
            LIVE_BUFFERS.lock().insert(ptr as usize, len);
        }
        // SAFETY: Caller guarantees `out_len` is a valid writable pointer.
        unsafe { *out_len = len };
        ptr
    }));
    res.unwrap_or_else(|_| {
        set_last_error("Panic inside ebook_rs_get_cover");
        ptr::null_mut()
    })
}

/// Retrieve raw resource bytes by NUL-terminated archive path.
/// Caller must free returned buffer with `ebook_rs_bytes_free(ptr, len)`.
///
/// # Safety
/// `handle`, `path_ptr`, and `out_len` must be valid.
// SAFETY: Caller must pass a valid handle, a NUL-terminated UTF-8 `path_ptr`, and writable `out_len`.
#[cfg_attr(not(target_arch = "wasm32"), unsafe(no_mangle))]
pub unsafe extern "C" fn ebook_rs_get_resource_bytes(
    handle: CBookHandle,
    path_ptr: *const c_char,
    out_len: *mut usize,
) -> *mut u8 {
    if out_len.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: Caller guarantees `out_len` is a valid writable pointer.
    unsafe { *out_len = 0 };
    if path_ptr.is_null() {
        set_last_error("Null resource path pointer");
        return ptr::null_mut();
    }
    let res = catch_unwind(AssertUnwindSafe(|| {
        let Some(book) = get_live_book(handle) else {
            return ptr::null_mut();
        };
        // SAFETY: Caller guarantees `path_ptr` is a valid NUL-terminated C string.
        let Ok(path_str) = (unsafe { CStr::from_ptr(path_ptr) }).to_str() else {
            set_last_error("Invalid UTF-8 resource path");
            return ptr::null_mut();
        };
        match book.resource_bytes(path_str) {
            Ok((bytes, _)) => {
                let mut boxed = bytes.into_boxed_slice();
                let len = boxed.len();
                let ptr = boxed.as_mut_ptr();
                std::mem::forget(boxed);
                if len > 0 {
                    LIVE_BUFFERS.lock().insert(ptr as usize, len);
                }
                // SAFETY: Caller guarantees `out_len` is a valid writable pointer.
                unsafe { *out_len = len };
                ptr
            }
            Err(e) => {
                set_last_error(e.to_string());
                ptr::null_mut()
            }
        }
    }));
    res.unwrap_or_else(|_| {
        set_last_error("Panic inside ebook_rs_get_resource_bytes");
        ptr::null_mut()
    })
}

/// Free a byte buffer returned by `ebook_rs_get_cover` or `ebook_rs_get_resource_bytes`.
/// Safely handles NULL and repeated calls (no-op on double-free).
///
/// # Safety
/// `ptr` and `len` must match the buffer returned by `ebook_rs_get_*`.
// SAFETY: Caller must pass `(ptr, len)` returned by `ebook_rs_get_*` at most once.
#[cfg_attr(not(target_arch = "wasm32"), unsafe(no_mangle))]
pub unsafe extern "C" fn ebook_rs_bytes_free(ptr: *mut u8, len: usize) {
    if !ptr.is_null() && len > 0 {
        let tracked = LIVE_BUFFERS.lock().remove(&(ptr as usize));
        if let Some(orig_len) = tracked
            && orig_len == len
        {
            // SAFETY: `(ptr, len)` was verified in `LIVE_BUFFERS` with matching original length.
            unsafe {
                drop(Box::from_raw(std::ptr::slice_from_raw_parts_mut(ptr, len)));
            }
        }
    }
}

/// Free a `Book` instance created by `ebook_rs_book_from_bytes`.
/// Safely handles NULL and repeated calls (no-op on double-free).
///
/// # Safety
/// The caller must pass a handle returned by this library.
// SAFETY: Caller must pass a live handle returned by `ebook_rs_book_from_*` at most once.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_book_free(handle: CBookHandle) {
    if handle.is_null() {
        return;
    }
    let removed = LIVE_BOOKS.lock().remove(&(handle as usize));
    if let Some(_book_arc) = removed {
        // SAFETY: `handle` was verified to be a live allocation tracked by `LIVE_BOOKS`
        // and was originally created via `Arc::into_raw`.
        let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
            drop(Arc::from_raw(handle));
        }));
    }
}

/// Helper to allocate a C-string tracked in LIVE_STRINGS
fn alloc_c_string(s: String) -> *mut c_char {
    match CString::new(s) {
        Ok(c_str) => {
            let raw = c_str.into_raw();
            LIVE_STRINGS.lock().insert(raw as usize);
            raw
        }
        Err(_) => {
            set_last_error("String contains interior NUL byte");
            ptr::null_mut()
        }
    }
}

/// Helper to safely acquire an Arc<Book> handle reference without TOCTOU race
fn get_live_book(handle: CBookHandle) -> Option<Arc<Book>> {
    if handle.is_null() {
        return None;
    }
    LIVE_BOOKS.lock().get(&(handle as usize)).cloned()
}

/// Get publication metadata formatted as a C JSON string.
/// Caller must free returned string using `ebook_rs_string_free`.
///
/// # Safety
/// Handle must be a valid handle created by `ebook_rs_book_from_bytes`.
// SAFETY: Caller must pass a live handle returned by `ebook_rs_book_from_*` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_get_metadata_json(handle: CBookHandle) -> *mut c_char {
    let book = match get_live_book(handle) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    let res = catch_unwind(AssertUnwindSafe(|| {
        match serde_json::to_string(book.metadata()) {
            Ok(json) => alloc_c_string(json),
            Err(_) => ptr::null_mut(),
        }
    }));
    res.unwrap_or(ptr::null_mut())
}

/// Get Table of Contents formatted as a C JSON string.
/// Caller must free returned string using `ebook_rs_string_free`.
///
/// # Safety
/// Handle must be a valid handle.
// SAFETY: Caller must pass a live handle returned by `ebook_rs_book_from_*` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_get_toc_json(handle: CBookHandle) -> *mut c_char {
    let book = match get_live_book(handle) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    let res = catch_unwind(AssertUnwindSafe(|| {
        match serde_json::to_string(book.toc()) {
            Ok(json) => alloc_c_string(json),
            Err(_) => ptr::null_mut(),
        }
    }));
    res.unwrap_or(ptr::null_mut())
}

/// Get processed HTML for a specific section index.
/// Caller must free returned string using `ebook_rs_string_free`.
///
/// # Safety
/// Handle must be a valid handle.
// SAFETY: Caller must pass a live handle returned by `ebook_rs_book_from_*` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_get_section_html(
    handle: CBookHandle,
    index: usize,
) -> *mut c_char {
    let book = match get_live_book(handle) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    let res = catch_unwind(AssertUnwindSafe(|| match book.section(index) {
        Ok(sec) => alloc_c_string(sec.processed_html),
        Err(_) => ptr::null_mut(),
    }));
    res.unwrap_or(ptr::null_mut())
}

/// Perform full-text search and return JSON array of search results with CFI anchors.
/// Caller must free returned string using `ebook_rs_string_free`.
///
/// # Safety
/// Handle and `query_ptr` must be valid pointers.
// SAFETY: Caller must pass a live handle and a NUL-terminated UTF-8 `query_ptr` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_search_json(
    handle: CBookHandle,
    query_ptr: *const c_char,
) -> *mut c_char {
    if query_ptr.is_null() {
        return ptr::null_mut();
    }
    let book = match get_live_book(handle) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    let res = catch_unwind(AssertUnwindSafe(|| {
        // SAFETY: Caller guarantees `query_ptr` is a valid NUL-terminated C string.
        unsafe {
            let query = match CStr::from_ptr(query_ptr).to_str() {
                Ok(q) => q,
                Err(_) => return ptr::null_mut(),
            };
            let results = book.search(query);
            match serde_json::to_string(&results) {
                Ok(json) => alloc_c_string(json),
                Err(_) => ptr::null_mut(),
            }
        }
    }));
    res.unwrap_or(ptr::null_mut())
}

/// Generate AI / RAG document chunks formatted as a C JSON string.
/// Caller must free returned string using `ebook_rs_string_free`.
///
/// # Safety
/// Handle must be a valid handle.
// SAFETY: Caller must pass a live handle returned by `ebook_rs_book_from_*` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_to_rag_chunks_json(
    handle: CBookHandle,
    max_tokens: usize,
) -> *mut c_char {
    let book = match get_live_book(handle) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    let res = catch_unwind(AssertUnwindSafe(|| {
        let config = RagChunkConfig {
            max_tokens: if max_tokens == 0 { 512 } else { max_tokens },
            ..Default::default()
        }
        .sanitized();
        let chunks = book.to_rag_chunks(&config);
        match serde_json::to_string(&chunks) {
            Ok(json) => alloc_c_string(json),
            Err(_) => ptr::null_mut(),
        }
    }));
    res.unwrap_or(ptr::null_mut())
}

/// Get character-chunk Locations index formatted as a C JSON string.
/// Caller must free returned string using `ebook_rs_string_free`.
///
/// # Safety
/// Handle must be a valid handle created by `ebook_rs_book_from_bytes`.
// SAFETY: Caller must pass a live handle returned by `ebook_rs_book_from_*` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_get_locations_json(handle: CBookHandle) -> *mut c_char {
    let book = match get_live_book(handle) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    let res = catch_unwind(AssertUnwindSafe(|| {
        match serde_json::to_string(book.locations()) {
            Ok(json) => alloc_c_string(json),
            Err(_) => ptr::null_mut(),
        }
    }));
    res.unwrap_or(ptr::null_mut())
}

/// Generate a Readium-compliant unified Locator formatted as a C JSON string.
/// Caller must free returned string using `ebook_rs_string_free`.
///
/// # Safety
/// Handle must be a valid handle created by `ebook_rs_book_from_bytes`.
// SAFETY: Caller must pass a live handle returned by `ebook_rs_book_from_*` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_to_readium_locator_json(
    handle: CBookHandle,
    spine_index: usize,
    char_offset: usize,
) -> *mut c_char {
    let book = match get_live_book(handle) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    let res = catch_unwind(AssertUnwindSafe(|| {
        match book.to_readium_locator(spine_index, char_offset) {
            Ok(locator) => match serde_json::to_string(&locator) {
                Ok(json) => alloc_c_string(json),
                Err(_) => ptr::null_mut(),
            },
            Err(_) => ptr::null_mut(),
        }
    }));
    res.unwrap_or(ptr::null_mut())
}

/// Get unified e-reader progress snapshot formatted as a C JSON string.
/// Pass `wpm = 0` to use the default 200 WPM reading speed.
/// Caller must free returned string using `ebook_rs_string_free`.
///
/// # Safety
/// Handle must be a valid handle created by `ebook_rs_book_from_bytes`.
// SAFETY: Caller must pass a live handle returned by `ebook_rs_book_from_*` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_get_book_progress_json(
    handle: CBookHandle,
    spine_index: usize,
    char_offset: usize,
    wpm: u32,
) -> *mut c_char {
    let book = match get_live_book(handle) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    let wpm_opt = if wpm == 0 { None } else { Some(wpm) };
    let res = catch_unwind(AssertUnwindSafe(|| {
        match book.book_progress(spine_index, char_offset, wpm_opt) {
            Ok(progress) => match serde_json::to_string(&progress) {
                Ok(json) => alloc_c_string(json),
                Err(_) => ptr::null_mut(),
            },
            Err(_) => ptr::null_mut(),
        }
    }));
    res.unwrap_or(ptr::null_mut())
}

/// Reverse-lookup a Readium Locator formatted as a C JSON string from a whole-book progression (0.0..=1.0).
/// Caller must free returned string using `ebook_rs_string_free`.
///
/// # Safety
/// Handle must be a valid handle created by `ebook_rs_book_from_bytes`.
// SAFETY: Caller must pass a live handle returned by `ebook_rs_book_from_*` (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_locator_from_progression_json(
    handle: CBookHandle,
    total_progression: f64,
) -> *mut c_char {
    let book = match get_live_book(handle) {
        Some(b) => b,
        None => return ptr::null_mut(),
    };
    let res = catch_unwind(AssertUnwindSafe(|| {
        match book.locator_from_progression(total_progression) {
            Ok(locator) => match serde_json::to_string(&locator) {
                Ok(json) => alloc_c_string(json),
                Err(_) => ptr::null_mut(),
            },
            Err(_) => ptr::null_mut(),
        }
    }));
    res.unwrap_or(ptr::null_mut())
}

/// Free C string allocated by `ebook-rs` C FFI functions.
/// Safely handles NULL and repeated calls (no-op on double-free).
///
/// # Safety
/// Pointer must have been allocated by this library or NULL.
// SAFETY: Caller must pass a pointer returned by an `ebook_rs_*` function at most once (or NULL).
#[unsafe(no_mangle)]
pub unsafe extern "C" fn ebook_rs_string_free(ptr: *mut c_char) {
    if ptr.is_null() {
        return;
    }
    let is_live = LIVE_STRINGS.lock().remove(&(ptr as usize));
    if !is_live {
        return; // Guard against double-free UB
    }
    // SAFETY: `ptr` was verified to be a live string allocation tracked in `LIVE_STRINGS`
    // originally created by `CString::into_raw`.
    let _ = catch_unwind(AssertUnwindSafe(|| unsafe {
        drop(CString::from_raw(ptr));
    }));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::sample_builder::generate_sample_epub;

    #[test]
    fn test_c_ffi_lifecycle() {
        // SAFETY: `bytes` is a valid owned buffer and all FFI-allocated pointers are freed via `ebook_rs_*_free`.
        unsafe {
            let bytes = generate_sample_epub().unwrap();
            let handle = ebook_rs_book_from_bytes(bytes.as_ptr(), bytes.len());
            assert!(!handle.is_null());

            let meta_json = ebook_rs_get_metadata_json(handle);
            assert!(!meta_json.is_null());
            let meta_str = CStr::from_ptr(meta_json).to_str().unwrap();
            assert!(meta_str.contains("The Rustonomicon"));
            ebook_rs_string_free(meta_json);

            let rag_json = ebook_rs_to_rag_chunks_json(handle, 256);
            assert!(!rag_json.is_null());
            let rag_str = CStr::from_ptr(rag_json).to_str().unwrap();
            assert!(rag_str.contains("chunk-sec"));
            ebook_rs_string_free(rag_json);

            let locs_json = ebook_rs_get_locations_json(handle);
            assert!(!locs_json.is_null());
            let locs_str = CStr::from_ptr(locs_json).to_str().unwrap();
            assert!(locs_str.contains("total_locations"));
            ebook_rs_string_free(locs_json);

            let loc_json = ebook_rs_to_readium_locator_json(handle, 0, 0);
            assert!(!loc_json.is_null());
            let loc_str = CStr::from_ptr(loc_json).to_str().unwrap();
            assert!(loc_str.contains("totalProgression"));
            ebook_rs_string_free(loc_json);

            let prog_json = ebook_rs_get_book_progress_json(handle, 0, 0, 0);
            assert!(!prog_json.is_null());
            let prog_str = CStr::from_ptr(prog_json).to_str().unwrap();
            assert!(prog_str.contains("book_progression"));
            ebook_rs_string_free(prog_json);

            let rev_json = ebook_rs_locator_from_progression_json(handle, 0.5);
            assert!(!rev_json.is_null());
            let rev_str = CStr::from_ptr(rev_json).to_str().unwrap();
            assert!(rev_str.contains("totalProgression"));
            ebook_rs_string_free(rev_json);

            ebook_rs_book_free(handle);
        }
    }
}
