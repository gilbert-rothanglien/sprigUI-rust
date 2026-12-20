# Comparing Sprig Native builds

Generated CSV and JSON results stay local. The published reports link to the archived data at [917ca80](https://github.com/gilbert-rothanglien/sprigUI-rust/tree/917ca800e0d4d2c4b3d18bcda15d5fd651cbb4b4/native/bench).

Run these commands from native/ in PowerShell with Windows x64 MSVC Rust, Node 22+ and the same installed fonts, display settings and power mode. Close other workloads. Leave SPRIG_HTML unset. Keep the four documents and linked CSS unchanged. Use the same probe and toolchain throughout.

```powershell
./bench/snapshot.ps1 before
# Make one optimization, then build the candidate.
./bench/snapshot.ps1 after
node bench/compare.mjs before after
node bench/compare.mjs --embedded before after
./bench/startup.ps1 -Before beforeembed -After afterembed
node bench/generate.mjs before after
./bench/startup.ps1 -Document pages/index.html
```

Snapshot names overwrite prior artifacts of that name under target/compare. Use distinct names for intermediate builds. The historical patches below target the layout in commit `49710ad`, before the workspace moved to the repository root. Check out that commit in a disposable clone before using them. To reproduce the [third milestone](milestone3/README.md), use a disposable project copy and apply `git apply bench/milestone3/baseline.patch` before the first snapshot. Reverse with `git apply -R bench/milestone3/baseline.patch` before building after. For the [second milestone](milestone2/README.md), start from the third milestone baseline and apply bench/milestone2/baseline.patch. For the earlier baseline apply bench/restore-baseline.patch on top of the second milestone baseline. The patch retains the probe and generator example.

The embedded probe uses the compiled journal tables with live loading disabled. Run the live comparison first with the same build names. The embedded comparison also verifies both widths against the corresponding live pixel hashes. The normal viewer and its embedded build exclude both probes.

## Reading the results

* compare.mjs accepts two or more identifiers in cumulative order. It generates 64 multilingual paragraphs with two media queries and includes the checklist, journal and converter UI without dynamic bindings. Every build reads the same files at 410 and 1040 by 700. Inputs are hashed before and after. Each build takes each process position twice in rotating, reversed orders. Each process uses two warmups and 15 samples. CSV contains raw observations. JSON contains upper medians in the order compile including file I/O, layout, paint through EndDraw, allocation calls, bytes requested, and total time. Time units are ns. Console output shows total μs and calls.
* The Rust allocator counts allocation and reallocation requests including zeroed allocations. The counters add overhead. COM resources, window startup, teardown and native allocations are outside these counts. Each process reuses a 96 DPI Direct2D software WIC target. The final top and scrolled frames must match byte for byte across every process. A mismatch leaves expected.raw and frame.raw for inspection. This covers the sampled viewports only.
* Exit fails on any pixel difference, increased median calls, over 1% more requested bytes, over 5% slower total or a phase above 110% plus 10 μs compared to either baseline or preceding stage. These tolerances flag changes for investigation. Small differences can be noise.
* generate.mjs compares Image::rust on the same documents using six alternating pairs, 31 batches of 64 per process. It rejects time increases above 5%. Sizes are generated source bytes. The unit test checks repeated row reuse.
* startup.ps1 opens real release windows, discards a warmup pair, and compares seven pairs by default. It fails above 10% slower startup or 5% higher private bytes or working set. It writes startup.csv to target/compare. The default is the embedded page. Supply -Document for live compilation.
* map.mjs uses MSVC section 0001 and attributes each interval to the first crate in a Rust v0 symbol at its start. Shared addresses count once. LTO, inlining, padding, generics and missing names limit attribution. Data, resources, imports and external DLLs are excluded. Compare actual executable lengths separately.
