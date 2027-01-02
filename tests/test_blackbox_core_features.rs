use ebook_rs::dom::decode_bytes_with_encoding;
use ebook_rs::layout::{LayoutMode, RenditionLayout};
use ebook_rs::paginator::ReflowPaginator;
use ebook_rs::section::parse_viewport_meta;
use ebook_rs::validator::EpubValidator;
use ebook_rs::{Book, Section, TxtBook};
use std::fs::File;
use std::io::Write;
use zip::write::SimpleFileOptions;

fn build_synthetic_epub_bytes() -> Vec<u8> {
    let mut buf = Vec::new();
    {
        let mut zip = zip::ZipWriter::new(std::io::Cursor::new(&mut buf));
        let options = SimpleFileOptions::default();

        zip.start_file("mimetype", options).unwrap();
        zip.write_all(b"application/epub+zip").unwrap();

        zip.start_file("META-INF/container.xml", options).unwrap();
        zip.write_all(
            b"<?xml version=\"1.0\"?>\n<container version=\"1.0\" xmlns=\"urn:oasis:names:tc:opendocument:xmlns:container\">\n  <rootfiles>\n    <rootfile full-path=\"OEBPS/content.opf\" media-type=\"application/oebps-package+xml\"/>\n  </rootfiles>\n</container>",
        )
        .unwrap();

        let opf = r#"<?xml version="1.0" encoding="UTF-8"?>
<package xmlns="http://www.idpf.org/2007/opf" version="3.0" unique-identifier="pub-id">
  <metadata xmlns:dc="http://purl.org/dc/elements/1.1/">
    <dc:title>Synthetic Test Book</dc:title>
    <dc:creator>Author Name</dc:creator>
    <dc:language>en</dc:language>
    <dc:identifier id="pub-id">urn:uuid:12345678-1234-1234-1234-123456789abc</dc:identifier>
  </metadata>
  <manifest>
    <item id="nav" href="nav.xhtml" media-type="application/xhtml+xml" properties="nav"/>
    <item id="ch1" href="ch1.xhtml" media-type="application/xhtml+xml"/>
  </manifest>
  <spine>
    <itemref idref="ch1"/>
  </spine>
</package>"#;
        zip.start_file("OEBPS/content.opf", options).unwrap();
        zip.write_all(opf.as_bytes()).unwrap();

        let nav = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops">
<body>
  <nav epub:type="toc">
    <h1>Table of Contents</h1>
    <ol>
      <li><a href="ch1.xhtml">Chapter 1: The Beginning</a></li>
    </ol>
  </nav>
</body>
</html>"#;
        zip.start_file("OEBPS/nav.xhtml", options).unwrap();
        zip.write_all(nav.as_bytes()).unwrap();

        let ch1 = r#"<?xml version="1.0" encoding="UTF-8"?>
<html xmlns="http://www.w3.org/1999/xhtml">
<head><title>Chapter 1</title></head>
<body>
  <h1>Chapter 1: The Beginning</h1>
  <p>This is the first chapter of the synthetic test book.</p>
</body>
</html>"#;
        zip.start_file("OEBPS/ch1.xhtml", options).unwrap();
        zip.write_all(ch1.as_bytes()).unwrap();

        zip.finish().unwrap();
    }
    buf
}

#[test]
fn test_blackbox_epub_parsing_and_metadata() {
    let epub_bytes = build_synthetic_epub_bytes();
    let book = Book::from_bytes(&epub_bytes).expect("Synthetic EPUB should parse cleanly");

    assert_eq!(book.metadata().title, "Synthetic Test Book");
    assert_eq!(book.metadata().creators, vec!["Author Name"]);
    assert_eq!(book.metadata().languages, vec!["en"]);
    assert_eq!(book.sections().len(), 1);
    assert_eq!(book.spine().len(), 1);

    let sec = book.section(0).expect("Section 0 should exist");
    assert!(sec.raw_html.contains("Chapter 1: The Beginning"));
    assert!(sec.plain_text.contains("This is the first chapter"));

    assert_eq!(book.toc().len(), 1);
    assert_eq!(book.toc()[0].label, "Chapter 1: The Beginning");
}

#[test]
fn test_blackbox_cbr_rar_detection_error_message() {
    let rar_header = b"Rar!\x1a\x07\x00\x00\x00\x00\x00\x00\x00\x00";
    let err = match Book::from_bytes(rar_header) {
        Ok(_) => panic!("CBR file should return Err"),
        Err(e) => e,
    };
    assert!(
        err.to_string()
            .contains("CBR (RAR format) is not supported in pure-Rust mode"),
        "unexpected error: {err}"
    );
}

