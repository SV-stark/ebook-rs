#!/usr/bin/env node
// Zero-dependency static site generator for ebook-rs documentation.
// Uses only Node.js built-in modules — zero npm dependencies, zero supply-chain risk.

import fs from 'node:fs';
import path from 'node:path';
import http from 'node:http';
import { fileURLToPath } from 'node:url';

const __dirname = path.dirname(fileURLToPath(import.meta.url));
const ROOT = __dirname;
const DOCS_DIR = path.join(ROOT, 'src', 'content', 'docs');
const DIST_DIR = path.join(ROOT, 'dist');
const BASE = (process.env.BASE_PATH ?? '/ebook-rs').replace(/\/$/, '');
const VERSION = '0.25.0';

const SIDEBAR = [
  {
    label: 'Getting Started',
    items: [
      { label: 'Quick Start', slug: 'getting-started/quickstart' },
      { label: 'Installation', slug: 'getting-started/installation' },
      { label: 'CLI Reference', slug: 'getting-started/cli' },
    ],
  },
  {
    label: 'Supported Formats',
    items: [
      { label: 'Overview & Matrix', slug: 'formats/overview' },
      { label: 'EPUB 2 & 3 (FXL)', slug: 'formats/epub' },
      { label: 'Amazon MOBI & AZW3', slug: 'formats/mobi-azw3' },
      { label: 'Amazon KFX (Clean-Room)', slug: 'formats/kfx' },
      { label: 'FB2 (FictionBook)', slug: 'formats/fb2' },
      { label: 'LIT (Microsoft Reader)', slug: 'formats/lit' },
      { label: 'PDF & Academic Reflow', slug: 'formats/pdf' },
      { label: 'Word DOCX & RTF', slug: 'formats/docx-rtf' },
      { label: 'Comics (CBZ / CBR)', slug: 'formats/comics' },
    ],
  },
  {
    label: 'Core Architecture',
    items: [
      { label: 'Zero-Alloc SIMD Search', slug: 'core/search' },
      { label: 'IDPF & Readium CFI Engine', slug: 'core/cfi' },
      { label: 'AI RAG & BM25 Scoring', slug: 'core/rag' },
      { label: 'DOM, XML & Tree-Sitter', slug: 'core/dom' },
      { label: 'Speech & SMIL Overlays', slug: 'core/tts-smil' },
      { label: 'Readium LCP DRM', slug: 'core/lcp' },
    ],
  },
  {
    label: 'Exporters & Optimizers',
    items: [
      { label: 'Universal EPUB 3 Exporter', slug: 'exporters/epub3' },
      { label: 'Amazon KFX Exporter', slug: 'exporters/kfx' },
      { label: 'CSS & Resource Optimizer', slug: 'exporters/optimizer' },
      { label: 'Compressed State Cache', slug: 'exporters/zstd' },
    ],
  },
  {
    label: 'Model Context Protocol (MCP)',
    items: [
      { label: 'AI Assistant MCP Server', slug: 'mcp/overview' },
      { label: 'Client Setup (Claude/Cursor)', slug: 'mcp/clients' },
    ],
  },
  {
    label: 'SDKs & Language Bindings',
    items: [
      { label: 'Python (PyO3)', slug: 'sdk/python' },
      { label: 'WebAssembly (WASM)', slug: 'sdk/wasm' },
      { label: 'C ABI & UniFFI', slug: 'sdk/uniffi' },
    ],
  },
  {
    label: 'Benchmarks & Parity',
    items: [
      { label: 'Calibre vs ebook-rs Benchmarks', slug: 'benchmarks/conversion' },
      { label: 'Feature Comparison Matrix', slug: 'benchmarks/parity' },
    ],
  },
  {
    label: 'API Reference',
    items: [
      { label: 'Rust API Reference', slug: 'api/reference' },
    ],
  },
];

const FLAT_PAGES = SIDEBAR.flatMap((g) => g.items.map((item) => ({ ...item, section: g.label })));

// ── Utilities ──
function escapeHtml(str) {
  return String(str)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;');
}

function slugify(text) {
  return text
    .toLowerCase()
    .replace(/<[^>]+>/g, '')
    .replace(/[^\w\s-]/g, '')
    .trim()
    .replace(/\s+/g, '-')
    .replace(/-+/g, '-');
}

function parseFrontmatter(raw) {
  const normalized = raw.replace(/\r\n/g, '\n');
  if (!normalized.startsWith('---\n')) {
    return { meta: {}, body: normalized };
  }
  const end = normalized.indexOf('\n---\n', 4);
  if (end === -1) return { meta: {}, body: normalized };
  const fm = normalized.slice(4, end);
  const body = normalized.slice(end + 5);
  const meta = {};
  for (const line of fm.split('\n')) {
    const m = line.match(/^([a-zA-Z0-9_-]+):\s*(.*)$/);
    if (m) {
      let val = m[2].trim();
      if ((val.startsWith('"') && val.endsWith('"')) || (val.startsWith("'") && val.endsWith("'"))) {
        val = val.slice(1, -1);
      }
      meta[m[1]] = val;
    }
  }
  return { meta, body };
}

