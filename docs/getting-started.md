# Build a Sprig app

Use stable Rust with Cargo and a local checkout of Sprig. On Windows install the MSVC toolchain, Visual Studio C++ Build Tools and a Windows SDK. On Ubuntu use a graphical session and install GTK 3 development files.

```sh
sudo apt install build-essential pkg-config libgtk-3-dev
```

From the checkout root, install the CLI and generate an independent Cargo project in a new directory.

```sh
cargo install --path cli --locked
sprig new my-counter
cd my-counter
sprig check
sprig run
```

Use `sprig build --release` for distribution. Build and run forward their arguments to Cargo. The CLI refuses existing directories. It uses the checkout it was built from, or you can set `SPRIG_SDK` or pass `--sdk <checkout>` to `new`. Keep the SDK and app in the same relative locations when moving between machines. Paths across Windows drives are absolute.

## Development preview

Run `sprig dev` in a generated single-binary project. It checks file metadata under `ui/` and `src/` plus `build.rs` and `Cargo.toml` every 250 ms. After edits settle, Cargo rebuilds and the preview restarts. The last successful preview stays open when compilation fails. Fix the error and save again. Close the preview normally to stop the watcher. Use Ctrl+C if no preview is running.

A restart resets in-memory state. Save important changes before editing. The watcher stops the previous process on replacement, so cleanup hooks are only guaranteed on ordinary Rust drops. Windows runs a temporary executable copy to keep Cargo's output unlocked. No watcher is linked into the app.

Run `sprig check` to see component expansion errors with their file and line. For errors in compiled CSS or bindings, the CLI lists up to four possible source lines when it can identify the offending token. Generated values may have no literal match.

## Component state

Start in `ui/index.html`. Place each component invocation on its own line. It loads a file from the page's `parts` directory.

```html
<sprig-use src="counter" scope="daily" handler="add" control="button"></sprig-use>
```

Inside `ui/parts/counter.html`, `data-bind="{{@total}}"` binds the text to `daily_total`. The nested button forwards `{{handler:binding}}` to `on:click`, which calls `on_add` in `src/main.rs`. The handler dispatches a typed message to the daily counter in `src/counter.rs` and copies its display value into `self.state.daily_total`. Generated code synchronizes changed bindings with the UI. The model itself is ordinary Rust.

A child inherits the parent scope. A child with its own scope of `summary` would bind `{{@total}}` to `daily_summary_total`. Choose unique scopes and unique IDs. When duplicating the starter, also parameterize its reset action because the button uses the action as its ID. Untyped props accept identifiers. The compiler rejects missing props, repeated scopes, cycles and nesting deeper than 32 components.

### Instances and lifecycle

Implement `sprig_native::component::Component` with Rust types for `Props` and `Message`. Store an `Instance<Counter>` per owner. The counter starter uses a default initial value of zero. To create another independent instance in Rust, use

```rust
let mut weekly = Instance::<Counter>::new(10);
assert_eq!(weekly.dispatch(Action::Add).count, 11);
assert_eq!(weekly.dispatch(Action::Reset).count, 10);
```

Construction calls `mount(props)`, messages call `update`, and dropping the instance calls `unmount`. Hiding a node keeps its Rust state alive. Use an `Option<Instance<_>>` and remove the instance when its lifetime should end. HTML scopes namespace the generated fields. Rust code owns the corresponding instances and maps their values into those fields.

### Typed props and named slots

In a fragment, a slot selects another local fragment by name. For example, the counter passes `control="button"`. In `ui/parts/counter.html` it renders the selected control with

```html
<sprig-use src="{{control:slot}}" action="{{handler:binding}}" label="Add"></sprig-use>
```

Use `control="kit/button"` for `ui/parts/kit/button.html`. Slot paths accept identifier segments separated by slashes. Keep shared fragments under the page's parts directory. Slots accept fragment names only. Each invocation must occupy one line.

