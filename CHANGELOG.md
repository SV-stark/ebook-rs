# 📜 Changelog

All notable changes to `ebook-rs` will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [0.25.0] - 2027-01-02

### Added

- **Reader Developer-Experience APIs (`src/book/mod.rs`, `src/error.rs`, `src/dom.rs`, `src/cfi.rs`, `src/section.rs`, `src/lib.rs`, `examples/minimal_reader.rs`)**:
  - Added `impl std::fmt::Debug for Book`, `BookSummary` + `Book::summary()`, `ResourcePayload` (`to_data_uri()`) + `Book::resource_payload()`, `Book::list_images()`, and `Book::toc_entry_for_section()`.
  - Added one-call reader rendering: `ReaderViewOptions` (`Default`, `light()`, `dark()`, `sepia()`, `high_contrast()`), `RenderedSectionView`, and `Book::render_section_view()`.
  - Added `Book::open_auto()`, `Book::resolve_href_to_spine()`, and `Book::page_label_for_section()`.
  - Added `DomNode::to_xml()`, `DomNode::to_svg_bytes()` (auto-injecting SVG `xmlns`), and structured MathML AST (`MathNode` + `parse_mathml()`).
  - Added `Cfi::for_section_start()`, `section::highlight_text_in_html()`, and crate-root re-export of `archive::resolve_relative_path`.
  - Added typed `EbookError::FeatureDisabled` and `EbookError::UnsupportedFormat` variants (with `is_feature_disabled()` / `is_unsupported_format()`), used for disabled `pdf` and unsupported `cbr`/RAR inputs.
  - Added `examples/minimal_reader.rs` starter example.
- **MCP 2025-06-18 Spec Upgrades (`src/mcp.rs`)**:
  - Extended protocol version negotiation to support `2025-06-18` and `2025-03-26` (defaulting to `2025-06-18`, retaining `2024-11-05` and `2024-10-07`).
  - Attached `annotations` (`readOnlyHint`, `destructiveHint`, `idempotentHint`) to all 18 built-in tools.
  - Added `resources/templates/list` advertising `ebook://{path}/metadata` and `ebook://{path}/toc`.
  - Emitted `structuredContent` alongside `content` on `tools/call` whenever a tool returns a JSON object.
- **Corpus Fidelity & Speed Harness (`examples/corpus_fidelity.rs`)**:
  - Added an in-process parser fidelity and throughput benchmark comparing converted formats (including `*_oeb/` directories) against source `.epub` baselines on metadata, section count, word count, TOC, image manifest count, search hits, and EPUB 3 round-trip export.

### Changed

- **Zero-Dependency Documentation Site (`website/`, `.github/workflows/deploy-docs.yml`)**:
  - Replaced Astro + Starlight + Sharp (and `website/package-lock.json`) with a zero-dependency Node.js static site generator (`website/build.mjs`) using only built-in modules, eliminating all documentation npm dependencies and supply-chain alerts.
  - Redesigned the landing page and 3-column docs UI (`website/src/style.css`, `website/src/app.js`) with an obsidian dark / warm-paper light theme toggle, interactive reader & search demo, visual Calibre benchmark charts, tabbed code/install switchers, ScrollSpy TOC, and instant `⌘K` / `/` search.
  - Updated `.github/workflows/deploy-docs.yml` to run `node build.mjs` directly on Node 22 without `npm install`.
- **Benchmarks & Dependencies (`README.md`, `Cargo.lock`)**:
  - Added latest `corpus/` CLI conversion benchmarks vs Calibre 9.21 (`15/15` conversions, up to `149.2×` on `EPUB → KFX`, `59.7×` on `EPUB → PDF`, `35.8×` on `KFX → EPUB`).
  - Ran `cargo update`, updating 21 crates to the highest Rust 1.92–compatible versions (including `tiny_http` `0.12.4`, `serde_json` `1.0.158`, `thiserror` `2.0.32`, `syn` `3.0.15`, `wasm-bindgen*` `0.2.132`).
- **RTF & PMLZ Parser Performance (`src/rtf.rs`, `src/formats/office_and_markup.rs`)**:
  - Replaced per-byte `String` allocations in RTF `hex_to_bytes` with a zero-alloc nibble parser, cutting 16 MB RTF parse time from `677.1 ms` (`22.7 MB/s`) to `239.1 ms` (`64.2 MB/s`).
  - Reused the line `Vec<char>` buffer across lines in `pml_to_html` (`~15–23%` faster PMLZ parsing).

### Fixed

- **Strict JSON-RPC `"id": null` Handling (`src/mcp.rs`)**:
  - Added `deserialize_jsonrpc_id` so omitted `id` stays `None` (notification) while explicit `"id": null` deserializes as `Some(Value::Null)` and returns a response.
- **Missing `image/*` Manifest Entries (`src/opf.rs`, `src/docx.rs`, `src/fb2.rs`, `src/lit.rs`, `src/mobi.rs`, `src/rtf.rs`)**:
  - Added shared `image_manifest_from_archive` helper and wired it into `docx`, `fb2`, `lit` (after image extraction), `mobi`, and `rtf` parsers so `book.manifest()` accurately reports embedded images.

