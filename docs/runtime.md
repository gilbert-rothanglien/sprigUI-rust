# Windows runtime hardening

The compact host now disconnects worker wakeups and drops application, page, graphics and timer state on message-loop success or failure. It destroys any remaining window and unregisters its class so the process can run another compact window sequentially. The host still supports one active window. An iconic window skips painting and pauses its animation clock until restore.

## Rendering errors

- For a Direct2D target loss the compact host releases its page and surfaces and retries on the same backend. Persistent failure can switch to the HWND fallback. A failed fallback exits the loop with an error.
- With `gpu3d`, implement `Application::graphics_device_lost` to drop device-bound resources on DXGI removal, reset, hang or internal driver failure. The host drops its presentation resources first. Return true only when the application can render independently of the lost device. The default implementation returns false.
- Kinetic preserves its form, time, camera, playback and controls, clears the cached frame, and lets the CPU draw while a worker initializes a replacement GPU pass. It attempts one replacement per application instance. A second loss leaves the mesh on CPU. The existing upload and mesh-draw errors still have their own direct CPU fallback.
- The tests inject Direct2D and DXGI errors into a test application. The Kinetic test discards a real GPU pass and validates the CPU image against the same form before rebuilding the pass. These checks do not reset the physical display driver.

## Reproduction

Use [the regression staging instructions](hardening.md) to create `baseline` and `candidate` release pairs. In PowerShell 7, run these commands sequentially from the repository root. The desktop tests open temporary windows. The graphics tests need Direct3D 11 hardware.

```powershell
cargo test --locked --no-default-features --features motion-advanced,gpu3d,probe --lib compact::window_test -- --include-ignored --test-threads=1
cargo test --locked --release --manifest-path example/kinetic/Cargo.toml -- --ignored --test-threads=1
./scripts/regression.ps1 -Reuse -Stages baseline,candidate -Pairs 7 -EnforceTiming
./scripts/runtime.ps1 -Stages baseline,candidate -Seconds 30
```

[The desktop script](../scripts/runtime.ps1) only operates on the children it launches. It alternates client sizes, samples process memory and handles, checks minimized CPU for two seconds, restores the window, verifies responsiveness and resumed CPU activity, and requests a normal close. It saves the samples under each example's ignored target/perf directory. Pass `-SoftwareOnly` to omit Kinetic GPU mode or `-GpuOnly` for just that mode. Use `-MoveAcrossMonitors` with two or more displays to include monitor changes. A 30-minute run per mode uses `-Seconds 1800`.

Default alerts compare the third sample with the last sample. They flag more than 8 decimal MB of additional private bytes, 12 process handles, four GDI or four USER objects, or over 100 ms CPU during the minimized interval. These are screening thresholds. Inspect the series for sustained growth before diagnosing a leak. The private memory threshold is configurable with `-PrivateGrowthMB`.

## Release comparison

The reference is the local compiler-hardened build immediately before the runtime changes. Timing is the median of five interleaved rounds after a warmup. Each harness measures 121 offscreen frames after 10 warmups. Values are median / p95 / p99 in microseconds. The original test harness printed only median and p95. The p99 control uses the pre-hardening source with percentile reporting added to the test only. The prior compiler checks had identical release code sections and pixels. The control uses the original release executable.

| Stage | Motion Studio bytes | Studio µs | Kinetic bytes | CPU µs | GPU readback µs | Native submit µs |
|---|---:|---:|---:|---:|---:|---:|
| Original | 790,528 | 978 / 1103 / — | 765,952 | 6140 / 6526 / — | 731 / 817 / — | 206 / 355 / — |
| p99 control | 790,528 | 961 / 1097 / 1279 | 765,952 | 6102 / 6489 / 6652 | 727 / 838 / 965 | 201 / 352 / 463 |
| Lifecycle cleanup | 792,064 | 947 / 1090 / 1219 | 767,488 | 6137 / 6669 / 6785 | 725 / 825 / 918 | 201 / 333 / 426 |
| Device recovery | 791,552 | 973 / 1127 / 1248 | 767,488 | 6058 / 6440 / 6577 | 728 / 821 / 965 | 201 / 343 / 447 |
| Size-optimized Windows wrappers | 791,552 | 972 / 1092 / 1250 | 766,976 | 6080 / 6460 / 6596 | 728 / 845 / 966 | 202 / 356 / 429 |
| Full release LTO | 757,760 | 988 / 1134 / 1329 | 724,992 | 6083 / 6458 / 6596 | 726 / 791 / 931 | 200 / 349 / 403 |

The selected builds use full link-time optimization in the two example manifests. The wrapper-specific profile was discarded. Full LTO can increase link time and memory during builds. Native submit measures CPU submission, excluding asynchronous GPU completion. Every sampled software image matched its original, including the p99 control.

## Desktop runs

Three measured launches per configuration after warmup. Entries give launch to first notification in ms and process working set 700 ms later in decimal MB. Kinetic presents a startup bitmap before asynchronous GPU initialization.

