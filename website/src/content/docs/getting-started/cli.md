---
title: CLI Reference
description: Complete command-line interface guide for ebook-rs.
---

The `ebook-rs` command-line interface provides high-performance utilities for inspecting, querying, converting, and serving eBook collections.

### Commands Overview

```bash
ebook-rs <COMMAND> [OPTIONS]
```

---

### 1. `parse`
Prints eBook metadata, Table of Contents (TOC), and spine structure in JSON format for any of the **30 supported input formats**.

```bash
ebook-rs parse <path> [--json]
```

---

### 2. `search`
Runs high-speed SIMD accelerated full-text search across all book chapters and prints matched CFI locators and highlighted snippets.

```bash
ebook-rs search <path> "search term" [--json]
```

---

### 3. `convert`
Converts any of the **30 supported input formats** to any of the **28 supported pure-Rust output formats** (`epub`, `kepub`, `kfx`, `mobi`, `azw3`, `fb2`, `pdf`, `docx`, `odt`, `rtf`, `pptx`, `html`, `htmlz`, `txt`, `txtz`, `md`, `oeb`, `zip`, `pdb`, `pmlz`, `rb`, `tcr`, `lit`, `typ`/`typst`, `adoc`, `org`, `rst`, `tex`) or **AI RAG JSON** (`json`), with optional overrides:
`--format <fmt>`, `--optimize`, `--title <t>`, `--author <a>`, `--cover <img_path>`, `--css <css_path>`, and `--passphrase <p>`.

```bash
# Convert MOBI to optimized EPUB 3 with custom title
ebook-rs convert book.mobi output.epub --optimize --title "Custom Title"

# Convert EPUB to Amazon KFX or Kobo KEPUB
ebook-rs convert book.epub output.kfx
ebook-rs convert book.epub output.kepub.epub

# Convert EPUB to PDF, DOCX, ODT, PPTX, LaTeX, Typst, AsciiDoc, Org, reST, or Markdown
ebook-rs convert book.epub output.pdf
ebook-rs convert book.epub output.docx
ebook-rs convert book.epub output.typ
ebook-rs convert book.epub output.md

# Export AI RAG JSON Chunks
ebook-rs convert book.epub output.json
```

---

### 4. `mcp`
Launches the **Model Context Protocol (MCP 2024-11-05)** JSON-RPC server on `stdio` for AI assistant integration, with optional `--sandbox-root` path confinement.

```bash
ebook-rs mcp
ebook-rs mcp --sandbox-root /path/to/library
```

---

### 5. `serve`
Spins up a lightweight local HTTP server and in-browser interactive eBook reader on port `8080`.

```bash
ebook-rs serve book.epub
```

---

### 6. `locations`, `validate`, and `optimize`
Computes IDPF Readium CFI reading progress locations, validates EPUB 2/3 structural conformance, or runs the lossless EPUB 3 optimizer.

```bash
ebook-rs locations book.epub [--json]
ebook-rs validate book.epub [--json]
ebook-rs optimize book.epub optimized.epub
```