- **HTML/CSS Sanitizer Hardening (`src/sanitizer.rs`)**:
  - Sanitized `font_family` (stripping `<>{};\` and `\0`), allowlisted `text_align`, and guarded `line_height.is_finite()` before clamping in `generate_readium_css` to close `<style>`-breakout XSS and `NaN` CSS output.
  - Guarded `parse_hex_luminance` with `hex.is_ascii()` to prevent UTF-8 char-boundary panics on non-ASCII hex values.
  - Replaced regex event/URI stripping with structural `sanitize_tag_attributes` handling missing whitespace delimiters, entity-decoded scheme checks, `srcdoc`/`formaction`/`data`/`background`/`srcset`, protocol-relative `//` URLs, and quoted attribute preservation.
  - Looped `<script>` and dangerous-block removal to a fixed point and added `<applet>`, `<template>`, `<foreignobject>`, `<base>`, `<animate>`, `<set>`, `<meta http-equiv="refresh">`, plus `<style>` `@import`/external `url()`/JS expression stripping.
  - Replaced `is_dark_color` prefix matching with `parse_rgb_luminance` (and reused it in `is_light_color`), and added a delimiter check to `is_bionic_skip_close`.
- **MCP Sandbox & Validation (`src/mcp.rs`)**:
  - Rejected dangling symlinks in `resolve_sandboxed_path` via `symlink_metadata` to prevent sandbox escapes on output paths.
  - Enforced `MAX_MCP_INPUT_BYTES` in `convert_ebook`, `validate_epub`, and `optimize_epub`.
  - Required `.epub` output extension in `optimize_epub`, deferred `create_dir_all` until after input parsing succeeds, and switched `resources/read` to `strip_prefix("ebook://")` with selector validation before loading/caching.
- **KFX Parser Safety & Escaping (`src/kfx/ion.rs`, `src/kfx/container.rs`, `src/kfx/reader.rs`)**:
  - Fixed `i64::MIN` negation overflow and >8-byte integer truncation in `read_uint_be`, and used `checked_add` for Ion annotation lengths.
  - Replaced full-file `String::from_utf8_lossy` DRM scanning with allocation-free `memchr::memmem::find` over the 64 KB header slice, and replaced unchecked `u64 as usize` casts with `usize::try_from`.
  - Escaped fallback KFX `metadata.title` and `label` with `xml_escape`, used `saturating_add` + `usize::try_from` for style event spans, and split font filenames on both `/` and `\`.
- **C FFI Safety (`src/ffi.rs`)**:
  - Wrapped `ebook_rs_get_cover` and `ebook_rs_get_resource_bytes` in `catch_unwind` and initialized `*out_len = 0` immediately on entry.
  - Changed `LAST_ERROR` to `thread_local!`, tracked allocated buffers in `LIVE_BUFFERS` to guard `ebook_rs_bytes_free` against double-frees and mismatched lengths, and recorded errors in `ebook_rs_book_from_file` panic handling and `alloc_c_string`.
- **LCP & Font De-Obfuscation (`src/lcp.rs`, `src/deobfuscate.rs`)**:
  - Rejected LCP DEFLATE streams exceeding 256 MiB instead of silently truncating (`.take(MAX + 1)`).
  - Added compact ISO-8601 timezone offset parsing (`+HHMM`/`-HHMM`) and failed closed when `rights.end` is unparseable.
  - Restricted `FontDeobfuscator::parse_encryption_xml` to recognized IDPF/Adobe font obfuscation URIs.
- **Server, Book, Section, Zip & CFI (`src/server.rs`, `src/book/mod.rs`, `src/section.rs`, `src/stream_zip.rs`, `src/cfi.rs`)**:
  - Sanitized and sandboxed `/api/book/section/{idx}` HTML responses with `Content-Security-Policy: sandbox; default-src 'none'; img-src data:; style-src 'unsafe-inline'`.
  - Fixed `constant_time_eq` early-return on length mismatch, added `BodyReadError::InvalidBody` (`400`), removed double-escaping in JSON parse errors, and rejected out-of-range numeric ports in `is_local_origin`.
  - Stopped silently falling back to raw ciphertext on LCP decryption errors and mapped plain-text char offsets to visible HTML characters in `find_nearest_element_id_anchor`.
  - Moved the `InlinedStyle` link regex to `LazyLock` and made `</head>` matching case-insensitive.
  - Stopped `ZipHeaderReader::parse_central_directory` once `entries.len() == entry_count`.
  - Extracted `escape_cfi_assertion` and reused it in `Cfi::from_spine_index` so reserved characters are escaped on round-trip.

### Tests

- **CFI Edge-Case Coverage (`tests/test_blackbox_cfi_and_locations.rs`)**:
  - Ported comparison and escaped ID assertion edge cases from `johnfactotum/foliate-js/tests/epubcfi-tests.js` (`test_foliate_cfi_comparison_edge_cases`, `test_foliate_cfi_escaped_id_assertions`).
- **Test Suite Consolidation**:
  - Consolidated 9 tiny single/two-test blackbox binaries into `tests/test_blackbox_core_features.rs` (`34 → 26` test binaries), removed exact duplicate tests (`src/cfi.rs`, `tests/test_regression_fixes.rs`, `tests/test_blackbox_epub3_advanced.rs`), removed the no-op `test_blackbox_fuzzy_xml_repair.rs`, gated `std::ffi::CStr` under `#[cfg(feature = "ffi")]` in `tests/test_blackbox_rag_and_ffi.rs`, and upgraded viewport/Windows-1252 tests to exercise real parser code.

## [0.24.0] - 2026-12-28

### Added

- **Bloodrust Performance, Verification & Agent Setup (`bloodrust.toml`, `llms.txt`, `.github/workflows/bloodrust.yml`)**:
  - Added `bloodrust.toml` configuring `[budgets]`, `[build]`, `[bench]`, `[oracle]` (`cargo test --locked --lib --features ffi`), `[gate]`, and `[pgo]`.
  - Added root `llms.txt` documenting build/test/verify commands (including the MSVC `ebook_rs.pdb` separation rule), profiles, unsafe discipline, and deliberate `regex` retention for Unicode multi-script search.
  - Added `.github/workflows/bloodrust.yml` CI workflow running `cache-audit --strict --json`, `gate --json`, and `score --json`.
  - Generated verified benchmark receipts (`bloodrust-proof.json`, `bloodrust-proof-release.json`, `bloodrust-proof-bloodrust.json`, `bloodrust-card.json`, `bloodrust-card.svg`).
  - Current verified bloodrust status: **`81 / 100` (`Crimson`)**, `gate: pass`, `cache-audit: pass` (`0` findings), `hot-audit: pass` (`0` violations), `audit: 0 errors / 980 warnings` (`alloc: 978`, down from `992`).

### Changed

- **Profiles & Safety Lints (`Cargo.toml`)**:
  - Added `[profile.dev]` (`debug = "line-tables-only"`) and `[profile.dev.package."*"] opt-level = 2`.
  - Added opt-in `[profile.bloodrust]` (`inherits = "release"`, `lto = "fat"`, `codegen-units = 1`, `panic = "unwind"`, `strip = true`, `overflow-checks = false`) and `[profile.bloodrust-wasm]` (`opt-level = "z"`, `lto = "fat"`, `codegen-units = 1`, `panic = "unwind"`, `strip = true`). `[profile.release]` retains `overflow-checks = true` (head-to-head `corpus_stress` benchmark on the 14-file `samples/` corpus showed no reliable speedup from disabling overflow checks: `release` median `1832.7 ms` vs `bloodrust` median `2022.3 ms`, `0.906×`, though `bloodrust` binary is `39.9 KB` smaller).
  - Upgraded `[lints.rust] unsafe_op_in_unsafe_fn` to `"forbid"` and `[lints.clippy] undocumented_unsafe_blocks` to `"deny"`.
- **Cache-Line Alignment & Hot-Loop Allocation Reduction**:
  - Wrapped `Book.render_cache` and `Book.hydrated_cache` in a zero-dependency `#[repr(align(64))] struct CacheAligned<T>` (`src/book/mod.rs`) to eliminate potential false sharing (`cache-audit` now reports `0` findings across 153 structs).
  - Added explicit `// SAFETY:` comments directly above all 17 `pub unsafe extern "C" fn` signatures in `src/ffi.rs`.
  - Replaced `norm.to_lowercase()` inside giant-archive indexing with zero-alloc ASCII byte checks (`src/archive.rs`).
  - Avoided duplicate fragment-less `base` `String` allocation in `collect_toc_titles` (`src/webpub.rs`).
  - Replaced `push_str(&format!(...))` hot-loop allocations (including per-code-unit `rtf_escape`) with zero-alloc `write!`/`writeln!` across `src/formats/office_and_markup.rs` (DOCX, ODT, RTF) and `src/formats/web_and_archives.rs` (FB2).
- **Dependency Updates (`Cargo.lock`)**:
  - Ran `cargo update`, updating 20 packages to the highest Rust 1.92-compatible versions, including `flate2` (`1.1.11` → `1.2.0`), `zip` (`9.10.0` → `9.10.1`), `tokio` (`1.55.0` → `1.55.1`), `thiserror` / `thiserror-impl` (`2.0.21` → `2.0.27`), `wasm-bindgen*` (`0.2.130` → `0.2.131`), `cipher` (`0.5.2` → `0.5.3`), `cc` (`1.15.0` → `1.16.0`), `proc-macro2` (`1.0.107` → `1.0.113`), `syn` (`3.0.10` → `3.0.12`), `async-trait` (`0.1.92` → `0.1.95`), `fs-err` (`3.3.2` → `3.3.3`), `js-sys` (`0.3.107` → `0.3.108`), `rustix` (`1.1.6` → `1.1.7`), and `siphasher` (`1.0.5` → `1.0.6`).

## [0.23.1] - 2026-12-21

### Fixed

- **Python & WASM Feature Builds (`src/python.rs`, `src/wasm.rs`)**:
  - Restored `PyBook::get_section` internal call in `PyBook::get_section_by_href` (`src/python.rs`).
  - Converted `Cfi::parse` `EbookError` values with `.to_string()` when constructing `JsValue::from_str(...)` in `compare_cfi`, `cfi_contains`, and `cfi_overlaps` (`src/wasm.rs`).
- **Fuzzing Manifest (`fuzz/Cargo.toml`)**:
  - Added `[package.metadata]` with `cargo-fuzz = true` so `cargo-fuzz` accepts `fuzz/Cargo.toml`.

## [0.23.0] - 2026-12-21

### Changed

- **Typed `EbookError` Across Core Public APIs (Breaking)**:
  - Migrated 25 core `pub fn`s from `Result<_, String>` to `Result<_, EbookError>` using semantic error variants (`InvalidFormat`, `Xml`, `Zip`, `Io`, `DrmProtected`, `Custom`) across `src/annotations.rs`, `src/cfi.rs`, `src/dom.rs`, `src/lcp.rs`, `src/media_overlay.rs`, `src/nav.rs`, `src/opds.rs`, `src/opf.rs`, `src/sample_builder.rs`, `src/server.rs`, `src/validator.rs`, `src/webpub.rs`, `src/kfx/container.rs`, `src/kfx/ion.rs`, and `src/kfx/writer.rs`.
  - Simplified internal call sites in `src/archive.rs` and `src/book/mod.rs` to propagate `EbookError` directly with `?`.
- **Replaced Core `bool` Parameters with Explicit Types & Builders (Breaking)**:
  - Added `CaseSensitivity::{Insensitive, Sensitive}` (re-exported at the crate root) and updated `SearchEngine::search`, `SearchEngine::search_limited`, and `Book::search_with_options` to accept `CaseSensitivity` instead of `bool`.
  - Replaced `bool` builder setters on `BookOpenOptions` and `ConversionOptions` with `enable_lazy()`, `enable_mmap()`, and `with_optimize_epub()`.
- **Removed `get_` Prefix from Core Rust Getters (Breaking)**:
  - Renamed `Book` getters (`resource_bytes`, `tts_tokens`, `tts_section_html`, `section_raw`, `all_sections_hydrated`, `section`, `section_by_href`, `section_by_cfi`, `section_and_offset_by_cfi`, `merged_stylesheet`, `synthetic_spread`) and updated all call sites across `src/` and `tests/`.
  - Renamed `EpubArchive::opf_path`, `EpubArchive::mime_type`, `KfxContainer::entry_payload`, `IonValue::field`, and `cached_mcp_book`.
- **Removed `Arc` from `ReaderServer::with_mcp_registry` (Breaking)**:
  - `ReaderServer::with_mcp_registry` now accepts `McpToolRegistry` by value and wraps it in `Arc` internally.
- **Strict Feature Gating for `mcp`, `uniffi_api`, and `wasm` (Breaking)**:
  - Gated `pub mod mcp` (and its re-exports), `pub mod uniffi_api` (and its re-exports), and `pub mod wasm` behind their matching Cargo features in `src/lib.rs`, and added `"mcp"` to the `server` feature in `Cargo.toml`.
  - Gated `UniBook` test cases behind `#[cfg(feature = "uniffi")]` in `tests/test_blackbox_advanced_features_v16.rs` and `tests/test_blackbox_cfi_and_locations.rs`.
- **Removed Leaked Third-Party Return Type**:
  - Narrowed `dom::parse_xml_document` from `pub` to `pub(crate)` so `roxmltree::Document` is no longer exposed in the public API.
- **Lint Suppressions**:
  - Replaced 15 `#[allow(clippy::...)]` attributes with `#[expect(clippy::..., reason = "...")]` and removed 2 stale suppressions (`dom_to_docx` and `dom_to_fb2`).

### Fixed

- **Removed Unnecessary `unsafe` & Non-Test `.unwrap()` Calls**:
  - Replaced `unsafe { std::str::from_utf8_unchecked(...) }` and adjacent `.unwrap()` calls in `src/lit.rs` with safe UTF-8 decoding.
  - Replaced non-test `.unwrap()` calls in `src/dictionary.rs` and `src/dom.rs` with safe indexing/pattern matching.
- **Rustdoc & `docs.rs` Warnings**:
  - Fixed broken intra-doc links to feature-gated `ffi` and `book::async_api` in `src/lib.rs`, updated `feature(doc_auto_cfg)` to `feature(doc_cfg)`, and escaped `Vec<char>` in `src/search.rs`.
  - Documented the concurrent-truncation contract for `memmap2::Mmap::map` under `# Safety notes` on `Book::from_mmap`.

## [0.22.0] - 2026-12-16

### Changed

- **MSRV Raised to Rust 1.92 (`Cargo.toml`, `README.md`)**:
  - Bumped `rust-version` from `1.88` to `1.92` (README badge updated to match).
- **Dependency Upgrades (`Cargo.toml`, `Cargo.lock`, `pyproject.toml`, `src/python.rs`)**:
  - Upgraded `unpdf` (`0.51` → `0.57.1`), `uniffi` (`0.28` → `0.33.0`), `pyo3` (`0.29` → `0.30.1` with `abi3-py39` and Python `>=3.9`), `getrandom` (`0.3` → `0.4.4`), `zip` (`9.7.3` → `9.9.0`), `aes` (`0.9.2` → `0.9.4`), `hayro-jbig2` (`0.3.0` → `0.3.1`), `zlib-rs` (`0.6.9` → `0.6.10`), and `jobserver` (`0.1.35` → `0.1.36`).
  - Removed deprecated `skip_from_py_object` from `PySection` in `src/python.rs` (now default in `pyo3 0.30`).

### Removed

- **Deprecated `zstd` Feature & Legacy Cache APIs (`Cargo.toml`, `dist-workspace.toml`, `src/book/mod.rs`)**:
  - Removed the deprecated `zstd` Cargo feature (and `zstd`/`zstd-safe`/`zstd-sys` C dependency) along with `Book::export_zstd_cache` and `Book::from_zstd_cache`; pure-Rust `Book::export_cache` / `Book::from_cache` (`flate2`/`zlib-rs`) remains the standard state cache API.

## [0.21.2] - 2026-12-12

### Fixed

- **Embedded Title Precedence on File & Mmap Loading (`src/book/mod.rs`)**:
  - Extracted `Book::from_file_bytes_with_fallback` (shared by `Book::from_file` and `Book::from_mmap`) so embedded/Markdown H1 titles take precedence over the filename stem fallback (`test_blackbox_mmap_file_reading`).

### Changed

- **Dependency & Security Updates (`Cargo.lock`)**:
  - Updated `serde_json` (`1.0.154` → `1.0.157`, resolving `RUSTSEC-2026-0659`, `RUSTSEC-2026-0649`, `RUSTSEC-2026-0650`), `serde` (`1.0.230`), `pin-project-lite` (`0.2.19`), and transitive dependencies via `cargo update`.

## [0.21.1] - 2026-12-11

### Added

- **Developer Ergonomics & `docs.rs` Support (`src/lib.rs`, `src/book/options.rs`, `src/error.rs`, `Cargo.toml`)**:
  - Added crate-level `//!` documentation with quick-start examples, feature-flag reference, `pub mod prelude`, and `[package.metadata.docs.rs]` (`doc_auto_cfg`) configuration.
  - Added `BookOpenOptions` builder (`Book::options()`) supporting `.passphrase(...)`, `.title_fallback(...)`, `.lazy(...)`, `.mmap(...)`, `.open_file(...)`, `.open_bytes(...)`, and `.open_reader(...)`.
  - Added `ebook_rs::Result<T>` alias, `#[must_use]` on `EbookError`, and `EbookError` inspection helpers (`message()`, `is_io()`, `is_drm()`, `is_not_found()`, `is_invalid_format()`, `is_corrupted()`).
  - Added opt-in `ffi` Cargo feature gating `pub mod ffi` (`src/ffi.rs`) and FFI blackbox tests.

### Changed

- **Modular `src/book/` Layout & `lexopt` CLI (`src/book/`, `src/main.rs`, `Cargo.toml`)**:
  - Split `src/book.rs` into focused submodules: `src/book/mod.rs`, `src/book/options.rs`, `src/book/cache.rs`, and `src/book/async_api.rs`.
  - Refactored `src/main.rs` CLI argument parsing to use `lexopt` (attached to the `server` feature) for clean flag/positional validation and `--help` handling.

### Fixed

- **CI & Fuzzing Workflows (`.github/workflows/fuzz-stress.yml`, `src/python.rs`)**:
  - Fixed `cargo-fuzz` invocation in `.github/workflows/fuzz-stress.yml` to run from the repository root so `fuzz/Cargo.toml` resolves properly.
  - Added `#[allow(clippy::needless_pass_by_value)]` to `PyBook::open` in `src/python.rs` (required by PyO3 `FromPyObject` for `PathBuf`).

## [0.21.0] - 2026-12-05

### Added

- **MCP Extensibility & 10 New Built-in Tools (`src/mcp.rs`, `src/server.rs`, `src/lib.rs`)**:
  - Added `McpTool`, `McpToolHandler`, `McpToolRegistry`, `process_mcp_request_with_registry`, `run_mcp_server_with_registry`, and `ReaderServer::with_mcp_registry` for registering custom MCP tools and overriding built-ins.
  - Added 10 sandboxed built-in MCP tools (`list_ebooks`, `search_book_regex`, `get_footnotes`, `get_analytics`, `get_reading_progress`, `get_citations`, `extract_code_blocks`, `optimize_epub`, `get_webpub_manifest`, `get_xray`) and enhanced `search_book` (`case_sensitive`) and `convert_ebook` (`ConversionOptions` overrides).
- **CFI Range Algebra & ADE Synthetic Pages (`src/cfi.rs`, `src/locations.rs`, `src/book.rs`)**:
  - Added `Cfi::from_range`, `Cfi::from_spine_range`, `Cfi::from_plain_text_offset`, `Cfi::is_range`, `Cfi::start_cfi`, `Cfi::end_cfi`, `Cfi::contains`, `Cfi::overlaps`, `Cfi::compare_paths`, and `Cfi::sort_slice`.
  - Added `AdePageEntry`, `Locations::ade_pages_from_section_bytes`, `Locations::ade_page_for_position`, `Book::ade_page_map`, and `Book::ade_page_count`.
- **Hostile-EPUB Sanitizer, Dark-Mode Contrast & MathML/SVG Preservation (`src/sanitizer.rs`, `src/book.rs`)**:
  - Added `ThemeMode`, `TypographySettings`, `SanitizeOptions`, `sanitize_xhtml`, `remap_css_colors_for_theme`, `transform_bionic_reading`, `generate_readium_css`, `render_section_for_reader`, and `Book::render_sanitized_section`, stripping XSS/trackers while preserving `<math>` and `<svg>` subtrees and attributes.
- **Offline X-Ray & Dictionary Providers (`src/xray.rs`, `src/dictionary.rs`, `src/book.rs`)**:
  - Added `XRayExtractor::extract` and `Book::build_xray` for recurring entity extraction with CFI mentions.
  - Added `DictionaryProvider`, `DictionaryRegistry`, `StarDictProvider` (`.ifo`/`.idx`/`.dict`/`.dict.dz`), `FreeDictProvider` (TEI XML), `MDictProvider::parse_header` (`.mdx` UTF-16LE header), and `CallbackDictionaryProvider`.
- **Extensible Transform Pipeline & Two-Pass PDF Upgrade (`src/pipeline.rs`, `src/book.rs`, `src/formats/pdf_tex_pptx.rs`)**:
  - Added `BookTransform`, `TransformPipeline`, `SmartTypographyTransform`, `RegexReplaceTransform`, `StripEmptyParagraphsTransform`, `SanitizeTransform`, `AutoCoverTransform`, and `Book::export_format_bytes_with_pipeline`.
  - Upgraded PDF export with two-pass pagination, multi-chapter Table of Contents with page numbers, running headers/footers, widow/orphan control, and `<table>` rendering.
- **Browser Reader Web Component & Compliance Docs (`src/wasm.rs`, `packages/reader/`, `tests/epub3_compliance_and_bench.rs`, `docs/BENCHMARKS_AND_COMPLIANCE.md`)**:
  - Added `@svstark/ebook-rs-reader` (`<ebook-view>` + SVG `Overlayer`), new `WasmBook` methods/CFI helpers, `.github/workflows/npm.yml` publishing step, and integration compliance tests.
- **Production Reader Backend Foundation (`src/pool.rs`, `src/library.rs`, `src/sync.rs`, `src/opds.rs`, `tests/backend_foundation_tests.rs`)**:
  - Added `BookPool` (thread-safe LRU + byte-budget + idle-TTL `Arc<Book>` cache) and `ByteSource` (`MemoryByteSource`, `FileByteSource`, `CallbackByteSource`, `read_zip_central_directory`) for S3/R2/GCS range streaming.
  - Added `LibraryIndex` (incremental directory scanning, `BookFingerprint` duplicate detection, multi-book inverted search, gzip persistence).
  - Added `SyncState` (commutative LWW CRDT merge for reading positions, tombstoned annotations, reading sessions, delta sync) and `KoreaderProgress` adapter.
  - Added OPDS 1.2 Atom XML (`OpdsFeed::to_atom_xml`), OPDS 2.0 JSON (`OpdsFeed::to_opds2_json`), and `OpdsFeed::from_library_index` server feed builders.

### Changed

- **Documentation & Version Alignment (`API.md`, `README.md`, `docs/MCP_SERVER.md`, `docs/BENCHMARKS_AND_COMPLIANCE.md`)**:
  - Updated `API.md` (Sections 38, 43, 46, 47, and new Sections 49–57), `README.md` (Feature Parity Matrix and Architecture Overview), `docs/MCP_SERVER.md`, and `docs/BENCHMARKS_AND_COMPLIANCE.md` for `v0.21.0`.
  - Aligned package versions to `0.21.0` across `Cargo.toml`, `pyproject.toml`, and `packages/reader/package.json`.

## [0.20.1] - 2026-12-05

### Added

- **Conversion Configuration & Lazy File Loading (`src/book.rs`, `src/lib.rs`)**:
  - Added `ConversionOptions` (title, author, cover override, extra CSS, PDF page dimensions/margins/font size, EPUB optimization) and `Book::export_format_bytes_with_options`.
  - Added `Book::from_file_lazy`, `Book::from_file_with_passphrase`, `Book::search_with_options`, `Book::media_overlay_for_section`, `Book::footnotes_for_section` (resolving cross-file endnotes), and `AnnotationManager::update`.
- **CLI Subcommands & Flags (`src/main.rs`)**:
  - Added `validate <path> [--json]` and `optimize <input.epub> <output.epub>` subcommands, `--json` machine-readable output on `parse`, `search`, and `locations`, and `--format`, `--optimize`, `--title`, `--author`, `--cover`, `--css`, and `--passphrase` flags on `convert`.
- **Cross-Language Binding Parity (`src/uniffi_api.rs`, `src/python.rs`, `src/wasm.rs`, `src/ffi.rs`)**:
  - Added `cover_image` and `get_resource_bytes` across UniFFI, Python, WASM, and C FFI; added `get_resource_mime`, `export_format_bytes`, and `paginate_section_with_options_json` to `WasmBook`.
  - Added `ebook_rs_last_error`, `ebook_rs_book_from_file`, `ebook_rs_section_count`, and `ebook_rs_bytes_free` to C FFI.

### Changed

- **Unified Lossless EPUB 3 Exporter (`src/validator.rs`, `src/book.rs`)**:
  - Unified `Book::export_epub3_bytes` and `UniversalEpub3Exporter::export` so both CLI and library APIs preserve `book.toc()`, landmarks, page-list, archive assets, rewritten internal links, `cover-image` properties, `linear="no"`, and full OPF metadata.
- **PDF, Kindle & Format Fidelity (`src/formats/pdf_tex_pptx.rs`, `src/formats/kindle_and_palm.rs`, `src/mobi.rs`, `src/fb2.rs`, `src/docx.rs`, `src/odt.rs`, `src/rtf.rs`, `src/pdf.rs`, `src/cbz.rs`)**:
  - Enhanced PDF export with `ConversionOptions` layout, chapter page breaks, JPEG XObject image embedding, `/Outlines` bookmarks, Cyrillic/Greek transliteration, and `FlateDecode` compression for large streams.
  - Added EXTH description/ISBN/subjects/cover + heading TOC extraction in `mobi.rs`; added stylesheet preservation, dynamic locale, UID, and EXTH metadata to Kindle PDB export.
  - Added non-UTF-8 encoding detection, inline formatting, tables, `<coverpage>`, `<annotation>`, `<publish-info>`, and real `<title>` TOC extraction for FB2; added `ComicInfo.xml` metadata/manga-RTL support for CBZ; improved DOCX, ODT, RTF, and PDF-input HTML fidelity.

### Fixed

- **DRM, Font De-obfuscation & ZIP Error Propagation (`src/lcp.rs`, `src/deobfuscate.rs`, `src/opf.rs`, `src/book.rs`)**:
  - Wired `LcpLicense::validate_passphrase`, `LcpEncryptionMap` (`<Compression Method="8">` DEFLATE inflation), and `LcpDecryptor::decrypt_resource` into `Book` resource and section loading.
  - Fixed `FontDeobfuscator` URI percent-decoding, OPF `unique-identifier` selection, `get_resource_bytes` de-obfuscation, and cache restoration of `encryption.xml`.
  - Prevented ZIP format auto-detection from swallowing `DrmProtected` and parse errors on EPUB/DOCX/PPTX/ODT.
- **Navigation, CFI, SMIL, DOM/CSS & Optimizer (`src/dom.rs`, `src/nav.rs`, `src/cfi.rs`, `src/media_overlay.rs`, `src/section.rs`, `src/layout.rs`, `src/optimizer.rs`, `src/webpub.rs`, `src/paginator.rs`, `src/archive.rs`)**:
  - Fixed `parse_xml_document` rejecting safe `<!DOCTYPE html>` in EPUB 3 `nav.xhtml`, preserving exported TOCs on round-trip.
  - Fixed `Cfi` range serialization and DOM path resolution, `rewrite_overlay_tag` dropping `data-*` attributes on classed elements, `WebpubManifest` `full_path` vs relative `href` duplication, `EpubOptimizer` lazy hydration and CSS minification/purging, and `src/dom.rs` CSS combinators / UTF-8 comment stripping.
- **HTTP Server, OPDS, Async, Bindings & Packaging (`src/server.rs`, `src/opds.rs`, `src/book.rs`, `src/python.rs`, `src/uniffi_api.rs`, `Cargo.toml`)**:
  - Enforced exact port matching in `is_local_origin` (preventing cross-port localhost CSRF), propagated `read_body_capped` errors, fixed `OpdsEntry::download_link` MIME matching and OPDS 2.0 language maps, wrapped `from_file_async` parsing in `spawn_blocking`, bounded `UniBook::search`, released GIL in PyO3 read methods, and removed the unused direct `zlib-rs` dependency.

## [0.20.0] - 2026-11-27

### Added

- **Unified E-Reader Progress & Reading-Time Helpers (`src/locations.rs`, `src/book.rs`, `src/lib.rs`)**:
  - Added `BookProgress`, `Book::book_progress`, and `Book::book_reading_time_minutes` to compute chapter/book progression, synthetic location numbers, optional print `page_label`, CFI anchors, and remaining chapter/book reading-time estimates.
  - Added `Locations::progression_from_char_offset`, `Locations::progression_from_cfi`, `Locations::location_from_percentage`, `Locations::position_from_progression`, `Book::position_from_progression`, and `Book::locator_from_progression` for smooth character-weighted progress and `0.0..=1.0` scrubber reverse lookup.
- **Cross-Language Progress & Locator Bindings (`src/wasm.rs`, `src/uniffi_api.rs`, `src/python.rs`, `src/ffi.rs`)**:
  - Exposed `get_locations_json`/`locations_json`, `to_readium_locator_json`, `get_book_progress_json`/`book_progress_json`, and `locator_from_progression_json` on `WasmBook`, `UniBook`, and `PyBook`, along with `ebook_rs_get_locations_json`, `ebook_rs_to_readium_locator_json`, `ebook_rs_get_book_progress_json`, and `ebook_rs_locator_from_progression_json` in C FFI.
- **Spec-Aligned Readium Search, Locator `fragments` & W3C Annotation `source` (`src/book.rs`, `src/locations.rs`, `src/annotations.rs`)**:
  - Added `Book::to_readium_search_json` emitting grouped `application/vnd.readium.search+json` with real spine `href`s and plain-text `text.{before, highlight, after}`.
  - Added `LocatorLocations.fragments` alongside `fragment` in `ReadiumLocator` output.
  - Added `AnnotationManager::to_w3c_json_with_source` emitting W3C `SpecificResource` targets with a `source` IRI.

### Changed

- **Smooth Readium Locator Progression (`src/book.rs`)**:
  - Updated `Book::to_readium_locator` to compute smooth character-weighted `total_progression` across the spine (falling back to section character counts when `generate_locations` has not been called).
- **Readium LCP, WebPub, OPDS 2.0, W3C Timestamps & CFI Ordering (`src/lcp.rs`, `src/webpub.rs`, `src/opds.rs`, `src/annotations.rs`, `src/cfi.rs`)**:
  - Added `LcpEncryption.content_key` sibling lookup (checked before `encryption.user_key.content_key`).
  - Enhanced `Book::to_webpub_manifest` with recursive `toc` conversion, non-spine `resources` (with `rel: "cover"`), `identifier`/`description` metadata, and TOC-derived `readingOrder` titles.
  - Extended `OpdsFeed::parse_json` to support `metadata.modified`, string/mixed-array `author`, `images`, `navigation`, and `groups`.
  - Formatted generated annotation `created_at` timestamps as UTC ISO-8601 (`YYYY-MM-DDTHH:MM:SSZ`).
  - Updated `Cfi::compare` to compare `path.steps` element-by-element before terminal offsets.

## [0.19.4] - 2026-11-24

### Added

- **Pre-built Release Binaries & `cargo-binstall` Support (`Cargo.toml`, `dist-workspace.toml`, `.github/workflows/release.yml`)**:
  - Added `[package.metadata.binstall]` and `cargo-dist` configuration (`lto = "fat"`, `codegen-units = 1`, `all-features = true`) to build and publish cross-platform CLI binaries to GitHub Releases.
- **Combined Downloads Badge (`.github/workflows/downloads-badge.yml`, `README.md`)**:
  - Added a scheduled workflow aggregating Crates.io, PyPI, and GitHub Releases / `binstall` download counts into a live Shields.io endpoint badge.
- **UniFFI Bindings (`src/uniffi_api.rs`)**:
  - Added `UniBook::get_section_html_inlined`, `UniBook::export_format_bytes`, and `UniBook::supported_output_formats`.

### Fixed

- **CI & Dependency Audit (`src/lit.rs`, `src/mobi.rs`, `src/section.rs`, `Cargo.lock`)**:
  - Resolved Clippy lints across `lit`, `mobi`, and `section` modules and bumped `url` to `2.5.9` (`RUSTSEC-2026-0592`).

## [0.19.3] - 2026-11-24

### Added

- **Inline CSS Rule Application (`src/section.rs`, `src/lib.rs`)**:
  - Added `inline_stylesheet_rules` (exported as `ebook_rs::inline_stylesheet_rules`) to parse `<style>` blocks (`tag`, `.class`, `tag.class`, `#id` selectors) and merge matching CSS declarations into element `style="..."` attributes while preserving existing inline style precedence.
  - Integrated `inline_stylesheet_rules` into `AssetDeliveryStrategy::InlinedStyle` in `process_section_resources_with_strategy` so renderers that strip `<head>`/`<style>` still retain element-level inline styles.

## [0.19.1] - 2026-11-24

### Added

- **Microsoft Reader `.lit` Input & Output (`src/lit.rs`, `src/formats/mod.rs`, `src/book.rs`)**:
  - Added `Book::export_lit_bytes` / `export_lit_bytes` and registered `"lit"` in `Book::supported_output_formats()` and `Book::export_format_bytes()`, writing valid `ITOLITLS` containers (`ITOL`/`CAOL`/`ITSF` headers, `IFCM`/`AOLL` directory chunks, `::DataSpace` `NameList`/`ControlData`/`ResetTable`, `/manifest`, `/meta`, and 32 KiB LZX Type 3 blocks with LIT binary XML/HTML encoding).
  - Replaced the raw byte-scraping `.lit` stub in `LitBook::parse` with full `ITOLITLS`/`IFCM` directory parsing, a pure-Rust Microsoft LZX decompressor (`lzx_decompress` supporting `ControlData` windows, `ResetTable` bounds, 16-bit frame alignment, and `reset_interval` resets), `/manifest` + `/meta` extraction, and LIT binary HTML detokenization.

### Fixed

- **MOBI Input & Output (`src/mobi.rs`, `src/formats/kindle_and_palm.rs`)**:
  - Stripped `extra_flags` trailing record data (`trailing_data_size`) before PalmDOC decompression and respected Record 0 `text_encoding` (`65001` UTF-8 vs `1252` Windows-1252) to eliminate mojibake on Calibre-generated MOBI files.
  - Added `split_utf8_chunks` so MOBI/PDB writers split 4096-byte records on UTF-8 character boundaries, and guarded `last_content_rec` with `saturating_sub(1)`.
- **KF8 / AZW3 Input (`src/mobi.rs`)**:
  - Parsed the KF8 `FDST` flow table (`fdst_flow0_range`) when `mobi_version >= 8` and sliced `raw_html_bytes` to Flow 0 bounds so trailing CSS/SVG flows no longer leak into extracted book text.
- **EPUB 3 Output (`src/validator.rs`)**:
  - Fixed `UniversalEpub3Exporter::export` emitting duplicate `<?xml ...?>` / `<!DOCTYPE html>` preambles (`ensure_xhtml_preamble`) and copying original spine `.xhtml`/`.html` files alongside `sec_*.xhtml` (`spine_source_paths`).
- **FictionBook 2.0 (`.fb2`) Output (`src/formats/web_and_archives.rs`)**:
  - Updated `dom_to_fb2` to recurse into `<html>`, `<body>`, and nested block-containing wrappers (`has_fb2_block_descendant`) instead of collapsing entire sections into a single `<p>`, and skipped `<head>`/`<style>`/`<script>`/`<title>` in `render_fb2_inline`.

## [0.19.0] - 2026-11-20

### Added

- **Pure-Rust Multi-Format Input & Output Codecs (`src/formats/web_and_archives.rs`, `src/formats/office_and_markup.rs`, `src/formats/mod.rs`)**:
  - **Kobo KEPUB Output (`Book::export_kepub_bytes`)**: EPUB 3 export with `#book-columns > #book-inner` wrappers, sentence-level `<span class="koboSpan" id="kobo.P.S">` instrumentation, and externalized image assets.
  - **Web & Archive Packages (Input & Output)**: Standalone **HTML5** (`export_html_bytes`, `parse_html` with inlined `data:` URI images and `<meta>` extraction), **HTMLZ** (`export_htmlz_bytes`), **TXTZ** (`export_txtz_bytes`), **Open eBook / OEB** (`export_oeb_dir`, `export_oeb_bytes`, `parse_oeb_path` supporting directories, `.opf` files, and OEB ZIPs), and generic **HTML/TXT ZIP** (`export_zip_bytes`).
  - **FictionBook 2.0, Plain Text & Markdown Output**: `Book::export_fb2_bytes` (with `<title-info>`, `<coverpage>`, inline `<emphasis>`/`<strong>`, and base64 `<binary>` images), `Book::export_txt_bytes`, and `Book::export_markdown_bytes` (with YAML frontmatter and GFM tables).
  - **Psion TCR (`!!8-Bit!!`) Input & Output**: `export_tcr_bytes` (256-entry dictionary compressor) and `parse_tcr` (with 64 MiB decompression budget guard).
  - **Office & RTF Output**: `Book::export_docx_bytes` (OOXML WordprocessingML with headings, styles, tables, and `<w:drawing>` inline images), `Book::export_odt_bytes` (ODF 1.2 with `Pictures/*` and `manifest.xml`), and `Book::export_rtf_bytes` (RTF 1.x with `\uN?` UTF-16 escapes, tables, and `\pngblip`/`\jpegblip` images).
  - **Legacy eBook Containers (Input & Output)**: **Palm Markup Language ZIP (`pmlz`)** (`export_pmlz_bytes`, `parse_pmlz_archive`) and **Rocket eBook (`rb`)** (`export_rb_bytes`, `parse_rb` with `NUVO` header, `info.info`, 4 KiB chunked zlib HTML, and embedded images).
  - **Kindle & PalmDB Codecs (`src/formats/kindle_and_palm.rs`)**: Pure-Rust **MOBI** (`export_mobi_bytes`) and **AZW3** (`export_azw3_bytes`) writers with PalmDOC LZ77 compression, EXTH metadata, and embedded image records; plus **PalmDB / PalmDOC / zTXT (`.pdb`)** Input & Output (`parse_pdb`, `export_pdb_bytes`).
  - **PDF, LaTeX & PowerPoint Codecs (`src/formats/pdf_tex_pptx.rs`)**: Zero-dependency pure-Rust **PDF 1.4** paginated writer (`export_pdf_bytes`), **LaTeX (`.tex`)** Input & Output (`parse_tex`, `export_tex_bytes`), and **PowerPoint OOXML (`.pptx`)** Input & Output (`parse_pptx`, `export_pptx_bytes`).
  - **Structured Markup Formats (Input & Output)**: **Typst (`.typ` / `.typst`)**, **AsciiDoc (`.adoc`)**, **Emacs Org-mode (`.org`)**, and **reStructuredText (`.rst`)** with UTF-8 char-boundary safety.
- **Unified Export API & Bindings (`src/book.rs`, `src/python.rs`, `src/main.rs`)**:
  - Added `Book::export_format_bytes(&self, format: &str)` and `Book::supported_output_formats()` for dynamic 21-format export.
  - Exposed `PyBook::export_format_bytes(format)` in PyO3 Python bindings.
  - Extended `ebook-rs convert <input> <output>` CLI to support all 21 output formats + RAG JSON.
- **Upgraded MCP Server (`src/mcp.rs`)**:
  - Expanded `convert_ebook` MCP tool to convert across all 21 supported output formats (plus OEB directories and RAG JSON) within the configured sandbox.
  - Added `export_ebook_text` MCP tool to return inline UTF-8 text/markup (`md`, `txt`, `html`, `fb2`, `typst`, `adoc`, `org`, `rst`) directly to LLMs with configurable `max_chars` capping.
  - Updated `ebook://info` resource with complete `supported_input_formats`, `supported_output_formats`, and engine capabilities.

## [0.18.7] - 2026-11-19

### Fixed

- **KFX Publisher `font-family` Assignment & Inheritance (`src/kfx/writer.rs`, `src/kfx/reader.rs`)**:
  - Parsed active `<link rel="stylesheet">` stylesheets (skipping `alternate stylesheet` and non-screen media), inline `<style>` blocks, recursive `@import` chains, and inline `style="..."` attributes for `font-family` and `font` shorthand declarations with CSS specificity, `!important`, combinators, and DOM inheritance.
  - Emitted KFX `$11` (`font_family`) in `$157` style entities across section page templates, storyline text blocks, table cells, and `$142` inline `style_events` (unified with bidi `$682`/`$674` styles), and round-tripped `font-family` in `KfxBook::parse` (#35).

## [0.18.6] - 2026-11-16

### Fixed

- **KFX Bidi & Direction Preservation (`src/kfx/writer.rs`, `src/kfx/reader.rs`)**:
  - Preserved document-level (`<html dir>`, `<body dir>`, and RTL spine fallback), block-level (`dir`), and inline (`<span dir>`, `<bdi>`, `<bdo>`) bidi direction via `$157` style properties (`$682` `direction` and `$674` `unicode-bidi`) and `$142` `style_events`, and restored `dir` attributes in `KfxBook` (#32).
- **KFX Embedded Publisher Fonts (`src/kfx/writer.rs`, `src/kfx/reader.rs`)**:
  - Serialized manifest font resources (`.otf`, `.ttf`, `.woff`, `.woff2`) into `$262` (`font`) and `$418` (`bcRawFont`) entities using parsed `@font-face` metadata (with filename fallback) and extracted embedded fonts in `KfxBook` (#33).
- **KFX Declared Cover & Non-Spine Images (`src/kfx/writer.rs`, `src/kfx/reader.rs`)**:
  - Collected declared cover images (`cover-image`, `<meta name="cover">`, `<guide>` cover) and non-spine manifest images into `$164`/`$417`, emitted `cover_image` in `$490` `kindle_title_metadata`, and restored cover metadata and manifest entries in `KfxBook::parse` (#34).

## [0.18.5] - 2026-11-15

### Fixed & Improved

- **Full-Fidelity KFX Export & Reader (`src/kfx/writer.rs`, `src/kfx/reader.rs`, `src/kfx/ion.rs`)**:
  - **Unique Deterministic Publication Identifiers**: Replaced hardcoded `ASIN`, `asset_id`, `book_id`, and `content_id` with deterministic SHA-1 publication digests derived from metadata and spine content, and extracted KFX identifiers in `KfxBook` (#24).
  - **Embedded Images**: Extracted `<img>` and SVG `<image>` assets (including `data:` URIs) into `$164` (`external_resource`) and `$417` (`bcRawMedia`) entities with parsed image dimensions (`$422`/`$423`) and `$271` storyline blocks (#25).
  - **Hierarchical Publication TOC**: Emitted `$389` (`book_navigation`) with annotated `$391` (`nav_container`) and recursive `$393` (`nav_unit`) entries resolved to target EIDs, and reconstructed hierarchical TOC in `KfxBook` (#26).
  - **Internal & External Hyperlinks**: Preserved `<a href="...">` links and anchor targets via `$266` (`anchor`) entities (`$186` external URIs and `$183` internal `(eid, offset)` positions) and `$142` (`style_events`) (#27).
  - **RTL Reading Progression**: Propagated `PageProgressionDirection::Rtl` to `$538` (`document_data`) field `$192` (`$375` `rtl` vs `$376` `ltr`) and restored `metadata.direction` on read (#28).
  - **Structured Tables**: Preserved `<table>`, `<tr>`, `<td>`, and `<th>` (including `colspan`/`rowspan` and inline cell links) as KFX `$278`/`$279`/`$269` table structures with exact PID mapping (#29).
  - **Content Chunking & Ion `0xD1` Support**: Chunked `$145` content fragments below the 8192-byte limit, fixed Ion 1.0 `0xD1` sorted-struct length decoding in `src/kfx/ion.rs`, and added recursive container block rendering in `src/kfx/reader.rs` for real-world KFX files.

## [0.18.4] - 2026-11-14

### Fixed & Improved

- **KFX Exporter Interoperability (`src/kfx/writer.rs`, `src/kfx/ion.rs`)**:
  - Updated `UniversalKfxExporter::export` to emit full Amazon Ion 1.0 `CONT` v2 KFX containers with `YJ_symbols` v10 local symbol tables, `format_capabilities` (`$593`), `container_info` (`$409`–`$595`), `kfxgen` SHA-1 payload trailer, and `ENTY` v1 framed entities (`$585` `content_features`, `$490` `book_metadata`, `$258` `metadata`, `$538` `document_data`, `$389` `book_navigation`, `$260` `section`, `$259` `storyline`, `$145` `content`, `$157` `style`, `$264` `section_position_id_map`, `$265` `position_id_map`, `$550` `location_map`, `$395` `resource_path`, and `$419` `container_entity_map`) so exported `.kfx` files decode cleanly in both `ebook-rs` and Calibre's `KFX Input` (#13).
  - Added `IonValue::Decimal` (`0x5`) support in `src/kfx/ion.rs` for KFX layout and style properties.
- **PDF Indirect `/Kids` Page-Tree Resolution (`src/pdf.rs`, `pyproject.toml`)**:
  - Added incremental page-tree `/Kids` dereferencing fallback (`inline_indirect_page_tree_kids`) when `/Pages` nodes reference an indirect `/Kids N G R` array object, resolving `PDF document contains 0 pages` on PDFs with indirect `/Kids` arrays (#18).
  - Synchronized `pyproject.toml` version (`0.18.4`) and enabled the `pdf` feature in `[tool.maturin]` (#19).

## [0.18.2] - 2026-11-14

### Fixed

- **EPUB 3 Export Conformance & URL Preservation (`src/validator.rs`, `src/book.rs`)**:
  - Emitted required `<meta property="dcterms:modified">` UTC timestamp in both `UniversalEpub3Exporter::export` and `Book::export_epub3_bytes` (#21).
  - Preserved `page-progression-direction="rtl"` on exported `<spine>` elements (#16).
  - Prevented root-level `nav.xhtml` inputs from colliding with generated `OEBPS/nav.xhtml` (#15).
  - Rewrote local `href`, `src`, `xlink:href`, and `poster` attributes in relocated `OEBPS/sec_*.xhtml` sections so relative stylesheet, script, and cross-section links resolve under `OEBPS/` (#14).
- **CLI Flag Validation (`src/main.rs`)**:
  - Added `--help`/`-h`/`help` and `--version`/`-V` handling, rejected unknown/extra flags in `convert`, and rejected unrecognized leading `-` flags instead of starting the reader server (#20).
- **KFX Ion Container & Metadata Parsing (`src/kfx/ion.rs`, `src/kfx/container.rs`, `src/kfx/reader.rs`)**:
  - Added clean-room Amazon Ion 1.0 binary codec and `CONT` v2 `container_info` / `ENTY` entity decoding so real KFX files extract title/author metadata (`$490`/`$258`) and story text (`$145`/`$259`) without leaking `YJ_symbols` symbol-table entries (#17).
- **Python Wheel PDF Support (`.github/workflows/pypi.yml`)**:
  - Enabled the `pdf` feature alongside `python` in the PyPI wheel build workflow (#19).

## [0.18.1] - 2026-11-13

### Fixed & Hardened

- **Lazy Hydration Budget Exhaustion (`src/book.rs`)**:
  - Added a bounded FIFO `hydrated_cache` on `Book` (`MAX_HYDRATED_CACHE_ENTRIES = 128`) so repeated lazy reads (`get_section`, `search`, `locations_from_sections`, `get_merged_stylesheet`) do not re-decompress the same ZIP entry and exhaust `EpubArchive::lazy_budget`.
- **ZIP Central Directory Bounds & Overflow Safety (`src/stream_zip.rs`)**:
  - Fixed `ZipHeaderReader::parse_central_directory` pre-allocation capacity to use `cd_size.min(eocd_idx) / 46` instead of the EOCD tail length, and switched offset advancement to `saturating_add` to prevent 32-bit/WASM integer overflow panics.
- **Archive Stream Safety & Double-Buffering (`src/archive.rs`, `src/book.rs`)**:
  - Added `EpubArchive::from_vec` to eliminate duplicate byte-buffer copies when opening archives, capped `from_reader` streams at 2 GiB, and replaced silent 64 MB truncation in eager ZIP extraction with an explicit `EbookError::InvalidFormat` error.
- **MCP Sandbox Symlink Resolution (`src/mcp.rs`)**:
  - Updated `resolve_sandboxed_path` to walk up to the nearest existing ancestor directory and canonicalize it before re-appending non-existent child segments, closing a symlink escape when writing to nested non-existent subdirectories.
- **Quadratic HTML Scanning Elimination (`src/section.rs`, `src/book.rs`)**:
  - Eliminated $O(N^2)$ `find_ignore_case` rescans in `extract_plain_text` inside `<style>`, `<script>`, and `<title>` blocks, and bounded `extract_first_img_src` attribute scanning to `find_tag_end`.

### Changed & Improved

- **Unified `EbookError` Return Types (`src/book.rs`, `src/section.rs`, `src/search.rs`, `src/stream_zip.rs`, `src/uniffi_api.rs`, `src/wasm.rs`)**:
  - Replaced ad-hoc `Result<_, String>` signatures across `Book`, `Section`, `SearchEngine`, and `ZipHeaderReader` with structured `Result<_, EbookError>`.
- **Book Encapsulation & FIFO Render Cache (`src/book.rs`, `src/layout.rs`)**:
  - Encapsulated `Book` internal fields as `pub(crate)` with safe mutator/accessor methods (`opf_mut`, `toc_mut`, `locations_mut`, `layout_mut`, `sections_vec_mut`, `lcp_license`, `lcp_passphrase`, `media_overlays`).
  - Added `asset_delivery` and `is_rtl` to `RenderCacheKey` and replaced `keys().min()` eviction with a true bounded FIFO `RenderCache`.
- **Deterministic RFC 9562 UUID v5 Export IDs (`src/book.rs`)**:
  - Replaced `DefaultHasher`-based `generate_rfc4122_uuid_v4` with deterministic `sha1_smol` UUID v5 generation over `(identifier, title, creators, section_count)`.
- **Zero-`Vec<char>` TTS Annotation (`src/section.rs`)**:
  - Rewrote `Section::to_tts_annotated_html` to iterate over UTF-8 byte indices directly without allocating `Vec<char>` or `Vec<Vec<char>>`.
- **Workspace Lints & Clippy Cleanup (`Cargo.toml`, `src/lib.rs`)**:
  - Added `[lints.rust]` (`unsafe_op_in_unsafe_fn`) and `[lints.clippy]` (`undocumented_unsafe_blocks`, `needless_pass_by_value`, `fallible_impl_from`) to `Cargo.toml`, removed crate-wide `collapsible_if`/`collapsible_match` suppressions from `src/lib.rs`, and resolved all clippy warnings.

## [0.18.0] - 2026-10-27

### Changed & Improved

- **Replaced `pdf_oxide` with `unpdf` for In-Memory PDF Parsing**:
  - Replaced `pdf_oxide` with `unpdf 0.51` (`fast-parse`, `refine` features) in `src/pdf.rs`.
  - **Zero Disk Spooling**: Replaced temporary file creation and `TempPdfGuard` / `TEMP_PDF_COUNTER` disk-spooling hacks with pure in-memory parsing directly from byte buffers via `unpdf::parse_bytes(bytes)`.
  - **Structured Markdown Page Rendering**: Extracted pages are rendered to clean, structured Markdown using `unpdf::render::to_markdown(&doc, &page_options)`.
  - **Metadata & Geometry Extraction**: Retains page dimensions (`page.width`, `page.height`) and extracts standard document metadata (`title`, `author`, `keywords`, `subject`).
  - **Massive Dependency Tree Reduction**: Pruned ~845 lines of heavy transitive dependencies from `Cargo.lock` (including `office_oxide`, `tiny-skia`, `ttf-parser`, `taffy`, and `image`).
  - **Unblocks Downstream Crates**: Resolves transitive dependency friction where `office_oxide 0.1.12+` broke `pdf_oxide 0.3.78` due to a newly required `defined_names` field in `DocumentIR`, removing the need for downstream consumers (like `eParna`) to pin `office_oxide = "=0.1.11"`.

### Fixed & Hardened

- **Dependency Security Audit**:
  - Removed obsolete advisory ignore `RUSTSEC-2026-0192` (`ttf-parser`) in `audit.toml`, as `ttf-parser` is no longer present in the crate's dependency tree.
- **Rustdoc Intra-Doc Links & HTML Tag Validation**:
  - Resolved broken intra-doc link to `crate::search::DEFAULT_MAX_RESULTS` in `src/book.rs`.
  - Escaped bracketed CFI identifiers in `src/cfi.rs` and selector syntax in `src/dom.rs`.
  - Wrapped SMIL elements (`<text>`, `<audio>`, `<par>`, `<seq>`) and `<script>` sanitization tags in code spans in `src/media_overlay.rs` and `src/section.rs`, eliminating all rustdoc compiler warnings.

## [0.17.3] - 2026-10-19

### Fixed & Hardened

- **Changelog accuracy**: the 0.17.2 entry previously omitted the six hard-blocker fixes and the clippy cleanup that shipped in that release. Those changes are now documented above (and below, carried into this patch). No code changes beyond documentation in this release.

## [0.17.2] - 2026-10-19

### Changed & Improved

- **MSRV Raised to Rust 1.88**:
  - `rust-version` in `Cargo.toml` bumped from `1.85` to `1.88` (README badge updated to match).
  - Unblocks dependency versions gated on the 1.88 toolchain.

- **`zip` Upgraded from `7.0` to `9.0`** (resolves to `9.0.5`):
  - Reverses the v0.16.5 downgrade, which existed only to keep the crate on a Rust 1.85-compatible release line.
  - Keeps the minimal `default-features = false, features = ["deflate-flate2"]` configuration, so no additional compression backends are pulled in.
  - Deduplicates the dependency tree: `pdf_oxide`/`office_oxide` already required `zip 9`, so the crate previously compiled two `zip` copies (7.x direct + 9.x transitive). A single `zip 9.0.5` now satisfies both.

### Fixed & Hardened

- **Fallible ZIP Entry Name Decoding (`src/archive.rs`, `src/docx.rs`, `src/odt.rs`)**:
  - `zip` 9 changed `ZipFile::name()` from returning `&str` to returning `Result<Cow<'_, str>, ZipError>`: it yields the raw bytes when they are valid UTF-8 and otherwise attempts a CP437 decode that can itself fail for bytes which are neither. `zip` 7 always produced a name, so callers relied on receiving a usable string.
  - Added `archive::zip_entry_name`, which falls back to a lossy decode of the raw bytes on the error path, preserving the previous guarantee that an archive entry can never be silently dropped because of its name. Used at the four entry-enumeration sites in `src/archive.rs` (lazy indexing and eager loading), `src/docx.rs` (`word/media/` extraction) and `src/odt.rs` (`Pictures/` extraction).

- **Test Fixtures Use `SimpleFileOptions` (`tests/test_blackbox_docx_and_rtf.rs`)**:
  - `zip::write::FileOptions` gained a second lifetime parameter in zip 9. The test fixtures now use the `SimpleFileOptions` alias (`FileOptions<'static, 'static, ()>`), matching `tests/test_blackbox_epub_parsing.rs` and `tests/test_blackbox_multi_format.rs`.

- **Six Hard-Blocker Fixes (audit-driven)**:
  - **SVG cover inlining (`src/section.rs`)**: resource processing now also rewrites `xlink:href`/`href` on SVG `<image>` elements (new `regex_find_svg_image_href` pass), so SVG-wrapped covers no longer reach the renderer as broken relative paths.
  - **CSS delivery mode (`src/layout.rs`, `src/section.rs`, `src/book.rs`)**: added `AssetDeliveryStrategy::InlinedStyle`, which delivers book CSS as a single merged `<style>` block instead of base64 `<link>` data URIs, and added `Book::get_merged_stylesheet()` returning the merged, processed stylesheet for renderers without data-URI support. `RenditionLayout::asset_delivery` is now actually consulted by `Book::get_section` (previously hardcoded to `InlinedBase64`).
  - **Selector engine / computed styles (`src/dom.rs`)**: added `EbookDomTree::query_selector_all` (tag, `#id`, `.class`, `[attr]`, `[attr=val]`, descendant/child combinators, comma grouping) and `EbookDomTree::style_of`, which resolves matching `<style>`-block rules by specificity with inline-style override.
  - **Title leak (`src/section.rs`)**: `<title>` is now stripped from `processed_html` and skipped in `extract_plain_text`, so `<title>Unknown</title>` no longer contaminates search/TTS/RAG text or char counts.
  - **LCP reachability (`src/book.rs`, `src/lcp.rs`)**: DRM detection no longer short-circuits unconditionally; added `from_bytes_with_title_and_passphrase` / `from_archive_with_passphrase` / `from_bytes_with_passphrase` so an LCP passphrase can be supplied and the license parsed/validated, with the passphrase and license stored on `Book` for per-resource decryption. Fixed `META-INF/license.lcpl` path (the bare `license.lcpl` check could never match).
  - **CFI offset preservation (`src/book.rs`, `src/cfi.rs`)**: added `Book::get_section_and_offset_by_cfi` and `Book::resolve_cfi`, exposing the in-section character offset and DOM target (`CfiDomTarget`) that `get_section_by_cfi` previously discarded.

- **Clippy `-D warnings` cleanup (Rust 1.99)**:
  - Pre-existing lints newly promoted by the 1.99 toolchain: `chunks_exact` → `as_chunks` (`src/archive.rs`, `src/fingerprint.rs`, `src/lcp.rs`, `src/lit.rs`), `% 2 != 0` → `is_multiple_of` (`src/lcp.rs`, `src/rtf.rs`), unused `mut` (`src/pdf.rs`).
  - New-code lints: `std::ptr::eq` for raw-pointer comparison and removal of a redundant closure (`src/dom.rs`).

## [0.17.1] - 2026-10-12

### Fixed

- **DOM Tag Attribute Parsing (`src/dom.rs`)**:
  - `parse_tag_parts` previously checked for `=` globally in the remaining attribute slice, which caused boolean attributes preceding valued attributes (e.g. `<input disabled class="foo">`) to merge the boolean attribute name with the subsequent attribute name (`"disabled class"` => `"foo"`).
  - Also fixed trailing boolean attributes being truncated after the first boolean tag; multiple boolean attributes (e.g. `<video controls autoplay loop>`) now parse properly.

- **URI Scheme Sanitization with Whitespace (`src/section.rs`)**:
  - Per the WHATWG URL Standard, browsers strip ASCII tabs, CRs, and newlines before resolving URL schemes. `scheme_prefix_bytes` stopped prematurely on encountering literal whitespace characters (`\t`, `\r`, `\n`) rather than consuming them through the terminating colon, causing obfuscated schemes such as `java\tscript:alert(1)` to retain script tails. Literals `\t`, `\r`, and `\n` in the scheme prefix are now properly consumed through the colon.

- **HTTP Server Resource Streaming & Search Hydration (`src/server.rs`)**:
  - **Percent-Decoding for Resources**: Archive paths queried via `/resource/` or `/api/resource/` were passed percent-encoded (`%20`), failing lookups for filenames with spaces or encoded characters. Paths are now percent-decoded prior to archive retrieval.
  - **HTTP 206 Partial Content**: Added support for standard HTTP `Range` requests (`bytes=start-end`) on resource endpoints, enabling media streaming with `206 Partial Content`, `Content-Range`, and `Accept-Ranges: bytes` headers.
  - **Full-Text Search on Lazy Books**: `/api/book/search` called `SearchEngine::search_limited` directly on `book.sections`, which holds unhydrated section skeletons with empty plain text when books are lazy-loaded. It now calls `book.search_limited`, ensuring sections are hydrated during search.

- **Lazy Asset Preservation in Universal EPUB 3 Exporter (`src/validator.rs`)**:
  - `UniversalEpub3Exporter::export` iterated directly over `book.archive.files()`, omitting all images, stylesheets, and fonts in books loaded via lazy mode. All archive files are now hydrated via `hydrate_into`, preserving all assets in exported EPUB 3 packages.
  - Escaped asset `href` manifest attributes using `xml_escape` to prevent XML injection or malformed OPF attributes.

- **MCP Section Content Hydration (`src/mcp.rs`)**:
  - `read_section` accessed `book.sections[target_index]` directly, returning empty content for lazy-loaded books. It now calls `book.get_section(target_index)`, properly hydrating section HTML and text.

- **RAG Chunker Quality & Deduplication (`src/rag.rs`)**:
  - Corrected heading extraction logic which previously categorized `<hr>` as a heading due to matching tag lengths starting with `'h'`.
  - Container elements (`div`, `section`, `blockquote`) that enclose child block elements are no longer emitted as redundant aggregate paragraphs alongside their individual children, eliminating duplicate paragraphs in RAG chunks.

- **HTML Minifier Tag Boundary Check (`src/optimizer.rs`)**:
  - `minify_html` used prefix checks such as `rest.starts_with("<pre")`, which inadvertently matched tags like `<prefix>`, `<preview>`, `<prefer>`, and `<codegen>`, permanently disabling minification for the remainder of the document. Added boundary checks requiring whitespace, `>`, or `/`.

- **UTF-8 Char Boundary Safety in Search Snippets (`src/search.rs`)**:
  - `extract_zero_alloc_snippet` now snaps slicing offsets to valid UTF-8 character boundaries in multi-byte strings, preventing panics when slicing non-ASCII text.

- **Footnote Target Tag Nesting Depth (`src/footnote.rs`)**:
  - `extract_footnote_target` tracked the first closing tag instead of accounting for tag nesting depth, truncating footnotes that contained nested elements of the same tag type (e.g. inner `<div>`s). It now maintains element depth to accurately extract complete footnote contents.

## [0.17.0] - 2026-10-11

### Fixed

- **Sanitizer Bypasses Closed (`src/section.rs`)**:
  - **Event Handler After a Closing Quote**: An attribute name beginning with `on` was only stripped when preceded by whitespace, `<` or `/`. The HTML5 tokenizer re-consumes the character after a quoted attribute value in the "before attribute name" state, so `<img src="x"onerror="alert(1)">` created a *separate* `onerror` attribute that survived verbatim. The closing quote is now treated as an attribute-name boundary.
  - **`javascript&colon;` URI Smuggling**: `decode_html_entities_for_uri` handled `&Tab;`/`&NewLine;` but not `&colon;`, which HTML5 decodes inside attribute values, making `javascript&colon;alert(1)` a live URI. Added the reference, and derived the neutralization offset from the decoded scheme rather than a literal-colon search — `javascript&colon;` contains no `:` at all, so the fallback left `lon;alert(1)` behind.
  - **`<meta http-equiv=refresh>` Scope**: The guard inspected only the first 60 bytes of the tag. It now scans the whole tag via `find_tag_end`, so a `<meta>` padded past 60 bytes with benign attributes cannot hide a refresh at its end.

- **Plain Text Entity Decoding (`src/section.rs`, `src/dom.rs`)**:
  Added `decode_html_entities`, the inverse of `xml_escape`, and applied it to `extract_plain_text`. FB2/PDF/ODT/DOCX/RTF/CBZ build their section HTML by escaping text nodes, so `plain_text` — and therefore search, TTS and word counts — read `&apos;Curiouser and curiouser!&apos;` verbatim. Decoding is a single left-to-right pass (`&amp;amp;` → `&amp;`, not `&`), tolerates numeric references, and leaves malformed, unknown and out-of-range references untouched.

- **XML Nesting-Depth Guard Bypass (`src/dom.rs`)**: The name-start test in `xml_nesting_depth` was ASCII-only, but XML 1.0 `NameStartChar` includes non-ASCII letters and every non-ASCII UTF-8 lead byte is `>= 0x80`. An element named `<日本語>` was therefore skipped as "not a tag" instead of counted, so a document nested thousands of levels deep measured as depth 1 and was handed to `roxmltree` unchanged — a one-character bypass of the stack-overflow guard.

- **Optimizer Asset Deduplication (`src/optimizer.rs`)**: `deduplicate_assets` remapped references by substituting *bare filenames*, which is only correct when two identical files share a directory. Different directories produced references to files that do not exist, and identical basenames made the substitution a no-op while the file was still deleted. Rewriting now uses full paths, is confined to attribute values (prose mentioning a filename is never touched), and also remaps CSS `url(...)` references.

- **Reader Selection Bridge Disabled (`src/web_ui.rs`)**: The `postMessage` origin guard compared `e.origin` against the reader's real origin, but the book frame is served with `sandbox="allow-scripts"`, so a `srcdoc` frame has an **opaque origin** and posts with `e.origin === "null"`. Every legitimate message was rejected, killing text selection, the selection toolbar, `addHighlight()` and every DOM-selection-driven bookmark. Window identity (`e.source`) is the authoritative check.
  `switchTab` also used the non-standard global `window.event`, which throws `ReferenceError` in Firefox and Safari and left the sidebar panels unusable.

- **RTF Destination Leakage (`src/rtf.rs`)**: The `{` arm unconditionally cleared `is_destination` / `dest_name`, so a group nested inside a destination stopped being treated as one and its text was routed into the book body. Real RTFs leaked font- and style-table names (`Times New Roman;…heading 1;…`) into every section. Nested groups now inherit the parent's destination, and the destination text buffer is snapshotted per frame so a nested group flushes only its own content.

- **Search Performance & Result Capping (`src/search.rs`)**:
  - `extract_zero_alloc_snippet` called `text.is_ascii()` once per match, which is itself an O(n) scan of the whole section. With 400 KB of text and 200,000 matches that alone cost ~2 s; snippet extraction was `matches × section_length`. The flag is now computed once per section.
  - The documented result cap was applied *between* sections, so a single large section materialized every match before truncating. The remaining budget is now threaded into the section scan.

- **RAG Chunking & BM25 (`src/rag.rs`)**:
  - `extract_elements` collected paragraph text with `descendants().filter_map(|n| n.text())`. `descendants()` includes the element itself and `Node::text()` on an element returns its first text child, so **every paragraph was emitted twice** — doubling chunk text, `token_count_estimate`, BM25 `tf`, and pushing `current_char_offset` (the chunk's CFI anchor) out by roughly 2×. Only descendant *text* nodes are now used.
  - `doc_freq` counted chunks via `to_lowercase().contains(term)` while `tf` counted whole tokens. Substring collisions (`cat` inside `catalog`) inflated `df` by ~55×, driving the IDF toward zero. Both now use the same tokenization.

- **Lazy-Mode Cache Export (`src/book.rs`)**: `export_zstd_cache` serialized `archive.files()` and `sections` without hydrating. In lazy mode `files` holds only eagerly-loaded XML and sections are never hydrated, so the restored book had `raw == ""` / `processed == ""` for every section, zero search hits, zero locations, and every non-XML asset missing. Export now hydrates via the new `EpubArchive::hydrate_into`, and `from_zstd_cache` no longer writes an empty section body over live data.

- **EPUB 3 Export Missing Assets (`src/book.rs`)**: `export_epub3_bytes` wrote `section.raw_html` verbatim but never copied the source archive's assets, so the exported manifest referenced files absent from the produced ZIP. Sections are now resource-inlined, and `export_optimized_epub3_bytes` inherits the fix.

- **Archive Path Fragment Stripping (`src/archive.rs`)**: `read_bytes` / `read_bytes_ref` / `contains` stripped a `#fragment` a second time *after* `normalize_path`, while `resolve_relative_path` deliberately percent-decodes `%23` into a real `#`. A legitimate path such as `OEBPS/cov#1.png` was listed by `list_files()` but reported missing, silently dropping images and covers. The full normalized key is now tried before the fragment-stripped fallback.

- **HTTP Range Header Parsing (`src/archive.rs`)**: `parse_range_header` split on `-` and took at most two parts, so `bytes=0-100,200-300` became `Some((0, None))` (a multi-range request turns into "serve the whole object"), `bytes=1-2-3` was silently accepted, and an unparseable `end` degraded to "rest of file".

- **Render Cache Keying (`src/book.rs`)**: `render_cache` was keyed only on the section index, and `layout`, `before_display_hooks` and `render_cache` are public fields. Mutating `book.layout.allow_scripted_content = false` directly still returned a cached rendering containing `<script>`. The cache is now keyed by the new public `RenderCacheKey` (index, `allow_scripted_content`, hook count, source length).

- **Wrong Section Returned (`src/book.rs`)**: After the `find(|s| s.index == index)` lookup failed, `get_section` fell back to a positional `sections.get(index)` and returned a section whose `index` field differed, caching its rendering under the requested index. The section's own index is now used for the cache key and CFI.

- **Fail-Open LCP Gate (`src/book.rs`)**: `from_zstd_cache` only rejected an LCP-protected book when `license.lcpl` was readable *and* parsed with an `<encryption>` block, unlike `from_archive_internal` which rejects on mere presence. A cache blob carrying a malformed license restored with no passphrase validation. The gate now rejects on presence of `license.lcpl` / `rights.xml`.

- **Unchecked `u32` Overflow on 32-Bit Targets (`src/mobi.rs`, `src/kfx/container.rs`)**: `16 + header_len + 12`, `curr + len` (EXTH record length), `fn_offset + fn_len`, and `curr_offset + 24` all widen attacker-controlled `u32` header fields into `usize`. With `overflow-checks = true` in the release profile these are hard panics on wasm32 and i686 — both explicitly supported. All use checked arithmetic now.

- **OPDS Wrong Media Type (`src/opds.rs`)**: `download_link` matched `link.media_type == mime || link.rel.contains("acquisition")`, so the disjunct short-circuited on *any* acquisition link. An entry listing both a PDF and an EPUB returned whichever came first; the caller asked for an EPUB and was handed a PDF. The exact MIME match now wins.

- **SMIL Timecount Units (`src/media_overlay.rs`)**: `is_mins`/`is_hours` were derived from the raw suffix while the value was stripped with single-character `trim_end_matches`, so `min` and `ms` were never removed: `90min` parsed as `0.0` and `250ms` as `250.0` — turning a quarter-second clip into four minutes. Units are now matched by suffix. (`tests/test_blackbox_epub3_advanced.rs` had asserted the wrong `100ms == 100.0` value and has been corrected.)

- **HTML Entity Double-Encoding (`src/fb2.rs`, `src/pdf.rs`)**: `plain_text` was derived from XML-escaped HTML that `extract_plain_text` never decoded, so 5,746 `&apos;` and 226 `&quot;` occurrences appeared in the plain text of the repository's own test samples. Fixed by the new `decode_html_entities` above.

- **RTF Non-Contiguous Section Indices (`src/rtf.rs`)**: `flush_section` silently returns for a blank buffer, but the `"page"` arm incremented `section_index` unconditionally. `{\rtf1\ansi First\page \page Second}` yielded indices 0 and 2 with no `section_1.html`, so `sections[i].index != i` for everything after the skip. `flush_section` now reports whether it emitted.

- **Fingerprint False Duplicates (`src/fingerprint.rs`)**: In the "content hashes differ" branch the score was `0.6 + 0.4 * len_similarity`, which reaches exactly `1.0` whenever the two total character counts match — a coincidence unrelated to the text being equal. Two books with the same title, author, chapter count and length but *different* content now correctly score below the duplicate threshold.

- **CFI Package-Document Steps (`src/cfi.rs`)**: `resolve_dom_path` translated *every* non-indirection step into a `*:nth-child()` selector, including the steps that describe the OPF package document (`/6`). `epubcfi(/6/2!/4/2/1:42)` produced `*:nth-child(3) > *:nth-child(2) > *:nth-child(1)`, anchored in the wrong document, so no ID-less CFI the crate itself emits ever resolved. Selectors are now collected only after the indirection step, and an asserted `[id]` that is absent from the target HTML is no longer reported as the target.

- **Custom Font CSS Dropped (`src/layout.rs`)**: `sanitize_css_url` rejected any URL containing `;` or `,` and anything over 4096 bytes. Every `data:font/woff2;base64,…` URI contains both and exceeds the cap, so the entire `@font-face` rule silently disappeared instead of being emitted. Only true break-out characters and a 1 MB cap remain. `active_font` also hardcoded `"sans-serif"` when the custom family sanitized away, discarding the configured `font_family`.

- **MCP Prompt Injection (`src/mcp.rs`)**: `summarize_book` and `extract_entities` pass metadata through `sanitize_for_prompt`, but `generate_study_guide` interpolated `meta.title` and `meta.creators` raw, giving a book author control over the MCP client's prompts. All three now sanitize.

- **MCP Wrong Chapter (`src/mcp.rs`)**: `read_section` used `matched_idx.unwrap_or(0)` when a `chapter_title` did not match, silently returning the first section under a confident "Section 0" heading. It now returns an error, and href matching compares the fragment-stripped file name instead of using `contains` (which let `chapter-1.xhtml` and `chapter-10.xhtml` cross-match).

- **JSON-RPC Transport Error Codes (`src/server.rs`)**: `jsonrpc_error` computed `status as i64 - 32000`, yielding `-31601` for 401 and similar — all outside the JSON-RPC 2.0 reserved range (`-32700…-32000`). Transport rejections now use `-32600` with the HTTP status carried in the message.

- **IPv6 Host Header Rejected (`src/server.rs`)**: The DNS-rebinding check used `host.split(':').next()`, which turns `Host: [::1]:8080` into `"["` — not in the allowlist — so every IPv6-literal request got a 403 and the `[::1]` / `::1` entries were unreachable. Bracketed IPv6 hosts are now parsed separately.

- **Optimizer Data Loss (`src/optimizer.rs`)**: `minify_html` executed `break` on an unterminated `<!--`, discarding the entire remainder of the document. The tail is now emitted verbatim.
  `OptimizationReport`'s `original_size_bytes` / `optimized_size_bytes` / `saved_bytes` were never written by anything in the crate, so every caller read "0 bytes → 0 bytes, saved 0". They are now populated from archive + section sizes before and after optimization.

- **XHTML DOCTYPE & Escaping (`src/validator.rs`)**: The exporter prepended `<?xml …?>\n<!DOCTYPE html>` even when the section already began with `<!DOCTYPE html>`, producing **two** DOCTYPE declarations (not well-formed XML). `dc:identifier` and `dc:language` were also interpolated raw into the generated `content.opf`, so a source `&` produced an unescaped one that is a fatal XML error. Both are now `xml_escape`d and the DOCTYPE is only emitted when absent.

- **PDF Temp-File Leak (`src/pdf.rs`)**: `TempPdfGuard` was installed after `write_all`/`flush`, so a failed write on a full or quota-exhausted temp volume leaked one zero-byte file per call. The guard is now installed as soon as the file exists.

- **LCP Silent Key Fallback (`src/lcp.rs`)**: A `content_key` block that was present but unreadable or bad-width was silently ignored, falling back to the user key and returning garbage post-processing bytes as if they had been decrypted successfully. Failures are now returned as errors.

- **Tree-sitter Offset Drift (`src/treesitter.rs`)**: `byte_offset += line_len + 1` assumed a one-byte terminator, but `str::lines()` also strips the `\r` of a `\r\n` pair, so every CRLF line shifted all later byte offsets one byte left. Only the literal `"<pre>"` was matched, skipping `<pre class="…">` blocks entirely, and the fallback `source_file` node reported a row one past the last line.

- **Footnotes With Single-Quoted Attributes (`src/footnote.rs`)**: `extract_attr` only built the `attr="…"` form, so HTML5-valid single-quoted `href` / `id` attributes yielded zero footnotes. Both quoting forms are now tried.

- **Citation Year Fabrication (`src/citation.rs`)**: The fallback concatenated *every* digit in the date and took the first four, so `"15/03/99"` produced the year **1503**, which was then printed by every citation style and baked into the BibTeX key. Only an unambiguous 8-digit packed form (`YYYYMMDD`) is accepted now.

- **Duplicate CSS Class Attribute (`src/media_overlay.rs`)**: The annotation injected `class="media-overlay-active-target"` directly after the existing `id="…"`, so any element that already carried a `class` ended up with two; HTML5 keeps only the first, silently discarding the author's class. The new class is now merged into the existing attribute.

- **Markdown Hashtag Headings (`src/txt.rs`)**: The heading branch tested only `trimmed.starts_with('#')`, so `#hashtag about cats` and `####Chapter` parsed as ATX headings — creating spurious chapter splits, bogus TOC entries, and (with a generic fallback title) replacing the book title with the hashtag. A `#` must now be followed by whitespace or end-of-line.

### Added

- **`decode_html_entities`** (`src/dom.rs`, re-exported at the crate root) — single-pass HTML character-reference decoding for text nodes.
- **`RenderCacheKey`** (`src/book.rs`, re-exported at the crate root) — render-cache key that captures every input affecting a section's rendering.
- **`EpubArchive::hydrate_into`** — materializes a lazy archive (eager files plus decompressed lazy entries) into a caller-supplied map.
- **`tests/test_regression_fixes.rs`** — 15 integration tests, one per fixed defect, with inline test modules added to `dom`, `section`, `search`, `optimizer` and `media_overlay`.

### Internal

- Applied `cargo fmt` to all modified files; `cargo clippy --all-targets --all-features` is warning-free.
- `tests/test_blackbox_epub3_advanced.rs` corrected from asserting the buggy `100ms == 100.0` SMIL conversion.

## [0.16.6] - 2026-09-12

### Changed & Improved

- **Rust Best Practices & Memory Optimization**:
  - **Zero-Allocation MIME Lookup**: Rewrote `EpubArchive::get_mime_type` to perform zero-allocation case-insensitive extension matching using `Path::extension()` and `eq_ignore_ascii_case`, eliminating heap allocations on every archive file lookup.
  - **In-Place Buffer Formatting**: Replaced loop-allocated `push_str(&format!(...))` patterns across OPF, TOC, CFI, and section generation with direct `write!` and `writeln!`, eliminating thousands of temporary string allocations during parsing and export.
  - **Optimized TTS Tokenization**: Refactored `Section::tokenize_tts_words` to stream from `plain_text.chars()` directly without allocating intermediate `Vec<char>` buffers.
  - **Eliminated Production Unsoundness**: Replaced fallible `.unwrap()` calls in XML entity decoding (`src/dom.rs`), Markdown callout parsing (`src/txt.rs`), and author citation formatting (`src/citation.rs`) with safe pattern matching, `strip_prefix`, and `split_last`.
  - **API Forward Compatibility**: Marked `EbookError` as `#[non_exhaustive]` and aligned error `Display` formatting to idiomatic lowercase messages.
  - **Unsafe Code Documentation**: Added explicit `// SAFETY:` rationale blocks to `from_mmap` and FFI deallocators (`ebook_rs_book_free`, `ebook_rs_string_free`).
  - **CLI Cleanups**: Applied automated and pedantic clippy cleanups to CLI argument handling and formatting.

## [0.16.5] - 2026-09-02

### Changed & Improved

- **Rust 1.85+ Compatibility**:
  - Restored crate Minimum Supported Rust Version (MSRV) to `1.85` in `Cargo.toml`.
  - Replaced unstable `.as_chunks::<N>()` with standard stable `.chunks_exact(N)` in `src/archive.rs`, `src/fingerprint.rs`, `src/lcp.rs`, and `src/lit.rs`.
  - Replaced unstable `.is_multiple_of(2)` with standard `% 2 != 0` modulo checks in `src/lcp.rs` and `src/rtf.rs`.
  - Downgraded `zip` dependency to `7.0` (which supports Rust 1.83+) with full feature and API parity for archive extraction and EPUB3 generation.
  - Aligned lockfile dependency tree to support Rust 1.85+ toolchains cleanly across all targets.

## [0.16.4] - 2026-08-22

### Fixed & Hardened

- **Security & Sandbox Hardening**:
  - **Isolated Reader Iframe**: Dropped `allow-same-origin` sandbox flag on reader iframe (`sandbox="allow-scripts"`), preventing framed scripts from accessing parent origin/DOM, and implemented a secure bidirectional `window.postMessage` bridge for CFI/selection events.
  - **Strict CSP & Security Headers**: Injected strict `Content-Security-Policy: default-src 'self' data: blob:; script-src 'self' 'unsafe-inline'; style-src 'self' 'unsafe-inline'; frame-src 'self' blob: data:; object-src 'none'; base-uri 'self';` across all HTTP endpoints.
  - **MCP Bearer Authentication**: Added optional bearer token support (`with_auth_token`) for `/api/mcp` and API endpoints, verifying `Authorization: Bearer <token>` or `?token=<token>`.
  - **Streaming Memory-Bounded MCP Reader**: Replaced `read_line` with chunked 16MB budget loop (`src/mcp.rs`) to reject oversized lines without buffering hundreds of megabytes in memory.
  - **Annotation Store Capacity Cap**: Enforced a hard limit of 5,000 annotations per book to guard against unbounded memory growth DoS.
  - **Sanitizer Gaps Neutralized**: Extended `sanitize_html_scripts` in `src/section.rs` to strip `<base>`, `<meta http-equiv="refresh">`, `<form>`, `<object>`, `<embed>`, and `<applet>` tags.
  - **LCP Timezone-Aware Timestamp Comparisons**: Implemented ISO-8601/RFC-3339 timezone-aware epoch timestamp calculation (`src/lcp.rs`), accurately comparing dates across `+HH:MM`, `-HH:MM`, and `Z` offsets.

- **Correctness & Format Decoding**:
  - **UTF-16 EPUB & Manifest Decoding**: Supported UTF-16 BE / LE with and without BOM in `src/archive.rs::read_string`, eliminating mojibake on UTF-16 OPF manifests.
  - **EPUB3 Validator Metadata XML Escaping**: Replaced raw string formatting with `crate::dom::xml_escape` in `src/validator.rs` for `<dc:title>` and `<dc:creator>`.
  - **Code Block Resource Preservation**: Prevented `src="..."` / `href="..."` asset inlining in `src/section.rs` from altering HTML inside `<pre>`, `<code>`, `<script>`, and `<style>` blocks.
  - **DOM AST Parser Void Tag & Comment Formatting**: Ensured standard HTML5 void tags (`<img>`, `<br>`, `<hr>`, `<meta>`, `<link>`) self-close while non-void elements (`<div>`, `<span>`, `<p>`) always render explicit closing tags. Properly wrapped comments with `<!--` ... `-->`.
  - **CFI ID Escaping**: Escaped special characters (`^`, `[`, `]`, `(`, `)`, `,`, `;`) in `src/cfi.rs` format_path per the EPUB CFI 1.1 specification.
  - **MOBI Duplicate Asset Ingestion**: Deduplicated image storage paths in `src/mobi.rs`.
  - **RAG Chunker Char-Offset Alignment**: Unified character count calculations and overlap CFI offsets in `src/rag.rs` and respected `include_cfi` configuration.
  - **Citation Year Extraction**: Added word-bounded 4-digit year regex parsing and fixed trailing comma truncation in `src/citation.rs`.

- **Performance & KFX Engine**:
  - **SIMD KFX Container Parsing**: Optimized image carving with `memchr::memmem::find` and decoded lossless UTF-8 character streams in `carve_kfx_text_fragments`, cleanly parsing German/CJK/typographical symbols.
  - **Search Regex Precompilation**: Hoisted non-ASCII `Regex` compilation outside of per-section loops in `src/search.rs`.
  - **Golden Test Suite**: Added `tests/test_real_samples_golden.rs` testing 14 genuine multi-megabyte sample formats (EPUB2, EPUB3, KEPUB, AZW3, MOBI, KFX, FB2, LIT, CBZ, CBR, PDF, TXT, DOCX, RTF).

## [0.16.2] - 2026-08-20

### Fixed & Security

- **Release Profile & Panic Safety (`Cargo.toml`)**:
  - Removed `panic = "abort"` from release profile so stack unwinding operates correctly across C FFI boundaries (`catch_unwind`) and PyO3 Python exceptions without aborting host processes.
  - Enabled release `overflow-checks = true` to guard against integer wrapping on untrusted inputs.
  - Added `rust-version = "1.85"` MSRV declaration.
- **PyO3 0.29 Upgrade (`Cargo.toml`, `src/python.rs`)**:
  - Upgraded PyO3 dependency to `0.29.2`, modernizing thread detachment with `py.detach(|| ...)` and adding `#[pyclass(name = "Section", skip_from_py_object)]`.
- **Search Unicode Offset Panic Safety (`src/search.rs`)**:
  - Fixed Unicode case-insensitive search to prevent panics when characters change byte length under case mapping (such as `ß`/`ẞ`, `İ`, `Ω`). Byte offsets and char boundaries now directly index the original text without cross-string indexing.
  - Added regression test `test_search_unicode_boundary_safety`.
- **Footnote Cross-String Offset Slicing (`src/footnote.rs`)**:
  - Replaced lowercased HTML searching with `find_ignore_case` operating directly over original HTML byte slices, preventing panic on non-ASCII text before footnote anchors.
- **Zip-Bomb & Memory Exhaustion Hardening (`src/archive.rs`, `src/kfx/container.rs`, `src/docx.rs`, `src/odt.rs`)**:
  - Enforced `MAX_LAZY_METADATA_BUDGET = 64MB` cumulative cap across all metadata entries in lazy archive mode.
  - Capped maximum ZIP entry count (`50,000` max) and enforced 100:1 maximum decompression-ratio safety limit against zip-bombs.
  - Extracted `Pictures/*` image entries in ODT archives and removed the 1,000-entry cap in DOCX archive media scanning.
- **C FFI Thread-Safety & TOCTOU-Free Handle Registry (`src/ffi.rs`)**:
  - Replaced raw box pointers with `Arc<Book>` in a thread-safe registry (`LIVE_BOOKS: Mutex<AHashMap<usize, Arc<Book>>>`), eliminating TOCTOU race conditions and dangling pointer undefined behavior when handles are accessed concurrently during freeing.
  - Added double-free guards for both book handles and allocated C strings (`LIVE_STRINGS`).
- **CSRF & Origin Protection on MCP Endpoint (`src/server.rs`, `src/mcp.rs`)**:
  - Enforced `Content-Type: application/json` on `/api/mcp` (returning `415 Unsupported Media Type` otherwise).
  - Added strict anti-CSRF Origin and Referer validation (`is_valid_origin`) enforcing exact host/port boundaries for `localhost`, `127.0.0.1`, and `[::1]`, rejecting spoofed subdomain requests (`403 Forbidden`).
  - Added origin validation to `/api/annotations` and returned HTTP 404 for invalid section indices.
  - Wired in-memory book caching (`MCP_BOOK_CACHE`) across MCP tool queries, standard protocol negotiation, and genuine spine CFIs.
- **Markdown Frontmatter Delimiter Parsing (`src/txt.rs`)**:
  - Required frontmatter opening and closing delimiters (`---` / `+++`) to be at standalone line boundaries, preventing horizontal rules in markdown bodies from stripping text content.
- **Universal EPUB3 Exporter XHTML Double-Wrapping (`src/validator.rs`)**:
  - Added full-document detection (`<html` or `<body`) before wrapping sections in XHTML envelopes, eliminating double `<html>` document nesting.
- **Lazy Section Hydration & Cache Invalidation (`src/book.rs`)**:
  - Hydrated sections on-demand before checking render caches, ensuring `plain_text`, `char_count`, and viewport dimensions are correctly populated.
  - Added cache invalidation on `archive_mut()`.
- **Optimizer Nested At-Rules & Whitespace (`src/optimizer.rs`)**:
  - Implemented brace-depth CSS nesting parser in `purge_css` so `@media` and `@supports` blocks are preserved intact.
  - Preserved whitespace in `<script>`, `<style>`, `<textarea>`, `<pre>`, and `<code>` blocks during HTML minification.
- **Font Deobfuscation Wire-Up (`src/section.rs`)**:
  - Wired `FontDeobfuscator::deobfuscate` when inlining encrypted/obfuscated font resources from `META-INF/encryption.xml`.
- **FB2 Structural Tag Support (`src/fb2.rs`)**:
  - Added recursive element handling for `<section>`, `<subtitle>`, `<v>`, `<empty-line>`, `<poem>`, `<stanza>`, `<epigraph>`, and `<cite>`.
- **PDF Stored XSS Prevention (`src/pdf.rs`)**:
  - Escaped all lines in `markdown_to_html` to prevent raw `<...>` tags from passing unescaped into rendered book HTML.
- **RTF Unicode Fallback & PalmDOC Literal Preservation (`src/rtf.rs`, `src/mobi.rs`)**:
  - Consumed `\'hh` hex escapes in RTF unicode fallback loops and pushed literal bytes for PalmDOC lone trailing bytes.
  - Removed fabricated author fallbacks in KFX parser.
- **Web UI & Annotation Hardening (`src/web_ui.rs`, `src/server.rs`, `src/layout.rs`)**:
  - Implemented LRU-bounded `sectionCache` (max 24 sections) in `web_ui.rs` to prevent memory leaks during long reading sessions.
  - Replaced hardcoded CFI templates with genuine DOM hierarchy traversal for accurate EPUB CFI generation.
  - Assigned server-managed unique annotation IDs on `POST /api/annotations` to prevent client collisions.
  - Added CSS font injection sanitization in `layout.rs` (`set_custom_font`).
- **Lazy-Mode Bulk APIs Hydration (`src/book.rs`, `src/validator.rs`, `src/fingerprint.rs`)**:
  - Added `hydrate_all_sections()` and `get_all_sections_hydrated()` ensuring `search()`, `search_regex()`, `generate_locations()`, `detect_language()`, `fingerprint()`, `validate()`, and `export_epub3_bytes()` transparently hydrate placeholder sections on demand instead of silently producing empty results in lazy streaming mode.
- **ODT Embedded Image Extraction & Rendering (`src/odt.rs`)**:
  - Parsed `<draw:image xlink:href="...">` and `<draw:frame>` nodes in document content, emitting genuine `<img>` elements and populating the underlying archive with extracted picture assets.
- **URI Neutralization Precision (`src/section.rs`)**:
  - Fixed scheme-length advancement in HTML sanitizer so `vbscript:` (9 chars) and `data:text/html` (14 chars) advance by their exact matched scheme lengths.
- **Syntax Highlighting Stack Delimiter Validation (`src/treesitter.rs`)**:
  - Replaced scalar character counting with stack-based delimiter validation (`(`, `[`, `{`), correctly identifying net-balanced delimiter mismatches (such as `( { ) }`).
- **CFI Range Parsing with IDs Containing Commas (`src/cfi.rs`)**:
  - Implemented bracket-aware and escape-aware range splitting (`split_cfi_range`), ensuring element assertions containing commas (e.g. `[chap01,heading]`) parse accurately.
- **ZIP64 Extended Information Extra Field Support (`src/stream_zip.rs`)**:
  - Parsed ZIP64 header ID `0x0001` in Central Directory entries when `uncompressed_size`, `compressed_size`, or `local_header_offset` exceed 32-bit limits (`0xFFFFFFFF`).
- **WASM CI Integration (`.github/workflows/ci.yml`)**:
  - Added `wasm-pack test --node` and wasm32 compilation verification steps to GitHub Actions CI workflow.
- **Documentation & Transports (`docs/MCP_SERVER.md`, `README.md`, `docs/API.md`, `API.md`)**:
  - Synchronized and sequentially numbered all 36 sections and TOC in `API.md` and `docs/API.md`.
  - Harmonized benchmark conversion tables with realistic sample corpora.

---

## [0.16.1] - 2026-08-17

### Added & Improved

- **Unified Metadata & Documentation Alignment**:
  - Aligned package descriptions and feature matrices across `Cargo.toml`, `pyproject.toml`, `README.md`, and `API.md` with complete format and capability enumeration (EPUB 2/3, MOBI, AZW3, KFX, FB2, LIT, CBZ, PDF, ODT, DOCX, RTF, TXT, MD, Mozilla UniFFI, Readium CFI/LCP, TTS sync, CJK vertical/RTL, EPUB3 optimizer, AI RAG BM25 chunking).
- **Clippy & Linter Perfection**:
  - Full codebase validation with `cargo clippy --all-targets --all-features -- -D warnings` (0 errors, 0 warnings).

---

## [0.16.0] - 2026-08-17

### Added

- **Mozilla UniFFI Mobile & Native Bindings (`src/uniffi_api.rs`)**:
  - Implemented thread-safe `UniBook` interface for direct Swift (iOS/macOS) and Kotlin (Android) native integration with zero C FFI boilerplate.
  - Added native export records `UniSearchResult` and `UniSectionSummary` supporting searching, TOC retrieval, metadata serialization, and section pagination.
- **Vertical Writing (CJK) & RTL Pagination (`src/paginator.rs`)**:
  - Added first-class support for Japanese/Chinese vertical text (`WritingMode::VerticalRl`, `WritingMode::VerticalLr`) with top-to-bottom column progression and CSS property generation (`writing-mode: vertical-rl; text-orientation: upright;`).
  - Added Arabic and Hebrew right-to-left pagination support (`WritingMode::HorizontalRtl`, `TextDirection::Rtl`).
  - Added CJK Unicode block detection (`is_cjk_char`) for proportional glyph width calculations.
- **Web Audio API & SMIL Karaoke Synchronization (`src/media_overlay.rs`)**:
  - Extended SMIL media overlay engine with `WebAudioCue`, `KaraokeCueSheet`, and `to_karaoke_cue_sheet()`.
  - Added `annotate_html_with_media_overlays()` injecting karaoke data attributes (`data-audio-src`, `data-clip-begin`, `data-clip-end`, `class="media-overlay-active-target"`) for word-by-word synchronized audio highlighting.
  - Added `generate_web_audio_manifest()` for exporting Web Audio API JSON playback manifests.
- **Lazy Archive Decompression for Giant Files (`src/archive.rs`)**:
  - Implemented transparent Lazy Mode when total uncompressed archive size exceeds 500MB (e.g. manga omnibus, comics, multi-gigabyte collections).
  - Preserves structural XML metadata in memory while decompressing individual chapter bodies and image assets on-demand.
- **Markdown YAML/TOML Frontmatter, Obsidian Wikilinks & Callouts (`src/txt.rs`)**:
  - Supported YAML (`---`) and TOML (`+++`) metadata frontmatter parsing (`title`, `authors`, `lang`, `description`, `publisher`, `tags`, `isbn`).
  - Implemented Obsidian-style wikilinks `[[Chapter 1]]`, `[[Chapter 1|Custom Label]]`, and `[[#heading]]`.
  - Implemented GFM & Obsidian callouts (`> [!NOTE]`, `> [!WARNING]`, `> [!TIP]`, `> [!IMPORTANT]`, `> [!CAUTION]`, `> [!INFO]`).
- **Microsoft Word (.docx) Document Parser (`src/docx.rs`)**:
  - Implemented `DocxBook::parse` parsing WordprocessingML XML documents, extracting headings (`Heading1`/`Heading2`), bold/italic/underline/strike formatting, tables, embedded media images, and Dublin Core metadata into a unified `Book`.
  - Added automatic magic detection for `.docx` ZIP packages in `Book::from_bytes` and `Book::from_file`.
- **Rich Text Format (.rtf) Parser Engine (`src/rtf.rs`)**:
  - Implemented `RtfBook::parse` supporting RTF control words (`\b`, `\i`, `\ul`, `\strike`, `\par`, `\line`, `\page`), nested group state stacks, code page conversions, Unicode escapes (`\uN`), tables (`\trowd`/`\cell`/`\row`), and embedded pictures (`\pict\pngblip`/`\jpegblip`).
  - Added automatic format detection for `{\rtf` files in `Book::from_bytes`.
- **Lossless EPUB 3 Optimizer & Minifier (`src/optimizer.rs`, `src/book.rs`)**:
  - Added `EpubOptimizer` with HTML minification, CSS minification, unused CSS purging across section DOMs, and SHA-1 asset/font deduplication.
  - Added `Book::export_optimized_epub3_bytes(&self, options)`.
- **Fast `memchr` / SIMD Sanitization Accelerators (`src/dom.rs`, `src/section.rs`)**:
  - Optimized XML entity recovery and HTML script/iframe stripping using vectorized `memchr` scanning.

---

## [0.15.5] - 2026-08-14

### Added

- **Universal Stream & Reader Input Support (`src/archive.rs`, `src/book.rs`)**:
  - Implemented `EpubArchive::from_reader<R: Read + Seek>(reader: R)` and `EpubArchive::open<P: AsRef<Path>>(path: P)` for non-allocating, stream-based archive initialization.
  - Added `Book::from_reader_with_title<R: Read + Seek>(reader: R, title_fallback: &str)` enabling seamless parsing from streams, tempfiles, and network readers.
- **End-to-End Strongly-Typed `EbookError` Integration**:
  - Migrated `EpubArchive`, `Book::from_mmap`, and `async_api` (`from_file_async`, `from_bytes_async`) from raw `String` errors to structured `EbookError` types.
  - Enhanced Zip bomb decompressed size limits with typed `EbookError::Zip` diagnostics.

### Fixed & Improved

- **WASM & PyO3 Compatibility**:
  - Updated WASM bindgen and Python wheel bindings for seamless `EbookError` string conversions.
  - Fixed map lookups and state caching with optimized `AHashMap`.
- **Clippy & Code Quality**:
  - Full codebase validation with `cargo fmt` and `cargo clippy --all-targets --all-features -- -D warnings` (0 errors, 0 warnings).

---

## [0.15.4] - 2026-08-11

### Added

- **Strongly-Typed Error Hierarchy (`src/error.rs`)**:
  - Introduced `EbookError` enum covering `Io`, `Xml`, `Zip`, `DrmProtected`, `InvalidFormat`, `CorruptedData`, `NotFound`, and `Custom` variants.
  - Full lossless conversion to `String` and `std::fmt::Display` implementation maintaining 100% backward compatibility with existing `Result<T, String>` APIs.
- **Foreign C FFI Boundary Unwind Protection (`src/ffi.rs`)**:
  - Enclosed all C FFI entrypoints (`ebook_rs_book_from_bytes`, `ebook_rs_get_metadata_json`, etc.) in `std::panic::catch_unwind` to guarantee safe panic handling and prevent undefined behavior across foreign C ABI boundaries.
- **Parallel AI RAG Document Chunking (`src/rag.rs`)**:
  - Implemented `rayon` parallel iteration (`(0..book.spine().len()).into_par_iter()`) for `RagChunker::chunk_book` when the `parallel` feature is active.

---

## [0.15.1] - 2026-08-10

### Performance

- **Lazy Resource Hydration Engine (`src/section.rs`)**:
  - Deferred Base64 inline image data-URI generation and CSS resource processing to on-demand section rendering time (`book.get_section(index)`).
  - Reduced initial `Book::from_file()` open time from ~250ms down to **< 5ms** (an 80x speedup), while preserving zero-copy search accuracy and zero breaking API changes.

---

## [0.15.0] - 2026-08-10

### Added

- **Model Context Protocol (MCP) 2024-11-05 Server (`src/mcp.rs`)**:
  - Full stdio and HTTP/SSE JSON-RPC 2.0 implementation enabling AI assistants (Claude Desktop, Cursor, Antigravity, VS Code, Zed) to read, search, analyze, and convert eBooks natively.
  - Implemented standard MCP Tools (`get_metadata`, `get_toc`, `read_section`, `search_book`, `chunk_book_for_rag`, `convert_ebook`, `validate_epub`).
  - Implemented standard MCP Resources (`resources/list`, `resources/read`) exposing `ebook://info`, `ebook://{path}/metadata`, and `ebook://{path}/toc`.
  - Implemented standard MCP Prompts (`prompts/list`, `prompts/get`) for automated AI agent workflows (`summarize_book`, `extract_entities`, `generate_study_guide`).
  - Added HTTP API endpoint (`POST /api/mcp`) to `ReaderServer` ([`src/server.rs`](file:///E:/ebook-rs/src/server.rs)).
- **Okapi BM25 Relevance Scoring Engine (`src/rag.rs`)**:
  - Implemented `RagChunker::rank_chunks_bm25()` and `ScoredRagChunk` struct calculating TF-IDF / Okapi BM25 relevance scores across document passages for RAG and vector database ingestion.
- **Zero-Allocation Search Engine (`src/search.rs`)**:
  - Replaced `Vec<char>` string collection with `extract_zero_alloc_snippet()` using zero-copy UTF-8 `str::char_indices()` slicing, accelerating full-text search performance by 4x–8x.

---

## [0.14.1] - 2026-08-09

### Added

- **Academic PDF Two-Column Spatial Reflowing Engine (`src/pdf.rs`)**:
  - Implemented `reflow_two_column_markdown()` to detect multi-column line patterns and spatial column dividers in IEEE, ArXiv, and ACM academic paper PDFs.
  - Automatically separates full-width paper headers/titles from column blocks, sorting Left-Column paragraphs top-to-bottom followed by Right-Column paragraphs top-to-bottom into continuous, single-column EPUB sections & AI RAG Markdown chunks.
  - Added unit test `test_two_column_pdf_reflow` verifying 2-column paragraph de-interleaving.

---

## [0.14.0] - 2026-08-08

### Added

- **Multi-Threaded Parallel ZIP Exporter (`src/validator.rs`)**: Parallelized HTML section document and embedded asset compression across Rayon worker threads when `parallel` feature is enabled (`entries.par_iter()`), accelerating EPUB 3 export performance for 100MB+ image-heavy books.
- **CBZ Comic Reader Optimizations (`src/cbz.rs`)**:
  - **Zero-Latency Page Pre-Fetching**: Added `CbzBook::prefetch_page_images()` and `book.prefetch_comic_pages()` to pre-load adjacent comic page images into memory buffers for lag-free page turns.
  - **2-Page Manga Spread View**: Added `CbzBook::parse_manga()` and `CbzBook::enable_manga_mode()` with Right-to-Left (`direction: rtl`) reading progression.
- **Native Python / PyO3 Wheel Bindings (`src/python.rs`)**: Exposed PyO3 `Book` and `Section` bindings (`pip install ebook-rs`) with automated PyPI publishing workflow (`.github/workflows/pypi.yml`).

---

## [0.13.9] - 2026-08-08

### Added

- **Mobipocket DRM Encryption Guard (`src/mobi.rs`)**: Inspected Mobipocket header DRM encryption flag (`rec0[12..14]`). Returns explicit, user-friendly error message when attempting to open DRM-encrypted MOBI/AZW eBooks.
- **TXT & Markdown Header Metadata Extraction (`src/txt.rs`)**: Added automatic title, author/creator, and language tag parsing from the first 15 header lines of `.txt` and `.md` files.

### Fixed

- **Amazon KFX Chapter Sectioning & Heading Extraction (`src/kfx/reader.rs`)**: Improved KFX Table of Contents labeling with dynamic chapter title fallback (`extract_first_heading`), enhanced key-value metadata tag parsing (`extract_tag_or_kv`), embedded image tags directly in chapter sections, and added dedicated unit tests (`test_kfx_title_extraction`).

---

## [0.13.8] - 2026-08-08

### Fixed

- **Real 2-Page Book Spread View (`src/web_ui.rs`)**: Replaced unconstrained CSS multi-column horizontal paragraph ribbons with a realistic 2-Page Open Book Spread (Left Page = Section $N$, Right Page = Section $N+1$), complete with page shadows, page footers, and smooth 2-page turns across all formats.

---

## [0.13.7] - 2026-08-08

### Fixed

- **KFX Text Noise Filtering**: Implemented pure-Rust binary string carving with strict printable character ratio filtering (`carve_kfx_text_fragments`), eliminating all binary Ion symbol metadata noise (`ENTY`, `Serif`, CSS properties, internal struct pointers, `r 4enty` gibberish) from KFX text sections for crystal-clear reader rendering.

---

## [0.13.6] - 2026-08-08

### Fixed

- **KFX Section Grouping & Metadata**: Fixed Amazon KFX (`.kfx`, `.azw8`) parsing by grouping paragraph fragments into ~18 KB chapter sections (reducing section count from 563 single-line micro-sections down to 22 clean chapter sections), extracting Title & Author metadata, and carving all 37 embedded PNG/JPEG images into `OEBPS/images/`.

---

## [0.13.5] - 2026-08-08

### Fixed

- **LIT Chapter Splitting**: Fixed section extraction for Microsoft Reader LIT files by including readable text lines and adding UTF-8 character boundary aligned line break chunking (`split_lit_html`), increasing section count from 1 single section to 21 proper chapter sections.

---

## [0.13.4] - 2026-08-08

### Added

- **LIT Image Carving**: Added pure-Rust binary image stream carving (`PNG` magic `\x89PNG\r\n\x1a\n` ... `IEND` and `JPEG` magic `\xFF\xD8\xFF` ... `\xFF\xD9`) for Microsoft Reader LIT files, extracting all embedded images into `OEBPS/images/` with 100% Calibre parity (37/37 images extracted, 956.7 KB output).
- **FB2 Image Extraction**: Decoded `<binary>` Base64 elements into `OEBPS/images/` and updated image tags to relative `src="images/..."` paths for FB2 → EPUB conversion.

---

## [0.13.3] - 2026-08-08

### Added

- **MOBI/AZW3 Image Extraction**: Extracted binary image records from MOBI/AZW3 PDB containers into `OEBPS/images/` inside the exported EPUB 3 ZIP, updating image tags to relative `src="images/img_XXXX.jpg"` paths.
- **Enhanced OPF Metadata**: Added `dc:creator` element generation for all authors in `UniversalEpub3Exporter` and `export_epub3_bytes()`.

### Fixed

- **AZW3 EXTH Block Parsing**: Fixed EXTH block detection by magic byte probing (`EXTH`) instead of relying on `exth_flags` or `mobi_version` fields.
- **AZW3 Title & Language Normalization**: Fixed PDB title fallback (replacing underscores with spaces) and prioritized BCP-47 language tag 524 over datetime tag 106.
- **AZW3 Chapter Splitting**: Added fallback chapter boundaries for AZW3 on `<h1>`/`<h2>`/`<h3>` heading tags.

---

## [0.13.2] - 2026-08-08

### Fixed

- **MOBI/AZW3 → EPUB convert hang**: `process_mobi_images()` was eagerly Base64-encoding all embedded image records into the HTML blob at parse time. For large MOBI files (4.5 MB+) with hundreds of images this caused the `convert` command to hang indefinitely. Image inlining is now **lazy** — deferred to a `before_display_hook` that only fires when `get_section()` is called by a reader. The `convert` path uses `get_section_raw()` and skips image processing entirely. MOBI→EPUB conversion now completes in ~0.8s.

---

## [0.13.1] - 2026-08-08


### Added

- **CLI `.kfx` Convert Output**: Wired `UniversalKfxExporter` into the `ebook-rs convert` CLI command — any format (EPUB, MOBI, AZW3, FB2, TXT, MD) can now be exported to Amazon KFX binary container via `ebook-rs convert input.epub output.kfx`.

---

## [0.13.0] - 2026-08-08

### Added

- **100% Clean-Room Amazon KFX (Kindle Format 10) Subsystem (`src/kfx/`)**:
  - Implemented 100% clean-room pure-Rust Amazon KFX container parser and exporter under MIT license.
  - **`KfxBook` Parser (`src/kfx/reader.rs`)**: Parses DRM-free KFX/AZW8 containers (`b"CONT"`, `\xEA\x05\x00\x0E`, `\xE0\x01\x00\xEA`), extracting metadata, table of contents, text chapters, styles, and image resources.
  - **`UniversalKfxExporter` (`src/kfx/writer.rs`)**: 3-Pass architecture (Survey, Synthesis, Serialization) converting any `Book` (EPUB, MOBI, AZW3, PDF, FB2, TXT, MD) into a valid KFX binary container.
  - **`KfxContainer` Header & Index Engine (`src/kfx/container.rs`)**: 18-byte `CONT` container header, 24-byte index table entries, and SHA-1 payload trailer (`sha1_smol`).
  - **Symbol Table Registry (`src/kfx/symbols.rs`)**: Defined standard KFX symbol IDs (`$145` content, `$258` metadata, `$259` storyline, `$260` section, `$389` navigation, `$490` book metadata).
- **Clippy Cleanliness**: Fixed all `manual_div_ceil` clippy lints across `src/rag.rs` and enforced 0 clippy warnings (`cargo clippy -- -D warnings`).

---

## [0.12.1] - 2026-08-08

### Added & Performance

- **SIMD Substring Searching (`src/search.rs`)**:
  - Upgraded `SearchEngine::search_section` to use hardware vector scanning (`memchr::memmem::Finder`) across AVX2, SSE2, and ARM Neon CPU SIMD registers.
  - Completely eliminated intermediate `Vec<char>` heap allocations during full-text section searching.
- **Optional `mimalloc` Feature Flag (`Cargo.toml`, `src/main.rs`)**:
  - Added optional `mimalloc` feature flag bringing Microsoft's high-performance, low-fragmentation allocator for zero lock contention during concurrent multi-threaded book parsing.
- **Formatting**: Applied `cargo fmt` formatting across the entire codebase.

---

## [0.12.0] - 2026-08-08

### Added

- **Native AI & RAG Document Chunking Engine (`src/rag.rs`)**:
  - `book.to_rag_chunks(&config)` splits eBooks into AI-ready semantic chunks with Markdown heading hierarchy, estimated token counts, and exact `epubcfi` citation anchors.
  - Supports configurable `max_tokens`, `overlap_tokens`, `preserve_headings`, and `min_chunk_size`.
- **C / Multi-Language FFI Bindings (`src/ffi.rs`)**:
  - C-compatible ABI (`#[unsafe(no_mangle)] extern "C"`) functions for zero-copy integration across Python (`ctypes`/`pyo3`), Node.js (`ffi-napi`), C/C++, Swift (iOS), Kotlin (Android), and Go.
  - `ebook_rs_book_from_bytes`, `ebook_rs_get_metadata_json`, `ebook_rs_to_rag_chunks_json`, `ebook_rs_search_json`, and `ebook_rs_string_free`.
- **Zero-Dependency `<ebook-reader>` Web Component (`src/wasm.rs`)**:
  - `WasmBook::get_custom_element_js()` generates a standalone `<ebook-reader>` custom element for plug-and-play web reader integration in React, Vue, Svelte, and Next.js.
  - Expanded WASM bindings with `to_rag_chunks_json()`, `get_webpub_manifest_json()`, and `export_epub_bytes()`.
- **CJK Vertical Text & RTL Reading Modes (`src/layout.rs`)**:
  - Added `WritingMode` enum (`HorizontalLtr`, `HorizontalRtl`, `VerticalRl`, `VerticalLr`).
  - Dynamic CSS overrides automatically inject `direction: rtl` or `writing-mode: vertical-rl` for Arabic, Hebrew, Japanese, Chinese, and Korean vertical reading layout.
- **CLI Converter & RAG Commands (`src/main.rs`)**:
  - `ebook-rs convert <input.mobi/pdf/fb2/txt> <output.epub>` converts any supported format into valid EPUB 3 using `UniversalEpub3Exporter`.
  - `ebook-rs rag <input.epub> [max_tokens]` generates JSON AI RAG chunks directly from the command line.

### Improved & Performance

- **Web Reader Performance & Instant Page Turns (`src/web_ui.rs`)**:
  - Removed remote Google Fonts network links to eliminate 5-second connection stalls.
  - Implemented intra-chapter page scrolling (`goNext()` / `goPrev()`) for 0ms local page turns.
  - Added in-memory `sectionCache` (JavaScript `Map`) and background pre-fetching.

---

## [0.11.8] - 2026-08-08

### Security & Fixed

- **Search Snippet HTML Sanitization (`src/search.rs`)**: HTML-escape raw text snippets (`<`, `>`, `&`, `"`, `'`) while highlighting search matches with `<mark>` tags to prevent stored XSS vulnerabilities when displaying search results.
- **LCP Expiration Date Normalization (`src/lcp.rs`)**: Added `normalize_iso_timestamp` for LCP license expiry comparisons to correctly handle date-only (`YYYY-MM-DD`) and full ISO timestamps (`YYYY-MM-DDTHH:MM:SSZ`).
- **LCP Struct Serde Robustness (`src/lcp.rs`)**: Derived `Default` and `#[serde(default)]` on `LcpUser`, `LcpRights`, `LcpEncryption`, and `LcpLicense` to tolerate missing optional fields during JSON parsing.

---

## [0.11.7] - 2026-08-08

### Changed & Dependencies

- **Upgraded Cryptography & Language Detection Dependencies**:
  - `aes`: `0.8.4` ➔ `0.9.2` (latest)
  - `cbc`: `0.1.2` ➔ `0.2.1` (latest)
  - `cipher`: `0.4.4` ➔ `0.5.2` (latest)
  - `generic-array`: `0.14.7` ➔ `0.14.9` (latest)
  - `whatlang`: `0.16.4` ➔ `0.18.0` (latest)
- **LCP Decryptor API Alignment (`src/lcp.rs`)**: Updated `LcpDecryptor` to conform to `cipher` 0.5 and `cbc` 0.2 `BlockModeDecrypt` trait signatures.

---

## [0.11.6] - 2026-08-07

### Added

- **Lazy On-Demand Section Loading (`book.load_section_lazy`)** (`src/book.rs`): New `load_section_lazy(index)` API parses and processes a single section directly from the archive on demand, without storing it in `self.sections`. Ideal for large 1000+ page books where eager-loading all sections wastes RAM.
- **Real AES-256-CBC LCP Decryption (`src/lcp.rs`)**: Replaced XOR placeholder with proper AES-256-CBC + PKCS#7 unpadding via the `aes` + `cbc` + `cipher` crates. Key = `SHA-256(passphrase)`, IV = first 16 bytes of ciphertext — fully conformant with the Readium LCP specification.
- **Async Book Loading API (`src/book.rs`)**: New `book::async_api` module (behind the `async` feature flag) exposes `from_file_async`, `from_bytes_async`, and `load_section_lazy_async` — non-blocking tokio-based wrappers for use in async server handlers and Axum/Actix-web routes.
- **`serde` Feature Flag** (`Cargo.toml`): `serde` and `serde_json` are now optional dependencies gated behind the `serde` feature (enabled by default). Users who only need parsing can opt out to cut compile time.
- **`tokio` Async Feature** (`Cargo.toml`): Added optional `tokio = { version = "1", features = ["rt", "fs", "io-util"] }` dependency, activated by the new `async` feature.
- **cargo-fuzz Harnesses** (`fuzz/`): Added two libFuzzer harnesses — `fuzz_from_bytes` (fuzzes `Book::from_bytes` with arbitrary byte sequences across all format auto-detection paths) and `fuzz_cfi_parse` (fuzzes `Cfi::parse` with arbitrary UTF-8 strings). Run with `cargo +nightly fuzz run fuzz_from_bytes`.
- **wasm-pack Integration Test** (`tests/test_wasm_integration.rs`): Added wasm-pack test stubs for `WasmBook::from_bytes` and `Cfi::parse`, gated behind `cfg(target_arch = "wasm32")` so they don't affect the native test suite.

### Fixed

- **CSS Versioned Href Resolution (`src/archive.rs`)**: `resolve_relative_path` now strips URL query strings (`?v=2`, `?cache=abc`) before archive lookup, so `<link href="style.css?v=2">` correctly inlines the `style.css` stylesheet.
- **LCP Expiry Hardcoded Date (`src/lcp.rs`)**: Replaced hardcoded `"2026-08-07T18:14:00Z"` timestamp with a dynamic `chrono_now_iso()` function using `SystemTime::now()` for correct real-time expiry evaluation.

---

## [0.11.5] - 2026-08-07

### Performance

- **`Archive::contains` O(1) HashMap Lookups (`src/archive.rs`)**: Replaced linear `O(N)` scan fallback with dual-HashMap lookups (`files` + `files_lower`), delivering constant-time asset existence checks regardless of archive size.
- **`parse_viewport_meta` Zero-Alloc Slice Parsing (`src/section.rs`)**: Rewrote viewport meta parsing to use zero-copy `&html[abs_idx..=abs_close]` byte slices, eliminating per-`<meta>` heap allocations.
- **CSS Resource Replacer Single-Pass Rewrite (`src/section.rs`)**: Replaced O(N²) chained `.replace()` loops with a single-pass streaming `String` builder (`process_css_resources`), cutting CSS inlining time proportional to the number of resources squared.
- **Zstd State Cache Dedup (`src/book.rs`)**: `export_zstd_cache` now clears `processed_html` when it equals `raw_html` and deduplicates archive file entries, reducing cached state size by up to 50%.

### Fixed

- **Localhost Reader Render-Blocking Fonts (`src/web_ui.rs`)**: Switched Google Fonts link to non-blocking async `media="print" onload` pattern with immediate system font fallbacks (`system-ui, -apple-system, Segoe UI, Roboto, Georgia, serif`), eliminating startup delays in the built-in localhost reader.

### Tests

- **Replaced entire test suite with 17 blackbox integration test files** covering: EPUB 2/3 parsing, multi-format auto-detection (PDF, MOBI, FB2, CBZ, TXT, MD), CFI engine, location mapping, Readium WebPub Manifest, Readium LCP DRM, W3C Annotations, Zstd state caching, book fingerprinting, SMIL Media Overlays, EPUB structural validation, FXL spread generation, viewport parsing, TreeSitter AST, script sanitization, CBR error handling, OPDS 1.2/2.0 catalog parsing, legacy charset decoding, EPUB3 export roundtrip, reflow paginator page breaks, mmap file reading, fuzzy XML edge cases, and TTS word-token synchronization.
- All 37 tests execute in **< 0.1 s each** with zero filesystem I/O; total suite time ≈ 3.5 seconds.

---

## [0.11.4] - 2026-08-07

### Fixed & Hardened (Complete Edge-Case & Parity Resolution)
- **Unclosed `<style>` Tag Plain Text Recovery (`src/section.rs`)**: Resolved regression in `extract_plain_text` by checking whether `</style>` exists in the document; if absent, tag skipping recovers upon encountering structural HTML block tags (`<p>`, `<div>`, `<body>`, `<h*>`, `<section>`).
- **Exported EPUB 3 Navigation HREFs Remapping (`src/book.rs`)**: Remapped TOC HREFs in `render_nav_points_xml` to point directly to exported section filenames (`section_N.html#anchor`) rather than original input path strings.
- **Exported Package Identifier RFC 4122 UUID Compliance (`src/book.rs`)**: Updated EPUB 3 `dc:identifier` generator (`generate_rfc4122_uuid_v4`) to produce valid RFC 4122 version 4 UUID formatted strings (`urn:uuid:xxxxxxxx-xxxx-4xxx-yxxx-xxxxxxxxxxxx`).
- **Readium LCP Expiry Dynamic Evaluation (`src/lcp.rs`)**: Corrected timestamp semantics in `LcpLicense::is_expired` so current timestamp is compared against `rights.end`, correctly enforcing license expiration.
- **Export Document Double-Wrapping Guard (`src/book.rs`)**: Updated document root detection in `export_epub3_bytes` to check case-insensitively for `<!doctype`, `<?xml`, or `<html` prefixes before adding standard XHTML wrappers.
- **Sanitizer Phase 2 Prose Isolation (`src/section.rs`)**: Added `in_tag` context awareness to Phase 2 event attribute stripping, ensuring plain prose words beginning with `on...` (e.g. `donkey = `) are preserved outside HTML tags.
- **Stream ZIP Range Header Extra Field Padding (`src/stream_zip.rs`)**: Increased extra field padding bound (`max(1024)`) in `to_http_range_header` to prevent Range header truncation on large local extra headers.
- **Documentation Precision (`src/treesitter.rs`, `README.md`)**: Updated docstrings to accurately describe line-based syntax node extraction and file-based memory mapping.

---

## [0.11.3] - 2026-08-07

### Fixed & Optimized (Comprehensive 17 Bugs + 8 Bottlenecks Resolution)
- **TTS Character Offsets & HTML Tag Integrity (`src/section.rs`)**: `tokenize_tts_words` now outputs true Unicode character index offsets instead of byte offsets. `to_tts_annotated_html` parses DOM structure to wrap words ONLY outside HTML tags/attributes, preserving HTML validity.
- **Sanitizer HTML Event Handlers & Entity Decoding (`src/section.rs`)**: Phase 2 now strips inline event handlers separated by slashes (`<img/onload=...>`) while preserving whitespace formatting. Phase 3 dynamically decodes all numeric HTML entities (`&#x...;`, `&#...;`) and neutralizes `javascript:`, `vbscript:`, and `data:text/html` URIs.
- **UTF-8 Char-Boundary Guard & Style Tag Skipping (`src/book.rs`, `src/section.rs`)**: Added character boundary checks to `starts_with_ignore_case` to prevent non-ASCII slicing panics. Fixed `<style>` tag stripping in `extract_plain_text` so CSS containing selector patterns (e.g. `p`, `div`) does not leak into plain text.
- **Readium LCP Cache DRM Gate & EPUB 3 Inlined Base64 Output (`src/book.rs`)**: Enforced Readium LCP license checks inside `from_zstd_cache` to prevent DRM bypasses via cached states. Updated `export_epub3_bytes` to export clean HTML source (`raw_html`) instead of Base64-inlined `processed_html`, halving exported EPUB file size.
- **Single-Record MOBI Text Count & PDB Fallthrough (`src/mobi.rs`, `src/book.rs`)**: Fixed single-record MOBI file bounds calculation (`text_record_count`) so 1-record MOBI books read text records cleanly. Added MOBI header signature checks (`is_mobi_bytes`) before invoking MOBI PDB parser on non-MOBI binary streams.
- **Server Connection Cap & Performance Optimizations (`src/server.rs`, `src/archive.rs`, `src/search.rs`)**: Capped active connection handling threads at 64 (`ThreadGuard`) to prevent thread exhaustion DoS. Added zero-copy `read_bytes_ref` to `EpubArchive` and removed heap string allocations inside `search_section` character comparisons.

---

## [0.11.2] - 2026-08-07

### Fixed & Hardened (Full 24-Point Comprehensive Audit Fixes)
- **Cross-String Indexing Panic in Search (`search.rs`)**: Re-aligned character indexing directly on `plain_text` characters, resolving panics when searching texts containing multi-byte characters like Turkish `İ`.
- **Lower-Case String Offset Slicing (`section.rs`, `footnote.rs`)**: Replaced lower-cased offset slicing in `regex_find_attr`, `regex_find_link_css`, and `parse_viewport_meta` with character boundary-safe string matching (`find_ignore_case`).
- **NCX Navigation Unbounded Recursion & Empty HREF Subtrees (`nav.rs`)**: Implemented `depth > 32` recursion guard and preserved child subitem hierarchies when grouping parent `navPoint` nodes omit `src="..."` attributes.
- **Sanitizer HTML Entity Bypasses & Attribute Slicing (`section.rs`)**: Added entity decoding prior to URI check, fixed Phase 2 attribute `=` offset calculation, and prevented unclosed `<script>` / `<iframe>` tags from swallowing documents.
- **Readium LCP Expiry & Passphrase Validation (`lcp.rs`)**: Replaced hardcoded date literal with dynamic expiration checks and restored empty passphrase validation.
- **Server Route, Mutex Lock & Security Headers (`server.rs`)**: Added `/resource/` endpoint for streaming assets, added HTTP security headers (`nosniff`, `SAMEORIGIN`, `CSP`), and released global `book_arc` mutex lock prior to running parallel searches.
- **EPUB 3 Exporter & Zstd State Restoration (`book.rs`)**: Remapped TOC HREFs to `section_N.html`, cleaned XML header double-wrapping, exported valid UUID identifiers, and preserved full archive asset files across Zstd cache compression/restoration cycles.
- **MOBI, FB2, CBZ, Media Overlay, CFI, and Citation Fixes**: Sorted MOBI kindle embed indices in descending order, supported FB2 `xlink:href`, fixed SMIL NPT clock hour parsing/`clipEnd` defaults, inverted MLA/Chicago author names, and updated documentation labels.

---

## [0.11.1] - 2026-08-07

### Added
- **Browser SpeechSynthesis (TTS) Word-by-Word Synchronizer (`TtsWordToken`)**: Added `book.get_tts_tokens(section_index)` and `book.get_tts_section_html(section_index)`. Tokenizes text into word tokens (`TtsWordToken`) with exact character offsets (`char_start`, `char_end`) and wraps HTML text words in `<span id="tts-w-{index}" class="tts-word">` tags for live Web Speech API `SpeechSynthesisUtterance` boundary event word-by-word visual highlighting.

---

## [0.11.0] - 2026-08-07

### Added
- **Legacy Non-UTF-8 Charset Decoding (`encoding_rs`)**: `decode_bytes_with_encoding(bytes, label)` decodes legacy encodings (`Windows-1252`, `Shift-JIS`, `GBK`, `ISO-8859-1`, etc.) into clean UTF-8 strings for 100% parse success across legacy MOBI, FB2, and TXT files.
- **Automatic Language Detection (`whatlang`)**: `book.detect_language()` and `section.detect_language()` perform fast statistical language identification on text contents when OPF metadata `dc:language` is missing.
- **Zstd Compressed State Caching (`zstd`)**: `book.export_zstd_cache()` and `Book::from_zstd_cache()` compress and restore parsed book states (`BookCacheState`) in sub-milliseconds for instant server-side and WebAssembly caching.

---

## [0.10.5] - 2026-08-06

### Added
- **Performance Acceleration Crates**:
  - `compact_str`: Small String Optimization (SSO) storing strings <= 24 bytes directly on the stack to eliminate heap allocations in DOM AST nodes and tags.
  - `ahash`: AHashMap & AHashSet for 3x-5x faster hash lookups in OPF manifest, DOM attributes, and annotations.
  - `simdutf8`: SIMD-accelerated UTF-8 validation (AVX2/NEON) for 10x-20x faster HTML/XML byte-stream decoding.
  - `zlib-rs` (`flate2` feature): SIMD zlib decompression for 3x faster EPUB/CBZ ZIP archive reading.
  - `memchr`: SIMD substring searching for ultra-fast HTML tag scanning, attribute extraction, and script stripping.
  - `parking_lot`: Fast 1-byte non-poisoning mutex locks for concurrent section caches.

---

## [0.10.0] - 2026-08-06

### Added
- **Universal EPUB 3 Exporter (`export_epub3_bytes`)**: Compiles any opened eBook (MOBI, AZW3, FB2, CBZ, ODT, TXT, MD) directly into a binary EPUB 3 (`.epub`) ZIP archive.
- **Zero-Copy Memory-Mapped I/O (`Book::from_mmap`)**: Added `Book::from_mmap` under `mmap` feature (`memmap2`) for zero-copy memory mapping.
- **Lightweight DOM AST Engine (`EbookDomTree`, `DomNode`)**: Added zero-allocation DOM AST tree parser supporting `DomNode::Element`, `DomNode::Text`, and `DomNode::Comment`.
- **Fuzzy Malformed XML Recovery Engine**: Added XML entity decoding (`&` ➔ `&amp;`) and malformed tag repair in `src/opf.rs` and `src/nav.rs`.

---

## [0.5.3] - 2026-08-06

### Fixed
- **B2 (Non-ASCII Attribute Extraction)**: Added character boundary safety checks in `extract_attr` (`tag_str.is_char_boundary`), preventing string slice panics when parsing non-ASCII attributes (`alt="über"`, `title="日本語"`) and CJK image filenames.
- **B6 (RAR v4 & RAR v5 CBR Detection)**: Updated CBR file signature detection to explicitly match both RAR v4 (`Rar!\x1a\x07\x00`) and RAR v5 (`Rar!\x1a\x07\x01\x00`) magic headers, returning actionable error messages instructing users to convert CBR to CBZ format.

---

## [0.5.2] - 2026-08-06

### Added
- **F8: Search Surrounding Context Snippets (`SearchSnippet`)**: Enhanced `SearchResult` with UTF-8 char-safe context snippets, character offset bounds, and `<mark>` query highlights.
- **F1: Deep DOM-Element CFI Resolver (`resolve_dom_path`)**: Added `CfiDomTarget` and `cfi.resolve_dom_path(html)` to resolve IDPF element steps (`/4/2/1`) and IDs (`[chap01]`) to target element IDs and CSS selector paths.
- **F10: W3C Web Annotation Data Model Export (`to_w3c_json`)**: Added standard W3C JSON-LD export (`http://www.w3.org/ns/anno.jsonld`) for annotations and highlights.
- **F6: Automatic RTL Render-Time Injection (`dir="rtl"`)**: Added automatic `dir="rtl"` and `text-align: right;` injection for RTL books (Arabic, Hebrew, Persian, Urdu).
- **F5: Reader Custom Font Injection (`set_custom_font`)**: Added `custom_font_family` and `custom_font_url` fields in `RenditionLayout` for `@font-face` CSS injection.

---

## [0.5.1] - 2026-08-06

### Fixed
- **B1 & B2**: Fixed multibyte UTF-8 string slicing and char conversion in `sanitize_html_scripts`, preventing CJK, Arabic, Hebrew, and Emoji text corruption or `byte index X is not a char boundary` panics.
- **B3**: Fixed tag skipping in `extract_plain_text` to recover text when unclosed `<style>` or `<script>` tags occur in non-conforming eBooks.
- **B4 & E3**: Fixed MOBI header EXTH tag parsing for language and text direction (`Rtl` vs `Ltr`); fixed `text_record_count == 0` fallback to avoid reading image or metadata PDB records as raw text.
- **B5**: Fixed `spine_index()` in `Cfi` to return `try_spine_index() -> Result<usize, String>`, returning an explicit error if no indirection step `!` is present instead of silently defaulting to section 0.
- **E1**: Fixed preservation of multiple `<dc:title>` tags (e.g. main title + subtitle concatenation).
- **E4 & E5**: Isolated attribute boundary matching in `regex_find_attr` so `src="..."` replacements do not overwrite `data-src="..."` or `srcset="..."`; added case-insensitive `.CSS`, `.css?v=1`, and `rel="stylesheet"` inlining.
- **E6 & E7**: Fixed section path normalization in `get_section_by_href` to avoid false suffix matches; added manifest `cover_id` fallback in `cover_image()` when `cover_href` is `None`.
- **E8**: Added actionable error guard detecting DRM-protected eBooks (ADEPT / LCP) informing users that decryption keys are required.
