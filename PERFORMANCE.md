# Sprig UI performance

Windows x64, WebView2 159.0.4402.55, default Form Studio window. [Raw observations](tools/results.csv) cover two sets of alternating releases, with a shared benchmark executable path and WebView2 profile. Run 0 in each set is a warm-up. The baseline has the previous three-resource demo plus identical timing and shutdown instrumentation.

| Median of nine completed pairs | Baseline | Bundled |
| --- | ---: | ---: |
| Rust main to JS ready message | 472.054 ms | 449.984 ms |
| Private committed memory for host and six WebView2 processes | 207.93 MiB | 177.71 MiB |

The optimized app used less private memory in all nine pairs. It reached ready sooner in six pairs. Time includes the initial canvas drawing commands, excluding process creation and final screen presentation. Memory was sampled about 1.8 seconds after ready. Private bytes are distinct from resident RAM and GPU allocations. No minimized-memory measurement was taken. The release executable grew from 554 to 554.5 KiB.

One optimized launch took 8.01 seconds and is included. In set 2, the fifth baseline timed out after 15 seconds and its partner was never launched. No timing is assigned to that incomplete pair. During initial setup a fresh baseline profile took 11.64 seconds. These observations do not establish a cold-start improvement or an upper bound on latency. Desktop load and profile initialization can influence timing. No browser features were switched off. The comparison evaluates the combined changes.

## Repeat

Close the release demo before rebuilding. In PowerShell run

```powershell
cargo build --release --locked --features benchmark
New-Item -ItemType Directory -Force target/bench
Copy-Item target/release/sprig_ui.exe target/bench/candidate.exe
./tools/measure.ps1 -CandidateOnly -Pairs 5
cargo build --release --locked
```

The benchmark feature prints microseconds and exits four seconds after ready. The last build restores the interactive executable. To compare revisions, save an earlier instrumented build as target/bench/baseline.exe and omit -CandidateOnly. The script uses a 30-second timeout for future measurements. Cargo clean removes the benchmark binaries and profile. For background memory behavior see [Microsoft's WebView2 performance guidance](https://learn.microsoft.com/en-us/microsoft-edge/webview2/concepts/performance).
