const SVG_NS = 'http://www.w3.org/2000/svg';

/**
 * Lightweight SVG Overlayer for rendering highlights, underlines, squigglies,
 * and outlines on top of DOM Ranges inside an `<ebook-view>` iframe/document.
 */
export class Overlayer {
    constructor() {
        this.element = document.createElementNS(SVG_NS, 'svg');
        Object.assign(this.element.style, {
            position: 'absolute',
            top: '0',
            left: '0',
            width: '100%',
            height: '100%',
            pointerEvents: 'none',
            zIndex: '10',
        });
        this.items = new Map();
    }

    /**
     * Add or replace an annotation overlay for `key` covering `range`.
     * @param {string} key
     * @param {Range} range
     * @param {(rects: DOMRect[], options: object) => SVGElement} [draw]
     * @param {{ color?: string, style?: 'highlight'|'underline'|'squiggly'|'outline' }} [options]
     */
    add(key, range, draw = null, options = {}) {
        this.remove(key);
        const doc = range.startContainer.ownerDocument;
        const win = doc?.defaultView;
        const scrollX = win?.scrollX || 0;
        const scrollY = win?.scrollY || 0;
        const rects = Array.from(range.getClientRects()).map((r) => ({
            left: r.left + scrollX,
            top: r.top + scrollY,
            width: r.width,
            height: r.height,
        }));
        const group = draw
            ? draw(rects, options)
            : Overlayer.drawDefault(rects, options);
        group.dataset.overlayKey = key;
        this.element.appendChild(group);
        this.items.set(key, { range, draw, options, group });
    }

    remove(key) {
        const existing = this.items.get(key);
        if (existing) {
            existing.group.remove();
            this.items.delete(key);
        }
    }

    clear() {
        this.element.replaceChildren();
        this.items.clear();
    }

    redraw() {
        const snapshot = Array.from(this.items.entries());
        for (const [key, item] of snapshot) {
            this.add(key, item.range, item.draw, item.options);
        }
    }

    static drawDefault(rects, options = {}) {
        const kind = options.style || 'highlight';
        const color = options.color || 'rgba(255, 235, 59, 0.45)';
        const g = document.createElementNS(SVG_NS, 'g');
        for (const r of rects) {
            if (kind === 'underline') {
                const line = document.createElementNS(SVG_NS, 'line');
                line.setAttribute('x1', String(r.left));
                line.setAttribute('x2', String(r.left + r.width));
                line.setAttribute('y1', String(r.top + r.height - 1));
                line.setAttribute('y2', String(r.top + r.height - 1));
                line.setAttribute('stroke', color);
                line.setAttribute('stroke-width', '2');
                g.appendChild(line);
            } else if (kind === 'squiggly') {
                const path = document.createElementNS(SVG_NS, 'path');
                const y = r.top + r.height - 2;
                let d = `M ${r.left} ${y}`;
                for (let x = r.left; x < r.left + r.width; x += 6) {
                    d += ` q 1.5 -2 3 0 t 3 0`;
                }
                path.setAttribute('d', d);
                path.setAttribute('fill', 'none');
                path.setAttribute('stroke', color);
                path.setAttribute('stroke-width', '1.5');
                g.appendChild(path);
            } else if (kind === 'outline') {
                const rect = document.createElementNS(SVG_NS, 'rect');
                rect.setAttribute('x', String(r.left));
                rect.setAttribute('y', String(r.top));
                rect.setAttribute('width', String(r.width));
                rect.setAttribute('height', String(r.height));
                rect.setAttribute('fill', 'none');
                rect.setAttribute('stroke', color);
                rect.setAttribute('stroke-width', '1.5');
                g.appendChild(rect);
            } else {
                const rect = document.createElementNS(SVG_NS, 'rect');
                rect.setAttribute('x', String(r.left));
                rect.setAttribute('y', String(r.top));
                rect.setAttribute('width', String(r.width));
                rect.setAttribute('height', String(r.height));
                rect.setAttribute('fill', color);
                rect.setAttribute('rx', '2');
                g.appendChild(rect);
            }
        }
        return g;
    }
}
