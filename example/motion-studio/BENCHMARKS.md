# Sprig Motion Core measurements

Windows x64 release builds on one 144 Hz desktop. The baseline is the local CSS transform build immediately before Motion Core. All desktop modes reported 144 paints/s. Small differences between runs can reflect scheduling and cache state.

See [the follow-up comparison](EXTENSIONS.md) for the optional timeline extensions.

## Motion Studio

| Stage | EXE bytes | Frame median / p95 (ms) | Launch / Rust first paint (ms) | Working set (MB) |
|---|---:|---:|---:|---:|
| before (CSS) | 768,512 | 0.868 / 0.974 | 52.69 / 36.45 | 28.16 |
| core (compiled out) | 768,512 | 0.864 / 0.961 | 52.82 / 36.89 | 28.23 |
| idle (enabled, unbound) | 776,192 | 0.943 / 1.101 | 53.86 / 36.94 | 28.05 |
| active (timeline and controls) | 799,744 | 0.978 / 1.141 | 51.22 / 35.80 | 28.49 |
| compact (in-place sort and matrix reuse) | 799,744 | 0.948 / 1.103 | 50.21 / 35.00 | 28.38 |
| size (app opt-level s) | 790,528 | 0.981 / 1.125 | 52.91 / 36.94 | 28.25 |
| shared (final, shared CSS easing) | 790,528 | 0.940 / 1.102 | 51.71 / 36.36 | 28.29 |
| off (final CSS only) | 761,344 | 0.860 / 0.955 | 53.03 / 38.06 | 28.67 |

The final demo adds 579 animated properties and playback controls to the original 288 tiles and perspective card. This costs 22,016 bytes and 72 microseconds per median frame (+8.3%) against the original. Compared with the final CSS-only build the difference is 29,184 bytes and 80 microseconds. The intermediate unbound build also had measurable overhead. Leave the feature disabled when unused.

The stress test advances at a fixed 60 Hz at 1040 x 700. After 10 warmups, 121 frames include synchronization and software painting. The test checks for zero Rust allocations on the rendering thread and zero layout requests during measurement. Final BGRA frame SHA-256 prefixes match within each workload. CSS-only and unbound builds produced `8A1F9A7FBC0052E`. All four active variants produced `E673FD1A41C8135`. These checks cover the sampled frame only.

The separate release test for 1,000 staggered ElasticOut x tracks measured 13.1 microseconds median and 23.2 microseconds p95 across 501 advances. It excludes binding, CSS and rendering.

## Kinetic control

Kinetic leaves Motion Core disabled. Its executable stayed at 765,952 bytes and its PE code section had the same SHA-256 prefix (`fd248aa4fba8469c`) across all three builds. Studio-only edits do not participate in Kinetic's build.

| Stage | CPU median / p95 (us) | GPU readback (us) | GPU resident submit (us) | CPU / GPU launch (ms) | CPU / GPU working set (MB) |
|---|---:|---:|---:|---:|---:|
| before | 6094 / 6480 | 716 / 822 | 197 / 344 | 52.56 / 52.99 | 30.45 / 52.69 |
| core | 6093 / 6428 | 712 / 820 | 198 / 353 | 51.16 / 55.66 | 30.72 / 52.50 |
| after | 6087 / 6476 | 717 / 810 | 200 / 326 | 49.30 / 53.56 | 30.52 / 52.89 |

Resident submission measures CPU work until submission. GPU execution can continue asynchronously. Kinetic displayed the startup frame while initializing D3D. The first GPU frame arrived at 221.8, 219.9 and 215.3 ms respectively. Each native presentation run passed the fallback checks. GPU counters reported 19.57 MB dedicated and 2.06 MB shared across builds. Those counters are separate from process working set.

## Repeating the comparison

The [script](../kinetic/compare.ps1) rotates and reverses order, discards round zero and reports the median of each column across five frame runs or three desktop launches. Launch includes process creation through first-frame notification. Rust timing starts inside the application. Memory is sampled 700 ms after notification in decimal MB.

For each revision, run the following in each example directory. Use `before` on the original source and `after` on the candidate. For Studio's CSS-only control add `--no-default-features` to both Cargo commands and use `off`. Historical intermediate builds and raw CSVs stay local in the ignored target directories.

```powershell
$stage = 'after'
$app = if ((Split-Path -Leaf $PWD) -eq 'kinetic') { 'sprig-kinetic' } else { 'sprig-motion-studio' }
New-Item -ItemType Directory -Force target/perf | Out-Null
cargo build --release --locked
Copy-Item "target/release/$app.exe" "target/perf/$stage.exe"
$test = cargo test --release --locked --no-run --message-format=json |
    ForEach-Object { $_ | ConvertFrom-Json } |
    Where-Object { $_.profile.test -and $_.executable -and $_.target.name -eq $app }
Copy-Item $test.executable "target/perf/$stage-test.exe"
```

From example/kinetic, run sequentially on an idle desktop.

```powershell
./compare.ps1 -Studio -Stages before,after,off -Pairs 5
./compare.ps1 -Studio -Desktop -Stages before,after,off -Pairs 3
./compare.ps1 -Stages before,after -Pairs 5
./compare.ps1 -Desktop -GpuMemory -Stages before,after -Pairs 3
```
