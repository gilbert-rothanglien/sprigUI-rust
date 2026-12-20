# Embedded viewer benchmark

The starting binary was the previous milestone's 606,208-byte embedded Field Notes viewer. Its SHA-256 matched the archived release. The candidate uses the same journal tables, CSS, Taffy layout features, DirectWrite text and Direct2D drawing. The live viewer, studio and interactive applications retain Tao. These results apply to the read-only embedded executable on Windows x64.

## Final results

Eleven measured pairs, alternating order, with the first pair excluded as warmup. Default 1040 × 700 journal, software presentation, 96 DPI.

| Metric | Frozen baseline | Final | Target |
|---|---:|---:|---:|
| Median launch to report | 70.858 ms | 44.735 ms | <45 ms |
| Median Rust entry to first frame | 57.93 ms | 31.85 ms | |
| Median working set | 31,309,824 B | 22,663,168 B | <25,000,000 B |
| Median private bytes | 13,848,576 B | 7,094,272 B | |
| Executable | 606,208 B | 428,032 B | <550,000 B |

Seven of eleven measured launches were below 45 ms. The range was 41.87–48.87 ms. These are repeated launches with warm caches. The median clears the target by 0.265 ms and may change with machine load. No cold-start guarantee is implied.

All 12 window comparisons matched. The [live](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone3/live.json) and [embedded](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone3/embedded.json) offscreen measurements passed their regression gates. The slowest relative change was the wide embedded journal, from 1.887 to 1.912 ms. No broad rendering speedup is claimed. All nine workspace tests passed.

Release SHA-256 is CA51343C482432D007655967C9A48CC6EEDAA54BAA7E676262951F26B3C33D47. The frozen baseline is 35F933690F1FBDF657F1FC44746869E2AE6C40E1FC3173F84089D08279D0B6D6.

## Experiments

See the [paired medians](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone3/summary.csv) and [raw launches](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone3/startup.csv). Each row compares a specific candidate to the frozen base3 binary. Use the paired baseline for each experiment because machine load changed across runs. The early comparisons used three measured pairs plus one warmup. Only the finalists received longer runs. Timing is wall time from process launch through first frame report. The working set is sampled 550 ms later, excluding startup peaks. All sizes use decimal units.

| Build | Experiment |
|---|---|
| win3 | Standalone Win32 message loop with original HWND target |
| dc3 | Direct2D device context presentation |
| ime3 | Device context with input method initialization disabled on the read-only viewer thread |
| fast3 | Original HWND surface with the same thread-local input choice |
| present3 | Immediate presentation |
| parallel3 | Prepare factories in a worker |
| idle3 | Shrink the surface after idle, rejected because memory stayed high |
| bitmap3 | Force bitmap remoting |
| wic3 | Present a Windows Imaging Component bitmap using GDI |
| section3 | Replace COM factory activation with an anonymous mapped bitmap |
| agile3 | Prepare the mapped bitmap in a worker and transfer an agile reference |
| sync3 | Seven-pair confirmation of section3 |
| final3 | Synchronous mapped surface with checked presentation, original target fallback and GPU option |

The final implementation keeps a full-resolution buffer throughout. No working-set trimming, smaller viewport or rendering feature removal was used. Memory grows with physical pixel count. The fallback may use more memory. At this milestone only the standalone viewer used this host. [Interactive applications](../../../example/image-converter/BENCHMARKS.md) now share its rendering path.

## Verification and reproduction

These historical paths and commands refer to commit `49710ad`. For the current tree see [the interactive guide](../../../docs/interactive.md). Use the [benchmark instructions](../README.md) with [this baseline patch](baseline.patch) in a disposable copy. New host files remain unreferenced in the patched baseline. Build snapshots named before and after, then run the live and embedded comparisons. For the real-window measurements use the following commands from native/.

```powershell
./bench/startup.ps1 -Before beforeembed -After afterembed -Pairs 11
cargo test --release --locked --no-default-features --bin viewer -- --ignored
```

The interactive test opens a temporary client window and compares RGB pixels between the original software HWND renderer and the new bitmap path. It checks four size/DPI combinations including a return to the original size and three scroll positions each. The comparison is limited to the journal. The offscreen probe covers additional fixtures through the shared renderer and excludes window presentation. No pixel data is persisted by the interactive test.