| Form | Accepted value |
| --- | --- |
| `{{label}}` or `{{label:ident}}` | ASCII letters, digits, hyphens and underscores |
| `{{handler:binding}}` | Lowercase binding name starting with a letter |
| `{{active:bool}}` | `true` or `false` |
| `{{count:u32}}`, `{{delta:i32}}` | Decimal integer within the stated range |
| `{{control:slot}}` | Local fragment path without extension |

These annotations validate substitutions during compilation. Use Rust's `Props` for application data.

Edit `ui/style.css` for layout. Generated projects opt into `layout-extras` for relative and absolute positioning, inset and edge offsets, row and column gaps and `justify-content: space-evenly`. See the [supported subset](../native/README.md#rendering). Run `sprig check` to validate markup, stylesheet support and bindings. Run `sprig build` to also type-check Rust handlers. The generated `build.rs` tracks page dependencies and regenerates the entry point in Cargo's output directory.

## Text input

```sh
sprig new my-editor --template input
cd my-editor
sprig dev
```

The example displays the current title beneath its editor. Try double-clicking Native, typing a new word, then dragging from right to left and pressing Backspace.

```html
<input type="text" bind:value="title" placeholder="Type a title">
<p data-bind="title"></p>
```

New projects enable `text-input` and `layout-extras`. In an older generated Windows project's Cargo.toml, add `text-input` to the features for `sprig-native` and rebuild with the updated SDK. You can keep `reactive` alone in Windows apps that do not need the editor. The Linux GTK backend includes editing for bound inputs.

Single-line text and search fields support click placement, word selection, dragging, replacement and horizontal scrolling. The compact Windows and Linux hosts also accept Left, Right, Home, End, Shift selection, Ctrl+A, Delete and Backspace. The caret blinks while the focused selection is collapsed. The compact Windows host and Linux support Ctrl+C, Ctrl+X and Ctrl+V. Single-line paste removes control characters. With `text-input`, navigation and deletion use Unicode grapheme clusters. Double-click groups letters, numbers and underscores. For platform-specific text shaping and bidirectional selection use the native controls below. The Linux test runs under X11. To check the Windows template on a 100% scale desktop, build a project named `windows-input` into the repository target directory and run `./scripts/windows_smoke.ps1 -InputOnly`.

## Native forms

From the SDK checkout run

```sh
cargo install --path cli --locked
sprig new my-form --template forms
cd my-form
sprig dev
```

The example previews a release announcement locally. The Publish button is disabled. Edit the title, paste several lines into Notes and press Tab to move between controls. Select a channel, toggle notifications, choose an audience and activate Preview. Resize the window to see document scrolling.

In an existing generated project add `forms` to the features of `sprig-native` with default features disabled. The feature includes `text-input`. Use the matching SDK compiler and rebuild. The compact Win32 host and GTK 3 host position platform widgets at Sprig layout bounds. Every control needs a unique static ID. Bindings live in the same generated Rust state as the rest of the page.

```html
<input native id="title" bind:value="title" placeholder="Release title">
<textarea id="notes" bind:value="notes"></textarea>
<select id="channel" bind:value="channel">
  <option value="stable">Stable</option>
  <option value="beta">Beta</option>
</select>
<input type="checkbox" id="alert" aria-label="Notify" bind:checked="notify">
<input type="radio" id="team" aria-label="Team" value="team" bind:value="audience">
<input type="radio" id="public" aria-label="Public" value="public" bind:value="audience">
<button native id="review" on:click="review">Preview</button>
```

- Initialize `String` values in `App::setup`. For dropdowns and radio groups choose a value from their options. The radio group shares one binding. A checkbox uses a `bool`.
- Text fields use the platform editor when marked `native`. Bound textareas wrap and scroll independently. Clipboard shortcuts, selection, input methods and undo follow the platform editor. Windows CRLF text is normalized to LF in Rust. Use `readonly` for read-only text or `disabled` to exclude a control from activation and Tab traversal.
- Tab and Shift+Tab traverse native fields in document order and bring the focused field into view. Page Up and Page Down scroll the document outside textareas and dropdowns. Keyboard activation follows each widget's platform behavior. The document scrollbar appears when content exceeds the viewport.
- Terminal `:hover`, `:focus`, `:checked` and `:disabled` rules can set a two-pixel outer border using `border-color` in #RGB or #RRGGBB. Disabled takes priority, followed by checked, focus and hover. The inner widget uses the OS theme.

```css
textarea { width: 100%; height: 120px; }
textarea:focus { border-color: #97ebc5; }
input:checked { border-color: #ffc666; }
button:hover { border-color: #67b7ff; }
button:disabled { border-color: #8291a8; }
```

This first version supports static single-select options and controls outside repeated rows. Use explicit sizes large enough for the theme. The widgets sit above the painted page. CSS transforms, arbitrary state-dependent layout, nested CSS overflow containers, browser form submission and a unified Tab order with custom-painted controls are outside this version. The OS can render fonts, carets, scrollbars and selection differently on each platform.

## Responsive sizing

```css
:root { font-size: 16px; }
input { font-size: 125%; padding: .6em 1rem; box-sizing: border-box; }
@media screen and (width >= 480px) and (width < 900px) {
    .preview { width: 20rem; aspect-ratio: 16 / 9; }
}
```

The compiler resolves `em` and `rem` on font sizes, dimensions, spacing, insets, border radius and flex basis. A percentage font size uses the inherited font size. The initial font size is 16px. Width conditions accept integer pixel thresholds and combine with `and`. The `layout-extras` feature enables `box-sizing` and numeric `aspect-ratio`. HTML width and height on img, canvas and video supply default dimensions which CSS can override. These dimensions do not add media playback or canvas drawing APIs.

## Optional 3D

From the checkout or another parent directory run

```sh
sprig new my-scene --template scene
cd my-scene
sprig run
```

Click Rotate to change the view. To add an object, insert the following before the render call in `setup`.

```rust
self.model.scene.add(
    Cube::new().at(0.85, 0.45, 0.4).size(0.45).rotate(20., 35.).color(0xffa66b)
);
```

The optional `sprig-scene` crate draws solid cubes in perspective with a fixed camera, degree rotations and reusable pixel and depth buffers. It rejects objects crossing the near plane. The starter displays the result in `#scene` and renders on state changes. This CPU renderer works on both platforms. GPU presentation remains specific to the Windows Kinetic example. The counter has no scene dependency.

## Platform coverage

Windows is the primary backend. Linux currently supports the generated app host, Taffy layout, text, basic fills, click handling, scrolling, simple keyboard input and image surfaces via GTK 3 and Cairo. Expect differences in font metrics and text wrapping. Linux support for the Windows viewer, image converter, motion examples and Direct3D is outside this preview. Use the Linux workflow's package-specific checks instead of building every Windows target.

The [Linux workflow](../.github/workflows/linux.yml) generates both projects and clicks their controls under Xvfb. It checks that the counter changes and resets and that rotating the cube changes the scene. This covers X11 in a virtual display. Native Wayland, desktop integration and accessibility still need separate testing.

### Comparing both renderers

For a local comparison at 100% display scale, generate projects named `windows-counter` and `windows-scene`, build them with the repository's `target` as `CARGO_TARGET_DIR`, then run `./scripts/windows_smoke.ps1` from the checkout in PowerShell. Keep the windows unobstructed. The script saves client screenshots in `target`.

On Linux, use the generated binaries and prerequisites from the Linux workflow. Make the Windows screenshots available in the same `target` folder and run

```sh
GDK_BACKEND=x11 SPRIG_CAPTURE=target xvfb-run -a /usr/bin/python3 scripts/linux_smoke.py target/debug/linux-counter target/debug/linux-scene
/usr/bin/python3 scripts/parity.py target/windows target/linux
```

The comparison aligns the cube by its visible bounds and checks material colors and coordinates before and after rotation. It intentionally excludes text, margins and window chrome. Both interaction tests also check that Reset restores the initial counter frame.

### Cost in existing apps

Five paired Windows release rounds per stage against the local pre-change build. Values below are median times in microseconds from the Kinetic and Motion Studio harnesses. Each column includes the earlier changes.

| Workload | Baseline | Preview CLI | Props, slots and diagnostics | Component lifecycle |
| --- | ---: | ---: | ---: | ---: |
| Kinetic software | 6364 | 6347 | 6360 | 6303 |
| Kinetic D3D | 809 | 808 | 774 | 765 |
| Kinetic native presentation | 228 | 224 | 212 | 216 |
| Motion Studio | 1134 | 1010 | 1005 | 1012 |

Across these stages the release executables stayed at 724,992 bytes for Kinetic and 770,048 bytes for Motion Studio. The machine code sections and software frame hashes matched each app's baseline. Treat timing differences as measurement variation. These examples measure the cost to existing applications that do not instantiate the new components. The Linux-only drawing fix was verified separately using the generated starters.

### Input and responsive sizing measurements

Windows release medians in microseconds. Each row compares the same document at each stage. The first seven pairs overlapped other validation work. The second run used nine pairs with the other builds and starter tests stopped and the timing gate enforced.

| Workload | First baseline | Editor | Editor + CSS | Repeat baseline | Editor | Editor + CSS |
| --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Motion Studio | 1005 | 998 | 1013 | 976 | 990 | 985 |
| Kinetic software | 6308 | 6451 | 6717 | 6217 | 6200 | 6212 |
| Kinetic D3D | 774 | 851 | 824 | 744 | 742 | 743 |
| Kinetic native presentation | 227 | 225 | 271 | 206 | 207 | 208 |

The first run flagged Kinetic D3D after the editor stage and all three Kinetic modes after CSS. The repeat passed the median, p95 and p99 limits at both stages. The machine code sections, executable sizes and reference frame hashes stayed unchanged for each app. Kinetic measured 724,992 bytes and Motion Studio 770,048 bytes. These apps exercise the cost to existing consumers without the optional editor. The input starter separately tests caret and selection behavior on Windows and Linux.

### Native forms measurements

Nine paired Windows release rounds against the pre-forms build. Numbers are microseconds per frame. Each subsequent stage includes the previous changes.

| Workload | Baseline median | Clipboard and graphemes | Native forms and scrolling | Final p95 | Final p99 |
| --- | ---: | ---: | ---: | ---: | ---: |
| Motion Studio | 983 | 983 | 981 | 1172 | 1256 |
| Kinetic software | 6228 | 6193 | 6200 | 6652 | 6789 |
| Kinetic D3D | 737 | 752 | 741 | 904 | 975 |
| Kinetic native presentation | 207 | 205 | 206 | 339 | 425 |

All three stages had matching Windows executable sizes, machine code sections and reference frame hashes. Kinetic stayed at 724,992 bytes and Motion Studio at 770,048 bytes. Both new builds passed the existing timing thresholds. These results measure existing apps with the optional editor and forms features off.

The [Windows forms test](../scripts/forms_smoke.ps1) exercises edits, select changes, radio grouping, a checkbox, a disabled button, preview and page scrolling. Generate a project named `native-forms`, build into the SDK's target directory and run the script from the checkout. The [Linux smoke test](../scripts/linux_smoke.py) also exercises clipboard and focus traversal inside an isolated X11 display. The [Linux workflow](../.github/workflows/linux.yml) lists the dependencies and commands.

The standalone release starters have different documents and exercise different features. Their size difference does not isolate the cost of a single widget.

| Starter | Windows executable | Ubuntu executable |
| --- | ---: | ---: |
| Single-line editor | 676,352 bytes | 783,104 bytes |
| Native forms | 688,128 bytes | 774,912 bytes |

Sizes exclude shared libraries, including GTK on Linux. Both release forms passed the platform interaction checks. Executable size does not measure working memory or startup latency.
