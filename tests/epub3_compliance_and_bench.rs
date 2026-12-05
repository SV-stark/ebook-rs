use ebook_rs::{
    AutoCoverTransform, Book, Cfi, ConversionOptions, DictionaryRegistry, EbookDomTree,
    FreeDictProvider, Locations, MDictProvider, SanitizeOptions, SmartTypographyTransform,
    StarDictProvider, StripEmptyParagraphsTransform, ThemeMode, TransformPipeline,
    TypographySettings, generate_sample_epub, remap_css_colors_for_theme,
    render_section_for_reader, sanitize_xhtml, transform_bionic_reading,
};
use flate2::Compression;
use flate2::write::GzEncoder;
use std::io::Write;

#[test]
fn test_cfi_range_algebra_and_canonical_sorting() {
    let c1 = Cfi::from_spine_index(0, None, 10);
    let c2 = Cfi::from_spine_index(0, None, 40);
    let c3 = Cfi::from_spine_index(0, None, 25);
    let c4 = Cfi::from_spine_index(1, None, 5);

    let range = Cfi::from_range(&c1, &c2).expect("valid range");
    assert!(range.is_range());
    assert!(range.to_cfi_string().contains(','));
    assert!(range.contains(&c3));
    assert!(!range.contains(&c4));
    assert!(range.overlaps(&Cfi::from_spine_range(0, None, 30, 60)));
    assert!(!range.overlaps(&c4));

    let mut list = vec![c4.clone(), c2.clone(), c1.clone(), c3.clone()];
    Cfi::sort_slice(&mut list);
    assert_eq!(list, vec![c1, c3, c2, c4]);
}

#[test]
fn test_ade_synthetic_page_map() {
    let pages = Locations::ade_pages_from_section_bytes(&[0, 1024, 2049]);
    assert_eq!(pages.len(), 5); // 1 + 1 + 3
    assert_eq!(Locations::ade_page_for_position(&pages, 2, 1500), Some(4));

    let book = Book::from_bytes(&generate_sample_epub().unwrap()).unwrap();
    assert!(book.ade_page_count() >= book.spine().len());
}

