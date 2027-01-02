/* ebook-rs Documentation & Landing Page — Zero-Dependency Client Script */
(() => {
  const BASE = document.documentElement.dataset.base || '/ebook-rs';

  // ── 1. Theme Toggle ──
  const themeBtn = document.getElementById('theme-toggle');
  const applyTheme = (theme) => {
    document.documentElement.dataset.theme = theme;
    try { localStorage.setItem('ebook-rs-theme', theme); } catch {}
    if (themeBtn) {
      themeBtn.setAttribute('aria-label', theme === 'dark' ? 'Switch to light theme' : 'Switch to dark theme');
      themeBtn.innerHTML = theme === 'dark'
        ? '<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><circle cx="12" cy="12" r="4"/><path d="M12 2v2m0 16v2M4.93 4.93l1.41 1.41m11.32 11.32 1.41 1.41M2 12h2m16 0h2M6.34 17.66l-1.41 1.41M19.07 4.93l-1.41 1.41"/></svg>'
        : '<svg width="17" height="17" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round"><path d="M21 12.79A9 9 0 1 1 11.21 3 7 7 0 0 0 21 12.79z"/></svg>';
    }
  };
  const saved = (() => { try { return localStorage.getItem('ebook-rs-theme'); } catch { return null; } })();
  applyTheme(saved === 'light' ? 'light' : 'dark');
  if (themeBtn) {
    themeBtn.addEventListener('click', () => {
      applyTheme(document.documentElement.dataset.theme === 'dark' ? 'light' : 'dark');
    });
  }

  // ── 2. Mobile Sidebar Drawer ──
  const menuBtn = document.getElementById('mobile-menu-btn');
  const sidebar = document.getElementById('docs-sidebar');
  if (menuBtn && sidebar) {
    menuBtn.addEventListener('click', () => sidebar.classList.toggle('open'));
    document.addEventListener('click', (e) => {
      if (sidebar.classList.contains('open') && !sidebar.contains(e.target) && !menuBtn.contains(e.target)) {
        sidebar.classList.remove('open');
      }
    });
  }

  // ── 3. Interactive Tabs (Docs & Code Examples) ──
  document.querySelectorAll('.tabs').forEach((group) => {
    const btns = group.querySelectorAll(':scope > .tabs-bar > .tab-btn');
    const panels = group.querySelectorAll(':scope > .tab-panel');
    btns.forEach((btn, idx) => {
      btn.addEventListener('click', () => {
        btns.forEach((b) => b.classList.remove('active'));
        panels.forEach((p) => p.classList.remove('active'));
        btn.classList.add('active');
        if (panels[idx]) panels[idx].classList.add('active');
      });
    });
  });

  // ── 4. Copy-to-Clipboard for Code Blocks ──
  document.querySelectorAll('.copy-btn').forEach((btn) => {
    btn.addEventListener('click', async () => {
      const code = btn.closest('.code-block')?.querySelector('code')?.textContent || '';
      try {
        await navigator.clipboard.writeText(code);
        const orig = btn.textContent;
        btn.textContent = 'Copied';
        setTimeout(() => { btn.textContent = orig; }, 1400);
      } catch {
        btn.textContent = 'Copy';
      }
    });
  });

  // ── 5. Landing Install Switcher ──
  const installCmds = {
    cargo: 'cargo add ebook-rs',
    cli: 'cargo install ebook-rs',
    python: 'pip install ebook-rs',
    wasm: 'npm install @svstark/ebook-rs',
  };
  const installCmdEl = document.getElementById('install-cmd');
  const installCopy = document.getElementById('install-copy');
  let activeInstall = 'cargo';
  document.querySelectorAll('.install-tab').forEach((tab) => {
    tab.addEventListener('click', () => {
      document.querySelectorAll('.install-tab').forEach((t) => t.classList.remove('active'));
      tab.classList.add('active');
      activeInstall = tab.dataset.install || 'cargo';
      if (installCmdEl) installCmdEl.textContent = installCmds[activeInstall];
    });
  });
  if (installCopy) {
    installCopy.addEventListener('click', async () => {
      try {
        await navigator.clipboard.writeText(installCmds[activeInstall]);
        installCopy.textContent = 'Copied';
        setTimeout(() => { installCopy.textContent = 'Copy'; }, 1400);
      } catch {}
    });
  }

  // ── 6. Landing Interactive Reader Demo ──
  const demoFormats = {
    epub3: { file: 'samples/alice-in-wonderland.epub', size: '933 KB', parse: '144.9 ms', sections: '15', assets: '37' },
    azw3: { file: 'samples/alice-in-wonderland.azw3', size: '1,007 KB', parse: '153.4 ms', sections: '14', assets: '38' },
    kfx: { file: 'samples/alice-in-wonderland.kfx', size: '1,107 KB', parse: '164.8 ms', sections: '16', assets: '38' },
    fb2: { file: 'samples/alice-in-wonderland.fb2', size: '1,333 KB', parse: '166.5 ms', sections: '15', assets: '37' },
    docx: { file: 'samples/alice-in-wonderland.docx', size: '924 KB', parse: '149.3 ms', sections: '13', assets: '37' },
    cbz: { file: 'samples/jumbo-comics-099.cbz', size: '20,949 KB', parse: '191.3 ms', sections: '52', assets: '52' },
  };
  const demoChapters = [
    {
      title: 'Chapter I: Down the Rabbit-Hole',
      cfi: 'epubcfi(/6/2[chapter1]!/4/2/4:0)',
      text: "Alice was beginning to get very tired of sitting by her sister on the bank, and of having nothing to do: once or twice she had peeped into the book her sister was reading, but it had no pictures or conversations in it, 'and what is the use of a book,' thought Alice 'without pictures or conversations?'\n\nSo she was considering in her own mind whether the pleasure of making a daisy-chain would be worth the trouble of getting up and picking the daisies, when suddenly a White Rabbit with pink eyes ran close by her.",
    },
    {
      title: 'Chapter II: The Pool of Tears',
      cfi: 'epubcfi(/6/4[chapter2]!/4/2/2:0)',
      text: "'Curiouser and curiouser!' cried Alice (she was so much surprised, that for the moment she quite forgot how to speak good English); 'now I'm opening out like the largest telescope that ever was! Good-bye, feet!'\n\nJust then her head struck against the roof of the hall: in fact she was now more than nine feet high, and she at once took up the little golden key and hurried off to the garden door.",
    },
    {
      title: 'Chapter III: A Caucus-Race',
      cfi: 'epubcfi(/6/6[chapter3]!/4/2/2:0)',
      text: "They were indeed a queer-looking party that assembled on the bank—the birds with draggled feathers, the animals with their fur clinging close to them, and all dripping wet, cross, and uncomfortable.\n\nThe first question of course was, how to get dry again: they had a consultation about this, and after a few minutes it seemed quite natural to Alice to find herself talking familiarly with them.",
    },
  ];

  const escapeHtml = (s) => s.replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  let curChapter = 0;
  const demoProse = document.getElementById('demo-prose');
  const demoCfi = document.getElementById('demo-cfi');
  const demoStats = document.getElementById('demo-stats');
  const demoSearch = document.getElementById('demo-search-input');

  const renderDemo = () => {
    if (!demoProse) return;
    const ch = demoChapters[curChapter];
    const query = (demoSearch?.value || '').trim();
    const safeTitle = escapeHtml(ch.title);
    const paras = ch.text.split('\n\n').map((p) => {
      let html = escapeHtml(p);
      let count = 0;
      if (query.length >= 2) {
        const re = new RegExp(`(${query.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')})`, 'gi');
        html = html.replace(re, (m) => { count++; return `<mark>${m}</mark>`; });
      }
      return { html, count };
    });
    const totalMatches = paras.reduce((a, b) => a + b.count, 0);
    demoProse.innerHTML = `<h3>${safeTitle}</h3>` + paras.map((p) => `<p>${p.html}</p>`).join('');
    if (demoCfi) demoCfi.textContent = `CFI: ${ch.cfi}`;
    if (demoStats) {
      demoStats.textContent = query.length >= 2
        ? `SIMD Search: 0.42 ms · ${totalMatches} match${totalMatches === 1 ? '' : 'es'}`
        : `Zero-Alloc Index Ready · 0.59 ms`;
    }
  };

  document.querySelectorAll('.demo-pill').forEach((pill) => {
    pill.addEventListener('click', () => {
      document.querySelectorAll('.demo-pill').forEach((p) => p.classList.remove('active'));
      pill.classList.add('active');
      const d = demoFormats[pill.dataset.format];
      if (!d) return;
      const setText = (id, v) => { const el = document.getElementById(id); if (el) el.textContent = v; };
      setText('demo-filename', d.file);
      setText('meta-size', d.size);
      setText('meta-parse', d.parse);
      setText('meta-sections', d.sections);
      setText('meta-assets', d.assets);
    });
  });

  document.querySelectorAll('.demo-toc-item').forEach((item, idx) => {
    item.addEventListener('click', () => {
      document.querySelectorAll('.demo-toc-item').forEach((i) => i.classList.remove('active'));
      item.classList.add('active');
      curChapter = idx;
      renderDemo();
    });
  });

  if (demoSearch) {
    demoSearch.addEventListener('input', renderDemo);
  }
  renderDemo();

  // ── 7. Landing Benchmark Chart Switcher ──
  const benchDatasets = {
    v24: [
      { name: 'TXT → EPUB', note: '140 KB', rs: 0.15, cal: 2.91, speedup: '19.4×' },
      { name: 'LIT → EPUB', note: '947 KB', rs: 0.17, cal: 2.96, speedup: '17.9×' },
      { name: 'KFX Parse JSON', note: '1,107 KB', rs: 0.16, cal: 2.74, speedup: '16.7×' },
      { name: 'AZW3 → EPUB', note: '1,007 KB', rs: 0.19, cal: 2.91, speedup: '15.0×' },
      { name: 'DOCX → EPUB', note: '924 KB', rs: 0.18, cal: 2.61, speedup: '14.7×' },
      { name: 'FB2 → EPUB', note: '1,333 KB', rs: 0.20, cal: 2.59, speedup: '12.8×' },
      { name: 'MOBI → EPUB', note: '4,451 KB', rs: 0.32, cal: 3.54, speedup: '10.9×' },
    ],
    export: [
      { name: 'EPUB → KFX', note: 'Ion 1.0 CONT v2', rs: 0.31, cal: 60.99, speedup: '~195×' },
      { name: 'EPUB → PDF', note: 'Zero-dep PDF 1.4', rs: 0.26, cal: 15.62, speedup: '60.3×' },
      { name: 'CBZ → EPUB', note: '21 MB comic', rs: 0.83, cal: 12.87, speedup: '15.5×' },
      { name: 'EPUB → TXTZ', note: 'Calibre package', rs: 0.16, cal: 1.92, speedup: '11.7×' },
      { name: 'EPUB → RB', note: 'Rocket eBook', rs: 0.23, cal: 2.65, speedup: '11.5×' },
      { name: 'EPUB → RTF', note: 'Unicode + pict', rs: 0.25, cal: 2.41, speedup: '9.8×' },
      { name: 'EPUB → MOBI', note: 'PalmDOC LZ77', rs: 0.36, cal: 2.64, speedup: '7.3×' },
    ],
  };

  const benchContainer = document.getElementById('bench-rows');
  const renderBench = (key) => {
    if (!benchContainer) return;
    const rows = benchDatasets[key] || benchDatasets.v24;
    const maxCal = Math.max(...rows.map((r) => r.cal));
    benchContainer.innerHTML = rows.map((r) => {
      const rsPct = Math.max(1.8, (r.rs / maxCal) * 100).toFixed(1);
      const calPct = Math.max(3, (r.cal / maxCal) * 100).toFixed(1);
      return `
        <div class="bench-row">
          <div class="bench-name">${escapeHtml(r.name)}<small>${escapeHtml(r.note)}</small></div>
          <div class="bench-bars">
            <div class="bar-track">
              <div class="bar rs" style="width:${rsPct}%"></div>
              <span class="bar-val rs">${r.rs.toFixed(2)}s</span>
            </div>
            <div class="bar-track">
              <div class="bar cal" style="width:${calPct}%"></div>
              <span class="bar-val">${r.cal.toFixed(2)}s</span>
            </div>
          </div>
          <div class="speedup-badge">${escapeHtml(r.speedup)} faster</div>
        </div>
      `;
    }).join('');
  };

  document.querySelectorAll('.bench-toggle button').forEach((btn) => {
    btn.addEventListener('click', () => {
      document.querySelectorAll('.bench-toggle button').forEach((b) => b.classList.remove('active'));
      btn.classList.add('active');
      renderBench(btn.dataset.bench);
    });
  });
  renderBench('v24');

  // ── 8. Right TOC ScrollSpy ──
  const tocLinks = Array.from(document.querySelectorAll('.toc-link'));
  if (tocLinks.length > 0 && 'IntersectionObserver' in window) {
    const headings = tocLinks.map((a) => document.getElementById(a.getAttribute('href').slice(1))).filter(Boolean);
    const observer = new IntersectionObserver((entries) => {
      entries.forEach((entry) => {
        if (entry.isIntersecting) {
          tocLinks.forEach((a) => a.classList.remove('active'));
          const active = tocLinks.find((a) => a.getAttribute('href') === `#${entry.target.id}`);
          if (active) active.classList.add('active');
        }
      });
    }, { rootMargin: '-80px 0px -70% 0px' });
    headings.forEach((h) => observer.observe(h));
  }

  // ── 9. Instant Search Modal (Cmd+K / Ctrl+K / /) ──
  const modal = document.getElementById('search-modal-backdrop');
  const modalInput = document.getElementById('search-modal-input');
  const resultsEl = document.getElementById('search-results');
  const openBtn = document.getElementById('open-search-btn');
  let searchIndex = null;
  let selectedIdx = 0;

  const loadIndex = async () => {
    if (searchIndex) return searchIndex;
    try {
      const res = await fetch(`${BASE}/search-index.json`);
      if (res.ok) searchIndex = await res.json();
    } catch {}
    return searchIndex || [];
  };

  const openSearch = async () => {
    if (!modal || !modalInput) return;
    modal.classList.add('open');
    modalInput.value = '';
    modalInput.focus();
    const data = await loadIndex();
    renderResults(data.slice(0, 8), '');
  };

  const closeSearch = () => {
    if (modal) modal.classList.remove('open');
  };

  const renderResults = (items, query) => {
    if (!resultsEl) return;
    selectedIdx = 0;
    if (items.length === 0) {
      resultsEl.innerHTML = `<div class="search-empty">No pages found for "${escapeHtml(query)}".</div>`;
      return;
    }
    resultsEl.innerHTML = items.map((item, idx) => `
      <a href="${escapeHtml(item.url)}" class="search-result-item${idx === 0 ? ' selected' : ''}">
        <div class="search-result-title">
          <span>${escapeHtml(item.title)}</span>
          <span class="search-result-section">${escapeHtml(item.section)}</span>
        </div>
        <div class="search-result-excerpt">${escapeHtml(item.description || item.excerpt)}</div>
      </a>
    `).join('');
  };

  if (openBtn) openBtn.addEventListener('click', openSearch);
  if (modal) {
    modal.addEventListener('click', (e) => {
      if (e.target === modal) closeSearch();
    });
  }

  document.addEventListener('keydown', (e) => {
    if ((e.metaKey || e.ctrlKey) && e.key.toLowerCase() === 'k') {
      e.preventDefault();
      if (modal?.classList.contains('open')) closeSearch();
      else openSearch();
    } else if (e.key === 'Escape' && modal?.classList.contains('open')) {
      closeSearch();
    } else if (e.key === '/' && !modal?.classList.contains('open') && !['INPUT', 'TEXTAREA'].includes(document.activeElement?.tagName)) {
      e.preventDefault();
      openSearch();
    }
  });

  if (modalInput) {
    modalInput.addEventListener('input', async () => {
      const q = modalInput.value.trim().toLowerCase();
      const data = await loadIndex();
      if (!q) {
        renderResults(data.slice(0, 8), '');
        return;
      }
      const scored = data.map((item) => {
        let score = 0;
        if (item.title.toLowerCase().includes(q)) score += 10;
        if (item.section.toLowerCase().includes(q)) score += 4;
        if ((item.description || '').toLowerCase().includes(q)) score += 5;
        if ((item.headings || '').toLowerCase().includes(q)) score += 3;
        if ((item.excerpt || '').toLowerCase().includes(q)) score += 1;
        return { item, score };
      }).filter((x) => x.score > 0).sort((a, b) => b.score - a.score).slice(0, 12);
      renderResults(scored.map((x) => x.item), q);
    });

    modalInput.addEventListener('keydown', (e) => {
      const items = Array.from(resultsEl?.querySelectorAll('.search-result-item') || []);
      if (items.length === 0) return;
      if (e.key === 'ArrowDown') {
        e.preventDefault();
        items[selectedIdx]?.classList.remove('selected');
        selectedIdx = (selectedIdx + 1) % items.length;
        items[selectedIdx]?.classList.add('selected');
        items[selectedIdx]?.scrollIntoView({ block: 'nearest' });
      } else if (e.key === 'ArrowUp') {
        e.preventDefault();
        items[selectedIdx]?.classList.remove('selected');
        selectedIdx = (selectedIdx - 1 + items.length) % items.length;
        items[selectedIdx]?.classList.add('selected');
        items[selectedIdx]?.scrollIntoView({ block: 'nearest' });
      } else if (e.key === 'Enter') {
        e.preventDefault();
        const href = items[selectedIdx]?.getAttribute('href');
        if (href) window.location.href = href;
      }
    });
  }
})();
