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
        let mut app = Self {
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
        app.state.stats = format!("{} triangles   /   Software 3D", scene::TRIANGLES);
        app.form(0);
        app.labels();
        app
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
    fn animating(&self) -> bool {
        self.running
    }
    fn advance(&mut self, dt: Duration) {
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
            scene.render(
                (area.w * scale).round().max(1.) as u32,
                (area.h * scale).round().max(1.) as u32,
                self.time,
                self.yaw,
                self.palette,
                self.wire,
            );
            result = g.preview(area, scene.width, scene.height, &scene.pixels);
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
        let (g, _) = Graphics::mapped_bitmap(1040, 700).unwrap();
        let mut app = Kinetic::new();
        app.sync();
        let page = app.layout(&g, 1040, 700.).unwrap();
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
        times.sort_unstable();
        println!("frame_us median={} p95={}", times[60], times[114]);
    }
}
