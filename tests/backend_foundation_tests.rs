use ebook_rs::{
    Book, BookPool, BookPoolConfig, ByteSource, CallbackByteSource, KoreaderProgress, LibraryIndex,
    MemoryByteSource, OpdsFeed, ReadingPosition, ReadingSession, SyncState, SyncedAnnotation,
    generate_sample_epub, read_zip_central_directory,
};
use std::time::Duration;

#[test]
fn test_book_pool_and_byte_source_remote_zip_cd() {
    let epub_bytes = generate_sample_epub().unwrap();

    // 1. ByteSource + remote ZIP Central Directory reader
    let mem = MemoryByteSource::new(epub_bytes.clone());
    assert_eq!(mem.len().unwrap(), epub_bytes.len() as u64);
    let cd = read_zip_central_directory(&mem).unwrap();
    assert!(!cd.is_empty());

    let total = epub_bytes.len() as u64;
    let cb = CallbackByteSource::new(total, move |off, len| {
        let s = (off as usize).min(epub_bytes.len());
        let e = s.saturating_add(len).min(epub_bytes.len());
        Ok(epub_bytes[s..e].to_vec())
    });
    let cd_cb = read_zip_central_directory(&cb).unwrap();
    assert_eq!(cd.len(), cd_cb.len());

    // 2. BookPool LRU + max_entries eviction + hit/miss stats
    let pool = BookPool::new(BookPoolConfig {
        max_entries: 2,
        max_bytes: 64 * 1024 * 1024,
        idle_ttl: Some(Duration::from_secs(60)),
    });

    let b1 = pool
        .get_or_load_with("b1", || Book::from_bytes(&generate_sample_epub().unwrap()))
        .unwrap();
    let b1_again = pool.get("b1").unwrap();
    assert_eq!(b1.metadata().title, b1_again.metadata().title);

    pool.get_or_load_with("b2", || Book::from_bytes(&generate_sample_epub().unwrap()))
        .unwrap();
    pool.get_or_load_with("b3", || Book::from_bytes(&generate_sample_epub().unwrap()))
        .unwrap();

    let stats = pool.stats();
    assert_eq!(stats.entries, 2);
    assert_eq!(stats.evictions, 1);
    assert_eq!(stats.hits, 1);
    assert_eq!(stats.misses, 3);
}

#[test]
fn test_library_index_scan_search_duplicates_and_opds_roundtrip() {
    let dir = std::env::temp_dir().join("ebook_rs_library_index_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let epub = generate_sample_epub().unwrap();
    std::fs::write(dir.join("book1.epub"), &epub).unwrap();
    std::fs::write(dir.join("book1_dup.epub"), &epub).unwrap();

    let mut lib = LibraryIndex::new();
    let r1 = lib.scan_dir(&dir, false).unwrap();
    assert_eq!(r1.added, 2);
    assert_eq!(lib.len(), 2);
    assert_eq!(lib.duplicates().len(), 1);

    // Second scan with unchanged mtime/size skips re-parsing
    let r2 = lib.scan_dir(&dir, false).unwrap();
    assert_eq!(r2.unchanged, 2);
    assert_eq!(r2.added, 0);

    // Cross-library search
    let hits = lib.search("Rustonomicon", 10);
    assert!(!hits.is_empty());

    // Compressed persistence roundtrip
    let blob = lib.to_bytes().unwrap();
    let restored = LibraryIndex::from_bytes(&blob).unwrap();
    assert_eq!(restored.len(), 2);

    // OPDS 1.2 Atom XML & OPDS 2.0 JSON server feed builder + parser roundtrip
    let feed = OpdsFeed::from_library_index(
        &restored,
        "urn:library:root",
        "My Library",
        "https://reader.example.com",
        1,
        10,
    );
    assert_eq!(feed.entries.len(), 2);

    let atom_xml = feed.to_atom_xml();
    let parsed_atom = OpdsFeed::parse_atom_xml(&atom_xml).unwrap();
    assert_eq!(parsed_atom.entries.len(), 2);

    let opds2_json = feed.to_opds2_json().unwrap();
    let parsed_opds2 = OpdsFeed::parse_json(&opds2_json).unwrap();
    assert_eq!(parsed_opds2.entries.len(), 2);

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn test_crdt_sync_state_and_koreader_adapter() {
    let mut dev_a = SyncState::new();
    let mut dev_b = SyncState::new();

    dev_a.set_position(ReadingPosition {
        book_id: "dune".to_string(),
        spine_index: 2,
        char_offset: 120,
        cfi: "epubcfi(/6/6!/4/2/1:120)".to_string(),
        progression: 0.25,
        updated_at_ms: 1000,
        device_id: "ios".to_string(),
    });
    dev_b.set_position(ReadingPosition {
        book_id: "dune".to_string(),
        spine_index: 5,
        char_offset: 40,
        cfi: "epubcfi(/6/12!/4/2/1:40)".to_string(),
        progression: 0.52,
        updated_at_ms: 2000,
        device_id: "web".to_string(),
    });

    dev_a.upsert_annotation(SyncedAnnotation {
        id: "ann-1".to_string(),
        book_id: "dune".to_string(),
        cfi: "epubcfi(/6/6!/4/2/1:10)".to_string(),
        quote: "Fear is the mind-killer".to_string(),
        note: None,
        color: Some("#ffeb3b".to_string()),
        deleted: false,
        updated_at_ms: 1500,
        device_id: "ios".to_string(),
    });
    dev_b.delete_annotation("ann-1", "dune", 2500, "web");

    dev_a.record_session(ReadingSession {
        session_id: "s1".to_string(),
        book_id: "dune".to_string(),
        started_at_ms: 1000,
        duration_secs: 300,
        pages_read: 12,
        device_id: "ios".to_string(),
    });

    // Commutative merge
    let mut merged_ab = dev_a.clone();
    merged_ab.merge(&dev_b);
    let mut merged_ba = dev_b.clone();
    merged_ba.merge(&dev_a);
    assert_eq!(merged_ab, merged_ba);
    assert_eq!(merged_ab.positions["dune"].spine_index, 5);
    assert!(merged_ab.active_annotations("dune").is_empty());
    assert_eq!(merged_ab.total_reading_secs(Some("dune")), 300);

    // Delta extraction
    let delta = merged_ab.delta_since(2000);
    assert_eq!(delta.positions.len(), 1);
    assert_eq!(delta.sessions.len(), 0);

    // KOReader adapter roundtrip
    let kr = KoreaderProgress::from_position(&merged_ab.positions["dune"], "kobo-clara");
    let back = ReadingPosition::from_koreader(&kr);
    assert_eq!(back.book_id, "dune");
    assert_eq!(back.spine_index, 5);
}
