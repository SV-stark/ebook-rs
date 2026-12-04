---
title: Python SDK (PyO3)
description: High-performance Python bindings for ebook-rs.
---

### Installation
```bash
pip install ebook-rs
```

### Usage Example
```python
import json

from ebook_rs import Book

# Open book from file path (str or pathlib.Path) or byte buffer
book = Book.open("sample.epub")

print(f"Title: {book.title}")
print(f"Authors: {', '.join(book.authors)}")
print(f"Sections count: {book.section_count}")

# Extract cover image, raw assets, and plain text (GIL released on reads)
cover = book.cover_image()
css_bytes, css_mime = book.get_resource_bytes("OEBPS/style.css")
text = book.get_section(0).plain_text

# Full text search
hits = json.loads(book.search("wonderland"))
for hit in hits:
    print(f"Spine: {hit['spine_index']} | CFI: {hit['cfi']}")

# Export RAG chunks
rag_data = book.to_rag_chunks_json(max_tokens=256)

# Export to any of the 27 pure-Rust output formats (v0.19.0)
pdf_bytes = book.export_format_bytes("pdf")
kfx_bytes = book.export_format_bytes("kfx")
typst_bytes = book.export_format_bytes("typst")
```