// ── Lightweight Build-Time Syntax Highlighter ──
function highlightCode(code, langRaw) {
  const lang = (langRaw || '').toLowerCase();
  const patterns = {
    rust: /(\/\/[^\n]*|\/\*[\s\S]*?\*\/|#\[[^\]]*\]|"(?:\\.|[^"\\])*"|\b(?:use|fn|let|mut|pub|struct|enum|impl|match|if|else|for|in|while|loop|return|async|await|where|type|const|static|mod|crate|self|super|ref|move|true|false|Ok|Err|Some|None)\b|\b(?:Result|Option|String|Vec|Box|Book|SearchEngine|RagChunkConfig|RagChunker|WasmBook)\b|\b\d+(?:\.\d+)?\b)/g,
    python: /(#[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\b(?:import|from|def|class|return|for|in|if|elif|else|with|as|try|except|True|False|None|and|or|not|print|f)\b|\b\d+(?:\.\d+)?\b)/g,
    js: /(\/\/[^\n]*|\/\*[\s\S]*?\*\/|`(?:\\.|[^`\\])*`|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\b(?:import|export|from|const|let|var|function|async|await|return|new|if|else|for|of|in|class|true|false|null|undefined)\b|\b\d+(?:\.\d+)?\b)/g,
    bash: /(#[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|\b(?:cargo|npm|pip|node|ebook-rs|git|curl|brew|rustup|wasm-pack|maturin|add|install|run|build|parse|search|convert|mcp|serve)\b)/g,
    json: /("(?:\\.|[^"\\])*"\s*:|"(?:\\.|[^"\\])*"|\b(?:true|false|null)\b|\b-?\d+(?:\.\d+)?\b)/g,
    toml: /(#[^\n]*|^\[[^\]]+\]|"(?:\\.|[^"\\])*"|^[a-zA-Z0-9_-]+(?=\s*=)|\b(?:true|false)\b|\b\d+(?:\.\d+)?\b)/gm,
    yaml: /(#[^\n]*|"(?:\\.|[^"\\])*"|'(?:\\.|[^'\\])*'|^[ \t]*[a-zA-Z0-9_-]+(?=:)|\b(?:true|false|null)\b|\b\d+(?:\.\d+)?\b)/gm,
  };

  let re = null;
  if (['rust', 'rs'].includes(lang)) re = patterns.rust;
  else if (['python', 'py'].includes(lang)) re = patterns.python;
  else if (['js', 'ts', 'javascript', 'typescript', 'mjs'].includes(lang)) re = patterns.js;
  else if (['bash', 'sh', 'shell', 'zsh', 'powershell', 'ps1'].includes(lang)) re = patterns.bash;
  else if (['json', 'jsonc'].includes(lang)) re = patterns.json;
  else if (lang === 'toml') re = patterns.toml;
  else if (['yaml', 'yml'].includes(lang)) re = patterns.yaml;

  if (!re) return escapeHtml(code);

  let out = '';
  let last = 0;
  for (const m of code.matchAll(re)) {
    const tok = m[0];
    const idx = m.index;
    out += escapeHtml(code.slice(last, idx));
    let cls = 'hl-kw';
    if (tok.startsWith('//') || tok.startsWith('/*') || (tok.startsWith('#') && !tok.startsWith('#['))) {
      cls = 'hl-cm';
    } else if (tok.startsWith('#[')) {
      cls = 'hl-attr';
    } else if (tok.startsWith('"') || tok.startsWith("'") || tok.startsWith('`')) {
      cls = lang === 'json' && tok.endsWith(':') ? 'hl-key' : 'hl-str';
    } else if (lang === 'toml' && tok.startsWith('[')) {
      cls = 'hl-type';
    } else if (lang === 'toml' && !tok.includes(' ') && /^[a-zA-Z0-9_-]+$/.test(tok) && !['true', 'false'].includes(tok)) {
      cls = 'hl-key';
    } else if (lang === 'yaml' && /^[ \t]*[a-zA-Z0-9_-]+$/.test(tok) && !['true', 'false', 'null'].includes(tok)) {
      cls = 'hl-key';
    } else if (/^-?\d/.test(tok)) {
      cls = 'hl-num';
    } else if (/^[A-Z]/.test(tok)) {
      cls = 'hl-type';
    } else if (lang === 'bash') {
      cls = 'hl-fn';
    }
    if (lang === 'json' && tok.endsWith(':')) {
      out += `<span class="hl-key">${escapeHtml(tok.slice(0, -1))}</span>:`;
    } else {
      out += `<span class="${cls}">${escapeHtml(tok)}</span>`;
    }
    last = idx + tok.length;
  }
  out += escapeHtml(code.slice(last));
  return out;
}

function renderCodeBlock(code, lang) {
  const label = lang ? escapeHtml(lang) : 'text';
  return `<div class="code-block"><div class="code-header"><span>${label}</span><button type="button" class="copy-mini copy-btn">Copy</button></div><pre><code>${highlightCode(code, lang)}</code></pre></div>`;
}

