---
title: C ABI & UniFFI (Swift / Kotlin)
description: Cross-platform mobile bindings for iOS, macOS, and Android.
---

`ebook-rs` exports clean Mozilla UniFFI interfaces and standard C ABI functions:
- **Swift / iOS & Kotlin / Android (`UniBook`)**: Exposes `open`, `get_section_html`, `get_section_html_inlined`, `cover_image`, `get_resource_bytes`, bounded `search`, `paginate_section`, `export_format_bytes`, and Readium locator/progress JSON helpers.
- **C ABI (`ebook_rs::ffi`)**: Exposes `ebook_rs_last_error`, `ebook_rs_book_from_bytes`, `ebook_rs_book_from_file`, `ebook_rs_section_count`, `ebook_rs_get_cover`, `ebook_rs_get_resource_bytes`, `ebook_rs_bytes_free`, and JSON accessors.