| Stage | Studio ms / MB | Kinetic CPU ms / MB | Kinetic GPU ms / MB | First native GPU frame ms |
|---|---:|---:|---:|---:|
| Original | 53.24 / 28.53 | 52.22 / 30.51 | 53.59 / 54.49 | 225.49 |
| Lifecycle cleanup | 49.79 / 30.91 | 50.41 / 30.71 | 52.88 / 52.72 | 223.28 |
| Device recovery | 49.74 / 28.38 | 50.53 / 30.82 | 53.55 / 52.36 | 224.03 |
| Windows wrappers | 49.53 / 28.39 | 50.71 / 30.85 | 53.24 / 52.45 | 227.47 |
| Full release LTO | 51.28 / 28.31 | 51.00 / 30.65 | 53.07 / 55.64 | 224.80 |

All full-LTO configurations reported 144 paints per second. The GPU working set exceeded the 40 MB goal. Dedicated GPU usage was 19.57 MB, a separate counter from process working set. These are early samples, not steady-state or peak limits.

## Lifecycle measurements

Each mode had 15 one-second samples with repeated resizing, a two-second minimized CPU check, restore and close. Entries compare the third and last active samples, both at the original window size. Positive private memory deltas include allocator and driver caches.

| Mode | Private growth original / full LTO (MB) | Process handles original / full LTO | GDI objects original / full LTO | USER objects original / full LTO |
|---|---:|---:|---:|---:|
| Motion Studio | +0.004 / +1.081 | 0 / 0 | −2 / 0 | 0 / 0 |
| Kinetic CPU | +1.171 / +1.217 | 0 / 0 | 0 / 0 | 0 / 0 |
| Kinetic GPU | +1.610 / +2.499 | +2 / +2 | 0 / 0 | +1 / +1 |

All six minimized windows registered zero additional process CPU time at the Windows counter resolution. All resumed activity and closed successfully. The reference run used the initial version of the script. The final run also asserted that resizing actually changed the window width.

The interactive pixel test compared a mapped bitmap and an HWND target at 96, 120, 144, 168 and 192 simulated DPI, with scroll changes and a narrow viewport. The test desktop reported a single physical display at 96 DPI. Actual multi-monitor transitions remain unverified. A separate test exercised three window lifetimes in one process, starting with a forced render failure and checking that application destructors ran and no stale quit message remained.


A separate 75-sample GPU test recorded the following. Some builds were running concurrently, so process scheduling and working set can vary. This check covers resource growth during resizes, not animation throughput.

| Kinetic GPU | Private MB at sample 3 → 75 → restored | Handle delta | GDI / USER delta | End working set MB |
|---|---|---:|---:|---:|
| Original | 80.29 → 84.17 → 82.01 | −4 | 0 / +1 | 61.92 |
| Full LTO | 78.36 → 84.34 → 82.17 | +5 | 0 / +1 | 62.31 |

Both configurations passed the scripted budgets. The full LTO build retained five additional handles at the end of the sample and private memory grew by 5.98 MB before minimization. The test does not rule out slower leaks. A longer isolated run with handle attribution is still warranted.

## Final selection

The first Motion Studio retest showed 986 µs median against 956 µs over 11 rounds. To check the tradeoff, a nine-round comparison tested full LTO with speed optimization for the example crate. The engine itself retained its size profile. Motion Studio kept the speed setting, reducing the original executable by 20 KiB. Kinetic retained full LTO with its earlier speed profile and saved 40 KiB. A separate seven-round GPU run measured 203 µs median submission against 201 µs. Five follow-up desktop GPU launches showed 52.32 MB working set against 54.48 MB and launch times of 51.06 ms against 51.01 ms. This variability makes a memory improvement inconclusive.

| Motion Studio | Bytes | Median / p95 / p99 µs | Launch ms (3 rounds) | Working set MB |
|---|---:|---:|---:|---:|
| Original | 790,528 | 977 / 1088 / — | 52.03 | 28.54 |
| p99 control | 790,528 | 967 / 1103 / 1231 | — | — |
| Full LTO with size profile | 757,760 | 953 / 1116 / 1258 | 53.43 | 28.94 |
| Full LTO with speed profile | 770,048 | 941 / 1079 / 1178 | 58.13 | 28.32 |

The three-round speed build launch measurement was higher, so the final manifest was rebuilt and compared in seven additional interleaved desktop rounds. Motion Studio measured 49.87 ms to first notification versus 50.91 ms previously, 28.49 MB versus 28.52 MB, and 144 paints/s for both. This does not establish a sustained startup improvement.

### Final regression gate

Seven offscreen rounds against the untouched runtime baseline passed the size, sampled pixel, median and p95 checks. The original harness has no p99 column, so p99 is reported without enforcing a threshold for this pair.

| Workload | Original median / p95 µs | Selected median / p95 / p99 µs |
|---|---:|---:|
| Motion Studio | 972 / 1114 | 971 / 1107 / 1269 |
| Kinetic CPU | 6109 / 6493 | 6076 / 6431 / 6613 |
| Kinetic GPU readback | 727 / 832 | 727 / 823 / 960 |
| Kinetic native submission | 204 / 361 | 202 / 355 / 438 |

On a final 15-sample software lifecycle check, both selected builds passed. Motion Studio gained 0.934 MB of private memory and Kinetic gained 0.696 MB. Neither gained process handles or USER objects. Minimized CPU again registered zero. The physical monitor count was one.