#[test]
fn test_sanitizer_preserves_mathml_and_svg_while_blocking_xss() {
    let hostile = r#"<html><head><style>body { color: #000000 !important; background-color: #ffffff; }</style></head>
        <body>
            <script>alert('xss')</script>
            <p onclick="evil()">Hello <a href="javascript:alert(1)">world</a></p>
            <img src="https://tracker.example.com/pixel.png" />
            <svg viewBox="0 0 100 100" preserveAspectRatio="xMidYMid meet" onload="bad()"><circle cx="50" cy="50" r="40"/></svg>
            <math xmlns="http://www.w3.org/1998/Math/MathML"><mfrac><mi>a</mi><mi>b</mi></mfrac></math>
        </body></html>"#;

    let opts = SanitizeOptions {
        remap_colors_for_theme: Some(ThemeMode::Dark),
        ..Default::default()
    };
    let clean = sanitize_xhtml(hostile, &opts);
    assert!(!clean.contains("<script"));
    assert!(!clean.contains("onclick="));
    assert!(!clean.contains("onload="));
    assert!(!clean.contains("javascript:"));
    assert!(!clean.contains("tracker.example.com"));
    assert!(clean.contains(r#"viewBox="0 0 100 100""#));
    assert!(clean.contains(r#"preserveAspectRatio="xMidYMid meet""#));
    assert!(clean.contains("<math "));
    assert!(clean.contains("<mfrac><mi>a</mi><mi>b</mi></mfrac></math>"));
    assert!(clean.contains("#e4e4e7"));
    assert!(clean.contains("#141417"));

    // DOM AST roundtrip preserves MathML and SVG case-sensitive attributes
    let dom = EbookDomTree::parse(&clean);
    let roundtrip = dom.to_html();
    assert!(roundtrip.contains("viewBox"));
    assert!(roundtrip.contains("<math"));

    // Bionic reading skips <svg> and <math>
    let bionic = transform_bionic_reading("<p>Hello world</p><math><mi>alpha</mi></math>");
    assert!(bionic.contains("<b class=\"ebook-bionic\">Hel</b>lo"));
    assert!(bionic.contains("<math><mi>alpha</mi></math>"));

    let rendered = render_section_for_reader(
        hostile,
        &SanitizeOptions::default(),
        &TypographySettings {
            theme: ThemeMode::Sepia,
            bionic_reading: true,
            ..Default::default()
        },
    );
    assert!(rendered.contains("data-ebook-rs-theme"));
    assert!(remap_css_colors_for_theme("p { color: black; }", ThemeMode::Dark).contains("#e4e4e7"));
}

#[test]
fn test_offline_xray_and_dictionary_providers() {
    let dir = std::env::temp_dir().join("ebook_rs_xray_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let md_path = dir.join("book.md");
    let md = "# Chapter 1\n\nPaul Atreides met Lady Jessica on Arrakis.\n\n# Chapter 2\n\nPaul Atreides spoke with Lady Jessica again.\n";
    std::fs::write(&md_path, md).unwrap();
    let book = Book::from_file(&md_path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);
    let xray = book.build_xray(20);
    assert!(xray.total_entities > 0);
    assert!(
        xray.entities
            .iter()
            .any(|e| e.name.contains("Paul Atreides"))
    );

    // StarDict (both raw and .dict.dz gzipped)
    let dict_body = b"spice\0Melange from Arrakis";
    let mut idx = Vec::new();
    idx.extend_from_slice(b"melange\0");
    idx.extend_from_slice(&0u32.to_be_bytes());
    idx.extend_from_slice(&(dict_body.len() as u32).to_be_bytes());
    let ifo = "StarDict's dict ifo file\nversion=2.4.2\nbookname=DuneDict\nidxoffsetbits=32\n";

    let mut gz = GzEncoder::new(Vec::new(), Compression::default());
    gz.write_all(dict_body).unwrap();
    let dz_bytes = gz.finish().unwrap();

    let stardict = StarDictProvider::from_bytes(ifo, &idx, &dz_bytes, true).unwrap();

    // FreeDict TEI XML
    let tei = r#"<TEI><text><body><entry><form><orth>planet</orth></form><sense><def>A celestial body</def></sense></entry></body></text></TEI>"#;
    let freedict = FreeDictProvider::from_tei_xml("TestFreeDict", tei).unwrap();

    let mut reg = DictionaryRegistry::new();
    reg.register(stardict).register(freedict);
    assert_eq!(reg.lookup_all("melange").len(), 1);
    // Inflection fallback: "planets" -> "planet"
    assert_eq!(reg.lookup_all("planets").len(), 1);
    assert!(!reg.suggest_all("mel", 5).is_empty());

    // MDict header parser
    let xml = r#"<Dictionary Title="OxfordTest" Encoding="UTF-8" GeneratedByEngineVersion="2.0" Description="Sample"/>"#;
    let mut utf16 = Vec::new();
    for u in xml.encode_utf16() {
        utf16.extend_from_slice(&u.to_le_bytes());
    }
    let mut mdx = Vec::new();
    mdx.extend_from_slice(&(utf16.len() as u32).to_be_bytes());
    mdx.extend_from_slice(&utf16);
    let hdr = MDictProvider::parse_header(&mdx).unwrap();
    assert_eq!(hdr.title, "OxfordTest");
}

#[test]
fn test_transform_pipeline_and_upgraded_pdf_export() {
    let dir = std::env::temp_dir().join("ebook_rs_pipeline_pdf_test");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let html_path = dir.join("book.html");
    let html_book = "<h1>Chapter One</h1><p>\"Hello\" -- world...</p><p>   </p><table><tr><th>Col1</th><th>Col2</th></tr><tr><td>A</td><td>B</td></tr></table>";
    std::fs::write(&html_path, html_book).unwrap();
    let book = Book::from_file(&html_path).unwrap();
    let _ = std::fs::remove_dir_all(&dir);

    let mut pipeline = TransformPipeline::new();
    pipeline
        .add(SmartTypographyTransform)
        .add(StripEmptyParagraphsTransform)
        .add(AutoCoverTransform);

    let pdf = book
        .export_format_bytes_with_pipeline("pdf", &ConversionOptions::default(), &pipeline)
        .unwrap();
    assert!(pdf.starts_with(b"%PDF-1.4"));
    let pdf_lossy = String::from_utf8_lossy(&pdf);
    assert!(pdf_lossy.contains("Page 1 of"));
}
