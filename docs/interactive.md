# Building an interactive Sprig Native app

The [image converter](../example/image-converter) is the working example. Its application builds separately so it can use the compact host without enabling live HTML loading.

## Animated frames on Windows

Enable the `animation` feature alongside `reactive` with default features disabled. In the compact host, implement `Application::animating` and `Application::advance`. Return true from `animating` during playback. Advance simulation using the elapsed `Duration` and draw in `paint`. See [Kinetic](../example/kinetic/src/main.rs).

The host requests timer events at 15 ms intervals while playing, stops the timer after a paused frame and suspends it on minimize. Scheduling depends on Windows and application load. The timer is independent of monitor refresh. Update only the overlay when possible, passing its bounds to `Viewer::draw_dirty`. Changes to generated state still trigger layout when needed.

## Automatic state and two-way input

Run the [reading queue](../native/examples/queue.rs) on Windows. The `probe` feature enables the example and benchmark fixtures. Production apps can depend on `reactive` alone.

```powershell
cargo run --locked --no-default-features --features reactive,probe --example queue
```

The [HTML](../native/examples/queue/index.html) supplies the field names. The build script calls `compile_file` and `reactive_rust`. Include the emitted Rust in the module with your application. Use fields named `ui: Viewer` and `state: SprigState`, initialized with `sprig_viewer()` and `SprigState::default()`. Put `sprig_model!();` inside the application's `impl Application` alongside `type Page = Page;`. Continue delegating clicks to `sprig_click!(self, page, x, y)`.

```html
<input bind:value="draft" placeholder="Title">
<button on:click="add">Add</button>
<p>{draft}</p>
<button for="entry in entries" id="{entry.key}" on:click="remove">{entry}</button>
```

A handler can now mutate ordinary fields on the generated state. This example assumes an application-owned `next: u64` counter.

```rust
fn on_add(&mut self, _: Click) {
    self.next += 1;
    let title = std::mem::take(&mut self.state.draft);
    self.state.entries.push((self.next.to_string(), title));
}
```

Both hosts synchronize before painting. An edit or a click schedules a redraw. Workers still need to wake the host. The generated hook compares text, flags and ordered key/value pairs, cloning only changed text and lists. This scan costs time proportional to the data compared. Fields default to empty strings, false and empty lists. Set initial values on the model when using this mode. The generated state owns all its fields, so manual writes to those viewer slots will be replaced on the next sync.

Click an input to focus it. A green outline indicates focus. Text and search inputs support committed Unicode characters and backspace at the end of a single line. The input and any matching `{draft}` displays update together. Selection, clipboard commands, cursor movement, per-row inputs and password fields are outside this implementation.

## Reusable HTML fragments

Put `<button on:click="{{handler}}">{{label}}</button>` in `parts/action.html`. Reference it on its own line in the document compiled by `compile_file`.

```html
<sprig-use src="action" handler="add" label="Add"></sprig-use>
<sprig-use src="action" handler="clear" label="Clear"></sprig-use>
```

The compiler loads each fragment once, substitutes identifier props and applies the page stylesheet to the expanded elements. Names and values accept ASCII letters, digits, underscores and hyphens. Handler names must also meet the binding rules below. Fragments cannot nest. The returned dependency list includes the fragment paths. Register all paths with Cargo.

## Keyed rows and painting

Use unique stable keys within each list. An unchanged key and label can retain its Taffy subtree and DirectWrite layout across moves. Changed labels rebuild that row. Insertions and removals update the parent, and hit testing uses the new row index. Duplicate keys, some empty-list transitions, inline runs and changed visibility can trigger a full layout.

`Viewer::paint` tracks the preceding display list on retained software bitmaps. It clips redraws to a conservative rectangle and skips unchanged frames when possible. Window targets, different geometry, scrolling, focus changes and invalidated surfaces use full painting. This optimization concerns rendering. The compact host still presents the bitmap through GDI.

For custom drawing, pass the union of changed overlay bounds to `Viewer::draw_dirty`, draw the overlays and call `Graphics::end` once. Its returned rectangle is the active clip. `None` means full drawing. Call `Viewer::invalidate` before replacing a bitmap or when a clip could cross a scaled image. See [Sprig Convert](../example/image-converter/src/main.rs).

## Explicit binding API

For a sibling package next to `native/`, use these manifest entries.

```toml
[dependencies]
sprig-native = { path = "../native", default-features = false, features = ["reactive"] }

[build-dependencies]
sprig-compiler = { path = "../native/compiler" }
```

Use [build.rs](../example/image-converter/build.rs) to compile the HTML and linked stylesheets. Call `page.reactive_rust()?` and write the result to `OUT_DIR`. Register the inputs with Cargo so changing the template rebuilds the app. This mode works with embedded documents. The live file viewer does not evaluate directives.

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
- In explicit mode, call the field setters through the viewer after changing Rust state. Worker threads send results to the UI thread as in [Sprig Convert](../example/image-converter/src/main.rs).
- Equal writes leave a clean page clean. The viewer retains the most recent layout tree for the same viewport and graphics target. A changed nonempty text leaf gets a fresh DirectWrite layout and invalidates its Taffy ancestors. Visibility changes, missing leaves, merged inline runs and some empty text transitions can require a full rebuild. Retained resources belong to one graphics target.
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
cargo test --release --locked --manifest-path example/image-converter/Cargo.toml converter_pixels -- --ignored
cargo test --release --locked --manifest-path example/image-converter/Cargo.toml slider_layout_equivalence -- --nocapture
```

The first two tests compare the RGB pixels of two rendering paths in a temporary window. The third compares slider paints with and without calling layout again. Interactive tests are sensitive to desktop interference. Investigate any mismatch before accepting a change.
