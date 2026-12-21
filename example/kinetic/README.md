# Kinetic

A real-time CPU and Direct3D 11 example using the Sprig Native compact Windows host. Run from the repository root with stable MSVC Rust and a Windows SDK.

```powershell
cargo run --locked --release --manifest-path example/kinetic/Cargo.toml
```

The default executable renders on the CPU unless you select the hardware path. To request hardware acceleration or build a software-only binary, run one of these commands.

```powershell
cargo run --locked --release --manifest-path example/kinetic/Cargo.toml -- --gpu3d
cargo build --locked --release --manifest-path example/kinetic/Cargo.toml --no-default-features
```

With `--gpu3d`, the first frame uses software while Direct3D starts on a worker thread. The footer reports the active renderer. The existing `--gpu` switch selects Direct2D window presentation separately. Use `--gpu3d` for mesh rendering.

![Trefoil in Kinetic](preview.png)

Choose Trefoil, Ripple or Weave. Drag horizontally on the scene to orbit, including while paused. Click the finish controls to cycle three color palettes or toggle wireframe. The speed buttons step between 0.25× and 3×. Reset restores the original mesh, camera and finish while preserving the play state. At narrow widths the controls move below the scene and can be reached by scrolling.

## How it works

- [HTML](ui/index.html) and [CSS](ui/style.css) declare the interface. The build script generates typed state, click handlers and layout tables.
- The compact host's optional [animation timer](../../docs/interactive.md#animated-frames-on-windows) advances the [application](src/main.rs) using elapsed time, capped at 100 ms per tick. Pausing freezes the mesh and CSS keyframe clock. Hover transitions can still finish. Minimizing suspends the timer.
- The [renderer](src/scene.rs) sweeps a 48-sided tube along 240 samples of each curve. It rotates and lights the vertices, projects 23,040 triangles with perspective and resolves occlusion using reciprocal depth. It reuses mesh, background, color and depth buffers between frames. The scene raster is capped at 1,152 × 900 to bound work on large displays. Direct2D presents it in the HTML viewport.
- The [hardware pass](../../native/src/gpu.rs) uses an indexed mesh, precompiled [shaders](src/scene.hlsl), a depth texture and a cached static background. Only a 64-byte constant buffer changes per frame. Direct2D samples the texture on the same device. DXGI presents the complete window. Use `--gpu3d --readback` to compare with bitmap presentation. Explicit `--gpu` or `--hwnd` also uses the bitmap scene path. The CPU renderer handles device failures.
- The [animation rules](ui/style.css) ease button backgrounds and corners on hover and selection. The play button cycles between mint and blue with `@keyframes`. No layout calculation is needed for these paint changes.

The animation clock follows the active monitor's nominal refresh rate. The meter counts application paints. The [benchmark report](BENCHMARKS.md) distinguishes GPU allocations from process memory.

### Optional compact working set

```powershell
cargo run --locked --release --manifest-path example/kinetic/Cargo.toml -- --gpu3d --compact-memory
```

Kinetic asks Windows to reclaim resident pages once after the transition to native presentation. This option can reduce physical residency while leaving private commit high. Reusing evicted pages can cause extra faults and latency. Keep it off for latency-sensitive work. See the [memory comparison](BENCHMARKS.md#process-memory-after-gpu-startup).

## Checks

```powershell
cargo test --locked --release --manifest-path example/kinetic/Cargo.toml -- --nocapture --test-threads=1
cargo test --locked --release --manifest-path example/kinetic/Cargo.toml -- --ignored --nocapture --test-threads=1
cargo run --locked --release --manifest-path example/kinetic/Cargo.toml -- --measure
```

The GPU comparison requires Direct3D 11 hardware and fails if the CPU fallback is used. See [measurements and methodology](BENCHMARKS.md) for the frame, startup, size and memory comparisons.
