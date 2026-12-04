---
title: Universal EPUB 3 Exporter
description: High-performance multi-format conversion to standardized EPUB 3.
---

`UniversalEpub3Exporter` compiles any parsed `Book` (from MOBI, AZW3, KFX, FB2, LIT, DOCX, RTF, PDF, TXT, or Markdown) into a compliant **W3C EPUB 3.3** package.

```rust
use ebook_rs::{Book, UniversalEpub3Exporter};

let book = Book::from_file("input.mobi")?;
let epub_bytes = UniversalEpub3Exporter::export(&book)?;
std::fs::write("output.epub", epub_bytes)?;
```

### Structure & Conformance

1. Uncompressed `mimetype` header (`application/epub+zip`) per the EPUB OCF specification.
2. `META-INF/container.xml` pointing to `OEBPS/content.opf`.
3. `OEBPS/content.opf` manifest and spine with full OPF metadata (`dc:description`, `dc:publisher`, `dc:subject`, `dc:date`, `dc:rights`, `dc:contributor`, `cover-image` property, `linear="no"`, `dcterms:modified`), and preserved `page-progression-direction="rtl"`.
4. `OEBPS/nav.xhtml` EPUB 3 navigation document preserving `book.toc()`, landmarks, and page-list (falling back to spine labels if TOC is empty).
5. Relocated XHTML spine documents (`OEBPS/sec_*.xhtml`) with rewritten relative `href`, `src`, `xlink:href`, and `poster` URLs plus embedded images and fonts.
