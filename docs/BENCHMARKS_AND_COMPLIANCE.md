# Benchmarks & Competitive Compliance Matrix

`ebook-rs` combines native Rust parsing/conversion speed with browser, mobile, Python, and AI/MCP ergonomics.

## Capability Matrix vs. Popular eBook Libraries

| Capability | `ebook-rs` | `foliate-js` | `epub.js` | `Readium` | `Calibre` |
| :--- | :---: | :---: | :---: | :---: | :---: |
| Pure Rust zero-copy / mmap core | ✅ | ❌ (JS) | ❌ (JS) | ⚠️ (Swift/Kotlin/TS) | ❌ (Python/C++) |
| Input / Output formats | **30 in / 28+ out** (incl. KFX) | ~6 in / 0 out | EPUB only | EPUB/PDF/Audiobook | ~30 in / ~20 out |
| Drop-in `<ebook-view>` + SVG Overlayer | ✅ (`@svstark/ebook-rs-reader`) | ✅ (`<foliate-view>`) | ⚠️ (legacy iframe) | ✅ (Navigator) | ❌ |
| Full EPUB CFI Range Algebra (`contains`, `overlaps`, `sort`) | ✅ | ✅ | ⚠️ (partial) | ✅ | ❌ |
| Print `page-list` + ADE 1024-byte Synthetic Pages | ✅ | ✅ | ⚠️ | ✅ | ❌ |
| Hostile-EPUB XSS Sanitizer + Dark/Sepia Contrast Remapper | ✅ | ⚠️ | ❌ | ✅ (Readium CSS) | ⚠️ |
| MathML & Inline SVG Preservation | ✅ | ✅ | ⚠️ | ✅ | ✅ |
| Offline X-Ray Entity Extractor + StarDict/FreeDict/MDict Hook | ✅ | ❌ | ❌ | ❌ | ❌ |
| Programmable `TransformPipeline` + Two-Pass PDF (TOC/Tables) | ✅ | ❌ | ❌ | ❌ | ⚠️ (Plugins/Qt) |
| Native MCP Server (`stdio` + `/api/mcp`) + `McpToolRegistry` | ✅ (18 built-in tools) | ❌ | ❌ | ❌ | ❌ |
| Memory-Budgeted `BookPool` & `ByteSource` (S3/R2/GCS Range) | ✅ | ❌ | ❌ | ❌ | ❌ |
| Multi-Book `LibraryIndex`, Dedup & Cross-Library Search | ✅ | ❌ | ❌ | ❌ | ⚠️ (Calibre DB) |
| Cross-Device CRDT `SyncState` + KOReader Adapter | ✅ | ❌ | ❌ | ❌ | ❌ |
| OPDS 1.2 / 2.0 Client & Server Feed Builder | ✅ | ❌ | ❌ | ⚠️ | ✅ |

## Running the Compliance & Feature Suite

```bash
cargo test --test epub3_compliance_and_bench
cargo test --test backend_foundation_tests
```