#[test]
fn test_blackbox_epub_structural_validator() {
    let md = "# Valid Book\n\nProperly formatted chapter text.";
    let book = TxtBook::parse(md.as_bytes(), "Valid Book", true).unwrap();
    let report = EpubValidator::validate(&book);
    assert!(report.is_valid);
    assert_eq!(report.errors_count, 0);
}

#[test]
fn test_blackbox_fxl_spread_and_viewport_meta() {
    let md = "# Page 1\nContent page 1\n\n# Page 2\nContent page 2";
    let mut book = TxtBook::parse(md.as_bytes(), "FXL Spread Test", true).unwrap();
    book.set_layout(RenditionLayout {
        layout_mode: LayoutMode::PrePaginated,
        ..Default::default()
    });

    let spread = book.synthetic_spread(0, Some(1)).unwrap();
    assert_eq!(spread.left_index, 0);
    assert_eq!(spread.right_index, Some(1));
    assert!(spread.combined_html.contains("Content page 1"));
    assert!(spread.combined_html.contains("Content page 2"));

    let html = r#"<html><head><meta name="viewport" content="width=1024, height=768"/></head><body>Fixed layout</body></html>"#;
    assert_eq!(parse_viewport_meta(html), (Some(1024.0), Some(768.0)));
}

#[test]
fn test_blackbox_legacy_charset_decoding() {
    // Non-ASCII Windows-1252 byte 0xE9 = 'é'
    let decoded = decode_bytes_with_encoding(b"caf\xe9", Some("windows-1252"));
    assert_eq!(decoded, "café");

    // Fallback to UTF-8 on unknown encoding name
    let decoded_fallback =
        decode_bytes_with_encoding("UTF-8 Direct".as_bytes(), Some("unknown-encoding-xyz"));
    assert_eq!(decoded_fallback, "UTF-8 Direct");
}

#[test]
fn test_blackbox_mmap_file_reading() {
    let md_content = b"# Mmap Test\n\nSample content for memory-mapped book parsing.";
    let temp_path = std::env::temp_dir().join("test_mmap_sample.md");
    {
        let mut f = File::create(&temp_path).unwrap();
        f.write_all(md_content).unwrap();
    }

    let book = Book::from_mmap(temp_path.to_str().unwrap()).expect("mmap open should succeed");
    assert_eq!(book.metadata().title, "Mmap Test");
    let _ = std::fs::remove_file(temp_path);
}

#[test]
fn test_blackbox_reflow_paginator_breaks() {
    let long_text = "Word ".repeat(500);
    let html = format!("<html><body><p>{long_text}</p></body></html>");
    let sec = Section {
        index: 0,
        idref: "s1".to_string(),
        href: "s1.html".to_string(),
        full_path: "s1.html".to_string(),
        raw_html: html.clone(),
        processed_html: html,
        plain_text: long_text,
        plain_text_lower: "word ".repeat(500),
        char_count: 2500,
        viewport_width: None,
        viewport_height: None,
    };

    let paginator = ReflowPaginator::new(16, 1.5, 800, 600, 20);
    let paginated = paginator.paginate_section(&sec);
    assert!(paginated.total_pages > 0);
    assert!(!paginated.page_ranges.is_empty());
}

#[test]
fn test_blackbox_tts_word_synchronizer_token_spans() {
    let text = "Antigravity 2.0 Fast eBook Engine";
    let sec = Section {
        index: 0,
        idref: "s1".to_string(),
        href: "s1.html".to_string(),
        full_path: "s1.html".to_string(),
        raw_html: format!("<p>{text}</p>"),
        processed_html: format!("<p>{text}</p>"),
        plain_text: text.to_string(),
        plain_text_lower: text.to_lowercase(),
        char_count: text.chars().count(),
        viewport_width: None,
        viewport_height: None,
    };

    let tokens = sec.tokenize_tts_words();
    assert!(!tokens.is_empty());
    assert_eq!(tokens[0].word, "Antigravity");
    assert_eq!(tokens[0].char_start, 0);
    assert_eq!(tokens[0].char_end, 11);

    let unicode_text = "電子 書籍";
    let u_sec = Section {
        index: 0,
        idref: "s2".to_string(),
        href: "s2.html".to_string(),
        full_path: "s2.html".to_string(),
        raw_html: format!("<p>{unicode_text}</p>"),
        processed_html: format!("<p>{unicode_text}</p>"),
        plain_text: unicode_text.to_string(),
        plain_text_lower: unicode_text.to_lowercase(),
        char_count: unicode_text.chars().count(),
        viewport_width: None,
        viewport_height: None,
    };

    let u_tokens = u_sec.tokenize_tts_words();
    assert_eq!(u_tokens.len(), 2);
    assert_eq!(u_tokens[0].word, "電子");
    assert_eq!(u_tokens[0].char_start, 0);
    assert_eq!(u_tokens[0].char_end, 2);
}

