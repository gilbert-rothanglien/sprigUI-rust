# Sprig Native optimization results

Windows x64 MSVC, rustc 1.100.1, Node 26.14.0. See [method and thresholds](README.md). Four cumulative builds ran against identical inputs. The second build looks up borrowed strings before allocating. The third shares up to 32 immutable brushes and 16 font family names per surface. The fourth traverses children directly and adds build-time row sharing. Each stage passed the timing and allocation thresholds against its predecessor and the baseline.

| Document | Width | Total μs before → after | Rust allocation calls before → after |
|---|---:|---:|---:|
| Checklist | 410 | 746 → 757 | 504 → 415 |
| Checklist | 1040 | 770 → 761 | 504 → 415 |
| Journal | 410 | 2784 → 2756 | 2825 → 2231 |
| Journal | 1040 | 2837 → 2801 | 2822 → 2228 |
| Converter | 410 | 3370 → 3286 | 7821 → 5747 |
| Converter | 1040 | 3477 → 3400 | 7795 → 5720 |
| Cards | 410 | 4663 → 4503 | 11047 → 7080 |
| Cards | 1040 | 4762 → 4615 | 11047 → 7080 |

[All stage medians and frame hashes](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/results.json) cover 120 measured iterations per build and case. A preliminary scrolling fixture produced one pixel comparison failure of unknown cause. Thirty repeat renders and a full rerun matched. The final fixture uses two supported media rules to exercise repeated rows. All top and scrolled frames matched byte for byte in the final run. Timings include allocation counter overhead. The narrow checklist took 11 μs longer. Resource sharing showed mixed timings so no independent speedup is claimed.

## Launch and memory

[Seven alternating pairs](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/startup.csv) after a warmup pair, live journal, software rendering. Upper precision in the CSV exceeds measurement accuracy. Startup is effectively unchanged. The memory readings are samples 550 ms after first frame. They do not bound peak usage or memory for other documents.

| Metric | Before | After |
|---|---:|---:|
| Process launch through report | 77.32 ms | 77.62 ms |
| Rust entry through EndDraw | 61.48 ms | 61.83 ms |
| Private bytes | 14,381,056 | 14,290,944 |
| Working set bytes | 33,976,320 | 33,943,552 |
| Viewer executable bytes | 1,308,160 | 1,309,184 |

## Code size

[Generator measurements](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/generation.csv) show 14–33% less time to emit Rust source. Reusing identical media rows reduced the cards source from 12,716 to 11,581 bytes. Other generated documents grew by two punctuation/spacing bytes. The linked viewer grew by 1 KiB with the caches and other changes.

[Baseline](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/before.csv) and [candidate](https://github.com/gilbert-rothanglien/sprigUI-rust/blob/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench/after.csv) estimate bytes by crate. The biggest third-party code contributors in the candidate are Taffy (173,271), html5ever (98,352), Tao (66,042), selectors (29,795), hashbrown (22,774) and cssparser (18,652). The estimates cover linked code only. Attribution is approximate after LTO.

For the next size experiment, compare package-level size optimization for Taffy, keeping grid, flexbox and block layout enabled. Re-run the same fixtures and real window gate. For packaged apps with fixed content, also measure the existing embedded-only build separately because it omits live document loading.
