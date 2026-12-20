# Sprig Convert

A local Windows image converter and a working example of a [Sprig Native interactive app](../../docs/interactive.md). It uses the compact Win32 host and a precompiled HTML/CSS interface. No browser or image upload is involved.

The [template](ui/index.html) turns the codec list into format buttons, shows image details after loading, and dispatches clicks to [Rust handlers](src/main.rs). The release profile applies size optimization to the application and native viewer. See the [paired benchmark](BENCHMARKS.md#reactive-converter).

## Run

From this directory, use PowerShell on Windows x64 with stable MSVC Rust, C++ Build Tools and the Windows SDK.

```powershell
cargo run --release --locked
cargo run --release --locked -- assets/dusk.svg
```

The first command loads the bundled Dusk illustration. Choose an image or drop a local file onto the window. Select a format, adjust the available controls, and save under a new name. The converter refuses to overwrite an existing file.

## Formats and limits

- Export to WebP, PNG, JPEG, AVIF, GIF, TIFF, BMP, ICO, TGA, QOI, OpenEXR, Radiance HDR, PPM, PAM and farbfeld.
- Additional inputs include HEIC/HEIF, SVG, SVGZ, DDS and portable bitmap formats. Support depends on the file and codec profile. Animation is reduced to one frame. Metadata retention is not guaranteed.
- Quality controls WebP, JPEG, AVIF and GIF encoding, and PNG compression effort. DPI applies to JPEG, PNG, TIFF and BMP. Scale changes pixel dimensions. Icons are limited to 256 × 256.
- Images are limited to 80 megapixels. The converter caches decoded images up to 16 megapixels for background estimates. Large images can use substantially more memory than the UI benchmark.

See [codec.rs](src/codec.rs) for encoder settings and [main.rs](src/main.rs) for preview rendering, the worker queue and input handling. Edit [index.html](ui/index.html) and [style.css](ui/style.css) and rebuild to change the layout.

## Verify

```powershell
cargo test --locked --release
cargo test --locked --release converter_pixels -- --ignored
```

The second command opens a temporary comparison window. See [benchmark results](BENCHMARKS.md) for the measurements and reproduction steps.

Licensed under [AGPL-3.0-only](../../LICENSE).
