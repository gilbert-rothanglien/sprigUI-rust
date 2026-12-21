# Building an interactive Sprig Native app

The [image converter](../example/image-converter) is the working example. Its application builds separately so it can use the compact host without enabling live HTML loading.

See [compiler limits and regression checks](hardening.md) for the optional strict validator used in Kinetic and Motion Studio.

## Animated frames on Windows

The [compact host runtime guide](runtime.md) describes window cleanup, the optional `graphics_device_lost` hook and the desktop test procedure.

Enable the `animation` feature alongside `reactive` with default features disabled. In the compact host, implement `Application::animating` and `Application::advance`. Return true from `animating` during playback. Advance simulation using the elapsed `Duration` and draw in `paint`. See [Kinetic](../example/kinetic/src/main.rs).

The compact host reads the current monitor's nominal refresh rate, updates it on window moves and display changes, and schedules one frame at a time with a high-resolution waitable timer. It skips missed deadlines after stalls and suspends the clock on pause or minimize. When the monitor rate is unavailable it uses 60 Hz. Older systems can fall back to a window timer. Refresh-aware pacing does not guarantee vsync or a particular display rate. Update only the overlay when possible, passing its bounds to `Viewer::draw_dirty`. Changes to generated state still trigger layout when needed.

## CSS transitions and keyframes

For embedded pages, enable `reactive` and `animation`, then emit Rust with `reactive_rust()`. Give animated boxes fixed, unique HTML IDs. The compiler resolves selectors before emitting numeric tracks. Unused keyframes add no runtime tracks.

```css
#save {background-color:#204060; border-radius:6px;
       transition:background-color 180ms ease-out, border-radius 200ms linear}
#save:hover {background-color:#307080; border-radius:14px}
@keyframes pulse {
    from, to {background-color:#76f2cb}
    50% {background-color:#85cfff}
}
#badge {animation:pulse 3s ease-in-out infinite}
```

Add these methods to the compact application's `Application` implementation. In a continuously animating app, combine this clock with your simulation as in [Kinetic](../example/kinetic/src/main.rs).

```rust
fn pointer(&mut self, page: &Page, x: f32, y: f32) -> bool {
    self.ui.hover(page, x, y)
}
fn animating(&self) -> bool { self.ui.motion_running(true) }
fn advance(&mut self, dt: std::time::Duration) {
    self.ui.advance_motion(dt, true);
}
```

- The supported paint properties are `background-color`, `border-color` and `border-radius`. Use hex RGB colors and integer pixel radii. Provide a base background or border and a nonzero border width when animating a border.
- Use a property or animation name followed by a positive duration in seconds or milliseconds. Optional timing keywords are `linear`, `ease`, `ease-in`, `ease-out` and `ease-in-out`. A second time is the delay. Keyframes support positive integer repeats or `infinite`, `alternate` and `forwards`. Include both endpoints for each property.
- Transitions respond to terminal `:hover` selectors and changes to the viewer's selected background or border. On interruption the next transition starts at the displayed value. Passing false to the clock methods pauses keyframes while allowing transitions to finish.
- The basic paint tracks exclude animated layout, per-row animation and longhand timing declarations. Use separate elements for tracks that would compete for one property.

## Sprig Motion Core

Enable `motion-core` on `sprig-native` with default features disabled. This includes `transforms` and adds no dependencies. Leave it off for CSS-only apps. The Rust timeline uses the existing animation clock and needs no JavaScript.

```rust
use sprig_native::motion::{Ease, Timeline, Tween};

let wave = Timeline::new()
    .stagger(".tile", 0.003, Tween::new()
        .rotation(90.).scale(0.7).duration(0.86).ease(Ease::BackOut))
    .at(0.15, "#cover", Tween::new()
        .rotate_y(22.).y(-8.).duration(1.25).ease(Ease::Smooth))
    .to("#cover", Tween::new().rotation(-7.).duration(0.6))
    .forever().yoyo(true);
ui.set_timeline(wave)?.play();
```

Attach one timeline per viewer. Binding resolves simple IDs and classes against the source document once. A missing target returns an error and leaves the old timeline intact. Instances of a repeated template share their source target. Independent keyed row selection is unsupported.

- Use `to` for sequential tweens and `at` for absolute start times. `stagger` and `stagger_at` offset matches in document order. Times, delays and gaps are in seconds. An overlapping tween takes over its property from the sampled value at its start.
- Translate with `x`, `y`, `z` in logical pixels. Rotate in degrees with `rotation`, `rotate_x`, `rotate_y`. Uniform scale and rotation use the local center. The timeline composes with CSS transforms and multiplies opacity. Layout stays fixed while bounds and pointer hits follow the painted element.
- Choose Linear, Smooth, BackOut, BounceOut, ElasticOut, ExpoOut or `Ease::Custom(fn(f32) -> f32)`. Use `repeat(n)` for n extra passes, or `forever()`. Yoyo reflects alternate passes.
- Advance via `ui.advance_motion(elapsed, true)` with a `Duration` and schedule frames while `ui.motion_running(true)`. Request a paint after manual changes while paused. Access playback through `ui.timeline_mut()`. Use `pause`, `resume`, `restart`, or `reverse` (toggles direction and starts playback). `seek(seconds)` uses absolute time across repeats and preserves pause. Read cycle progress through `ui.timeline()` or detach with `ui.clear_timeline()`.

