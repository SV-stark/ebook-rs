//! Minimal end-to-end eBook reader example using `ebook-rs` high-level APIs.
//!
//! Run with:
//! `cargo run --example minimal_reader -- "corpus/Dracula Gutenberg.epub"`

use ebook_rs::{Book, EbookError, ReaderViewOptions};

fn main() -> Result<(), EbookError> {
    let book = match std::env::args().nth(1) {
        Some(path) => Book::from_file(path)?,
        None => {
            let sample = ebook_rs::generate_sample_epub()?;
            Book::from_bytes(&sample)?
        }
    };

    // 1. Compact overview for library cards / diagnostics
    let summary = book.summary();
    println!(
        "Opened: {} by {:?} ({} sections, {} words, {} images, {} TOC entries)",
        summary.title,
        summary.creators,
        summary.section_count,
        summary.word_count,
        summary.image_count,
        summary.toc_count
    );

    // 2. One-call sanitized, dark-themed reader view with TTS word spans
    let mut opts = ReaderViewOptions::dark();
    opts.include_tts_tokens = true;
    let view = book.render_section_view(0, &opts)?;
    println!(
        "Section 0: chapter={:?}, {} words (~{} min), {} HTML bytes, {} TTS tokens",
        view.toc_label,
        view.word_count,
        view.reading_time_minutes,
        view.html.len(),
        view.tts_tokens.as_ref().map_or(0, Vec::len)
    );

    // 3. Full-text search + jump to CFI + bookmark annotation
    if let Some(hit) = book.search("the").first() {
        println!("First hit: [sec {}] {}", hit.spine_index, hit.cfi);
        let mut book = book;
        book.annotations_mut()
            .create_bookmark(&hit.cfi, Some("Sample bookmark"));
        println!("Saved {} annotation(s)", book.annotations().list().len());
    }

    Ok(())
}
