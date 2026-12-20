# Shared host verification

The compact window host now accepts any embedded application implementing the Sprig Native Application trait. [Sprig Convert results](../../../example/image-converter/BENCHMARKS.md) cover the interactive app. This check isolates the effect on the standalone Field Notes journal.

Seven measured pairs follow a discarded warmup pair. Both executables opened the same compiled document in a 1040 × 700 logical window using software rendering. Working set and private bytes were sampled 550 ms after the first report. See [the paired runs](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone4/startup.csv).

| Metric | Previous embedded viewer | Shared host |
| --- | ---: | ---: |
| Median launch to report | 43.39 ms | 43.21 ms |
| Median Rust entry to first frame | 31.37 ms | 30.51 ms |
| Working set | 22,736,896 B | 23,339,008 B |
| Private bytes | 7,131,136 B | 7,286,784 B |
| Executable | 428,032 B | 431,104 B |

The shared host costs 3,072 executable bytes and about 0.60 MB of working set on this workload. Startup is effectively unchanged. The three previous targets of 550 KB, 25 MB and 45 ms still hold for these medians. These are warm measurements on one PC.

The [live](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone4/live.json) and [embedded](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone4/embedded.json) probes passed all ten fixture and viewport cases. These tests compare the same top and scrolled pixels, allocation requests and stage timings as the [previous suite](../README.md). The real-window journal test also matched all 12 comparisons. Small timing changes went both ways.

To repeat the comparison, build commit 49710ad and main in separate worktrees using the [snapshot script](../snapshot.ps1) in each native directory. Copy the baseline snapshots under native/target/compare beside the new ones, and run the live, embedded and startup comparisons from the [measurement guide](../README.md).