See [Motion Studio](../example/motion-studio/README.md) for a draggable timeline and [measurements](../example/motion-studio/BENCHMARKS.md).

### Optional timeline extensions

Each feature enables `motion-core`. Use `motion-advanced` for all three. The default framework and Motion Studio builds leave the extensions disabled.

| Cargo feature | What it adds |
|---|---|
| `motion-sequence` | Named positions, single-pass child timelines, callbacks |
| `motion-physics` | Damped spring easing and cubic Bézier paths |
| `motion-scroll` | Scroll-driven scrubbing |

```rust
use sprig_native::motion::{Ease, ScrollTrigger, Timeline, Tween};

let entrance = Timeline::new()
    .to("#cover", Tween::new()
        .path([32., -28.], [56., 12.], [80., 0.])
        .scale(0.9)
        .ease(Ease::Spring { cycles: 2., damping: 0.45 })
        .duration(1.2))
    .label("arrived")
    .call(|forward| println!("Arrival crossed, forward = {forward}"));

let scene = Timeline::new()
    .nest_at(0.2, entrance)
    .to("#cover", Tween::new().rotation(15.).duration(0.4))
    .repeat(1).yoyo(true);
let clock = ui.set_timeline(scene)?;
clock.play();
```

**Labels and nesting.** `label(name)` records the current end after binding staggered targets. `label_at(name, seconds)` names an explicit position. Use `clock.label_time("arrived")` for lookup or `clock.seek_label("arrived")` to jump to the first pass. Unknown names return false on seek. Names must be unique across the tree. `nest(child)` appends a child and `nest_at(seconds, child)` overlaps it with existing tracks. Child times are relative to the insertion point. Binding flattens all children once. Apply repeats and yoyo to the outer timeline. Repeating children return a binding error.

**Callbacks.** `call(f)` runs at the current end, and `call_at(seconds, f)` places a cue at a specific time. The closure receives the local direction, including yoyo reflection. Callbacks run synchronously on the UI thread during playback. Seek, label navigation and scroll scrubbing are silent. At a yoyo turn the arrival fires once. After a large time jump the clock dispatches at most the last 1,024 passes to bound catch-up work.

**Springs and paths.** A spring starts at rest. Set positive natural cycles per tween and a nonnegative damping ratio. Values below one oscillate, one gives critical damping and higher values are overdamped. The target is fixed at the duration endpoint. Choose enough cycles for the spring to settle. Path arguments are two control points and an endpoint, all absolute translation offsets in logical pixels. The path starts at the sampled translation. Chain tweens for multiple segments. X and Y follow the cubic parameter linearly in time. Other properties such as scale use the selected easing independently.

**Scroll trigger.** For a scrollable document, call `ui.set_scroll_trigger(ScrollTrigger::new(0., 180.))` after binding. This pauses the timeline and maps vertical scroll offsets in logical pixels to the first pass. Values outside the range clamp to its endpoints. Reverse the range for reverse scrolling. Equal or nonfinite endpoints return `None`. For a custom scroll source use `trigger.scrub(clock, offset)` directly. Detach with `ui.set_scroll_trigger(None)` and resume the clock explicitly. CSS animation continues independently.

See the [extension benchmarks](../example/motion-studio/EXTENSIONS.md) for size, frame time and the demo commands.

## CSS transforms and opacity

Enable `transforms` on `sprig-native` with default features disabled. It enables `reactive` and `animation`. In the build script, use `image.reactive_rust_with_transforms()?` in place of `image.reactive_rust()?`. Keep the pointer, animation and elapsed-time callbacks above. [Motion Studio](../example/motion-studio/build.rs) is a complete example.

```css
.stage { perspective:600px }
.card {
    transform-origin:50% 75%;
    transition:transform 220ms ease-out, opacity 180ms linear;
}
.card:hover {transform:translateY(-6px) rotateY(16deg) scale(1.04);opacity:0.88}
@keyframes drift {
    from {transform:translateX(-20%) rotate(-10deg)}
    to   {transform:translateX(20%) rotate(10deg)}
}
.dot {animation:drift 2s ease-in-out infinite alternate}
```

