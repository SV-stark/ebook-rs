---
title: WebAssembly SDK (WASM)
description: Run ebook-rs directly in browsers and Node.js with WebAssembly.
---

### Installation
```bash
npm install @sv-stark/ebook-rs
```

### Web Browser Integration
```typescript
import init, { WasmBook } from '@sv-stark/ebook-rs';

async function run() {
  await init();
  
  const res = await fetch('/books/alice.epub');
  const buffer = new Uint8Array(await res.arrayBuffer());
  
  const book = WasmBook.from_bytes(buffer);
  console.log('Book Title:', book.title);
  
  const sectionHtml = book.get_section_html(0);
  const cover = book.cover_image();
  const assetBytes = book.get_resource_bytes('OEBPS/style.css');
  const assetMime = book.get_resource_mime('OEBPS/style.css');
  document.getElementById('content').innerHTML = sectionHtml;
}

run();
```
