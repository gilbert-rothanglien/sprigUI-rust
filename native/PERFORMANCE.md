# Sprig Native release measurements

See the [embedded window benchmarks](bench/milestone3/README.md), [live and embedded results](bench/milestone2/README.md), [previous optimization results](bench/RESULTS.md) and [benchmark instructions](bench/README.md).

## Earlier renderer comparison

Windows x64, 1040 × 700 logical pixels, December 19, 2026. Medians of three runs in alternating order per mode, excluding the first pair. Memory is in decimal MB. See [viewer readings](viewer-results.csv) and [Form Studio readings](studio-results.csv).

| Page | Direct2D target | Launch through first report | Rust entry through first EndDraw | Private MB | Working set MB |
|---|---|---:|---:|---:|---:|
| Field Notes, opened from disk | Software | 103.2 ms | 75.1 ms | 14.54 | 36.36 |
| Field Notes, opened from disk | Automatic | 266.0 ms | 242.0 ms | 58.40 | 53.61 |
| Form Studio | Software | 110.9 ms | 88.6 ms | 27.36 | 40.86 |
| Form Studio | Automatic | 267.4 ms | 242.4 ms | 60.59 | 53.93 |

[measure.ps1](measure.ps1) starts a process, waits for the first successful Direct2D EndDraw report, samples memory 550 ms later and waits for the test window to exit. First report includes launch and stdout notification overhead. It does not measure physical screen presentation. Private bytes measure private committed memory. Working set includes resident shared pages. Neither includes separate GPU allocations. These small samples characterize the tested machine and pages only. Large windows, high DPI, longer documents and different drivers can change the results.

Software Direct2D is the default. The --gpu switch restores automatic device selection and cannot guarantee hardware acceleration. For continuous animation, compare CPU usage and frame times before choosing. The host sleeps between events, caches its window scale and size, reuses layouts on scroll and skips redundant surface resize calls.

## Repeat from native

```powershell
cargo build --release --locked --bin viewer --bin studio
./measure.ps1 -Document pages/index.html -Pairs 3
./measure.ps1 -Binary studio -Pairs 3
```

## Executable size plan

1. **Applied**. Keep whole-program LTO, one codegen unit, stripped symbols and abort-on-panic. Optimize the local package for size with z. In a controlled final-crate trial, switching s to z reduced the runtime viewer from 1,346,048 to 1,303,040 bytes with the same features. After adding repeated grid tracks and other changes, the final live binary is 1,304,576 bytes (1,274 KiB). Studio is 598,016 bytes (584 KiB).
2. **Applied for fixed documents**. The optional embedded build is 603,136 bytes (589 KiB). It retains the same layout and painting implementation but omits the ability to open another document. Keep the live build for general file use.
3. **Next experiment**. Generate a linker map and rank contributions from HTML parsing, selector matching, layout, text shaping and window creation. Check for duplicate implementations and unused dependency features. Use one shared implementation for any repeated conversions or large generic routines that the linker cannot fold.
4. **Acceptance gate**. Compare identical live inputs and feature flags. Run the workspace tests and check both responsive widths, text wrapping, inline styling and linked CSS. Alternate at least ten launch pairs on an idle machine. Keep only reductions with unchanged rendering and no repeatable startup, CPU or memory regression. Avoid binary packers that move the cost into launch time.