- Use `translate`, `scale`, their X/Y/Z and 3d variants, `rotate`, `rotateX/Y/Z`, `skew`, `skewX/Y` and `perspective()` within the transform list. Separate arguments with commas. Angles accept deg, rad or turn. Translation accepts px or zero, plus percentages on X and Y.
- The `perspective` property projects descendants around the parent center. The function applies within the local transform list. Origin components accept px, percentages and positional keywords, with an optional Z in px. Opacity accepts numbers and percentages.
- The compiler shares numeric programs by style map. Transform-only frames reuse layout. The viewer tracks projected rectangles and inverse-maps pointer coordinates. `Viewer::bounds` returns the displayed axis-aligned rectangle. Each animation tick calls `advance_motion`, and `restart_motion` resets the keyframe clock.
- This feature targets boxes in embedded reactive pages. Inline text runs follow the containing box. Use one transform/opacity keyframe sequence per style. Matching operation lists interpolate parameters. Mismatched operations blend matrix entries. There is no general CSS matrix decomposition, depth sorting or clipping across the camera plane. Keep projected boxes in front of the camera. The host paints in document order.
- Software and accelerated Direct2D targets share the renderer. Affine operations use native transforms. Perspective uses a bounded pool of compatible bitmap targets. Group opacity uses layers. Plain single-fill tiles use brush alpha.

## Startup memory policy

On the compact host, switching from a startup bitmap to a native DXGI surface requests driver cache cleanup after the first successful presentation. For a process that can tolerate extra page faults, `--compact-memory` additionally requests a process-wide working set trim after the following presentation. This choice affects every thread and library in the process. It leaves private allocations committed and can add latency on later access. Software-only and explicit readback modes bypass this policy. See [Kinetic measurements](../example/kinetic/BENCHMARKS.md#process-memory-after-gpu-startup).

## Optional Direct3D 11 pass

Enable `gpu3d` to use [Pass](../native/src/gpu.rs). Create it once from trusted compiled vertex and pixel shader bytes, then upload a triangle list with 16-bit indices. Each vertex has two float4 attributes named POSITION and NORMAL. The two shader stages receive 16 floats in constant buffer b0. For window presentation return a clone of the pass device from `Application::presentation_device`. When `Graphics::native()` is true, call `Pass::draw` with no output slice and pass the resulting `Pass::texture()` to `Graphics::preview_gpu`. The host composites the scene with Direct2D on a DXGI swap chain. The GPU retains the background and no staging buffer is allocated. For screenshots, explicit `--readback` and fallback targets, use `Pass::render` with tightly packed BGRA bytes. Supply the full static background after a size or output-mode change. Call `invalidate()` to refresh the background at unchanged dimensions. Kinetic's [build script](../example/kinetic/build.rs) illustrates build-time HLSL compilation. Handle initialization or rendering errors by dropping the pass and falling back to software.

## Automatic state and two-way input

Run the [reading queue](../native/examples/queue.rs) on Windows. The `probe` feature enables the example and benchmark fixtures. Production apps with editable fields should enable `text-input`, which includes `reactive`. Use `reactive` alone for Windows apps without a text editor.

```powershell
cargo run --locked --no-default-features --features text-input,probe --example queue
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

With the [single-line editor](getting-started.md#text-input), click inside the field to place a blinking caret. Drag to select a range or double-click a word. Type to replace the selection. The input and matching `{draft}` displays update together. Bind each editable field to its own state key. With `text-input`, navigation and deletion follow grapheme boundaries. The compact Windows and Linux hosts support clipboard shortcuts. Use [native forms](getting-started.md#native-forms) for platform text editing and multiline controls. Repeated-row inputs and password editing remain unsupported.

## Reusable HTML fragments

Put `<button on:click="{{handler}}">{{label}}</button>` in `parts/action.html`. Reference it on its own line in the document compiled by `compile_file`.

```html
<sprig-use src="action" handler="add" label="Add"></sprig-use>
<sprig-use src="action" handler="clear" label="Clear"></sprig-use>
```

The compiler loads each fragment once, substitutes identifier props and applies the page stylesheet to the expanded elements. Names and values accept ASCII letters, digits, underscores and hyphens. Handler names must also meet the binding rules below. Fragments can nest up to 32 levels with cycle detection. [Component scopes](getting-started.md#component-state) give each instance its own generated fields. The returned dependency list includes the fragment paths. Register all paths with Cargo.

## Keyed rows and painting

Use unique stable keys within each list. An unchanged key and label can retain its Taffy subtree and DirectWrite layout across moves. Changed labels rebuild that row. Insertions and removals update the parent, and hit testing uses the new row index. Duplicate keys, some empty-list transitions, inline runs and changed visibility can trigger a full layout.

`Viewer::paint` tracks the preceding display list on retained software bitmaps. It clips redraws to a conservative rectangle and skips unchanged frames when possible. Window targets, different geometry, scrolling, focus changes and invalidated surfaces use full painting. This optimization concerns rendering. The compact host still presents the bitmap through GDI.

For custom drawing, pass the union of changed overlay bounds to `Viewer::draw_dirty`, draw the overlays and call `Graphics::end` once. Its returned rectangle is the active clip. `None` means full drawing. Call `Viewer::invalidate` before replacing a bitmap or when a clip could cross a scaled image. See [Sprig Convert](../example/image-converter/src/main.rs).

## Explicit binding API

For a sibling package next to `native/`, use these manifest entries.

```toml
[dependencies]
sprig-native = { path = "../native", default-features = false, features = ["text-input"] }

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
