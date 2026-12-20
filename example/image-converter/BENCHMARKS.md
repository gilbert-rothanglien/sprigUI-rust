# Sprig Convert benchmarks

The [latest paired results](../../native/bench/state/README.md) cover model synchronization, list updates, reusable fragments, slider controls and retained rendering. The measurements below document earlier releases.

## Reactive converter

The final build uses `opt-level="z"` for Sprig Convert and Sprig Native. Codec dependencies keep their existing settings. The [startup measurements](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/image-converter/bench/reactive.csv) passed the unchanged size, memory and startup checks. Seven paired warm launches produced these medians.

| Metric | Previous converter | Reactive, final profile |
| --- | ---: | ---: |
| Click through layout | 942 µs | 96 µs |
| Click through paint | 2,008 µs | 1,087 µs |
| Process launch | 107.53 ms | 107.47 ms |
| Rust entry to first frame | 42.57 ms | 43.24 ms |
| Working set | 42,455,040 B | 42,528,768 B |
| Private bytes | 21,078,016 B | 21,319,680 B |
| Executable | 15,350,784 B | 15,273,984 B |

The [paired format test](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/image-converter/bench/formats.csv) measured 89.8% less time through layout and 45.9% less time through paint. All 120 paired format frames matched byte for byte. All 102 slider comparisons and the separate desktop window comparison passed. Updates still redraw the visible page. Structural changes still rebuild the tree.

Warm launch times were effectively unchanged. The excluded first launch took 112.73 ms for the baseline and 2,170.03 ms for the new executable. The latter reported 42.26 ms inside Rust. The cause of the additional time is unknown. This run cannot establish a cold-start improvement.

### Original profile experiment

