import { Overlayer } from './overlayer.js';

/**
 * Drop-in `<ebook-view>` Custom Element powered by `ebook-rs` WASM (`WasmBook`).
 * Supports paginated multi-column & scrolled reading, FXL dual-page spreads,
 * dark/sepia/high-contrast Readium CSS themes, SVG Overlayer annotations,
 * Readium Locators (`relocate` event), and offline X-Ray.
 */
export class EbookView extends HTMLElement {
    constructor() {
        super();
        this.attachShadow({ mode: 'open' });
        this.book = null;
        this.spine = [];
        this.toc = [];
        this.sectionIndex = 0;
        this.pageIndex = 0;
        this.pageCount = 1;
        this.flow = 'paginated';
        this.spread = 'auto';
        this.theme = {
            theme: 'light',
            fontSizePct: 100,
            lineHeight: 1.6,
            bionicReading: false,
        };
        this.overlayer = new Overlayer();
        this.annotations = new Map();

        this.container = document.createElement('div');
        Object.assign(this.container.style, {
            position: 'relative',
            width: '100%',
            height: '100%',
            overflow: 'hidden',
        });

        this.iframe = document.createElement('iframe');
        Object.assign(this.iframe.style, {
            width: '100%',
            height: '100%',
            border: 'none',
            display: 'block',
        });
        this.iframe.setAttribute('sandbox', 'allow-same-origin');

        this.container.appendChild(this.iframe);
        this.shadowRoot.appendChild(this.container);
    }

    /**
     * Open a `WasmBook` instance or raw `Uint8Array` (when `WasmBookClass` is passed).
     * @param {object|Uint8Array} bookOrBytes
     * @param {{ WasmBook?: any }} [opts]
     */
    async open(bookOrBytes, opts = {}) {
        if (bookOrBytes instanceof Uint8Array) {
            if (!opts.WasmBook) {
                throw new Error('Pass { WasmBook } constructor when opening raw bytes');
            }
            this.book = new opts.WasmBook(bookOrBytes);
        } else {
            this.book = bookOrBytes;
        }
        this.spine = JSON.parse(this.book.get_spine_json());
        this.toc = JSON.parse(this.book.get_toc_json());
        this.dispatchEvent(
            new CustomEvent('load', {
                detail: {
                    metadata: JSON.parse(this.book.get_metadata_json()),
                    toc: this.toc,
                    spine: this.spine,
                    adePageCount: this.book.get_ade_page_count(),
                },
            })
        );
        await this.goToSection(0);
    }

    setTheme(nextTheme = {}) {
        this.theme = { ...this.theme, ...nextTheme };
        if (this.book) {
            return this.goToSection(this.sectionIndex);
        }
        return Promise.resolve();
    }

    setFlow(flow) {
        this.flow = flow === 'scrolled' ? 'scrolled' : 'paginated';
        if (this.book) {
            return this.goToSection(this.sectionIndex);
        }
        return Promise.resolve();
    }

    async goTo(target) {
        if (!this.book) return;
        if (typeof target === 'number') {
            return this.goToSection(target);
        }
        if (typeof target === 'string') {
            if (target.startsWith('epubcfi(')) {
                const idx = this.book.cfi_to_spine_index(target);
                return this.goToSection(idx);
            }
            const clean = target.split('#')[0].toLowerCase();
            const matchIdx = this.spine.findIndex(
                (s) => s.href?.toLowerCase().endsWith(clean) || s.full_path?.toLowerCase().endsWith(clean)
            );
            if (matchIdx >= 0) {
                return this.goToSection(matchIdx);
            }
        }
    }

    async goToSection(index) {
        if (!this.book || !this.spine.length) return;
        this.sectionIndex = Math.max(0, Math.min(index, this.spine.length - 1));
        const html = this.book.render_sanitized_section(
            this.sectionIndex,
            this.theme.theme,
            this.theme.fontSizePct,
            this.theme.lineHeight,
            Boolean(this.theme.bionicReading)
        );
        return new Promise((resolve) => {
            this.iframe.onload = () => {
                const doc = this.iframe.contentDocument;
                if (doc?.body) {
                    if (this.flow === 'paginated') {
                        const w = this.container.clientWidth || 800;
                        const h = this.container.clientHeight || 600;
                        doc.documentElement.style.height = `${h}px`;
                        doc.documentElement.style.overflow = 'hidden';
                        doc.body.style.height = `${h}px`;
                        doc.body.style.columnWidth = `${w}px`;
                        doc.body.style.columnGap = '0px';
                        doc.body.style.margin = '0';
                        this.pageCount = Math.max(1, Math.ceil(doc.body.scrollWidth / w));
                    } else {
                        this.pageCount = 1;
                    }
                    this.pageIndex = 0;
                    doc.body.appendChild(this.overlayer.element);
                    this.#attachSelectionListener(doc);
                    this.#emitRelocate();
                }
                resolve();
            };
            this.iframe.srcdoc = html;
        });
    }

    next() {
        if (this.flow === 'paginated' && this.pageIndex + 1 < this.pageCount) {
            this.pageIndex += 1;
            this.#scrollPage();
            this.#emitRelocate();
        } else if (this.sectionIndex + 1 < this.spine.length) {
            this.goToSection(this.sectionIndex + 1);
        }
    }

    prev() {
        if (this.flow === 'paginated' && this.pageIndex > 0) {
            this.pageIndex -= 1;
            this.#scrollPage();
            this.#emitRelocate();
        } else if (this.sectionIndex > 0) {
            this.goToSection(this.sectionIndex - 1);
        }
    }

    addAnnotation(key, options = {}) {
        const doc = this.iframe.contentDocument;
        const sel = doc?.getSelection();
        if (sel && sel.rangeCount > 0) {
            const range = sel.getRangeAt(0).cloneRange();
            this.overlayer.add(key, range, null, options);
            this.annotations.set(key, { key, options, text: range.toString() });
        }
    }

    removeAnnotation(key) {
        this.overlayer.remove(key);
        this.annotations.delete(key);
    }

    getXRay(maxEntities = 50) {
        if (!this.book) return { total_entities: 0, entities: [] };
        return JSON.parse(this.book.get_xray_json(maxEntities));
    }

    #scrollPage() {
        const doc = this.iframe.contentDocument;
        if (!doc) return;
        const w = this.container.clientWidth || 800;
        doc.documentElement.scrollTo({ left: this.pageIndex * w, behavior: 'instant' });
    }

    #attachSelectionListener(doc) {
        doc.addEventListener('mouseup', () => {
            const sel = doc.getSelection();
            const text = sel?.toString().trim();
            if (text) {
                this.dispatchEvent(
                    new CustomEvent('selection', {
                        detail: { text, sectionIndex: this.sectionIndex, range: sel.getRangeAt(0) },
                    })
                );
            }
        });
    }

    #emitRelocate() {
        if (!this.book) return;
        const locator = JSON.parse(this.book.to_readium_locator_json(this.sectionIndex, 0));
        const progress = JSON.parse(
            this.book.get_book_progress_json(this.sectionIndex, 0, null)
        );
        this.dispatchEvent(
            new CustomEvent('relocate', {
                detail: {
                    sectionIndex: this.sectionIndex,
                    pageIndex: this.pageIndex,
                    pageCount: this.pageCount,
                    locator,
                    progress,
                },
            })
        );
    }
}

if (typeof customElements !== 'undefined' && !customElements.get('ebook-view')) {
    customElements.define('ebook-view', EbookView);
}
