# Kinetic

A real-time software 3D example using the Sprig Native compact Windows host. Run from the repository root with stable MSVC Rust and a Windows SDK.

```powershell
cargo run --locked --release --manifest-path example/kinetic/Cargo.toml
```

![Trefoil in Kinetic](preview.png)

Choose Trefoil, Ripple or Weave. Drag horizontally on the scene to orbit, including while paused. Click the finish controls to cycle three color palettes or toggle wireframe. The speed buttons step between 0.25× and 3×. Reset restores the original mesh, camera and finish while preserving the play state. At narrow widths the controls move below the scene and can be reached by scrolling.

## How it works

- [HTML](ui/index.html) and [CSS](ui/style.css) declare the interface. The build script generates typed state, click handlers and layout tables.
- The compact host's optional [animation timer](../../docs/interactive.md#animated-frames-on-windows) advances the [application](src/main.rs) using elapsed time, capped at 100 ms per tick. Pausing or minimizing stops the timer.
- The [renderer](src/scene.rs) sweeps a 48-sided tube along 240 samples of each curve. It rotates and lights the vertices, projects 23,040 triangles with perspective and resolves occlusion using reciprocal depth. It reuses mesh, background, color and depth buffers between frames. The scene raster is capped at 1,152 × 900 to bound work on large displays. Direct2D presents it in the HTML viewport.
- Geometry and lighting are specific to this example. The animation hooks are reusable. CSS keyframes, 3D CSS transforms, Direct3D and external model loading are outside this first version.

## Checks

```powershell
cargo test --locked --release --manifest-path example/kinetic/Cargo.toml -- --nocapture --test-threads=1
cargo run --locked --release --manifest-path example/kinetic/Cargo.toml -- --measure
```

On the development Windows desktop, three short 1040 × 700 release runs reported 61–63 paints per second. The counter measures application paints, independent of actual monitor refresh. The offscreen test recorded a 6.23 ms median and 7.03 ms 95th percentile across 121 samples following ten warmups. That test includes simulation, synchronization, software rendering and bitmap painting. Window presentation and timer waits are excluded. Performance depends on hardware, display settings and system load.
