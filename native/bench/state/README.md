# State, lists and retained rendering

The baseline is [ed7580d](https://github.com/gilbert-rothanglien/sprigUI-rust/commit/ed7580d), the previous reactive release. These measurements are local Windows x64 MSVC results. The initial experiment with a clipped preview failed exact pixel comparison on eight format frames. The final converter invalidates the complete frame when changing formats or replacing the source. Sliders and estimate updates can reuse the preview. The final release also uses `opt-level="z"` for usvg and rfd. The application results include those settings.

## Converter

| Metric | Baseline | Final |
| --- | ---: | ---: |
| Quality click through paint | 961 µs | 428 µs |
| DPI click through paint | 981 µs | 436 µs |
| Scale click through paint | 974 µs | 426 µs |
| Format click through layout | 97 µs | 97 µs |
| Format click through paint | 1,077 µs | 1,087 µs |
| Warm process launch | 107.438 ms | 107.705 ms |
| Rust entry to first frame | 43.883 ms | 43.875 ms |
| Working set | 42,692,608 B | 42,553,344 B |
| Private bytes | 21,409,792 B | 21,168,128 B |
| Executable | 15,273,984 B | 15,252,992 B |

Seven measured pairs alternate order after one excluded warmup pair. See [slider samples](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/state/controls.csv), [format samples](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/state/formats.csv) and [launch samples](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/state/milestone.csv). The first process launch took 108.56 ms and 279.36 ms respectively. First-frame timing can precede preview loading. Working set and private bytes are sampled 550 ms after the report. The launch and format differences are small and do not establish improvements.

Interaction timings are medians of per-process medians on the same 1040 × 700 bitmap, without a concurrent encoder. The slider test uses 31 measured clicks per control after three warmups. Compare the ClickPaintUs columns across builds. The reference path in the new binary also forces full drawing. All 102 slider comparisons in each candidate process matched its full redraw. Each format process warms all 15 formats and measures 60 more switches. All 120 paired format frame hashes matched. The separate HWND versus bitmap window comparison passed.

## Individual development steps

The [fixture](../../tests/milestone.html) contains a text input, a second view of the field and 15 rows. Values are median microseconds on a 640 × 480 software bitmap, 101 samples after 10 warmups. Each row adds to the previous one. [Raw results](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/state/stages.csv) include a final pixel checksum for each workload. Checksums were identical across stages.

| Stage | Text update | Rotate rows | Rename row | Unchanged paint |
| --- | ---: | ---: | ---: | ---: |
| Baseline | 194.4 | 195.8 | 188.8 | 267.9 |
| Automatic sync | 310.1 | 191.0 | 186.2 | 275.7 |
| Bound input and leaf reuse | 18.2 | 197.0 | 193.3 | 274.3 |
| Keyed reconciliation | 18.1 | 17.3 | 24.9 | 311.7 |
| Fragment expansion | 18.5 | 16.7 | 25.1 | 264.2 |
| Retained redraw | 18.8 | 24.8 | 24.8 | 19.1 |
| Final | 18.3 | 17.3 | 25.8 | 18.8 |

These are sequential development measurements, one run per stage. The baseline uses explicit setters, data-bind and inline markup. Later stages use generated state, bind:value and an expanded fragment with the same visual content. The first three workloads include synchronization and layout. Unchanged paint measures a clean frame and does not represent an edit. The separate alternating text test measured 181.7 µs clipped and 297.0 µs full paint on the same page, with exact bitmap equality for all 31 frames. It checks a bounded clip for each of the 30 changes after initialization. Direct2D clipping reduces drawing work. The host still presents the full software bitmap.

## Reproduce the final comparisons

From the repository root, set up two clean checkouts at the baseline and this revision. Run `cargo build --release --locked` and `cargo test --release --locked --no-run` in each converter directory (`image-converter` on the baseline and `example/image-converter` here). Copy the two release binaries into the final checkout under `example/image-converter/target/compare` as `reactive-old.exe` and `reactive-new.exe`, and the reported test binaries as `oldtest.exe` and `newtest.exe`. Run on an idle interactive desktop.

```powershell
./example/image-converter/compare-sliders.ps1
./example/image-converter/compare-formats.ps1
./example/image-converter/compare.ps1 -Reactive -Report milestone
cargo test --release --locked --manifest-path example/image-converter/Cargo.toml converter_pixels -- --ignored
cargo test --locked --no-default-features --features reactive,probe --example queue
cargo test --release --locked --config profile.release.lto=false --no-default-features --features reactive,probe --test milestone -- --nocapture --test-threads=1
```

Only the small framework fixture disables release LTO. The converter uses its standard release profile. The earlier development stages are recorded measurements from intermediate builds.
