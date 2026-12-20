# Sprig Native release comparison

Windows x64 MSVC, Rust 1.100.1. The baseline was rebuilt from the source at the start of this milestone. The older embedded.exe in target/release was a stale 603,136-byte artifact from a previous milestone. It was archived as target/compare/legacy-embedded.exe and excluded from like-for-like comparisons.

## Cumulative changes

| Stage | Change | Live bytes | Embedded bytes |
|---|---|---:|---:|
| base2 | Current source rebuilt | 1,309,184 | 608,768 |
| small2 | Compile Taffy at opt-level z | 1,307,136 | 607,232 |
| drop2 | Skip unused drop registration on the standalone viewer | 1,307,136 | 607,232 |
| tree2 | Reserve bounded layout capacity from the body subtree | 1,307,648 | 607,232 |
| font2 | Cache the base paragraph format directly | 1,306,624 | 606,208 |

[MSVC map estimates](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone2/sizes.csv) put Taffy at 173,271 bytes initially and 172,030 live or 172,035 embedded after tuning. These are approximate symbol intervals after LTO. Taffy retains its block, flexbox and grid algorithms. A consuming workspace sets its own Cargo release profile. To match the size setting, add the following to that workspace root.

```toml
[profile.release.package.taffy]
opt-level = "z"
```

Applications continue to receive dropped files by default. Only the plain viewer opts out because it has no drop handler. Opening HTML via the live executable still uses the command line. The final build uses a default trait method for the option so Application remains usable as a trait object. The intermediate host experiment used an associated constant.

The first reservation experiment requested 79,960 bytes on the checklist compared with 78,760 previously. This exceeded the 1% limit and was rejected. The revised version leaves the default 16-slot capacity on bodies below 32 nodes. Larger bodies reserve up to 144 entries, then grow as necessary. This bounds speculative allocation for documents with many collapsed or hidden nodes. It cannot guarantee reduced allocation for every document.

See [benchmark instructions](../README.md) for reproduction, thresholds and measurement scope. The [baseline patch](baseline.patch) restores the previous runtime with the new benchmark support in place.

## Rendering

The [live results](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone2/live.json) and [embedded results](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone2/embedded.json) include all five stages. Each cell has 150 measured iterations across ten processes. Offscreen pixels matched exactly at the top and after scrolling. The two embedded cases also matched the live journal. Coverage is limited to these viewports and the software WIC target. The timings include Rust allocation counters. Requested bytes count repeated requests and reallocations. They exclude DirectWrite and Direct2D allocations.

| Fixture | Width | Median total μs before → after | Requested bytes before → after |
|---|---:|---:|---:|
| Checklist | 410 | 727 → 726 | 78,760 → 78,760 |
| Checklist | 1040 | 770 → 764 | 78,760 → 78,760 |
| Journal | 410 | 2,774 → 2,780 | 485,582 → 440,414 |
| Journal | 1040 | 2,865 → 2,825 | 483,006 → 437,838 |
| Converter UI | 410 | 3,304 → 3,297 | 880,736 → 715,552 |
| Converter UI | 1040 | 3,411 → 3,377 | 847,896 → 682,712 |
| Cards | 410 | 4,489 → 4,554 | 1,243,135 → 1,091,151 |
| Cards | 1040 | 4,659 → 4,614 | 1,243,135 → 1,091,151 |
| Embedded journal | 410 | 1,796 → 1,805 | 326,128 → 280,960 |
| Embedded journal | 1040 | 1,886 → 1,875 | 323,552 → 278,384 |

The largest total slowdown was 1.46% on narrow cards. No case exceeded the 5% total-time threshold. There is no clear universal rendering speedup. The [rejected reservation](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone2/rejected-reservation.json) is included separately.

## Real window startup

[Raw paired runs](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/milestone2/startup.csv) use separate matched baselines for each candidate. Exclude run zero, the first pair. Intermediate builds have three measured pairs each and the final build has seven per mode. The journal opens from disk in live mode and from static tables in embedded mode. Launch time includes process creation through the first EndDraw report. This measures repeated starts with a warm file cache. Memory was sampled 550 ms after the report.

| Median | Live before → after | Embedded before → after |
|---|---:|---:|
| Launch ms | 62.67 → 59.70 | 59.89 → 55.61 |
| Rust entry to first EndDraw ms | 48.15 → 43.51 | 47.87 → 42.73 |
| Private bytes | 13,987,840 → 13,770,752 | 13,922,304 → 13,549,568 |
| Working set bytes | 31,657,984 → 29,532,160 | 31,219,712 → 28,979,200 |

These numbers apply to the standalone viewer on this machine. Workloads using file drops retain the registration cost. The converter fixture measures its static UI only. It excludes image decoding, preview pixels and conversion.
