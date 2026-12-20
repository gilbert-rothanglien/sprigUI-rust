# Building an interactive Sprig Native app

The [image converter](../image-converter) is the working example. Its application builds separately so it can use the compact host without enabling live HTML loading.

## Compile a document

For a sibling package next to `native/`, use these manifest entries.

```toml
[dependencies]
sprig-native = { path = "../native", default-features = false }

[build-dependencies]
sprig-compiler = { path = "../native/compiler" }
```

Use [build.rs](../image-converter/build.rs) to compile your HTML, emit the tables under `OUT_DIR` and register the HTML and linked stylesheets with Cargo. Start with a local relative stylesheet and simple markup.

```html
<link rel="stylesheet" href="style.css">
<main>
  <h1 data-bind="title">Welcome</h1>
  <button id="change">Change title</button>
</main>
```

Including the emitted file provides `STRINGS`, `NODES`, `MAPS` and `WIDTHS`. Pass those into `Document::embedded(Tables { ... })` and create a `Viewer`. See [Converter::new](../image-converter/src/main.rs) for the exact mapping. These tables are immutable. Keep application state in Rust.

## Implement Application

The [trait](../native/src/host.rs) uses an associated page type. A wrapper around `Viewer` can use `sprig_native::viewer::Page` and delegate layout and scrolling.

| Callback | Responsibility |
| --- | --- |
| `layout` | Compute the page at the supplied width and height. Coordinates are logical pixels. |
| `paint` | Delegate to `Viewer::paint`, or call `Viewer::draw`, draw overlays, then call `Graphics::end` exactly once. |
| `click` | Locate a control with `Viewer::hit`, update state and set text in `viewer.bindings`. |
| `relayout_on_click` | Return true after changing measured text or layout. Fixed-size overlay changes can reuse the page. |
| `slide` and `release` | Update a captured slider, request a repaint by returning true, then end the drag. |
| `attach` and `update` | Keep the wake callback, send worker results over a channel, then wake the UI. Drain results in `update`. |
| `file_dropped` | Receive a local Windows file path. Validate it before starting background work. |

Pass the app, title and startup timestamp to `sprig_native::compact::run`. This single-window host is built with the live feature disabled. It uses a mapped software bitmap, with a fallback to the original HWND target on presentation failure. `--hwnd` selects that target explicitly. `--gpu` requests automatic device selection. Neither option changes CSS layout.

The host keeps input methods and file registration enabled by default. The static viewer opts out of both. Avoid disabling input methods in applications that open text-entry dialogs. The compact host accepts Windows file drops through WM_DROPFILES. It does not expose general OLE data transfer.

## Verification

Run these commands separately from the repository root on an interactive Windows desktop.

```powershell
cargo test --locked --no-default-features --lib compare_window_pixels -- --ignored
cargo test --release --locked --manifest-path image-converter/Cargo.toml converter_pixels -- --ignored
cargo test --release --locked --manifest-path image-converter/Cargo.toml slider_layout_equivalence -- --nocapture
```

The first two tests compare the RGB pixels of two rendering paths in a temporary window. The third compares slider paints with and without rebuilding the page. Interactive tests are sensitive to desktop interference. Investigate any mismatch before accepting a change.
