# Kinetic rendering benchmarks

## CSS transform engine control

Kinetic keeps the new `transforms` feature off. The control was the 765,440-byte working executable saved immediately before this milestone (SHA-256 `FEFE0B29D12F75E9CAFF06081335870D65D730E6C3BDB13734F2C3397287EF16`). The [Motion Studio results](../motion-studio/README.md#stress-measurements) cover the enabled path. Both examples were built with locked dependencies, x64 release profiles and the existing renderer size settings.

### Final comparison

| Kinetic | Previous | Updated |
| --- | ---: | ---: |
| EXE bytes | 765,440 | 765,952 |
| CPU frame median / p95 (ms) | 6.086 / 6.485 | 6.124 / 6.501 |
| GPU readback median / p95 (ms) | 0.720 / 0.851 | 0.721 / 0.838 |
| Resident GPU submission median / p95 (ms) | 0.197 / 0.344 | 0.198 / 0.353 |
| Launch to first paint CPU / GPU (ms) | 49.00 / 55.55 | 50.11 / 55.57 |
| Working set CPU / GPU (MB) | 30.44 / 54.37 | 30.90 / 52.33 |
| GPU ready (ms) | 208.68 | 220.18 |
| Paints/s CPU / GPU | 144 / 144 | 144 / 144 |

Five measured rounds after one discarded round. See the protocol below. GPU-ready time includes driver initialization and varies more than offscreen submission. The updated median was 11.50 ms later. Median CPU work increased by 38 µs, and native submission by 1 µs. This measurement does not establish zero regression. Both versions met the display-paced workload. The new short-label stack buffer costs 512 bytes in this build and removes a per-paint UTF-16 allocation. Software first-frame bytes matched the control. The GPU scene and composition comparisons passed.

A GPU-only follow-up revealed that the old benchmark ordering always started the same binary first when exactly two modes were requested. That run showed 210.13 / 215.43 ms to GPU readiness. After fixing the rotation and retesting seven measured rounds with both launch orders, the medians were **209.54 / 210.42 ms**. First paint was 49.91 / 48.80 ms and working set was 54.40 / 52.33 MB. Both delivered 144 paints/s. The 11.50 ms difference from the original four-mode run did not repeat at that magnitude. Use `./compare.ps1 -Desktop -GpuOnly -GpuMemory -Stages standard,labels -Pairs 7` for the follow-up.

### Intermediate measurements

Separate three-round desktop comparison, identical scene, one warm-up round. Each stage includes the preceding changes. The final label change is covered by the five-round comparison above.

| Stage | Bytes | CPU / GPU launch (ms) | CPU / GPU working set (MB) | Paints/s |
| --- | ---: | ---: | ---: | ---: |
| Control | 765,440 | 50.54 / 56.84 | 30.85 / 54.38 | 144 |
| Compiler and CSS timing | 765,440 | 49.93 / 61.36 | 30.86 / 52.58 | 144 |
| Matrix and rendering integration | 764,928 | 55.94 / 61.28 | 31.08 / 55.22 | 144 |
| Single-fill optimization and cached footprints | 765,440 | 49.97 / 56.71 | 30.67 / 55.84 | 144 |

In the five-round offscreen test the two intermediate renderer stages took 6.100 / 6.103 ms on the CPU, 0.711 / 0.713 ms for GPU readback and 0.199 / 0.198 ms for resident GPU submission (medians). The compiler-only stage was measured on the desktop. The executable contains no transform runtime unless the feature is enabled.

Use the capture steps below with `standard` for the pre-transform control and `labels` for the current build. Local intermediate binaries stay in the ignored target directory. From `example/kinetic` run the following separately.

```powershell
./compare.ps1 -Stages standard,labels -Pairs 5
./compare.ps1 -Desktop -GpuMemory -Stages standard,labels -Pairs 5
```

## Process memory after GPU startup

The baseline is the exact 763,392-byte native presentation executable saved before this change (SHA-256 `E01316F56CF116CBA269FCCCA8F468D6BF548FE058FAB2D83153B349C4A93678`). Windows x64, RTX 4060, 143 Hz, 1,040 × 700, same trefoil and CSS animations. All MB figures use decimal units.

| GPU mode | First paint / GPU ready (ms) | Working set / private commit (MB) | Dedicated / shared GPU (MB) | Paints/s |
| --- | ---: | ---: | ---: | ---: |
| Saved build | 62.11 / 221.03 | 59.87 / 75.68 | 19.57 / 2.25 | 144 |
| Updated build | 50.14 / 209.11 | 54.59 / 70.76 | 19.57 / 2.06 | 144 |
| Updated with `--compact-memory` | 50.55 / 214.42 | 18.46 / 71.70 | 19.57 / 2.06 | 144 |

Medians of five interleaved desktop rounds after one warm-up round. The last two rows use the same 765,440-byte executable. Working set includes shared pages, with memory sampled 700 ms after first paint. GPU readiness uses the application clock. The 40 MB threshold applies to the sampled working set in compact mode. Private commit exceeds 40 MB in every configuration. Startup peaks and other devices can exceed these measurements.

### What changed

- [memory.ps1](memory.ps1) samples resident pages by module using Windows working set information. In one baseline snapshot the NVIDIA user-mode driver and compiler together occupied 16.0 MB and private resident pages across the process occupied 23.3 MB. These categories overlap. Module totals vary across launches.
- Kinetic has no text entry or file drop actions. Opting out of both registrations reduced working set from 60.04 to 56.39 MB in a paired three-round run. The framework defaults still support both.
- A Windows heap optimization request produced 56.42 MB against 56.32 MB without it. We removed it. Asking DXGI to discard driver caches after the initial bitmap-to-GPU handoff produced 52.79 MB against 56.64 MB in a separate three-round comparison. The saved build measured 59.96 MB in that round.
- An immediate process working set trim increased the median first-to-second GPU paint interval from 7.33 to 10.51 ms. The optional mode now calls `K32EmptyWorkingSet` after the second presentation. The median maximum interval over the first 30 GPU paint intervals was 7.49 ms with this option and 7.38 ms without it. These measurements include scheduling and presentation. They do not establish a guarantee against stalls.

### Sustained interaction

[Endurance check](endurance.ps1) samples at 250 ms intervals, sends control clicks to the launched Kinetic window, narrows it, then restores it. Each row is a single 15-second run.

| GPU mode | Highest sampled working set (MB) | Final working set / private commit (MB) | Cumulative page faults |
| --- | ---: | ---: | ---: |
| Saved build | 63.07 | 60.65 / 75.51 | 24,437 |
| Updated | 57.79 | 55.96 / 71.81 | 24,584 |
| Updated with compact memory | 28.36 | 26.52 / 73.38 | 30,453 |

A separate 60-second compact run averaged 26.19 MB across 240 samples. The highest sample was 28.26 MB, and the last was 27.05 MB with 74.21 MB committed. These intervals can miss a transient peak, particularly during initialization.

The opt-in policy evicts resident pages across the process, including active pages. It leaves allocations committed. Pages can return on demand, so subsequent operations can have extra latency, especially under memory pressure. The fault counter combines soft and hard faults. There is no periodic eviction or hard cap.

The offscreen comparison isolates the unchanged rendering loop. Median / p95 times in milliseconds were 6.100 / 6.510 → 6.097 / 6.461 for CPU, 0.717 / 0.836 → 0.717 / 0.826 for GPU readback, and 0.198 / 0.354 → 0.198 / 0.356 for resident submission. Offscreen runs bypass the desktop handoff and its memory policy.

### Reproduce the memory comparison

Use 64-bit PowerShell from `example/kinetic`. Follow the capture steps below with `$stage = 'standard'` for the current build. Use `resident` for a saved pre-change build if available. The scripts select `--compact-memory` for the `deferred` copy. Remove `resident` from the commands if you only have the updated build. Keep other workloads idle.

```powershell
Copy-Item target/perf/standard.exe target/perf/deferred.exe
./compare.ps1 -Desktop -GpuOnly -GpuMemory -Stages resident,standard,deferred -Pairs 5
./compare.ps1 -Stages resident,standard -Pairs 5
./memory.ps1 -Stage standard
./memory.ps1 -Stage deferred
./endurance.ps1 -Stages resident,standard,deferred -Seconds 15
```

## Native presentation and refresh pacing

Windows x64, GeForce RTX 4060, 143 Hz reported by Windows, 1,040 × 700 client area. The baseline is the saved **750,592-byte GPU-capable working build** immediately before the presentation changes. It includes CSS motion and asynchronous GPU startup. The older CPU-only baseline below belongs to a separate experiment.

| Cumulative GPU configuration | EXE bytes | First paint / GPU ready (ms) | Paints/s | Working set / private bytes (MB) | Dedicated / shared GPU (MB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Previous GPU with readback | 750,592 | 62.89 / 223.98 | 63 | 62.64 / 71.34 | 12.85 / 4.14 |
| DXGI and shared texture | 758,272 | 65.53 / 229.85 | 63 | 62.44 / 78.39 | 19.57 / 2.24 |
| Monitor-aware clock | 761,344 | 63.34 / 228.47 | 144 | 62.79 / 78.68 | 19.57 / 2.13 |
| Release scene buffers and cache shared bitmap | 763,392 | 61.82 / 221.06 | 144 | 59.83 / 75.89 | 19.57 / 2.26 |

GPU allocation counters totaled **21.83 MB**, below 40 MB but above the previous 16.98 MB. The DXGI window needs its own render target. The 40 MB target for total process working set remains **unmet**. Releasing CPU copies of the mesh, background and output saved 2.96 MB relative to the preceding stage. Private commit increased 4.55 MB from baseline. GPU memory, private commit and working set overlap and should not be added together. Measurements are snapshots at this window size, not peaks or limits on other displays.

| CPU mode | First paint (ms) | Working set (MB) | Paints/s |
| --- | ---: | ---: | ---: |
| Previous | 58.90 | 34.91 | 63 |
| DXGI-capable build | 62.17 | 35.09 | 63 |
| Monitor-aware clock | 60.89 | 35.96 | 144 |
| Final | 60.21 | 35.59 | 144 |

| Offscreen workload | Median / p95 (ms) |
| --- | ---: |
| Previous CPU | 6.096 / 6.579 |
| Final CPU | 6.101 / 6.497 |
| Previous GPU readback | 0.718 / 0.852 |
| Final GPU readback | 0.718 / 0.836 |
| Final resident GPU submission | 0.197 / 0.344 |

The resident path saves 72.6% of median application-thread time. It submits Direct2D composition to a device texture without waiting for readback. Offscreen timing excludes swap-chain presentation and scanout. It cannot establish GPU completion time or end-to-end latency. Desktop paint rates are rounded counts over short intervals, independent of physical scanout. Higher frame rates can increase power use.

The script uses the protocol below. GPU counters come from Windows GPU Process Memory for the launched PID, summed across adapters 700 ms after the first paint signal. Launch time starts before process creation. GPU readiness starts inside the application and ends after the first GPU draw. Desktop measurements include a real swap chain. Validation also exercised explicit readback and narrow-window presentation. The software first frame matched the previous BGRA hash. All 18 composited scene regions matched GPU readback byte for byte across both finishes, all three shapes and wide, narrow and restored widths. This check covers the mesh viewport at 96 DPI.

To compare saved builds, name the executable and test harness pairs `previous` and `lean` using the capture commands below. The previous working build and intermediate executables are local benchmark artifacts. The old CPU-only commit cannot reproduce the GPU baseline. With the current build alone use `-Stages lean`.

```powershell
./compare.ps1 -Stages previous,lean -Pairs 5
./compare.ps1 -Desktop -GpuMemory -Stages previous,lean -Pairs 3
cargo test --locked --release -- --ignored --test-threads=1
```

## Earlier GPU and CSS milestone

Windows x64, NVIDIA GeForce RTX 4060, Rust 1.100.1 MSVC, locked release builds. Baseline [c8a5ba9](https://github.com/gilbert-rothanglien/sprigUI-rust/tree/c8a5ba9) is the previous CPU-only Kinetic. These numbers describe one machine with warm caches.

### Earlier final comparison

| Configuration | EXE bytes | Frame median / p95 (ms) | First paint (ms) | Working set / private bytes (MB) | Paints/s |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline | 797,184 | 6.168 / 6.619 | 49.87 | 32.63 / 14.03 | 62 |
| Size tuning, CPU | 727,040 | 6.164 / 6.618 | 48.72 | 32.97 / 14.45 | 63 |
| Size tuning, synchronous GPU | 727,040 | 0.723 / 0.820 | 196.53 | 59.33 / 70.19 | 63 |
| Final, CPU (default) | 750,592 | 6.163 / 6.645 | 48.68 | 32.75 / 14.32 | 63 |
| Final, background GPU | 750,592 | 0.721 / 0.862 | 52.80 | 60.35 / 71.54 | 63 |

The final binary saves 46,592 bytes (5.8%). CPU frame costs stayed close to baseline. GPU rendering reduced median frame work by 88.3% and added 27.6 MB of working set over the final CPU mode. The host timer still limits actual paint frequency. The extra frame budget can support more scene work.

With `--gpu3d`, the CPU paints while a worker initializes Direct3D. The first completed GPU paint occurred 221.41 ms after application construction began (internal timer). First paint in the table includes process launch. Direct3D still reads the scene back to the host bitmap each frame. The process counters exclude a separate accounting of video memory.

### Earlier cumulative changes

This earlier run includes the same baseline and the build before background initialization. Compare rows within each run. Small changes between runs show timing noise.

| Stage | EXE bytes | CPU median / p95 (ms) | GPU median / p95 (ms) | First paint CPU / GPU (ms) | Working set CPU / GPU (MB) |
| --- | ---: | ---: | ---: | ---: | ---: |
| Baseline | 797,184 | 6.060 / 6.470 | — | 51.77 / — | 32.74 / — |
| Direct3D pass and shaders | 814,592 | 6.111 / 6.509 | 0.708 / 0.812 | 50.16 / 198.72 | 32.79 / 59.36 |
| CSS motion engine and hover transitions | 824,320 | 6.063 / 6.402 | 0.706 / 0.812 | 49.32 / 198.16 | 32.80 / 59.34 |
| Play button keyframes | 824,320 | 6.132 / 6.496 | 0.718 / 0.827 | 49.86 / 197.53 | 32.75 / 59.26 |
| Size tuning and still-frame reuse | 727,040 | 6.107 / 6.474 | 0.717 / 0.817 | 48.70 / 195.05 | 32.69 / 59.36 |

Size tuning uses Rust optimization level `s` for Sprig Native and `z` for Taffy in this example. Scene code retains level 3. The timed workload continuously rotates the scene. It does not measure the benefit of cached paused frames or simulate pointer movement.

## Method and visual checks

- [compare.ps1](compare.ps1) rotates and reverses process order, discards one warm-up round, then reports the median of five frame runs and three desktop runs per mode.
- Frame runs use a 1,040 × 700 offscreen page and the same 23,040-triangle trefoil. After ten warm-up frames, 121 fixed 1/60 s steps time advance, state sync and painting, including GPU readback. Each run reports sorted samples 61 and 115. Hardware runs force synchronous initialization before timing and assert the pass stays active.
- Desktop runs time process launch through the first frame signal, sample memory 700 ms later (decimal MB), and read the last reported paint rate. These short runs do not measure peak memory or sustained throughput.
- All six software first frames matched byte for byte. The CSS test samples transition and keyframe colors, checks pause and hover exit, and reuses one layout.
- The hardware test compares 18 scenes across three meshes, two finishes and three camera/size cases. Worst mean absolute RGB error was 0.08470 on an 8-bit scale. At most 0.048% of pixels differed by more than eight levels on any channel. Limits are mean error below 1 and fewer than 1% such pixels.

## Capture release build pairs

For the historical comparison use separate checkouts for the baseline and matching milestone source. In each checkout, run the following from `example/kinetic` with the same toolchain. Set `$stage` to `base` for the old checkout and `final` for the new one. Point `$dir` at the same absolute directory in the current checkout both times.

```powershell
$stage = 'final'
$dir = Join-Path $PWD 'target/perf'
New-Item -ItemType Directory -Force $dir
cargo build --locked --release
Copy-Item target/release/sprig-kinetic.exe "$dir/$stage.exe"
$test = cargo test --locked --release --no-run --message-format=json |
    ForEach-Object { $_ | ConvertFrom-Json } |
    Where-Object { $_.profile.test -and $_.executable -and $_.target.name -eq 'sprig-kinetic' }
Copy-Item $test.executable "$dir/$stage-test.exe"
```

From the current checkout's `example/kinetic` directory, run each command separately with other workloads idle. Desktop measurement opens and closes real windows. Raw CSV files stay under the ignored `target/perf` directory.

```powershell
./compare.ps1 -Stages base,final -Pairs 5
./compare.ps1 -Desktop -Stages base,final -Pairs 3
cargo test --locked --release -- --test-threads=1
cargo test --locked --release compare_gpu -- --ignored --nocapture
```

## Sprig Motion Core

See the [paired comparison with Motion Studio](../motion-studio/BENCHMARKS.md). Kinetic keeps the optional timeline disabled.

The [timeline extension comparison](../motion-studio/EXTENSIONS.md) uses Kinetic as a control with all three extensions disabled.
