# Building an interactive Sprig Native app

The [image converter](../image-converter) is the working example. Its application builds separately so it can use the compact host without enabling live HTML loading.

## Compile a document

For a sibling package next to `native/`, use these manifest entries.

```toml
[dependencies]
sprig-native = { path = "../native", default-features = false, features = ["reactive"] }

[build-dependencies]
sprig-compiler = { path = "../native/compiler" }
```

Use [build.rs](../image-converter/build.rs) to compile the HTML and linked stylesheets. Call `page.reactive_rust()?` and write the result to `OUT_DIR`. Register the inputs with Cargo so changing the template rebuilds the app. This mode works with embedded documents. The live file viewer does not evaluate directives.

```html
<main>
  <h1>{count}</h1>
  <button on:click="add">Add one</button>
  <p if="visible">The count has changed.</p>
  <button for="entry in history" id="{entry.key}" on:click="restore">{entry}</button>
</main>
```

Include the generated file in the application module. It defines `sprig_viewer()`, typed constants in `fields` and the `sprig_click!` dispatcher. The following snippets show the state and callbacks for this markup.

```rust
use sprig_native::viewer::{Click, Page, Viewer};
include!(concat!(env!("OUT_DIR"), "/counter.rs"));

struct Counter {
    ui: Viewer,
    count: u32,
    history: Vec<u32>,
}

impl Counter {
    fn new() -> Self {
        let mut ui = sprig_viewer();
        ui.set_text(fields::COUNT, "0");
        Self { ui, count: 0, history: Vec::new() }
    }

    fn on_add(&mut self, _: Click) {
        self.history.push(self.count);
        self.count += 1;
        self.ui.set_text(fields::COUNT, self.count.to_string());
        self.ui.show(fields::VISIBLE, true);
        self.ui.set_list(fields::HISTORY, self.history.iter().enumerate()
            .map(|(i, n)| (format!("step-{i}"), n.to_string())).collect());
    }

    fn on_restore(&mut self, event: Click) {
        if let Some(value) = event.row.and_then(|i| self.history.get(i)) {
            self.count = *value;
            self.ui.set_text(fields::COUNT, value.to_string());
        }
    }
}
```

Inside the `Application` implementation, delegate clicks and invalidation as follows.

```rust
fn click(&mut self, page: &Page, x: f32, y: f32) {
    sprig_click!(self, page, x, y);
}
fn relayout_on_click(&self) -> bool { self.ui.needs_layout() }
fn relayout_on_update(&self) -> bool { self.ui.needs_layout() }
```

### Binding rules

- Use lowercase field and handler names starting with a letter, followed by letters, numbers or underscores. A field has one type across the document. Multiple elements may share it.
- `{count}` occupies the entire text of one element. Use a separate span inside a sentence. Unset fields are blank. `data-bind="count"` keeps the original child content until the first value arrives.
- `if="visible"` omits the entire subtree when false or unset. A list accepts an ordered vector of (key, text) strings. Row keys provide IDs for bounds queries. CSS is matched to the template at build time. Nested loops, arbitrary expressions and per-row CSS selector matching are unsupported.
- Use `on:click` on a box such as a button. The generated dispatcher calls `on_<handler>` on the Rust app with coordinates, bounds and an optional zero-based row index. Inline text merged into an ancestor paragraph has no independent hit box.
- Rust owns the state. Call the generated field setters through the viewer after changing it. Assigning to an ordinary Rust field alone cannot trigger a UI update. Worker threads send results to the UI thread as in [Sprig Convert](../image-converter/src/main.rs).
- Equal writes leave a clean page clean. The viewer retains the most recent layout tree for the same viewport and graphics target. A changed nonempty text leaf gets a fresh DirectWrite layout and invalidates its Taffy ancestors. Structural changes, missing leaves, merged inline runs and some empty text transitions use a full rebuild. Painting still traverses the visible display list. Retained resources belong to one graphics target.
- For an existing app using `page.rust()`, the original `Viewer::new`, `viewer.bindings` and `Viewer::hit` API remains available without the reactive feature.

## Implement Application

The [trait](../native/src/host.rs) uses an associated page type. A wrapper around `Viewer` can use `sprig_native::viewer::Page` and delegate layout and scrolling.

| Callback | Responsibility |
| --- | --- |
| `layout` | Compute the page at the supplied width and height. Coordinates are logical pixels. |
| `paint` | Delegate to `Viewer::paint`, or call `Viewer::draw`, draw overlays, then call `Graphics::end` exactly once. |
| `click` | Call the generated dispatcher and update state in the matching Rust method. |
| `relayout_on_click` and `relayout_on_update` | Return true after changing measured text or layout. Fixed-size overlay changes can reuse the page. |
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

The first two tests compare the RGB pixels of two rendering paths in a temporary window. The third compares slider paints with and without calling layout again. Interactive tests are sensitive to desktop interference. Investigate any mismatch before accepting a change.
