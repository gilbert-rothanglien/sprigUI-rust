mod scene;
use scene::Scene;
use sprig_native::{
    graphics::Graphics,
    host::Application,
    viewer::{Click, Page, Viewer},
};
use std::{
    cell::{Cell, RefCell},
    time::{Duration, Instant},
};
use windows::core::Result;
include!(concat!(env!("OUT_DIR"), "/kinetic.rs"));

struct Kinetic {
    #[cfg(feature = "gpu")]
    pending: Option<std::thread::JoinHandle<Result<sprig_native::gpu::Pass>>>,
    #[cfg(feature = "gpu")]
    request_gpu: bool,
    #[cfg(feature = "gpu")]
    retried: bool,
    #[cfg(feature = "gpu")]
    report: Cell<Option<Instant>>,
    #[cfg(feature = "gpu")]
    next_frame: Cell<Option<(Instant, u8, u128)>>,
    ui: Viewer,
    state: SprigState,
    mesh: RefCell<Scene>,
    running: bool,
    time: f32,
    yaw: f32,
    speed: u8,
    palette: usize,
    wire: bool,
    drag: Option<f32>,
    frames: Cell<u32>,
    measure: bool,
    period: f32,
    meter: String,
}
impl Kinetic {
    fn new() -> Self {
        let request_gpu = std::env::args_os().any(|a| a == "--gpu3d");
        #[cfg(not(feature = "gpu"))]
        if request_gpu {
            eprintln!("GPU support disabled at build time, using CPU");
        }
        let mut app = Self {
            #[cfg(feature = "gpu")]
            pending: None,
            #[cfg(feature = "gpu")]
            retried: false,
            #[cfg(feature = "gpu")]
            request_gpu: request_gpu && std::env::var_os("KINETIC_D3D11").is_none(),
            #[cfg(feature = "gpu")]
            report: Cell::new(request_gpu.then(Instant::now)),
            #[cfg(feature = "gpu")]
            next_frame: Cell::new(None),
            ui: sprig_viewer(),
            state: SprigState::default(),
            mesh: RefCell::new(Scene::new()),
            running: true,
            time: 0.,
            yaw: 0.,
            speed: 4,
            palette: 0,
            wire: false,
            drag: None,
            frames: Cell::new(0),
            measure: std::env::args_os().any(|arg| arg == "--measure"),
            period: 0.,
            meter: "LIVE".into(),
        };
        #[cfg(feature = "gpu")]
        if std::env::var_os("KINETIC_D3D11").is_some()
            && let Err(e) = app.mesh.get_mut().enable_gpu()
        {
            eprintln!("D3D11 unavailable, using CPU: {e}");
        }
        app.backend_label();
        app.form(0);
        app.labels();
        app
    }
    fn backend_label(&mut self) {
        let backend = if self.mesh.get_mut().hardware() {
            "Direct3D 11"
        } else {
            "Software 3D"
        };
        self.state.stats = format!("{} triangles   /   {}", scene::TRIANGLES, backend);
    }
    fn labels(&mut self) {
        self.state.transport = if self.running { "Pause" } else { "Play" }.into();
        self.state.finish = [
            "Lagoon     /     Blue + mint",
            "Solar     /     Rose + gold",
            "Orchid     /     Violet + pink",
        ][self.palette]
            .into();
        self.state.mode = if self.wire {
            "View     /     Wireframe"
        } else {
            "View     /     Polished"
        }
        .into();
        self.state.speed = format!("{:.2} ×", self.speed as f32 / 4.);
    }
    fn form(&mut self, i: usize) {
        let (id, name) = [
            ("trefoil", "Trefoil knot"),
            ("ripple", "Ripple ring"),
            ("weave", "Woven loop"),
        ][i];
        if self.ui.selected.is_some() {
            self.mesh.get_mut().change(i);
        }
        self.backend_label();
        self.ui.selected = Some(id.into());
        self.state.name = name.into();
        self.time = 0.;
        self.yaw = 0.;
    }
    fn on_trefoil(&mut self, _: Click) {
        self.form(0);
    }
    fn on_ripple(&mut self, _: Click) {
        self.form(1);
    }
    fn on_weave(&mut self, _: Click) {
        self.form(2);
    }
    fn on_play(&mut self, _: Click) {
        self.running = !self.running;
        self.period = 0.;
        self.frames.set(0);
        self.meter = "LIVE".into();
        self.labels();
    }
    fn on_reset(&mut self, _: Click) {
        self.speed = 4;
        self.palette = 0;
        self.wire = false;
        self.form(0);
        self.labels();
    }
    fn on_palette(&mut self, _: Click) {
        self.palette = (self.palette + 1) % 3;
        self.labels();
    }
    fn on_mode(&mut self, _: Click) {
        self.wire = !self.wire;
        self.labels();
    }
    fn on_slower(&mut self, _: Click) {
        self.speed = (self.speed - 1).max(1);
        self.labels();
    }
    fn on_faster(&mut self, _: Click) {
        self.speed = (self.speed + 1).min(12);
        self.labels();
    }
    fn on_orbit(&mut self, e: Click) {
        self.drag = Some(e.x);
    }
}
impl Application for Kinetic {
    type Page = Page;
    // Kinetic has no editable controls or file drop actions.
    fn needs_ime(&self) -> bool {
        false
    }
    fn accepts_file_drops(&self) -> bool {
        false
    }
    #[cfg(feature = "gpu")]
    fn presentation_device(&self) -> Option<windows::Win32::Graphics::Direct3D11::ID3D11Device> {
        self.mesh.borrow().pass.as_ref().map(|p| p.device().clone())
    }
    #[cfg(feature = "gpu")]
    fn graphics_device_lost(&mut self) -> bool {
        // Discard the cached frame even when the clock is paused. Keep the
        // selected model, camera and controls while software covers the gap.
        self.mesh.get_mut().discard_device();
        self.backend_label();
        self.request_gpu = !std::mem::replace(&mut self.retried, true);
        true
    }
    sprig_model!();
    fn click(&mut self, page: &Page, x: f32, y: f32) {
        sprig_click!(self, page, x, y);
    }
    fn slide(&mut self, x: f32) -> bool {
        if let Some(prev) = self.drag.as_mut() {
            self.yaw += (x - *prev) * 0.012;
            *prev = x;
            true
        } else {
            false
        }
    }
    fn release(&mut self) {
        self.drag = None;
    }
    fn pointer(&mut self, page: &Page, x: f32, y: f32) -> bool {
        self.ui.hover(page, x, y)
    }
    fn animating(&self) -> bool {
        #[cfg(feature = "gpu")]
        if self.request_gpu || self.pending.is_some() {
            return true;
        }
        self.running || self.ui.motion_running(false)
    }
    fn advance(&mut self, dt: Duration) {
        #[cfg(feature = "gpu")]
        if std::mem::take(&mut self.request_gpu) {
            match std::thread::Builder::new().spawn(Scene::create_pass) {
                Ok(worker) => self.pending = Some(worker),
                Err(e) => eprintln!("Cannot start D3D11, using CPU: {e}"),
            }
        } else if self.pending.as_ref().is_some_and(|job| job.is_finished()) {
            match self.pending.take().unwrap().join() {
                Ok(result) => match result.and_then(|pass| self.mesh.get_mut().install(pass)) {
                    Ok(()) => self.backend_label(),
                    Err(e) => eprintln!("D3D11 unavailable, using CPU: {e}"),
                },
                Err(_) => eprintln!("D3D11 initialization failed, using CPU"),
            }
        }
        if !self.mesh.get_mut().hardware() && self.state.stats.ends_with("Direct3D 11") {
            self.backend_label();
        }
        self.ui.advance_motion(dt, self.running);
        if !self.running {
            return;
        }
        let seconds = dt.as_secs_f32();
        if self.drag.is_none() {
            self.time += seconds.min(0.1) * self.speed as f32 / 4.;
        }

        self.period += seconds;
        if self.period >= 0.55 {
            self.meter = format!("{:.0} FPS", self.frames.get() as f32 / self.period);
            if self.measure {
                eprintln!("Paint rate: {}", self.meter);
            }
            self.period = 0.;
            self.frames.set(0);
        }
    }
    fn layout(&self, g: &Graphics, w: u32, h: f32) -> Result<Page> {
        self.ui.layout(g, w, h)
    }
    fn scroll_by(&mut self, page: &Page, h: f32, d: f32) {
        self.ui.scroll_by(page, h, d);
    }
    fn paint(&self, g: &Graphics, page: &Page, h: f32) -> Result<()> {
        let area = self.ui.bounds(page, "scene").unwrap();
        let meter = self.ui.bounds(page, "meter").unwrap();
        self.ui.draw_dirty(g, page, h, Some(area.union(meter)));
        let mut result = Ok(());
        if area.y < h && area.y + area.h > 0. && area.w > 1. && area.h > 1. {
            let mut scene = self.mesh.borrow_mut();
            let scale = (1152. / area.w).min(900. / area.h).min(1.);
            #[cfg(feature = "gpu")]
            scene.presentation(g.native());
            scene.render(
                (area.w * scale).round().max(1.) as u32,
                (area.h * scale).round().max(1.) as u32,
                self.time,
                self.yaw,
                self.palette,
                self.wire,
            );
            #[cfg(feature = "gpu")]
            let shared = if g.native() {
                scene
                    .pass
                    .as_ref()
                    .and_then(|p| p.texture())
                    .map(|t| g.preview_gpu(area, t))
            } else {
                None
            };
            #[cfg(not(feature = "gpu"))]
            let shared = None;
            result =
                shared.unwrap_or_else(|| g.preview(area, scene.width, scene.height, &scene.pixels));
        }
        g.text(
            meter,
            if self.running { &self.meter } else { "PAUSED" },
            13.,
            true,
            0x96a7bf,
            0.5,
        );
        g.end().and(result)?;
        #[cfg(feature = "gpu")]
        if self.measure
            && let Some((last, count, worst)) = self.next_frame.take()
        {
            let now = Instant::now();
            let gap = now.duration_since(last).as_micros();
            let worst = gap.max(worst);
            if count == 0 {
                eprintln!("Second GPU frame gap us: {gap}");
            }
            if count < 29 {
                self.next_frame.set(Some((now, count + 1, worst)));
            } else {
                eprintln!("Worst GPU frame gap us: {worst}");
            }
        }
        #[cfg(feature = "gpu")]
        if self.measure
            && self.mesh.borrow().hardware()
            && let Some(start) = self.report.take()
        {
            self.next_frame.set(Some((Instant::now(), 0, 0)));
            eprintln!("Native presentation: {}", g.native());
            eprintln!("GPU frame us: {}", start.elapsed().as_micros());
        }
        self.frames.set(self.frames.get() + 1);
        Ok(())
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    sprig_native::compact::run(Kinetic::new(), "Kinetic  /  Sprig Native", start)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn renders_and_responds() {
        let mut app = Kinetic::new();
        app.sync();
        let (g, bitmap) = Graphics::mapped_bitmap(1040, 700).unwrap();
        let p = app.layout(&g, 1040, 700.).unwrap();
        app.paint(&g, &p, 700.).unwrap();
        let mut bytes = vec![0; 1040 * 700 * 4];
        unsafe {
            bitmap
                .CopyPixels(std::ptr::null(), 4160, &mut bytes)
                .unwrap();
        }
        std::fs::write("target/preview.bgra", &bytes).unwrap();
        let initial = app.mesh.borrow().pixels.clone();
        app.advance(Duration::from_millis(100));
        assert!(!app.sync());
        app.paint(&g, &p, 700.).unwrap();
        assert!(initial != app.mesh.borrow().pixels);
        let click = |app: &mut Kinetic, id: &str| {
            let b = app.ui.bounds(&p, id).unwrap();
            app.click(&p, b.x + b.w / 2., b.y + b.h / 2.);
        };
        click(&mut app, "play");
        assert!(!app.animating());
        click(&mut app, "scene");
        assert!(app.slide(164.));
        app.release();
        assert!(app.yaw.abs() > 0.1);
        click(&mut app, "play");
        assert!(app.animating());
        click(&mut app, "faster");
        assert_eq!(app.speed, 5);
        click(&mut app, "slower");
        assert_eq!(app.speed, 4);
        click(&mut app, "palette");
        assert_eq!(app.palette, 1);
        click(&mut app, "mode");
        assert!(app.wire);
        for id in ["ripple", "weave", "trefoil"] {
            click(&mut app, id);
            assert_eq!(app.ui.selected.as_deref(), Some(id));
            app.sync();
            let page = app.layout(&g, 1040, 700.).unwrap();
            app.paint(&g, &page, 700.).unwrap();
            assert!(app.mesh.borrow().pixels != initial);
        }
        click(&mut app, "reset");
        assert!(!app.wire);
        app.sync();
        let page = app.layout(&g, 410, 700.).unwrap();
        let viewport = app.ui.bounds(&page, "scene").unwrap();
        assert!(app.ui.bounds(&page, "ripple").unwrap().y > viewport.y + viewport.h);
        app.paint(&g, &page, 700.).unwrap();
    }
    #[test]
    fn frame_cost() {
        let mut app = Kinetic::new();
        let offscreen = || Graphics::mapped_bitmap(1040, 700).unwrap().0;
        #[cfg(not(feature = "gpu"))]
        let g = offscreen();
        #[cfg(feature = "gpu")]
        let g = if std::env::var_os("KINETIC_RESIDENT").is_some() {
            use windows::core::Interface;
            let (_, target) = test_target(&app.presentation_device().unwrap(), 1040).unwrap();
            eprintln!("resident=true");
            Graphics::dxgi(&target.cast().unwrap()).unwrap()
        } else {
            offscreen()
        };
        g.resize(1040, 700, 96.).unwrap();
        app.sync();
        let page = app.layout(&g, 1040, 700.).unwrap();
        eprintln!("hardware={}", app.mesh.borrow().hardware());
        if std::env::var_os("KINETIC_D3D11").is_some() {
            assert!(app.mesh.borrow().hardware());
        }
        let mut times = Vec::new();
        for i in 0..131 {
            let start = Instant::now();
            app.advance(Duration::from_secs_f32(1. / 60.));
            assert!(!app.sync());
            app.paint(&g, &page, 700.).unwrap();
            if i >= 10 {
                times.push(start.elapsed().as_micros());
            }
        }
        if std::env::var_os("KINETIC_D3D11").is_some() {
            assert!(app.mesh.borrow().hardware(), "unexpected GPU fallback");
        }
        times.sort_unstable();
        println!(
            "frame_us median={} p95={} p99={}",
            times[60], times[114], times[119]
        );
    }
}

#[test]
fn css_paint_without_relayout() {
    let (g, bitmap) = Graphics::mapped_bitmap(1040, 700).unwrap();
    let mut app = Kinetic::new();
    app.sync();
    let page = app.layout(&g, 1040, 700.).unwrap();
    let mut bytes = vec![0u8; 1040 * 700 * 4];
    let mut sample = |app: &Kinetic, id: &str| {
        app.paint(&g, &page, 700.).unwrap();
        let b = app.ui.bounds(&page, id).unwrap();
        unsafe {
            bitmap
                .CopyPixels(std::ptr::null(), 4160, &mut bytes)
                .unwrap();
        }
        let index = ((b.y + b.h * 0.5) as usize * 1040 + b.x as usize + 6) * 4;
        [bytes[index + 2], bytes[index + 1], bytes[index]]
    };
    assert_eq!(sample(&app, "play"), [118, 242, 203]);
    app.ui.advance_motion(Duration::from_millis(1500), true);
    assert_eq!(sample(&app, "play"), [133, 207, 255]);
    let b = app.ui.bounds(&page, "reset").unwrap();
    let base = sample(&app, "reset");
    app.running = false;
    assert!(app.pointer(&page, b.x + 6., b.y + 8.));
    assert_eq!(base, sample(&app, "reset"));
    assert!(app.animating());
    app.advance(Duration::from_millis(90));
    let middle = sample(&app, "reset");
    app.advance(Duration::from_millis(100));
    let end = sample(&app, "reset");
    assert!(base[0] < middle[0] && middle[0] < end[0]);
    assert_eq!(end, [40, 81, 91]);
    assert!(!app.animating());
    assert_eq!(sample(&app, "play"), [133, 207, 255]);
    assert!(app.pointer(&page, -1., -1.));
    sample(&app, "reset");
    app.advance(Duration::from_millis(200));
    assert_eq!(base, sample(&app, "reset"));
    assert!(!app.sync());
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires Direct3D 11 hardware"]
fn compare_gpu() {
    let (mut cpu, mut gpu) = (Scene::new(), Scene::new());
    gpu.enable_gpu().unwrap();
    for wire in [false, true] {
        for form in 0..3 {
            cpu.change(form);
            gpu.change(form);
            for (w, h, t) in [(672, 462, 0.), (363, 336, 2.7), (672, 462, 4.2)] {
                for scene in [&mut cpu, &mut gpu] {
                    scene.render(w, h, t, t * 0.12, form, wire);
                }
                assert!(gpu.hardware());
                let mut sum = 0u64;
                let mut large = 0;
                for (a, b) in cpu
                    .pixels
                    .as_chunks::<4>()
                    .0
                    .iter()
                    .zip(gpu.pixels.as_chunks::<4>().0)
                {
                    let delta = std::array::from_fn::<_, 3, _>(|i| a[i].abs_diff(b[i]));
                    sum += delta.iter().map(|&d| d as u64).sum::<u64>();
                    if delta.iter().any(|&d| d > 8) {
                        large += 1;
                    }
                }
                let count = (w * h) as f64;
                let mae = sum as f64 / (count * 3.);
                println!("form={form} wire={wire} t={t} mae={mae:.5} over8={large}");
                assert!(mae < 1. && large as f64 / count < 0.01);
            }
        }
    }
}

#[cfg(all(test, feature = "gpu"))]
#[test]
#[ignore = "requires Direct3D 11 hardware"]
fn composite_gpu() -> Result<()> {
    use windows::{Win32::Graphics::Direct3D11::*, core::Interface};
    let mut app = Kinetic::new();
    app.mesh.get_mut().enable_gpu()?;
    app.backend_label();
    app.sync();
    let device = app.presentation_device().unwrap();
    let ctx = unsafe { device.GetImmediateContext()? };
    for width in [1040, 410, 1040] {
        let (mut desc, target) = test_target(&device, width)?;
        let mut read = None;
        unsafe {
            desc.Usage = D3D11_USAGE_STAGING;
            desc.BindFlags = 0;
            desc.CPUAccessFlags = D3D11_CPU_ACCESS_READ.0 as u32;
            device.CreateTexture2D(&desc, None, Some(&mut read))?;
        }
        let read = read.unwrap();
        let g = Graphics::dxgi(&target.cast()?)?;
        g.resize(width, 700, 96.)?;
        let page = app.layout(&g, width, 700.)?;
        let area = app.ui.bounds(&page, "scene").unwrap();
        let mut reference = Scene::new();
        reference.enable_gpu()?;
        for form in 0..3 {
            app.mesh.get_mut().change(form);
            reference.change(form);
            for wire in [false, true] {
                app.time += 0.27;
                app.wire = wire;
                app.paint(&g, &page, 700.)?;
                let scene = app.mesh.borrow();
                assert!(scene.hardware() && scene.pixels.is_empty());
                reference.render(
                    scene.width,
                    scene.height,
                    app.time,
                    app.yaw,
                    app.palette,
                    app.wire,
                );
                let mut error = 0u64;
                unsafe {
                    ctx.CopyResource(&read, &target);
                    let mut map = D3D11_MAPPED_SUBRESOURCE::default();
                    ctx.Map(&read, 0, D3D11_MAP_READ, 0, Some(&mut map))?;
                    let x = area.x.round() as usize;
                    let y = area.y.round() as usize;
                    assert!(
                        x + scene.width as usize <= width as usize
                            && y + scene.height as usize <= 700
                    );
                    for (i, row) in reference
                        .pixels
                        .chunks_exact(scene.width as usize * 4)
                        .enumerate()
                    {
                        let data = map
                            .pData
                            .cast::<u8>()
                            .add((y + i) * map.RowPitch as usize + x * 4);
                        let actual = std::slice::from_raw_parts(data, row.len());
                        error += actual
                            .iter()
                            .zip(row)
                            .map(|(a, b)| a.abs_diff(*b) as u64)
                            .sum::<u64>();
                    }
                    ctx.Unmap(&read, 0);
                }
                let mae = error as f64 / reference.pixels.len() as f64;
                eprintln!("width={width} area={area:?} mae={mae}");
                assert!(mae < 1.);
            }
        }
        let (bitmap, _) = Graphics::mapped_bitmap(width, 700)?;
        let page = app.layout(&bitmap, width, 700.)?;
        app.paint(&bitmap, &page, 700.)?;
        assert_eq!(app.mesh.get_mut().pixels, reference.pixels);
    }
    Ok(())
}

#[cfg(all(test, feature = "gpu"))]
fn test_target(
    device: &windows::Win32::Graphics::Direct3D11::ID3D11Device,
    width: u32,
) -> Result<(
    windows::Win32::Graphics::Direct3D11::D3D11_TEXTURE2D_DESC,
    windows::Win32::Graphics::Direct3D11::ID3D11Texture2D,
)> {
    use windows::Win32::Graphics::{Direct3D11::*, Dxgi::Common::*};
    let desc = D3D11_TEXTURE2D_DESC {
        Width: width,
        Height: 700,
        MipLevels: 1,
        ArraySize: 1,
        Format: DXGI_FORMAT_B8G8R8A8_UNORM,
        SampleDesc: DXGI_SAMPLE_DESC {
            Count: 1,
            Quality: 0,
        },
        BindFlags: D3D11_BIND_RENDER_TARGET.0 as u32,
        ..Default::default()
    };
    let mut target = None;
    unsafe {
        device.CreateTexture2D(&desc, None, Some(&mut target))?;
    }
    Ok((desc, target.unwrap()))
}

#[cfg(feature = "gpu")]
#[test]
#[ignore = "requires Direct3D 11 hardware"]
fn recover_device_preserves_scene() {
    let mut app = Kinetic::new();
    app.form(2);
    app.running = false;
    let mesh = app.mesh.get_mut();
    mesh.enable_gpu().unwrap();
    mesh.presentation(true);
    mesh.render(320, 240, 0., 0., 0, false);
    assert!(mesh.hardware());
    assert!(app.graphics_device_lost());
    assert!(app.request_gpu);
    let mesh = app.mesh.get_mut();
    mesh.presentation(false);
    mesh.render(320, 240, 0., 0., 0, false);
    let mut reference = Scene::new();
    reference.change(2);
    reference.render(320, 240, 0., 0., 0, false);
    assert_eq!(mesh.pixels, reference.pixels);
    let start = Instant::now();
    while app.request_gpu || app.pending.is_some() {
        assert!(start.elapsed() < Duration::from_secs(10));
        app.advance(Duration::from_millis(10));
        std::thread::sleep(Duration::from_millis(5));
    }
    assert!(app.mesh.borrow().hardware());
    assert!(!app.running);
    assert!(app.graphics_device_lost());
    assert!(!app.request_gpu && !app.mesh.borrow().hardware());
}