#[test]
fn test_reader_ergonomics_apis_and_typed_errors() {
    use ebook_rs::{EbookError, ReaderViewOptions};

    let bytes = ebook_rs::generate_sample_epub().unwrap();
    let book = Book::from_bytes(&bytes).unwrap();

    // Debug trait works cleanly without dumping raw archive bytes
    let dbg = format!("{book:?}");
    assert!(dbg.contains("Book") && dbg.contains("title:"));

    // Compact summary
    let s = book.summary();
    assert!(!s.title.is_empty());
    assert_eq!(s.section_count, book.sections().len());
    assert!(s.word_count > 0);
    assert_eq!(s.toc_count, book.toc().len());

    // Active TOC lookup
    assert!(book.toc_entry_for_section(0).is_some());

    // One-call reader view
    let mut opts = ReaderViewOptions::dark();
    opts.include_tts_tokens = true;
    let view = book.render_section_view(0, &opts).unwrap();
    assert!(view.html.contains("data-ebook-rs-theme=\"true\""));
    assert!(view.tts_tokens.is_some());
    assert!(view.word_count > 0);

    // Resource payload & data URI helper
    if let Some(first_img) = book.list_images().first() {
        let payload = book.resource_payload(&first_img.full_path).unwrap();
        assert!(payload.to_data_uri().starts_with("data:image/"));
    }

    // Typed unsupported/disabled errors
    let rar_err = Book::from_bytes(b"Rar!\x1a\x07\x00\x00\x00\x00\x00\x00\x00\x00")
        .expect_err("CBR should return UnsupportedFormat");
    assert!(rar_err.is_unsupported_format());
    assert!(matches!(rar_err, EbookError::UnsupportedFormat { .. }));

    #[cfg(not(feature = "pdf"))]
    {
        let pdf_err =
            Book::from_bytes(b"%PDF-1.4\n1 0 obj\n<<>>\nendobj").expect_err("PDF disabled");
        assert!(pdf_err.is_feature_disabled());
        assert!(matches!(
            pdf_err,
            EbookError::FeatureDisabled { feature: "pdf", .. }
        ));
    }
}

#[test]
fn test_eparna_reader_primitives() {
    use ebook_rs::section::highlight_text_in_html;
    use ebook_rs::{Cfi, EbookDomTree, MathNode, parse_mathml, resolve_relative_path};

    // 1. DomNode::to_xml & to_svg_bytes (auto-injects xmlns)
    let svg_dom = EbookDomTree::parse(r#"<svg viewBox="0 0 10 10"><circle r="4"/></svg>"#);
    let svg_bytes = svg_dom.root_nodes[0].to_svg_bytes();
    let svg_str = String::from_utf8(svg_bytes).unwrap();
    assert!(svg_str.contains(r#"xmlns="http://www.w3.org/2000/svg""#));
    assert!(svg_str.contains(r#"<circle r="4"/>"#));

    // 2. MathML AST parser
    let math_dom = EbookDomTree::parse(r#"<math><mfrac><mi>a</mi><mn>2</mn></mfrac></math>"#);
    let math = parse_mathml(&math_dom.root_nodes[0]).expect("should parse mathml");
    assert!(matches!(
        math,
        MathNode::Mrow(ref items) if matches!(&items[0], MathNode::Mfrac(_, _))
    ));

    // 3. Cfi::for_section_start
    assert_eq!(
        Cfi::for_section_start(2).to_string(),
        "epubcfi(/6/6!/4/2/1:0)"
    );

    // 4. highlight_text_in_html leaves tags/attributes untouched
    let hl = highlight_text_in_html(r#"<p class="rabbit">A White Rabbit ran.</p>"#, "rabbit");
    assert_eq!(
        hl,
        r#"<p class="rabbit">A White <mark>Rabbit</mark> ran.</p>"#
    );

    // 5. resolve_relative_path re-exported at crate root
    assert_eq!(
        resolve_relative_path("OEBPS/Text", "../Images/cover.jpg"),
        "OEBPS/Images/cover.jpg"
    );

    // 6. Book::resolve_href_to_spine, page_label_for_section & Book::open_auto
    let sample = ebook_rs::generate_sample_epub().unwrap();
    let tmp = std::env::temp_dir().join("ebook_rs_open_auto_test.epub");
    std::fs::write(&tmp, &sample).unwrap();
    let book = Book::open_auto(&tmp).unwrap();
    let sec0_href = book.sections()[0].href.clone();
    let resolved = book.resolve_href_to_spine(&format!("{sec0_href}#top"));
    assert_eq!(resolved, Some((0, Some("top".to_string()))));
    let _ = book.page_label_for_section(0);
    let _ = std::fs::remove_file(tmp);
}
