# Sprig Native

Describe a native desktop app with HTML and CSS and handle interactions in Rust. Windows uses Direct2D and DirectWrite. The experimental Linux backend runs the generated counter and 3D starters with GTK 3 and Cairo.

[Quick start](#quick-start) · [Build an interactive app](docs/interactive.md) · [Supported HTML and CSS](native/README.md#rendering) · [Benchmarks](#benchmarks) · [License](LICENSE)

**Sprig Native is the default framework on `main`.** It runs without WebView2 or a JavaScript engine. The previous browser-based implementation and its build guide are preserved on [`legacy-webview2`](https://github.com/gilbert-rothanglien/sprigUI-rust/tree/legacy-webview2).

## Quick start

[Generate a new app on Windows or Linux](docs/getting-started.md) with the Sprig CLI. From a local checkout with the platform prerequisites installed, run

```sh
cargo install --path cli --locked
sprig new my-counter
cd my-counter
sprig check
sprig dev
```

The [development preview](docs/getting-started.md#development-preview) rebuilds and restarts on edits. Use `sprig run` for a single launch. The [counter starter](docs/getting-started.md#component-state) demonstrates typed messages, lifecycle hooks and named fragment slots.

Try `sprig new my-editor --template input` for a [bound text field](docs/getting-started.md#text-input) with a blinking caret and drag selection.

Use `sprig new my-form --template forms` for [native forms](docs/getting-started.md#native-forms) with a multiline editor, dropdown, checkboxes, radio buttons, keyboard navigation and scrolling on Windows and Linux.

### Windows viewer and examples

Use Windows x64, stable Rust with the MSVC toolchain, Visual Studio C++ Build Tools and a Windows SDK. Run these commands in PowerShell. The first build downloads Cargo dependencies.

```powershell
git clone https://github.com/gilbert-rothanglien/sprigUI-rust.git
Set-Location sprigUI-rust
cargo run --locked --release
```

The default viewer opens **Field Notes**, the bundled journal. Resize the window to exercise the responsive grid. Close the window before rebuilding the same executable.

| Try this | Command from the repository root |
| --- | --- |
| Preview a different HTML file | `cargo run --release --locked -- native/pages/check.html` |
| Package the journal without the live parser | `cargo run --release --locked --no-default-features --bin viewer` |
| Run native Form Studio | `cargo run --release --locked --bin studio` |
| Explore GPU-accelerated 3D | `cargo run --release --locked --manifest-path example/kinetic/Cargo.toml -- --gpu3d` |
| Stress-test CSS transforms | `cargo run --release --locked --manifest-path example/motion-studio/Cargo.toml` |
| Convert an image | `cargo run --release --locked --manifest-path example/image-converter/Cargo.toml` |

## How it works

1. The [compiler](native/compiler/src/tree.rs) parses trusted local HTML and matches CSS selectors. It interns repeated strings and maps and records style variants for supported width queries.
2. For an embedded app, a [build script](example/image-converter/build.rs) emits static Rust tables. The live viewer can also compile documents at startup.
3. The [renderer](native/src/viewer/render.rs) lays out boxes with Taffy, shapes text with DirectWrite, and paints visible content with Direct2D.
4. A Rust [application](native/src/host.rs) handles events. The [compact Win32 host](native/src/compact.rs) supports mouse capture, file drops, scrolling, background work and high-DPI windows. The Tao host remains available.

This is a prototype with a [documented subset of HTML and CSS](native/README.md#rendering). It supports block, flex and grid layouts. It does not execute scripts or implement browser DOM APIs. Use trusted input.

## Interactive examples

- [Kinetic](example/kinetic/README.md) renders animated 3D knots on CPU or Direct3D 11, with [CSS transitions and keyframes](docs/interactive.md#css-transitions-and-keyframes). See the [Kinetic benchmark](example/kinetic/BENCHMARKS.md).
- [Motion Studio](example/motion-studio/README.md) animates 288 tiles and a perspective card using [CSS transforms](docs/interactive.md#css-transforms-and-opacity) and [Sprig Motion Core](docs/interactive.md#sprig-motion-core). The optional `motion-core` feature adds Rust timelines, easing, stagger and playback controls. See the [Kinetic and Motion Studio comparison](example/motion-studio/BENCHMARKS.md).
- [Sprig Convert](example/image-converter/README.md) converts images locally. The standalone examples have their own manifests and lockfiles under [example](example/).

## Try the reactive reading queue

```powershell
cargo run --locked --no-default-features --features reactive,probe --example queue
```

[Sprig Queue](native/examples/queue.rs) uses a generated Rust state model, single-line two-way input, reusable HTML fragments and keyed rows. Type a title, add it, reverse the list or click a row to remove it. See the [interactive guide](docs/interactive.md) and [per-stage measurements](native/bench/state/README.md).

## Build your own interface

Start with the [interactive guide](docs/interactive.md) and the [image converter](example/image-converter/README.md). Edit [the converter HTML](example/image-converter/ui/index.html) and [stylesheet](example/image-converter/ui/style.css), then rebuild. The [Rust application](example/image-converter/src/main.rs) handles controls, rendering the preview, and dispatching codec work.

The opt-in [reactive build](docs/interactive.md#binding-rules) compiles text bindings, conditional elements, repeated rows and click handlers into Rust. Sprig Convert generates its format buttons from the codec list and reuses layout across text changes.

For a read-only page, [package a single HTML file](native/README.md#package-a-single-page) with `SPRIG_HTML`. The sample converter has a separate manifest and lockfile to keep image codecs out of the framework workspace.

For scroll triggers, labels, nested timelines, callbacks, springs and cubic paths, enable the [optional timeline extensions](docs/interactive.md#optional-timeline-extensions). See [extension benchmarks and demo commands](example/motion-studio/EXTENSIONS.md).

## Regression checks

See [Windows runtime hardening](docs/runtime.md) for compact host cleanup, graphics recovery, desktop stress tests and p99 measurements.

See [compiler limits and Windows regression checks](docs/hardening.md) for fallible HTML compilation, strict template checks and the paired Kinetic and Motion Studio measurements. Run `cargo test --locked -p sprig-compiler` to test the format limits without opening a window.

## Benchmarks

Windows x64 release builds, 1040 × 700 logical pixels, software rendering. Times are median warm launches from process start to the first reported frame. Working set was sampled 550 ms later. Units are decimal.

| Comparison | Launch | Working set | Executable |
| --- | ---: | ---: | ---: |
| [Embedded journal](native/bench/milestone3/README.md), standalone host milestone | 70.86 → 44.74 ms | 31.31 → 22.66 MB | 606 → 428 KB |
| [Sprig Convert](example/image-converter/BENCHMARKS.md), interactive host milestone | 115.97 → 102.38 ms | 45.72 → 40.17 MB | 15.57 → 15.35 MB |

The [reactive converter benchmark](example/image-converter/BENCHMARKS.md#reactive-converter) compares the next release profile with the compact converter. Format switches took 2.008 → 1.087 ms through paint. The executable shrank by 76,800 bytes and warm launch time was effectively unchanged.

These rows describe different workloads. The converter includes image codecs and decodes a 1440 × 960 SVG on a worker. Its first frame can precede the preview and estimated output size. Memory readings are snapshots, not peak limits. Hardware, DPI, file cache state and concurrent work affect the results.

See the [native measurement guide](native/bench/README.md) for reproducible comparisons and [interactive results](example/image-converter/BENCHMARKS.md) for slider timing, pixel checks and raw data.

## Development

```powershell
cargo fmt --all --check
cargo test --locked --workspace --all-features
cargo test --locked --no-default-features --lib
cargo test --locked --release --manifest-path example/image-converter/Cargo.toml
```

The window pixel tests are opt-in because they open real windows. [Run them on an interactive desktop](docs/interactive.md#verification). Node.js is only used by some benchmark tools.

## License

[GNU Affero General Public License version 3](LICENSE) (`AGPL-3.0-only`). Third-party packages retain their own licenses.
