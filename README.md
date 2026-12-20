# Sprig UI · WebView2 legacy branch

This branch preserves the original Rust and WebView2 implementation. Active development continues on [Sprig Native](https://github.com/gilbert-rothanglien/sprigUI-rust/tree/main).

Clone this version with `git clone --branch legacy-webview2 --single-branch https://github.com/gilbert-rothanglien/sprigUI-rust.git`.

A Windows desktop framework prototype for trusted HTML, CSS and JavaScript. The included Form Studio demo renders a flower in Canvas 2D. Change a slider for a local redraw or click Shuffle for a round trip through Rust.

## Run

Use stable Rust for x64 Windows MSVC, the Visual Studio C++ tools, a Windows SDK and the [WebView2 Runtime](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/distribution). From the project directory run `cargo run --locked --release`. Close the release window before rebuilding the same executable on Windows. After the dependencies have been downloaded you can add `--offline`.

The output is `target/release/sprig_ui.exe`. WebView2 also needs a writable user data directory. Test deployment from a writable folder. This prototype has no installer.

## Architecture

| Layer | Responsibility |
| --- | --- |
| [Framework](src/lib.rs) | Tao owns one native window and waits for OS events. Wry hosts the system WebView2 runtime and routes embedded assets and messages. |
| [Application](src/main.rs) | Sets the title and dimensions, registers assets and handles the two demo commands. |
| [Document](ui/index.html) | Defines semantic controls and the demo content policy. |
| [Build script](build.rs) | Assembles one HTML page with only the referenced component fragments and their styles. |
| [Layout](ui/style.css) | Uses CSS Grid and switches to a stacked layout on narrow windows. |
| [Interaction](ui/app.js) | Handles inputs, renders the canvas and listens for native replies. |

### Build another window

Replace the body of main with an App builder. Run once on the main thread.

```rust
fn main() -> sprig_ui::Result {
    sprig_ui::App::new("My app", include_str!(concat!(env!("OUT_DIR"), "/page.html")))
        .size(960, 640)
        .run(|name| match name {
            "ready" => Some(sprig_ui::json!({"version": "1.0"})),
            "shuffle" => Some(sprig_ui::json!(42)),
            _ => None,
        })
}
```

Wry maps the private protocol to https://sprig.localhost/ on Windows. The demo serves the generated document in one response. Missing paths return 404. No HTTP server or filesystem lookup is involved. Rebuild after editing assets. The content policy allows only the specific compiled script and style blocks by hash. Navigation is limited to the root and popups are denied.

### Include just the components you use

Place a marker such as `<!--sprig:palette-->` on its own line in [ui/index.html](ui/index.html). The compiler inserts [palette.html](ui/parts/palette.html) at that location and [palette.css](ui/parts/palette.css) at the styles marker in [ui/style.css](ui/style.css). Repeated includes share one stylesheet. Component names accept ASCII letters, digits, underscores and hyphens. Keep includes at one level. Avoid duplicate IDs when reusing fragments.

Only referenced parts are read. The base CSS and application JavaScript are always included. Update JavaScript references when removing a control that the demo needs. The build preserves selectors that can appear after startup, including the connected indicator, keyboard focus, radio selection and responsive layout. No styles are discarded based on a single DOM snapshot. All three current parts are in use. For other apps with separate modules or assets, use `App::asset` with a leading slash and a content policy that allows those resources.

### Bridge

Register a listener for the window event `sprig` before calling `window.ipc.postMessage("ready")`. Rust accepts command names of 1–64 ASCII letters, digits or underscores and queues them on the UI loop. The handler returns an optional JSON value. Read `event.detail.name` and `event.detail.data` in JavaScript. Use explicit command matches and keep handlers short. This version has no arbitrary arguments, request IDs or background task scheduler. Only use trusted bundled code.

### Performance and compatibility

The release profile uses size optimization, thin LTO, one codegen unit, stripped symbols and abort-on-panic. The demo coalesces redraws with requestAnimationFrame, caps canvas pixel density at 2 and schedules no recurring animation when idle. It requires no Node process or bundled browser. Available web APIs depend on the installed [WebView2 runtime](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/evergreen-vs-fixed-version), browser permissions and content policy. Feature-test optional APIs before use.

The demo fits the canvas backing store to the flower, reuses the seed path, batches seed drawing and skips duplicate frames. The host asks WebView2 for a lower memory target on minimize and restores the normal target on return. This [best-effort hint](https://learn.microsoft.com/en-us/dotnet/api/microsoft.web.webview2.core.corewebview2.memoryusagetargetlevel) can trade some resume latency for reduced memory pressure. See [benchmark results](PERFORMANCE.md).

### Checks

Run `cargo fmt --check`, `cargo test --locked` and `cargo clippy --locked --release --all-targets -- -D warnings`. For a manual smoke test, confirm Connected appears, Shuffle changes the figure and control values, and Reset restores figure 01. Check the stacked layout by narrowing the window below 760 CSS pixels.

## License

[GNU Affero General Public License v3.0](LICENSE) (AGPL-3.0-only).
