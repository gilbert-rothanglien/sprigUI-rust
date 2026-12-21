# Compiler limits and Windows regression checks

Sprig consumes trusted project files. These checks apply to the retained document after HTML parsing. They do not bound file size, parser memory, stylesheet complexity or expansion of runtime lists. Keep untrusted content out of the renderer.

## Handling errors

```rust
let page = sprig_compiler::try_compile(&html)?;
page.validate_strict()?;
let generated = page.reactive_rust_with_transforms()?;
```

For file-backed templates, use `compile_file` to expand fragments and read local stylesheets. A format limit produces `io::ErrorKind::InvalidData` with a `CompileError` source. For strings, `try_compile` returns `CompileError::TableFull` with the table name or `CompileError::TooDeep`. The original `compile` still panics on these errors to preserve its infallible signature.

- Nodes, strings and maps each have 65,535 slots. The empty string and map occupy slot zero. Existing interned entries can be reused at capacity.
- The 128-level element limit counts HTML and body, including implicit elements. Ignored subtrees such as scripts consume no retained slots.
- The default compiler recovers HTML using html5ever and records skipped selectors and malformed declarations in `Image::skipped`.
- Strict validation rejects skipped CSS, unrecognized retained property names, selected non-finite numeric values, duplicate static IDs and unknown `bind:` or `on:` directives. Dynamic IDs and runtime keys need application-level validation. The validator checks the compiled result and covers a subset of CSS. Declarations removed by cascading or unused selectors may be absent. Reactive generation separately checks binding types and animation grammar.

Both benchmark apps enable strict checks at build time. Set `$env:SPRIG_STRICT = '1'` to check the viewer's embedded page selected by `SPRIG_HTML`. This flag does not change the live file loader or the historical Form Studio snapshot. That snapshot still warns about seven skipped selectors.

## Automated checks

The [Windows workflow](../.github/workflows/windows.yml) runs on pull requests, pushes to main and manual dispatch. It uses read-only repository access. The reference is the PR base, previous push commit or the fixed pre-hardening commit for manual runs. Both revisions build on the same runner, reducing differences from fonts, Windows and toolchain versions.

The workflow runs workspace tests, embedded and reactive tests, individual feature checks and optional Motion Studio configurations. [The comparison script](../scripts/regression.ps1) fails on a test failure, missing or incomplete capture, changed pixels or executable growth. It compares one 1040 × 700 software frame per app. Review intentional changes against the reference before changing a budget. Timing increases over 5% for the median, 10% for p95 or 15% for p99 (when both harnesses report it) produce warnings on shared runners. Use `-EnforceTiming` on a stable machine to fail on those differences. These tolerances flag changes for investigation.

Run from the repository root in PowerShell 7 with a separate reference checkout on Windows. Leave Cargo's target directory at its project default.

```powershell
cargo test --locked -p sprig-compiler
./scripts/regression.ps1 -BaselineRoot ../sprig-reference -SoftwareOnly -Pairs 3
./scripts/regression.ps1 -Reuse -Stages baseline,candidate -Pairs 7 -EnforceTiming
./example/kinetic/compare.ps1 -Studio -Desktop -Stages baseline,candidate -Pairs 3
./example/kinetic/compare.ps1 -Desktop -GpuMemory -Stages baseline,candidate -Pairs 3
```

The third command includes Direct3D tests. The last two require an interactive desktop and the final command needs Windows GPU process counters. Captures, stage binaries and raw CSVs stay under each example's ignored target directory. For repeated comparisons, keep stage names unique and reserve the default baseline and candidate names for paired builds.

## Hardening measurements

Reference [b350b2d](https://github.com/gilbert-rothanglien/sprigUI-rust/commit/b350b2dc5a097bf26dd239f0f08629a4a1a108c9) on Windows x64. The limits stage adds checked tables and depth. The checked stage adds declaration diagnostics and strict validation. Each row uses the median of five interleaved offscreen rounds and three desktop launches after warmup. Frame columns show median / p95 in microseconds. Launch includes process creation through first paint. Working set is sampled 700 ms later in decimal MB.

| Motion Studio | EXE bytes | Frame µs | Launch ms | Working set MB |
|---|---:|---:|---:|---:|
| Baseline | 790,528 | 981 / 1182 | 46.71 | 28.27 |
| Limits | 790,528 | 985 / 1197 | 47.04 | 28.05 |
| Checked | 790,528 | 982 / 1177 | 45.55 | 28.28 |

| Kinetic | EXE bytes | CPU µs | Readback µs | GPU submission µs | CPU / GPU launch ms | CPU / GPU working set MB |
|---|---:|---:|---:|---:|---:|---:|
| Baseline | 765,952 | 6219 / 6723 | 721 / 831 | 204 / 330 | 46.47 / 45.73 | 30.78 / 52.42 |
| Limits | 765,952 | 6173 / 6536 | 727 / 863 | 206 / 344 | 45.73 / 48.08 | 30.85 / 52.38 |
| Checked | 765,952 | 6167 / 6626 | 726 / 893 | 204 / 336 | 45.59 / 46.52 | 30.37 / 52.71 |

Kinetic's GPU submission measures CPU time through submission. The first native GPU frame arrived at 207.75, 210.82 and 211.60 ms respectively. All checked desktop configurations reported 144 paints/s. Every stage matched the original PE code section and sampled software pixels. SHA-256 prefixes for code and pixels were `fd248aa4fba8469c` and `CB44F1C0B6A37837` for Kinetic, `7d9adb3feb36bd43` and `E673FD1A41C81357` for Motion Studio.

Since readback p95 increased in the first run, a separate 11-round GPU-only comparison checked the baseline and checked binaries again. Readback measured 718 / 831 µs versus 715 / 835 µs. Resident submission measured 198 / 360 µs versus 201 / 354 µs. The initial p95 increase did not recur at the same magnitude. Small timing differences remain possible even with identical compiled code.

See [Windows runtime checks](runtime.md) for follow-up tests of handle growth, minimized CPU, DPI changes and simulated graphics failures. Accessibility testing remains open. The frame comparisons cover the two default embedded examples. They do not measure live parsing speed or compilation cost.
