# Optional Motion Core extensions

[API guide](../../docs/interactive.md#optional-timeline-extensions) · [Original Motion Core results](BENCHMARKS.md)

## Try the demo

Run from the repository root in PowerShell. The example keeps the original scene by default for pixel comparisons. The showcase adds a cubic path and a damped scale spring to the cover. The turn callback can log a message when playback crosses the end of the nested timeline.

```powershell
$env:SPRIG_SHOWCASE = '1'
$env:SPRIG_TRACE_TURNS = '1'
cargo run --release --locked --manifest-path example/motion-studio/Cargo.toml --features advanced
$env:SPRIG_SCROLL = '1'
cargo run --release --locked --manifest-path example/motion-studio/Cargo.toml --features advanced -- --narrow
Remove-Item Env:SPRIG_SHOWCASE, Env:SPRIG_TRACE_TURNS, Env:SPRIG_SCROLL
```

The second run uses the first 180 logical pixels of vertical scrolling. Shrink the height if needed for overflow. Scrolling pauses and scrubs the Rust timeline while CSS continues running. A manual play action can resume the clock until the next scroll change. The scroll test uses a 410 by 400 viewport and checks both directions and detachment.

## Measurements

Windows x64 release builds on the same desktop. The baseline is the saved local build immediately before this milestone. [compare.ps1](../kinetic/compare.ps1) interleaves launch order, discards a warmup round and reports medians. Desktop measurements use three measured launches. Launch is elapsed time to the first frame notification including process creation. Memory is the working set 700 ms later in decimal MB. Frame tests run at 1040 by 700 with 10 warmups and 121 measured frames per run. They include synchronization and painting to a bitmap, excluding desktop presentation. Frame columns report the median of each run's median and p95 in microseconds.

### Motion Studio implementation stages

Five measured offscreen rounds per build. Each row includes the changes above it except the default control and the separate showcase. Early builds included an endpoint callback bug. They are recorded for comparison only.

| Stage | EXE bytes | Frame median / p95 (µs) | Launch (ms) | Working set (MB) |
|---|---:|---:|---:|---:|
| prior, original | 790,528 | 941 / 1065 | 48.48 | 28.07 |
| next, extensions disabled | 790,528 | 936 / 1099 | 54.87 | 28.39 |
| seq, labels, nesting and callbacks | 808,960 | 943 / 1081 | 49.14 | 28.26 |
| physics, spring and path support | 811,008 | 929 / 1126 | 48.50 | 28.32 |
| advanced, scroll support | 812,032 | 944 / 1103 | 48.99 | 28.21 |
| tuned, corrected callbacks and ordered insertion | 807,936 | 949 / 1092 | 48.81 | 28.31 |
| showcase, tuned with spring and path active | 807,936 | 927 / 1079 | 48.75 | 28.77 |

The tuned build removed 4,096 bytes by replacing a separate callback sort with ordered insertion at bind time. The spring/path showcase changes the scene, so its frame cost is reported separately. Scroll events are tested independently of timed frames.

### Final comparison

Seven interleaved frame rounds compared the original, both controls and both versions of the affine pivot calculation. The new calculation updates only the translation row before composing with the existing CSS and perspective matrices. Desktop runs used the four final configurations and all reported 144 paints/s.

| Stage | EXE bytes | Frame median / p95 (µs) | Launch (ms) | Working set (MB) |
|---|---:|---:|---:|---:|
| prior, original | 790,528 | 951 / 1095 | 50.26 | 28.27 |
| next, extensions off before pivot optimization | 790,528 | 943 / 1064 | — | — |
| plain, final default | 790,528 | 944 / 1067 | 50.70 | 28.38 |
| tuned, all extensions before pivot optimization | 807,936 | 959 / 1150 | — | — |
| pivot, all extensions on original scene | 807,936 | 937 / 1065 | 49.25 | 27.93 |
| demo, active spring and path | 807,936 | 948 / 1082 | 50.05 | 28.48 |

The full extension build added 17,408 bytes (17 KiB). Median frame cost on the same scene was 14 µs lower than the original. The default launch measured 0.44 ms higher. Differences this small can reflect measurement variation. These results establish no sustained frame-rate loss on this desktop. They cannot guarantee timing on other hardware.

The timed frames requested no layout and allocated no Rust heap memory on the rendering thread. The sampled BGRA frame SHA-256 prefix matched the original for every unchanged scene (`E673FD1A41C8135`). The active showcase matched its pre-optimization image (`DB5CC4517DF5B3B`). A unit test checks the optimized pivot against the full product across 21 positions with translation, scale and rotation around three axes.

### Kinetic control

All added code lives behind Motion Core feature gates or in Motion Studio. Kinetic does not enable these features. Its release binary remained 765,952 bytes and the executable code section retained SHA-256 prefix `fd248aa4fba8469c`. The Kinetic control applies across the Studio stages. Five measured rounds per mode.

| Build | CPU median / p95 (µs) | GPU readback (µs) | GPU submission (µs) | CPU / GPU launch (ms) | CPU / GPU working set (MB) |
|---|---:|---:|---:|---:|---:|
| prior | 6141 / 6488 | 720 / 849 | 199 / 345 | 50.45 / 52.40 | 30.45 / 52.80 |
| next | 6088 / 6489 | 717 / 811 | 197 / 331 | 51.36 / 53.79 | 30.77 / 52.71 |

GPU submission times cover CPU work through submission. The first native GPU frame appeared at 229.59 ms before and 223.57 ms after. Desktop runs verified native presentation and recorded 144 paints/s in both modes. Startup values vary even for the same compiled code.

## Reproduction

Use the [staging instructions](BENCHMARKS.md#repeating-the-comparison) for each release binary and its test harness. Stage the original source as `prior` and the Kinetic candidate as `next`. For Studio, stage the default build as `plain` and add `--features advanced` to both Cargo commands for `pivot`. Copy the pivot pair to `demo.exe` and `demo-test.exe`. The script supplies `SPRIG_SHOWCASE` for the demo stage. The historical intermediate binaries and CSVs are local benchmark artifacts.

Run sequentially from example/kinetic.

```powershell
./compare.ps1 -Studio -Stages prior,plain,pivot,demo -Pairs 7
./compare.ps1 -Studio -Desktop -Stages prior,plain,pivot,demo -Pairs 3
./compare.ps1 -Stages prior,next -Pairs 5
./compare.ps1 -Desktop -GpuMemory -Stages prior,next -Pairs 3
```