// ── Markdown Parser ──
function parseInline(text) {
  const codeSpans = [];
  let s = text.replace(/`([^`]+)`/g, (_, code) => {
    const id = codeSpans.length;
    codeSpans.push(`<code>${escapeHtml(code)}</code>`);
    return `\u0000CODE${id}\u0000`;
  });

  // Escape raw HTML except simple safe tags we don't want to double-escape
  s = s.replace(/&(?!(?:amp|lt|gt|quot|nbsp|#\d+);)/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');

  // Images
  s = s.replace(/!\[([^\]]*)\]\(([^)]+)\)/g, '<img src="$2" alt="$1" loading="lazy">');
  // Links (rewrite internal /ebook-rs paths cleanly if BASE differs)
  s = s.replace(/\[([^\]]+)\]\(([^)]+)\)/g, (_, label, href) => {
    let url = href.trim();
    if (url.startsWith('/ebook-rs')) {
      url = BASE + url.slice('/ebook-rs'.length);
    }
    const isExt = /^https?:\/\//.test(url);
    return `<a href="${escapeHtml(url)}"${isExt ? ' target="_blank" rel="noopener noreferrer"' : ''}>${label}</a>`;
  });
  // Bold / Italic / Strikethrough
  s = s.replace(/\*\*([^*]+)\*\*/g, '<strong>$1</strong>');
  s = s.replace(/__([^_]+)__/g, '<strong>$1</strong>');
  s = s.replace(/~~([^~]+)~~/g, '<del>$1</del>');
  s = s.replace(/(?<!\*)\*([^*]+)\*(?!\*)/g, '<em>$1</em>');

  return s.replace(/\u0000CODE(\d+)\u0000/g, (_, i) => codeSpans[Number(i)]);
}

function renderMarkdown(rawBody) {
  // Strip Starlight component imports
  let body = rawBody.replace(/^import\s+\{[^}]+\}\s+from\s+['"]@astrojs\/starlight\/components['"];?\s*$/gm, '');

  // Extract <Tabs> blocks into placeholders first
  const tabBlocks = [];
  body = body.replace(/<Tabs>([\s\S]*?)<\/Tabs>/g, (_, inner) => {
    const items = [];
    const itemRe = /<TabItem\s+label="([^"]+)">([\s\S]*?)<\/TabItem>/g;
    let m;
    while ((m = itemRe.exec(inner)) !== null) {
      items.push({ label: m[1], content: m[2].trim() });
    }
    const id = tabBlocks.length;
    tabBlocks.push(items);
    return `\n\n@@TABBLOCK_${id}@@\n\n`;
  });

  const lines = body.split('\n');
  const out = [];
  const headings = [];
  const usedIds = new Map();

  const uniqueId = (raw) => {
    const base = slugify(raw) || 'section';
    const n = usedIds.get(base) || 0;
    usedIds.set(base, n + 1);
    return n === 0 ? base : `${base}-${n}`;
  };

  let i = 0;
  while (i < lines.length) {
    const line = lines[i];

    // Blank line
    if (!line.trim()) { i++; continue; }

    // Tab block placeholder
    const tabMatch = line.trim().match(/^@@TABBLOCK_(\d+)@@$/);
    if (tabMatch) {
      const items = tabBlocks[Number(tabMatch[1])] || [];
      const btns = items.map((it, idx) => `<button type="button" class="tab-btn${idx === 0 ? ' active' : ''}">${escapeHtml(it.label)}</button>`).join('');
      const panels = items.map((it, idx) => {
        const rendered = renderMarkdown(it.content).html;
        return `<div class="tab-panel${idx === 0 ? ' active' : ''}">${rendered}</div>`;
      }).join('');
      out.push(`<div class="tabs"><div class="tabs-bar">${btns}</div>${panels}</div>`);
      i++;
      continue;
    }

    // Fenced code block
    const fence = line.match(/^```([\w+-]*)\s*$/);
    if (fence) {
      const lang = fence[1];
      const codeLines = [];
      i++;
      while (i < lines.length && !/^```\s*$/.test(lines[i])) {
        codeLines.push(lines[i]);
        i++;
      }
      i++; // skip closing ```
      out.push(renderCodeBlock(codeLines.join('\n'), lang));
      continue;
    }

    // Heading
    const hMatch = line.match(/^(#{1,4})\s+(.+)$/);
    if (hMatch) {
      const depth = hMatch[1].length;
      const text = hMatch[2].trim();
      const id = uniqueId(text);
      if (depth === 2 || depth === 3) {
        headings.push({ depth, text: text.replace(/`/g, '').replace(/\*\*/g, ''), id });
      }
      out.push(`<h${depth} id="${id}">${parseInline(text)}<a class="heading-anchor" href="#${id}" aria-label="Link to section">#</a></h${depth}>`);
      i++;
      continue;
    }

    // Horizontal rule
    if (/^---+\s*$/.test(line) || /^\*\*\*+\s*$/.test(line)) {
      out.push('<hr>');
      i++;
      continue;
    }

    // Blockquote
    if (line.startsWith('>')) {
      const qLines = [];
      while (i < lines.length && lines[i].startsWith('>')) {
        qLines.push(lines[i].replace(/^>\s?/, ''));
        i++;
      }
      out.push(`<blockquote>${renderMarkdown(qLines.join('\n')).html}</blockquote>`);
      continue;
    }

    // Table
    if (line.includes('|') && i + 1 < lines.length && /^\|?[\s:-]+\|[\s|:-]+\|?\s*$/.test(lines[i + 1])) {
      const splitRow = (r) => r.trim().replace(/^\|/, '').replace(/\|$/, '').split('|').map((c) => c.trim());
      const headers = splitRow(line);
      const aligns = splitRow(lines[i + 1]).map((sep) => {
        if (sep.startsWith(':') && sep.endsWith(':')) return 'center';
        if (sep.endsWith(':')) return 'right';
        return 'left';
      });
      i += 2;
      const rows = [];
      while (i < lines.length && lines[i].includes('|') && lines[i].trim() !== '') {
        rows.push(splitRow(lines[i]));
        i++;
      }
      const thead = '<thead><tr>' + headers.map((h, idx) => `<th style="text-align:${aligns[idx] || 'left'}">${parseInline(h)}</th>`).join('') + '</tr></thead>';
      const tbody = '<tbody>' + rows.map((r) => '<tr>' + r.map((c, idx) => `<td style="text-align:${aligns[idx] || 'left'}">${parseInline(c)}</td>`).join('') + '</tr>').join('') + '</tbody>';
      out.push(`<div class="table-wrap"><table>${thead}${tbody}</table></div>`);
      continue;
    }

    // Unordered list
    if (/^\s*[-*]\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^\s*[-*]\s+/.test(lines[i])) {
        items.push(`<li>${parseInline(lines[i].replace(/^\s*[-*]\s+/, ''))}</li>`);
        i++;
      }
      out.push(`<ul>${items.join('')}</ul>`);
      continue;
    }

    // Ordered list
    if (/^\s*\d+\.\s+/.test(line)) {
      const items = [];
      while (i < lines.length && /^\s*\d+\.\s+/.test(lines[i])) {
        items.push(`<li>${parseInline(lines[i].replace(/^\s*\d+\.\s+/, ''))}</li>`);
        i++;
      }
      out.push(`<ol>${items.join('')}</ol>`);
      continue;
    }

    // Paragraph
    const pLines = [];
    while (
      i < lines.length &&
      lines[i].trim() !== '' &&
      !/^(#{1,4}\s+|```|>|---|\s*[-*]\s+|\s*\d+\.\s+|@@TABBLOCK_)/.test(lines[i]) &&
      !(lines[i].includes('|') && i + 1 < lines.length && /^\|?[\s:-]+\|[\s|:-]+\|?\s*$/.test(lines[i + 1]))
    ) {
      pLines.push(lines[i].trim());
      i++;
    }
    if (pLines.length > 0) {
      out.push(`<p>${parseInline(pLines.join(' '))}</p>`);
    } else {
      i++;
    }
  }

  return { html: out.join('\n'), headings };
}

function stripText(md) {
  return md
    .replace(/```[\s\S]*?```/g, ' ')
    .replace(/<[^>]+>/g, ' ')
    .replace(/import\s+.*$/gm, ' ')
    .replace(/[#>*_`~[\]()|]/g, ' ')
    .replace(/\s+/g, ' ')
    .trim();
}

// ── Shared Chrome ──
const ICON_SEARCH = '<svg width="15" height="15" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="11" cy="11" r="8"/><path d="m21 21-4.3-4.3"/></svg>';
const ICON_GITHUB = '<svg width="17" height="17" viewBox="0 0 16 16" fill="currentColor"><path d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82.64-.18 1.32-.27 2-.27.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.28.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.012 8.012 0 0 0 16 8c0-4.42-3.58-8-8-8z"/></svg>';
const ICON_MENU = '<svg width="18" height="18" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round"><path d="M4 6h16M4 12h16M4 18h16"/></svg>';

function renderHead({ title, description }) {
  return `<!DOCTYPE html>
<html lang="en" data-theme="dark" data-base="${escapeHtml(BASE)}">
<head>
  <meta charset="UTF-8">
  <meta name="viewport" content="width=device-width, initial-scale=1.0">
  <title>${escapeHtml(title)}</title>
  <meta name="description" content="${escapeHtml(description)}">
  <link rel="icon" type="image/svg+xml" href="${BASE}/assets/logo.svg">
  <link rel="preconnect" href="https://fonts.googleapis.com">
  <link rel="preconnect" href="https://fonts.gstatic.com" crossorigin>
  <link href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600;700;800&family=JetBrains+Mono:wght@400;500;600;700&family=Newsreader:ital,wght@0,400;0,500;1,400&display=swap" rel="stylesheet">
  <link rel="stylesheet" href="${BASE}/assets/style.css">
</head>`;
}

function renderTopbar(activeNav = '') {
  return `<header class="topbar">
  <div class="topbar-inner">
    <div style="display:flex;align-items:center;gap:0.6rem">
      <button type="button" class="icon-btn mobile-menu-btn" id="mobile-menu-btn" aria-label="Toggle navigation">${ICON_MENU}</button>
      <a class="brand" href="${BASE}/">
        <img src="${BASE}/assets/logo.svg" alt="ebook-rs logo" width="30" height="30">
        <span>ebook-rs</span>
        <span class="brand-version">v${VERSION}</span>
      </a>
    </div>
    <nav class="nav-links" aria-label="Primary">
      <a href="${BASE}/getting-started/quickstart/"${activeNav === 'docs' ? ' class="active"' : ''}>Docs</a>
      <a href="${BASE}/formats/overview/"${activeNav === 'formats' ? ' class="active"' : ''}>Formats</a>
      <a href="${BASE}/benchmarks/conversion/"${activeNav === 'bench' ? ' class="active"' : ''}>Benchmarks</a>
      <a href="${BASE}/mcp/overview/"${activeNav === 'mcp' ? ' class="active"' : ''}>MCP Server</a>
      <a href="${BASE}/api/reference/"${activeNav === 'api' ? ' class="active"' : ''}>API</a>
    </nav>
    <div class="topbar-actions">
      <button type="button" class="search-btn" id="open-search-btn" aria-label="Search documentation">
        <span class="search-btn-left">${ICON_SEARCH}<span class="search-label">Search docs...</span></span>
        <span class="kbd">⌘K</span>
      </button>
      <button type="button" class="icon-btn" id="theme-toggle" aria-label="Toggle theme"></button>
      <a class="icon-btn" href="https://github.com/SV-stark/ebook-rs" target="_blank" rel="noopener noreferrer" aria-label="GitHub repository">${ICON_GITHUB}</a>
    </div>
  </div>
</header>`;
}

function renderSearchModal() {
  return `<div class="search-modal-backdrop" id="search-modal-backdrop" role="dialog" aria-modal="true" aria-label="Search documentation">
  <div class="search-modal">
    <div class="search-modal-input">
      ${ICON_SEARCH}
      <input type="text" id="search-modal-input" placeholder="Search formats, APIs, benchmarks, MCP..." autocomplete="off">
      <span class="kbd">ESC</span>
    </div>
    <div class="search-results" id="search-results"></div>
  </div>
</div>`;
}

function renderFooter() {
  return `<footer class="site-footer">
  <div class="footer-inner">
    <div>Built in pure Rust · Zero-dependency static docs · MIT Licensed © SV-stark</div>
    <div class="footer-links">
      <a href="${BASE}/getting-started/quickstart/">Docs</a>
      <a href="${BASE}/benchmarks/conversion/">Benchmarks</a>
      <a href="https://docs.rs/ebook-rs" target="_blank" rel="noopener noreferrer">docs.rs</a>
      <a href="https://crates.io/crates/ebook-rs" target="_blank" rel="noopener noreferrer">Crates.io</a>
      <a href="https://pypi.org/project/ebook-rs/" target="_blank" rel="noopener noreferrer">PyPI</a>
      <a href="https://github.com/SV-stark/ebook-rs" target="_blank" rel="noopener noreferrer">GitHub</a>
    </div>
  </div>
</footer>`;
}

// ── Bespoke Landing Page ──
function renderLandingPage() {
  const rustSample = renderCodeBlock(`use ebook_rs::{Book, RagChunkConfig};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let book = Book::from_file("alice.azw3")?;
    println!("{} — {} sections", book.metadata().title, book.sections.len());

    // Zero-allocation SIMD full-text search with CFI locators
    for hit in book.search("Rabbit").iter().take(3) {
        println!("[{}] {}", hit.cfi, hit.snippet);
    }

    // Okapi BM25 ranked chunks ready for any LLM / RAG pipeline
    let chunks = book.to_rag_chunks(&RagChunkConfig::default());
    Ok(())
}`, 'rust');

  const pythonSample = renderCodeBlock(`import json
from ebook_rs import Book

book = Book.open("alice.epub")
print(f"{book.title} ({book.section_count} sections)")

# Fast SIMD search + CFI citations
hits = json.loads(book.search("Rabbit"))
for hit in hits[:3]:
    print(hit["cfi"], hit["snippet"])

# Export token-bounded RAG chunks directly to JSON
rag_json = book.to_rag_chunks_json(max_tokens=512)`, 'python');

  const wasmSample = renderCodeBlock(`import init, { WasmBook } from '@svstark/ebook-rs';

await init();
const bytes = new Uint8Array(await (await fetch('/alice.epub')).arrayBuffer());
const book = WasmBook.from_bytes(bytes);

console.log(book.title, book.section_count);
document.querySelector('#reader').innerHTML = book.get_section_html(0);`, 'typescript');

  const mcpSample = renderCodeBlock(`{
  "mcpServers": {
    "ebook-rs": {
      "command": "ebook-rs",
      "args": ["mcp"]
    }
  }
}`, 'json');

  const cliSample = renderCodeBlock(`# Inspect metadata & TOC as JSON
ebook-rs parse alice.kfx --json

# Convert between any of the 30 input / 28 output formats
ebook-rs convert alice.azw3 alice.epub

# Launch the 18-tool MCP server for Claude / Cursor / VS Code
ebook-rs mcp`, 'bash');

  return `${renderHead({
    title: `ebook-rs v${VERSION} — Pure-Rust Multi-Format eBook Engine`,
    description: 'Pure Rust multi-format eBook engine supporting 30 input and 28 output formats with SIMD search, Readium CFI/LCP, AI RAG chunking, 18-tool MCP server, and Python/WASM/UniFFI bindings.',
  })}
<body>
${renderTopbar('')}
<main>
  <div class="hero-bg">
    <section class="hero container">
      <div class="hero-pill">
        <span class="hero-pill-badge">RUST 2024</span>
        <span>v${VERSION} released · 30 input &amp; 28 output formats</span>
      </div>
      <h1>The Pure-Rust Engine for <span class="gradient-text">Every eBook Format</span></h1>
      <p class="hero-sub">Parse, search, sanitize, convert, and stream EPUB, KFX, MOBI, AZW3, FB2, LIT, PDF, DOCX, CBZ, and 20+ more formats — with Readium CFI/LCP, Okapi BM25 RAG chunking, and a built-in 18-tool MCP server.</p>
      <div class="hero-cta">
        <a href="${BASE}/getting-started/quickstart/" class="btn btn-primary">
          Get Started
          <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"><path d="M5 12h14m-6-6 6 6-6 6"/></svg>
        </a>
        <a href="https://github.com/SV-stark/ebook-rs" target="_blank" rel="noopener noreferrer" class="btn btn-secondary">
          ${ICON_GITHUB}
          View on GitHub
        </a>
      </div>

      <div class="install-widget" aria-label="Install ebook-rs">
        <div class="install-tabs">
          <button type="button" class="install-tab active" data-install="cargo">Cargo</button>
          <button type="button" class="install-tab" data-install="cli">CLI</button>
          <button type="button" class="install-tab" data-install="python">Python</button>
          <button type="button" class="install-tab" data-install="wasm">WASM / npm</button>
        </div>
        <div class="install-cmd-row">
          <code><span class="prompt">$</span><span id="install-cmd">cargo add ebook-rs</span></code>
          <button type="button" class="copy-mini" id="install-copy">Copy</button>
        </div>
      </div>
    </section>
  </div>

  <div class="container">
    <section class="metrics-strip" aria-label="Key metrics">
      <div class="metric-cell">
        <div class="metric-value accent">30</div>
        <div class="metric-label">Input Formats</div>
      </div>
      <div class="metric-cell">
        <div class="metric-value accent">28</div>
        <div class="metric-label">Output Exporters</div>
      </div>
      <div class="metric-cell">
        <div class="metric-value green">~195×</div>
        <div class="metric-label">Faster KFX Export</div>
      </div>
      <div class="metric-cell">
        <div class="metric-value">18</div>
        <div class="metric-label">MCP AI Tools</div>
      </div>
      <div class="metric-cell">
        <div class="metric-value green">0</div>
        <div class="metric-label">Panics in Fuzzing</div>
      </div>
    </section>
  </div>

  <section class="section container" id="demo">
    <div class="section-head">
      <span class="section-eyebrow">Interactive Preview</span>
      <h2>One API, Instant Search, Every Format</h2>
      <p>Switch formats and search across chapters to preview how <code>ebook-rs</code> unifies parsing, CFI locators, and highlighted snippets.</p>
    </div>

    <div class="demo-shell">
      <div class="demo-bar">
        <div class="window-dots"><span class="r"></span><span class="y"></span><span class="g"></span></div>
        <div class="demo-format-pills">
          <button type="button" class="demo-pill active" data-format="epub3">EPUB 3</button>
          <button type="button" class="demo-pill" data-format="azw3">AZW3</button>
          <button type="button" class="demo-pill" data-format="kfx">KFX</button>
          <button type="button" class="demo-pill" data-format="fb2">FB2</button>
          <button type="button" class="demo-pill" data-format="docx">DOCX</button>
          <button type="button" class="demo-pill" data-format="cbz">CBZ</button>
        </div>
        <div class="demo-file" id="demo-filename">samples/alice-in-wonderland.epub</div>
      </div>
      <div class="demo-grid">
        <aside class="demo-sidebar">
          <div class="demo-sidebar-label">Table of Contents</div>
          <button type="button" class="demo-toc-item active">I. Down the Rabbit-Hole</button>
          <button type="button" class="demo-toc-item">II. The Pool of Tears</button>
          <button type="button" class="demo-toc-item">III. A Caucus-Race</button>
          <div class="demo-meta-box">
            <div class="demo-meta-row"><span>Size</span><strong id="meta-size">933 KB</strong></div>
            <div class="demo-meta-row"><span>CLI Parse</span><strong id="meta-parse">144.9 ms</strong></div>
            <div class="demo-meta-row"><span>Sections</span><strong id="meta-sections">15</strong></div>
            <div class="demo-meta-row"><span>Assets</span><strong id="meta-assets">37</strong></div>
          </div>
        </aside>
        <div class="demo-reader">
          <div class="demo-search">
            ${ICON_SEARCH}
            <input type="text" id="demo-search-input" value="Rabbit" placeholder="Try searching 'Rabbit', 'Alice', 'garden'..." aria-label="Search preview text">
          </div>
          <div class="demo-prose" id="demo-prose"></div>
          <div class="demo-footer">
            <span id="demo-cfi">CFI: epubcfi(/6/2[chapter1]!/4/2/4:0)</span>
            <span class="demo-status" id="demo-stats">Zero-Alloc Index Ready · 0.59 ms</span>
          </div>
        </div>
      </div>
    </div>
  </section>

  <section class="section container" id="features">
    <div class="section-head">
      <span class="section-eyebrow">Architecture</span>
      <h2>Engineered for Speed, Safety &amp; AI</h2>
      <p>Built from the ground up in Rust 2024 with continuous libFuzzer chaos testing and zero unsafe shortcuts.</p>
    </div>

    <div class="bento-grid">
      <div class="bento-card wide">
        <div class="bento-icon">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polygon points="13 2 3 14 12 14 11 22 21 10 12 10 13 2"/></svg>
        </div>
        <h3>Zero-Alloc SIMD Search &amp; Range Streaming</h3>
        <p>Pre-computed section caches and <code>memchr</code> SIMD scanning deliver sub-millisecond full-text and bounded regex search. Stream remote books over HTTP Range requests with <code>ByteSource</code> and LRU-budgeted <code>BookPool</code>.</p>
        <div class="bento-tags">
          <span class="tag">SIMD</span><span class="tag">memchr</span><span class="tag">BookPool</span><span class="tag">ByteSource</span><span class="tag">LibraryIndex</span>
        </div>
      </div>

      <div class="bento-card">
        <div class="bento-icon rust">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 8V4H8"/><rect width="16" height="12" x="4" y="8" rx="2"/><path d="M2 14h2m16 0h2M15 13v2m-6-2v2"/></svg>
        </div>
        <h3>18-Tool MCP &amp; RAG Engine</h3>
        <p>Native Model Context Protocol (2024-11-05) stdio &amp; HTTP server with Okapi BM25 ranking, CFI citations, and inline <code>convert_ebook</code>.</p>
        <div class="bento-tags">
          <span class="tag">MCP</span><span class="tag">BM25</span><span class="tag">RAG</span>
        </div>
      </div>

      <div class="bento-card">
        <div class="bento-icon green">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M12 22s8-4 8-10V5l-8-3-8 3v7c0 6 8 10 8 10z"/></svg>
        </div>
        <h3>Hostile-EPUB Sanitizer &amp; LCP</h3>
        <p>Strict XHTML sanitization preserving MathML/SVG, Readium LCP AES-256-CBC decryption, and IDPF/Adobe font de-obfuscation.</p>
        <div class="bento-tags">
          <span class="tag">XSS Guard</span><span class="tag">LCP DRM</span><span class="tag">libFuzzer</span>
        </div>
      </div>

      <div class="bento-card wide">
        <div class="bento-icon">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M4 19.5v-15A2.5 2.5 0 0 1 6.5 2H20v20H6.5a2.5 2.5 0 0 1 0-5H20"/></svg>
        </div>
        <h3>Complete IDPF &amp; Readium CFI, TTS &amp; Sync</h3>
        <p>Canonical Fragment Identifier parsing with full range algebra, ADE 1024-byte page lists, SMIL media overlays, SpeechSynthesis word tokenization, CRDT <code>SyncState</code>, KOReader sync, and OPDS 1.2/2.0 feeds.</p>
        <div class="bento-tags">
          <span class="tag">CFI Algebra</span><span class="tag">SMIL</span><span class="tag">TTS Sync</span><span class="tag">CRDT</span><span class="tag">OPDS 2.0</span>
        </div>
      </div>

      <div class="bento-card">
        <div class="bento-icon rust">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><polyline points="16 18 22 12 16 6"/><polyline points="8 6 2 12 8 18"/></svg>
        </div>
        <h3>Polyglot SDKs</h3>
        <p>Ship everywhere from one Rust core: PyO3 Python wheels, WebAssembly + <code>&lt;ebook-view&gt;</code>, C ABI, and Mozilla UniFFI (Swift/Kotlin).</p>
        <div class="bento-tags">
          <span class="tag">PyO3</span><span class="tag">WASM</span><span class="tag">UniFFI</span>
        </div>
      </div>

      <div class="bento-card wide">
        <div class="bento-icon green">
          <svg width="20" height="20" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 16V8a2 2 0 0 0-1-1.73l-7-4a2 2 0 0 0-2 0l-7 4A2 2 0 0 0 3 8v8a2 2 0 0 0 1 1.73l7 4a2 2 0 0 0 2 0l7-4A2 2 0 0 0 21 16z"/></svg>
        </div>
        <h3>Clean-Room KFX &amp; Zero-Dep PDF 1.4 Writers</h3>
        <p>Compile directly to Amazon Ion 1.0 <code>CONT</code> v2 KFX without Kindle Previewer, or export clean two-pass PDF 1.4 documents without Chromium WebEngine overhead.</p>
        <div class="bento-tags">
          <span class="tag">KFX Ion 1.0</span><span class="tag">PDF 1.4</span><span class="tag">EPUB 3 Optimizer</span><span class="tag">TransformPipeline</span>
        </div>
      </div>
    </div>
  </section>

  <section class="section container" id="benchmarks">
    <div class="section-head">
      <span class="section-eyebrow">Empirical Benchmarks</span>
      <h2>Orders of Magnitude Faster than Calibre</h2>
      <p>3-run median CLI wall-clock timings on <em>Alice in Wonderland</em> and <em>Jumbo Comics 099</em> (Windows 11 / AMD Ryzen 9 / PCIe 4.0 NVMe).</p>
    </div>

    <div class="bench-card">
      <div class="bench-toolbar">
        <div class="bench-toggle" role="tablist">
          <button type="button" class="active" data-bench="v24">v${VERSION} CLI Parse &amp; Convert</button>
          <button type="button" data-bench="export">Full Export Matrix vs Calibre</button>
        </div>
        <div class="bench-legend">
          <span><i class="legend-dot rs"></i>ebook-rs</span>
          <span><i class="legend-dot cal"></i>Calibre</span>
        </div>
      </div>
      <div class="bench-rows" id="bench-rows"></div>
      <div style="margin-top:1.35rem;text-align:right">
        <a href="${BASE}/benchmarks/conversion/" style="font-size:0.86rem;font-weight:600">View complete 30+ format benchmark tables →</a>
      </div>
    </div>
  </section>

  <section class="section container" id="code">
    <div class="section-head">
      <span class="section-eyebrow">Developer Experience</span>
      <h2>Two Lines to Open Any Book</h2>
      <p>Idiomatic APIs across Rust, Python, TypeScript/WASM, CLI, and MCP clients.</p>
    </div>

    <div class="tabs">
      <div class="tabs-bar">
        <button type="button" class="tab-btn active">Rust</button>
        <button type="button" class="tab-btn">Python</button>
        <button type="button" class="tab-btn">WASM / TS</button>
        <button type="button" class="tab-btn">MCP Config</button>
        <button type="button" class="tab-btn">CLI</button>
      </div>
      <div class="tab-panel active">${rustSample}</div>
      <div class="tab-panel">${pythonSample}</div>
      <div class="tab-panel">${wasmSample}</div>
      <div class="tab-panel">${mcpSample}</div>
      <div class="tab-panel">${cliSample}</div>
    </div>
  </section>

  <section class="section container" id="formats">
    <div class="section-head">
      <span class="section-eyebrow">Format Coverage</span>
      <h2>30 Input &amp; 28 Output Formats</h2>
      <p>Native pure-Rust parsers and exporters with automatic magic-byte detection and full bidirectional round-trips.</p>
    </div>

    <div class="formats-grid">
      <div class="format-group">
        <h4>E-Readers</h4>
        <div class="format-chips">
          <span class="format-chip">EPUB 2</span><span class="format-chip">EPUB 3</span>
          <span class="format-chip">KEPUB</span><span class="format-chip">KFX</span>
          <span class="format-chip">AZW3</span><span class="format-chip">MOBI</span>
          <span class="format-chip">FB2</span><span class="format-chip">LIT</span>
        </div>
      </div>
      <div class="format-group">
        <h4>Office &amp; Print</h4>
        <div class="format-chips">
          <span class="format-chip">PDF</span><span class="format-chip">DOCX</span>
          <span class="format-chip">ODT</span><span class="format-chip">RTF</span>
          <span class="format-chip">PPTX</span><span class="format-chip">HTML</span>
          <span class="format-chip">HTMLZ</span>
        </div>
      </div>
      <div class="format-group">
        <h4>Markup &amp; Source</h4>
        <div class="format-chips">
          <span class="format-chip">Markdown</span><span class="format-chip">Typst</span>
          <span class="format-chip">LaTeX</span><span class="format-chip">AsciiDoc</span>
          <span class="format-chip">Org</span><span class="format-chip">reST</span>
          <span class="format-chip">TXT</span><span class="format-chip">TXTZ</span>
        </div>
      </div>
      <div class="format-group">
        <h4>Archives &amp; Legacy</h4>
        <div class="format-chips">
          <span class="format-chip">CBZ</span><span class="format-chip">PDB</span>
          <span class="format-chip">PMLZ</span><span class="format-chip">RB</span>
          <span class="format-chip">TCR</span><span class="format-chip">OEB</span>
          <span class="format-chip">ZIP</span>
        </div>
      </div>
    </div>
  </section>
</main>
${renderFooter()}
${renderSearchModal()}
<script src="${BASE}/assets/app.js" defer></script>
</body>
</html>`;
}

// ── Documentation Page Shell ──
function renderDocPage({ slug, section, title, description, html, headings, prev, next }) {
  let activeNav = 'docs';
  if (slug.startsWith('formats/')) activeNav = 'formats';
  else if (slug.startsWith('benchmarks/')) activeNav = 'bench';
  else if (slug.startsWith('mcp/')) activeNav = 'mcp';
  else if (slug.startsWith('api/')) activeNav = 'api';

  const sidebarHtml = SIDEBAR.map((g) => `
    <div class="sidebar-group">
      <div class="sidebar-group-title">${escapeHtml(g.label)}</div>
      ${g.items.map((it) => `<a class="sidebar-link${it.slug === slug ? ' active' : ''}" href="${BASE}/${it.slug}/">${escapeHtml(it.label)}</a>`).join('')}
    </div>
  `).join('');

  const tocHtml = headings.length > 0
    ? `<aside class="docs-toc" aria-label="On this page">
        <div class="toc-title">On this page</div>
        ${headings.map((h) => `<a class="toc-link depth-${h.depth}" href="#${h.id}">${escapeHtml(h.text)}</a>`).join('')}
      </aside>`
    : '<aside class="docs-toc"></aside>';

  const prevHtml = prev
    ? `<a class="page-nav prev" href="${BASE}/${prev.slug}/"><small>← Previous</small><span>${escapeHtml(prev.label)}</span></a>`
    : '<div></div>';
  const nextHtml = next
    ? `<a class="page-nav next" href="${BASE}/${next.slug}/"><small>Next →</small><span>${escapeHtml(next.label)}</span></a>`
    : '';

  return `${renderHead({ title: `${title} — ebook-rs Docs`, description: description || `${title} documentation for ebook-rs.` })}
<body>
${renderTopbar(activeNav)}
<div class="docs-layout">
  <aside class="docs-sidebar" id="docs-sidebar" aria-label="Documentation sidebar">
    ${sidebarHtml}
  </aside>
  <main class="docs-main">
    <article class="docs-article">
      <div class="docs-breadcrumb">
        <a href="${BASE}/">Home</a>
        <span>/</span>
        <span>${escapeHtml(section)}</span>
      </div>
      <h1 class="docs-title">${escapeHtml(title)}</h1>
      ${description ? `<p class="docs-desc">${escapeHtml(description)}</p>` : ''}
      <div class="prose">${html}</div>
      <nav class="docs-pagination" aria-label="Page pagination">
        ${prevHtml}
        ${nextHtml}
      </nav>
    </article>
  </main>
  ${tocHtml}
</div>
${renderFooter()}
${renderSearchModal()}
<script src="${BASE}/assets/app.js" defer></script>
</body>
</html>`;
}

// ── Build Pipeline ──
function build() {
  const t0 = performance.now();
  fs.rmSync(DIST_DIR, { recursive: true, force: true });
  fs.mkdirSync(path.join(DIST_DIR, 'assets'), { recursive: true });

  // Copy static assets
  fs.copyFileSync(path.join(ROOT, 'src', 'style.css'), path.join(DIST_DIR, 'assets', 'style.css'));
  fs.copyFileSync(path.join(ROOT, 'src', 'app.js'), path.join(DIST_DIR, 'assets', 'app.js'));
  fs.copyFileSync(path.join(ROOT, 'src', 'assets', 'logo.svg'), path.join(DIST_DIR, 'assets', 'logo.svg'));

  // Landing page
  fs.writeFileSync(path.join(DIST_DIR, 'index.html'), renderLandingPage(), 'utf8');

  // .nojekyll for GitHub Pages
  fs.writeFileSync(path.join(DIST_DIR, '.nojekyll'), '', 'utf8');

  const searchIndex = [
    {
      title: 'ebook-rs Home',
      section: 'Overview',
      description: 'Pure Rust multi-format eBook engine with 30 input and 28 output formats, benchmarks, interactive demo, and MCP server.',
      headings: 'Interactive Preview Architecture Benchmarks Developer Experience Formats',
      excerpt: 'EPUB KFX MOBI AZW3 FB2 LIT PDF DOCX CBZ SIMD Search Readium CFI LCP RAG BM25 MCP Python WASM UniFFI',
      url: `${BASE}/`,
    },
  ];

  // Render all docs in sidebar order
  for (let i = 0; i < FLAT_PAGES.length; i++) {
    const page = FLAT_PAGES[i];
    const mdPath = path.join(DOCS_DIR, `${page.slug}.md`);
    if (!fs.existsSync(mdPath)) {
      console.warn(`[warn] Missing doc file: ${mdPath}`);
      continue;
    }
    const raw = fs.readFileSync(mdPath, 'utf8');
    const { meta, body } = parseFrontmatter(raw);
    const { html, headings } = renderMarkdown(body);
    const outDir = path.join(DIST_DIR, page.slug);
    fs.mkdirSync(outDir, { recursive: true });

    const rendered = renderDocPage({
      slug: page.slug,
      section: page.section,
      title: meta.title || page.label,
      description: meta.description || '',
      html,
      headings,
      prev: FLAT_PAGES[i - 1] || null,
      next: FLAT_PAGES[i + 1] || null,
    });
    fs.writeFileSync(path.join(outDir, 'index.html'), rendered, 'utf8');

    searchIndex.push({
      title: meta.title || page.label,
      section: page.section,
      description: meta.description || '',
      headings: headings.map((h) => h.text).join(' '),
      excerpt: stripText(body).slice(0, 260),
      url: `${BASE}/${page.slug}/`,
    });
  }

  fs.writeFileSync(path.join(DIST_DIR, 'search-index.json'), JSON.stringify(searchIndex), 'utf8');
  const elapsed = (performance.now() - t0).toFixed(1);
  console.log(`Built ${searchIndex.length} pages + search index into dist/ in ${elapsed} ms (0 npm dependencies).`);
}

function serve() {
  build();
  const MIME = {
    '.html': 'text/html; charset=utf-8',
    '.css': 'text/css; charset=utf-8',
    '.js': 'text/javascript; charset=utf-8',
    '.json': 'application/json; charset=utf-8',
    '.svg': 'image/svg+xml',
    '.png': 'image/png',
    '.jpg': 'image/jpeg',
    '.webp': 'image/webp',
    '.woff2': 'font/woff2',
  };
  const port = Number(process.env.PORT || 4321);
  const server = http.createServer((req, res) => {
    const reqUrl = (req.url || '/').split('?')[0];
    if (BASE && reqUrl === '/') {
      res.writeHead(302, { Location: `${BASE}/` });
      res.end();
      return;
    }
    const rel = BASE && reqUrl.startsWith(BASE) ? reqUrl.slice(BASE.length) : reqUrl;
    let filePath = path.join(DIST_DIR, rel);
    if (fs.existsSync(filePath) && fs.statSync(filePath).isDirectory()) {
      filePath = path.join(filePath, 'index.html');
    }
    if (!fs.existsSync(filePath) || !path.resolve(filePath).startsWith(DIST_DIR)) {
      res.writeHead(404, { 'Content-Type': 'text/plain; charset=utf-8' });
      res.end('Not found');
      return;
    }
    const ext = path.extname(filePath).toLowerCase();
    res.writeHead(200, { 'Content-Type': MIME[ext] || 'application/octet-stream' });
    fs.createReadStream(filePath).pipe(res);
  });
  server.listen(port, () => {
    console.log(`Preview server running at http://localhost:${port}${BASE}/`);
  });
}

if (process.argv.includes('--serve')) serve();
else build();
