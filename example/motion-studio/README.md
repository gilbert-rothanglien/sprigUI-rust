# Motion Studio

A Windows stress test for [Sprig Native CSS transforms](../../docs/interactive.md#css-transforms-and-opacity). The [build script](build.rs) creates 288 anonymous tiles with staggered negative animation delays. The [stylesheet](ui/style.css) controls the wave, the perspective card, and hover transitions. Rust controls playback and measures paint rate. No JavaScript or browser runtime is involved.

![Motion Studio wave and projected card](preview.png)

This preview uses a fixed 60 Hz simulation clock. The desktop meter counts paints in real time.

## Run from the repository root

```powershell
cargo run --locked --release --manifest-path example/motion-studio/Cargo.toml
cargo run --locked --release --manifest-path example/motion-studio/Cargo.toml -- --gpu
cargo run --locked --release --manifest-path example/motion-studio/Cargo.toml -- --narrow
```

The example enables [Motion Core](../../docs/interactive.md#sprig-motion-core) by default. Drag the scrubber to seek or click **Reverse** to change timeline direction. CSS keyframes run independently. Add `--no-default-features` before any `--` to build the original CSS-only demo. See the [current benchmarks](BENCHMARKS.md).

Use **Pause** to freeze the wave and card while keeping hover effects active. **Restart** resets the keyframe clock. **Shift phase** advances it by 2.5 seconds, including while paused. Select 0.5×, 1× or 2× to adjust time. Narrow windows use a 16-column field and put the card below it.

The default uses the retained software bitmap. `--gpu` asks Direct2D to select a device for its window target. It does not load Kinetic's 3D mesh pipeline. The card is HTML boxes and text projected onto a plane.

## Optional extensions

Run `cargo run --release --locked --manifest-path example/motion-studio/Cargo.toml --features advanced` to enable all three extensions. See [the demo commands and measurements](EXTENSIONS.md) for the spring and path showcase, callback tracing and narrow scroll mode.

## Original CSS-only measurements

Windows x64 release build, same desktop as the [Kinetic comparison](../kinetic/BENCHMARKS.md#css-transform-engine-control). Motion Studio weighs **768,512 bytes**. Five software test runs reported median frame times of 0.913, 0.923, 0.945, 0.868 and 0.892 ms. The median of those medians was **0.913 ms** and the median p95 was **1.071 ms**. Offscreen timing includes animation, synchronization and painting at 1,040 × 700 with 10 warm-up and 121 timed frames. It excludes window presentation.

The first implementation applied an opacity layer to every tile and took 72.49 ms in one development run. Drawing single fills with brush alpha avoids those layers. Against the original layer raster, a sample of the wave field differed by at most two levels per 8-bit color channel, with mean absolute error 0.034. Groups with multiple draws still use opacity layers.

| Desktop mode | Internal first paint | Working set | Private commit | Paints/s |
| --- | ---: | ---: | ---: | ---: |
| Default | 32.03 ms | 28.95 MB | 12.99 MB | 144 |
| Direct2D automatic device | 196.39 ms | 45.50 MB | 60.54 MB | 144 |
| Narrow | 29.97 ms | 23.28 MB | 8.86 MB | 144 |

Each desktop row is one launch with `--measure`. Internal timing starts at entry to the app. Process memory was sampled 700 ms after the first paint signal. Paint rates depend on the monitor and host, and do not measure scanout. The default software path is a good fit for this scene.

## Verification

```powershell
cargo test --locked --release --manifest-path example/motion-studio/Cargo.toml -- --nocapture --test-threads=1
```

The stress test reuses one page, asserts clean synchronization and checks that each timed frame has zero Rust heap allocations on the rendering thread. The counter excludes DirectWrite, Direct2D and the GPU driver. The controls test compares partial repaint pixels with a full redraw and checks pause, hover, transformed clicks, speed changes, scrolling and a narrow layout. The offscreen capture is written to the ignored `target/studio.bgra`.
