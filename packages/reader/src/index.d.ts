export interface EbookThemeOptions {
    theme?: 'light' | 'dark' | 'sepia' | 'high_contrast';
    fontSizePct?: number;
    lineHeight?: number;
    bionicReading?: boolean;
}

export interface OverlayerOptions {
    color?: string;
    style?: 'highlight' | 'underline' | 'squiggly' | 'outline';
}

export class Overlayer {
    readonly element: SVGSVGElement;
    add(
        key: string,
        range: Range,
        draw?: ((rects: DOMRect[], options: OverlayerOptions) => SVGElement) | null,
        options?: OverlayerOptions
    ): void;
    remove(key: string): void;
    clear(): void;
    redraw(): void;
}

export class EbookView extends HTMLElement {
    overlayer: Overlayer;
    open(bookOrBytes: unknown, opts?: { WasmBook?: unknown }): Promise<void>;
    setTheme(nextTheme?: EbookThemeOptions): Promise<void>;
    setFlow(flow: 'paginated' | 'scrolled'): Promise<void>;
    goTo(target: number | string): Promise<void>;
    goToSection(index: number): Promise<void>;
    next(): void;
    prev(): void;
    addAnnotation(key: string, options?: OverlayerOptions): void;
    removeAnnotation(key: string): void;
    getXRay(maxEntities?: number): { total_entities: number; entities: unknown[] };
}