The previous compact converter at [30ce88c](https://github.com/gilbert-rothanglien/sprigUI-rust/commit/30ce88c) provides the baseline. Both versions use the same stylesheet, sample, codecs, format order and 1040 × 700 software surface. The reactive template expands one button over all 15 output formats. The earlier release settings produced these [format timings](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/image-converter/bench/formats-balanced.csv) and [process measurements](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/image-converter/bench/reactive-balanced.csv).

| Median | Previous converter | Reactive, original profile |
| --- | ---: | ---: |
| Click through layout | 924 µs | 92 µs |
| Click through paint | 1,980 µs | 1,106 µs |
| Process launch | 108.80 ms | 113.75 ms |
| Rust entry to first frame | 44.17 ms | 45.77 ms |
| Working set | 42,450,944 B | 42,590,208 B |
| Private bytes | 21,291,008 B | 21,372,928 B |
| Executable | 15,350,784 B | 15,357,952 B |

The original profile missed the no-growth check by 7,168 bytes. Each test process selects every format once as warmup, then times 60 switches without concurrent encoding. The table reports the median of seven process medians per build after one excluded pair. Each process uses the upper middle sample of 60. Each pair compares one complete bitmap per format by SHA-256, including the warmup pair. All 120 comparisons matched. The process test alternates launch order and samples memory 550 ms after the first frame. It does not wait for the preview or measure peak memory.

### Repeat the reactive comparison

Build both release binaries with locked dependencies, keeping the baseline in a separate checkout. Place them under `example/image-converter/target/compare` as `reactive-old.exe` and `reactive-new.exe`. Copy only the `format_frames` test from [ui_tests.rs](src/ui_tests.rs) into the baseline test module. Run `cargo test --release --locked --no-run` inside each converter directory and copy the two reported test executables into the same comparison directory as `oldtest.exe` and `newtest.exe`.

```powershell
./example/image-converter/compare-formats.ps1 -Pairs 7
./example/image-converter/compare.ps1 -Reactive -Pairs 7
cargo test --locked --no-default-features --features reactive --test reactive
```

## Earlier compact host milestone

The baseline is the converter built from [49710ad](https://github.com/gilbert-rothanglien/sprigUI-rust/commit/49710ad) with its Tao window host. The candidate uses the same HTML, CSS, sample image, codecs and options. The compact host handles mouse capture, scrolling, dropped file paths, window resizing and worker notifications. It keeps input methods enabled for native file dialogs.

### Startup and memory

Windows x64 MSVC release builds. The [benchmark script](compare.ps1) rotates three launches per round. Round zero warms each mode and is excluded. These are medians of seven measured rounds using the bundled 1440 × 960 Dusk SVG in a default 1040 × 700 logical window. See [all launches](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/image-converter/bench/startup.csv).

| Metric | Baseline | Compact + HWND | Compact + mapped bitmap |
| --- | ---: | ---: | ---: |
| Process launch to report | 115.97 ms | 104.58 ms | 102.38 ms |
| Rust entry to first frame | 51.47 ms | 35.55 ms | 33.81 ms |
| Working set | 45,715,456 B | 43,614,208 B | 40,169,472 B |
| Private bytes | 27,312,128 B | 26,980,352 B | 21,114,880 B |
| Executable | 15,566,336 B | 15,350,784 B | 15,350,784 B |

The last two columns use the same binary. The middle column passes `--hwnd` to isolate the window-host change. The final mode cut median launch time by 11.7%, working set by 12.1%, and executable size by 215,552 bytes. The [earlier host-only experiment](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/image-converter/bench/host-only.csv) preceded slider layout reuse. Compare each experiment with its own baseline because system load varied.

Memory was sampled 550 ms after the first report. File decoding and size estimation run asynchronously. Neither preview completion nor conversion throughput is measured here. Large inputs can require much more memory. Startup is measured through the first successful paint report, including process creation and stdout overhead. A cold start can take longer.

### Slider click to paint

[Release test](src/ui_tests.rs) timings in microseconds use the same converter and decoded sample for both strategies. The test alternates which path runs first, discards three warmup pairs, and reports medians of 31 pairs per slider. Rendering uses a full-resolution mapped bitmap. Pixel readback and file encoding are outside the timed section.

| Slider | Rebuild layout | Reuse layout |
| --- | ---: | ---: |
| Quality | 2,017 µs | 1,007 µs |
| DPI | 2,025 µs | 1,013 µs |
| Scale | 2,061 µs | 1,021 µs |

All 102 paired bitmap comparisons, including warmups, matched byte for byte. Only active slider clicks reuse the page. Format changes and updated text still trigger layout. [Median data](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/image-converter/bench/sliders.csv) is included.

### Verification

The control test exercises asynchronous preview loading, estimation, all 15 format selections, quality, DPI, scale, compression and the file-drop callback. Codec tests write and reopen each format and convert it to WebP. They also check overwrite protection and invalid input. Native file-picker interaction and OS drag initiation require separate manual testing.

The temporary window test compares the loaded sample and controls on the HWND and mapped rendering paths at four size/DPI settings and three scroll positions each. One early run differed by 10 pixels at 144 DPI after scrolling. The cause was not established. Twelve sequential reruns and both final release test runs matched exactly. No pixel tolerance was added.

### Reproduce the earlier host comparison

Run these historical commands at commit `30ce88c`. Use a disposable sibling checkout for the baseline. From the repository root in PowerShell, with an idle interactive desktop and unchanged display settings, run the following.

```powershell
git worktree add --detach ../sprig-baseline 49710ad
cargo build --release --locked --manifest-path ../sprig-baseline/image-converter/Cargo.toml
cargo build --release --locked --manifest-path image-converter/Cargo.toml
New-Item -ItemType Directory -Force image-converter/target/compare
Copy-Item ../sprig-baseline/image-converter/target/release/sprig-convert.exe image-converter/target/compare/before.exe
Copy-Item image-converter/target/release/sprig-convert.exe image-converter/target/compare/after.exe
./image-converter/compare.ps1 -Pairs 7
cargo test --release --locked --manifest-path image-converter/Cargo.toml slider_layout_equivalence -- --nocapture
cargo test --release --locked --manifest-path image-converter/Cargo.toml converter_pixels -- --ignored
```

The script writes new measurements under `image-converter/target/compare`. It fails on an increase in executable size, more than 5% higher memory or more than 10% slower startup. It checks the final mode against the baseline.
