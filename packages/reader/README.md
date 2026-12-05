# `@svstark/ebook-rs-reader`

Drop-in `<ebook-view>` Custom Element and SVG `Overlayer` powered by `ebook-rs` WASM (`WasmBook`).

## Usage

```html
<script type="module">
  import init, { WasmBook } from '@svstark/ebook-rs';
  import '@svstark/ebook-rs-reader';

  await init();
  const bytes = new Uint8Array(await (await fetch('/book.epub')).arrayBuffer());
  const view = document.querySelector('ebook-view');
  view.addEventListener('relocate', (e) => console.log(e.detail.locator));
  await view.open(bytes, { WasmBook });
  await view.setTheme({ theme: 'dark', bionicReading: true });
</script>
<ebook-view style="width: 100%; height: 100vh; display: block;"></ebook-view>
```
