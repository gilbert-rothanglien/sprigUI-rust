# Sprig Native

For the [Windows and Linux starters](../docs/getting-started.md), use the CLI from the repository root. Generated apps enable `layout-extras` for relative and absolute positioning, edge offsets, separate row and column gaps and space-evenly distribution.

The Windows viewer opens trusted local HTML with embedded CSS, inline styles and relative stylesheet links. Run these commands from the native directory.

```powershell
cargo run --release --locked -- pages/index.html
cargo run --release --locked -- --narrow pages/check.html
cargo run --release --locked --bin studio
cargo test --workspace --locked
```

You can also drag an HTML file onto ../target/release/viewer.exe. Supply one file per process. The default page is [Field Notes](pages/index.html). Edit [its stylesheet](pages/journal.css) and reopen the HTML file directly to see changes. Launching without a filename displays the copy compiled into the binary. Close a running executable before rebuilding it on Windows.

## Rendering

Embedded interactive applications can opt into [CSS transforms, opacity and perspective](../docs/interactive.md#css-transforms-and-opacity). See [Motion Studio](../example/motion-studio/README.md) for the animated stress test.

[The viewer](src/viewer/render.rs) walks the document in source order. There are no required IDs, classes, text strings or page-specific coordinates. [The compiler](compiler/src/tree.rs) uses html5ever through scraper to parse HTML. It matches static selectors once per element, reuses matches across width intervals, and keeps parent styles only while needed by descendants. It interns strings and shares repeated attribute and style maps. The [cascade](compiler/src/css.rs) handles specificity, inline declarations, importance, source order, selected inherited properties and simple variable substitution. The [style adapter](src/style.rs) feeds Taffy layout. DirectWrite measures inline runs, wraps text and retains layouts for repaint. [Direct2D](src/graphics.rs) draws visible boxes and text. The [host](src/host.rs) sleeps between events, reflows on size or DPI changes and scrolls on wheel input.

Supported features include block layout, common Flexbox settings, simple Grid tracks and integer repeats, pixel and percentage sizes, some viewport units, margins, padding, solid colors, basic borders, rounded rectangles, text spans and integer width media queries including combined ranges. See [responsive sizing](../docs/getting-started.md#responsive-sizing) for relative units and aspect ratios and [text input](../docs/getting-started.md#text-input) for bound editors. Display none and the HTML hidden attribute suppress drawing. Stylesheet links must point to local files within the document directory or its subdirectories. Use UTF-8. No network requests or script execution are required.

This is a static subset of HTML and CSS. Unsupported declarations can be ignored. Selectors involving interaction and generated content are skipped. Full browser defaults, arbitrary CSS functions, positioning, table layout, image and SVG decoding, interactive forms, links, scripting and DOM mutation remain incomplete or absent. Images show alt text and some inputs display their values. Use trusted files with at most 65,535 entries per compact table and 128 retained element levels including HTML and body. See [fallible compilation and strict checks](../docs/hardening.md). The renderer is not a sandbox for untrusted input.

Form Studio remains an independent interactive example using [custom Rust controls](src/bin/studio/demo.rs) and the original shared template. Its seven skipped CSS selectors are reported during builds. The previous browser demo is archived on [legacy-webview2](https://github.com/gilbert-rothanglien/sprigUI-rust/tree/legacy-webview2). See the [interactive application guide](../docs/interactive.md) for the shared compact host.

## Package a single page

Use a separate target directory to keep the interactive file viewer intact. SPRIG_HTML is interpreted relative to the native package directory unless absolute.

```powershell
$env:SPRIG_HTML = (Resolve-Path pages/index.html).Path
try {
    cargo build --release --locked --no-default-features --bin viewer --target-dir target/package
} finally {
    Remove-Item Env:SPRIG_HTML
}
```

The resulting target/package/release/viewer.exe contains the compiled page and the same renderer. This configuration omits the runtime HTML parser and cannot load a different file. The compact host accepts `--hwnd` for the original window target and `--gpu` for automatic device selection. See [measurements and size plan](PERFORMANCE.md).
