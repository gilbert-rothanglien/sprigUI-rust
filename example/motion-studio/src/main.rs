use sprig_native::{
    graphics::Graphics,
    host::Application,
    viewer::{Click, Page, Viewer},
};
use std::time::{Duration, Instant};
use windows::core::Result;
include!(concat!(env!("OUT_DIR"), "/studio.rs"));
struct Studio {
    ui: Viewer,
    state: SprigState,
    running: bool,
    speed: f32,
    elapsed: f32,
    frames: std::cell::Cell<u32>,
    measure: bool,
    meter: String,
    #[cfg(feature = "timeline")]
    dragging: Option<sprig_native::graphics::Box2>,
}
impl Studio {
    fn new() -> Self {
        let mut app = Self {
            ui: sprig_viewer(),
            state: SprigState::default(),
            running: true,
            speed: 1.,
            elapsed: 0.,
            frames: Default::default(),
            measure: std::env::args_os().any(|a| a == "--measure"),
            meter: "LIVE".into(),
            #[cfg(feature = "timeline")]
            dragging: None,
        };
        #[cfg(feature = "timeline")]
        {
            use sprig_native::motion::{Ease, Timeline, Tween};
            #[cfg(feature = "physics")]
            let showcase = std::env::var_os("SPRIG_SHOWCASE").is_some();
            let cover = Tween::new().rotate_y(22.).duration(1.25).ease(Ease::Smooth);
            #[cfg(not(feature = "physics"))]
            let cover = cover.y(-8.);
            #[cfg(feature = "physics")]
            let cover = if showcase { cover } else { cover.y(-8.) };
            let wave = Timeline::new()
                .stagger(
                    ".tile",
                    0.003,
                    Tween::new()
                        .rotation(90.)
                        .scale(0.7)
                        .duration(0.86)
                        .ease(Ease::BackOut),
                )
                .at(0.15, "#cover", cover);
            #[cfg(feature = "physics")]
            let wave = if showcase {
                wave.at(
                    0.,
                    "#cover",
                    Tween::new()
                        .duration(1.7)
                        .path([38., -26.], [-38., -26.], [0., 0.]),
                )
                .at(
                    0.,
                    "#cover",
                    Tween::new().scale(0.88).duration(1.25).ease(Ease::Spring {
                        cycles: 2.,
                        damping: 0.36,
                    }),
                )
            } else {
                wave
            };
            let turn = Tween::new()
                .rotation(-7.)
                .duration(0.6)
                .ease(Ease::BounceOut);
            #[cfg(feature = "sequence")]
            let trace = std::env::var_os("SPRIG_TRACE_TURNS").is_some();
            #[cfg(feature = "sequence")]
            let wave = wave
                .label("turn")
                .nest(Timeline::new().to("#cover", turn).call(move |forward| {
                    if trace {
                        eprintln!("Turn {forward}");
                    }
                }));
            #[cfg(not(feature = "sequence"))]
            let wave = wave.to("#cover", turn);
            let wave = wave.forever().yoyo(true);
            app.ui.set_timeline(wave).expect("studio timeline").play();
            #[cfg(feature = "scroll")]
            if std::env::var_os("SPRIG_SCROLL").is_some() {
                app.ui
                    .set_scroll_trigger(sprig_native::motion::ScrollTrigger::new(0., 180.));
            }
            app.state.direction = "Reverse".into();
        }
        app.meter.reserve(12);
        app.state.transport = "Pause".into();
        app.speed("normal", 1.);
        app
    }
    fn speed(&mut self, id: &str, speed: f32) {
        self.speed = speed;
        self.ui.selected = Some(id.into());
    }
    fn on_slow(&mut self, _: Click) {
        self.speed("slow", 0.5)
    }
    fn on_normal(&mut self, _: Click) {
        self.speed("normal", 1.)
    }
    fn on_fast(&mut self, _: Click) {
        self.speed("fast", 2.)
    }
    #[cfg(feature = "timeline")]
    fn on_reverse(&mut self, _: Click) {
        let p = self.ui.timeline_mut().unwrap();
        p.reverse();
        if !self.running {
            p.pause();
        }
        self.state.direction = if p.is_reversed() {
            "Forward"
        } else {
            "Reverse"
        }
        .into();
    }
    #[cfg(feature = "timeline")]
    fn on_seek(&mut self, e: Click) {
        self.dragging = Some(e.bounds);
        self.ui.timeline_mut().unwrap().pause();
        self.slide(e.x);
    }
    fn on_reset(&mut self, _: Click) {
        #[cfg(feature = "timeline")]
        {
            let p = self.ui.timeline_mut().unwrap();
            p.restart();
            if !self.running {
                p.pause();
            }
            self.state.direction = "Reverse".into();
        }
        self.ui.restart_motion();
    }
    fn on_play(&mut self, _: Click) {
        self.running = !self.running;
        #[cfg(feature = "timeline")]
        {
            let p = self.ui.timeline_mut().unwrap();
            if self.running { p.resume() } else { p.pause() }
        }
        self.elapsed = 0.;
        self.frames.set(0);
        self.state.transport = if self.running { "Pause" } else { "Play" }.into();
    }
    fn on_tilt(&mut self, _: Click) {
        #[cfg(feature = "timeline")]
        if !self.running {
            let p = self.ui.timeline_mut().unwrap();
            p.seek(p.position() + 2.5);
        }
        self.ui.advance_motion(Duration::from_millis(2500), true);
    }
}
impl Application for Studio {
    type Page = Page;
    sprig_model!();
    fn needs_ime(&self) -> bool {
        false
    }
    fn accepts_file_drops(&self) -> bool {
        false
    }
    fn animating(&self) -> bool {
        self.running || self.ui.motion_running(false)
    }
    #[cfg(feature = "timeline")]
    fn slide(&mut self, x: f32) -> bool {
        let Some(b) = self.dragging else { return false };
        let p = self.ui.timeline_mut().unwrap();
        let progress = ((x - b.x - 6.) / (b.w - 12.).max(1.)).clamp(0., 1.);
        p.seek(progress as f64 * p.cycle_duration());
        true
    }
    #[cfg(feature = "timeline")]
    fn release(&mut self) {
        if self.dragging.take().is_some() && self.running {
            self.ui.timeline_mut().unwrap().resume();
        }
    }
    fn pointer(&mut self, p: &Page, x: f32, y: f32) -> bool {
        self.ui.hover(p, x, y)
    }
    fn advance(&mut self, dt: Duration) {
        self.ui.advance_motion(dt.mul_f32(self.speed), self.running);
        if self.running {
            self.elapsed += dt.as_secs_f32();

            if self.elapsed >= 0.6 {
                use std::fmt::Write;
                self.meter.clear();
                write!(
                    self.meter,
                    "{:.0} FPS",
                    self.frames.get() as f32 / self.elapsed
                )
                .unwrap();
                self.elapsed = 0.;
                if self.measure {
                    eprintln!("Paint rate: {}", self.meter);
                }
                self.frames.set(0);
            }
        }
    }
    fn click(&mut self, p: &Page, x: f32, y: f32) {
        sprig_click!(self, p, x, y);
    }
    fn layout(&self, g: &Graphics, w: u32, h: f32) -> Result<Page> {
        self.ui.layout(g, w, h)
    }
    fn scroll_by(&mut self, p: &Page, h: f32, d: f32) {
        self.ui.scroll_by(p, h, d)
    }
    fn paint(&self, g: &Graphics, p: &Page, h: f32) -> Result<()> {
        let meter = self.ui.bounds(p, "rate").unwrap();
        #[cfg(feature = "timeline")]
        let scrub = self.ui.bounds(p, "scrub").unwrap();
        #[cfg(feature = "timeline")]
        let damage = meter.union(scrub);
        #[cfg(not(feature = "timeline"))]
        let damage = meter;
        self.ui.draw_dirty(g, p, h, Some(damage));
        #[cfg(feature = "timeline")]
        {
            use sprig_native::graphics::Box2;
            let t = self.ui.timeline().unwrap().progress() as f32;
            let (x, y, w) = (
                scrub.x + 6.,
                scrub.y + scrub.h * 0.5,
                (scrub.w - 12.).max(1.),
            );
            g.rect(Box2::new(x, y - 2., w, 4.), 2., 0x393948, None);
            g.rect(Box2::new(x, y - 2., w * t, 4.), 2., 0xab9aff, None);
            g.dot(x + w * t, y, 6., 0xcbfb84);
        }
        g.text(
            meter,
            if self.running { &self.meter } else { "PAUSED" },
            13.,
            true,
            0xcbfb84,
            0.5,
        );
        g.end()?;
        self.frames.set(self.frames.get() + 1);
        Ok(())
    }
}
fn main() -> std::result::Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    sprig_native::compact::run(Studio::new(), "Motion Studio  /  Sprig Native", start)
}
#[cfg(test)]
mod tests {
    use std::alloc::{GlobalAlloc, Layout, System};
    struct Counter;
    thread_local! {static ALLOCATIONS:std::cell::Cell<usize>=const {std::cell::Cell::new(0)};}
    // Counts Rust allocations on this thread. Direct2D and driver memory
    // are outside the Rust allocator.
    unsafe impl GlobalAlloc for Counter {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            ALLOCATIONS.with(|n| n.set(n.get() + 1));
            unsafe { System.alloc(layout) }
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            unsafe { System.dealloc(ptr, layout) }
        }
    }
    #[global_allocator]
    static TEST_ALLOC: Counter = Counter;
    use super::*;
    #[test]
    fn controls_and_repaint() {
        let mut app = Studio::new();
        app.sync();
        let (g, bm) = Graphics::mapped_bitmap(1040, 700).unwrap();
        let pixels = || {
            let mut b = vec![0; 1040 * 700 * 4];
            unsafe {
                bm.CopyPixels(std::ptr::null(), 4160, &mut b).unwrap();
            }
            b
        };
        let page = app.layout(&g, 1040, 700.).unwrap();
        let button = app.ui.bounds(&page, "play").unwrap();
        let card = app.ui.bounds(&page, "cover").unwrap();
        let x = button.x + 20.;
        let y = button.y + 10.;
        app.paint(&g, &page, 700.).unwrap();
        app.advance(Duration::from_millis(350));
        app.paint(&g, &page, 700.).unwrap();
        assert_ne!(card, app.ui.bounds(&page, "cover").unwrap());
        let partial = pixels();
        app.ui.invalidate();
        app.paint(&g, &page, 700.).unwrap();
        let full = pixels();
        let diff = partial.iter().zip(full).filter(|(a, b)| **a != *b).count();
        assert_eq!(diff, 0, "dirty frame differs");
        app.click(&page, x, y);
        assert!(!app.running);
        app.sync();
        let page = app.layout(&g, 1040, 700.).unwrap();
        app.paint(&g, &page, 700.).unwrap();
        let paused = app.ui.bounds(&page, "cover").unwrap();
        assert!(app.pointer(&page, x, y));
        app.paint(&g, &page, 700.).unwrap();
        assert!(app.animating());
        app.advance(Duration::from_millis(210));
        app.paint(&g, &page, 700.).unwrap();
        let moved = app.ui.bounds(&page, "play").unwrap();
        assert!(moved.y < button.y && moved.w > button.w);
        assert_eq!(paused, app.ui.bounds(&page, "cover").unwrap());
        assert!(!app.animating());
        assert!(app.ui.event(&page, x, button.y + button.h - 1.).is_none());
        app.click(&page, x, button.y - 2.);
        assert!(app.running);
        for (id, speed) in [("fast", 2.), ("slow", 0.5), ("normal", 1.)] {
            let b = app.ui.bounds(&page, id).unwrap();
            app.click(&page, b.x + 10., b.y + 10.);
            assert_eq!(app.speed, speed);
        }
        let (small, _) = Graphics::mapped_bitmap(410, 700).unwrap();
        let page = app.layout(&small, 410, 700.).unwrap();
        app.scroll_by(&page, 700., -10000.);
        app.paint(&small, &page, 700.).unwrap();
        let b = app.ui.bounds(&page, "reset").unwrap();
        assert!(app.ui.event(&page, b.x + 20., b.y + 16.).is_some());
    }
    #[cfg(feature = "timeline")]
    #[test]
    fn timeline_controls() {
        let mut app = Studio::new();
        app.sync();
        let (g, _) = Graphics::mapped_bitmap(1040, 700).unwrap();
        let page = app.layout(&g, 1040, 700.).unwrap();
        let click = |app: &mut Studio, name: &str| {
            let b = app.ui.bounds(&page, name).unwrap();
            assert!(b.w > 12.);
            app.click(&page, b.x + b.w * 0.5, b.y + 10.);
        };
        click(&mut app, "play");
        let start = app.ui.bounds(&page, "cover").unwrap();
        click(&mut app, "scrub");
        app.release();
        assert!((app.ui.timeline().unwrap().progress() - 0.5).abs() < 0.01);
        app.paint(&g, &page, 700.).unwrap();
        assert_ne!(start, app.ui.bounds(&page, "cover").unwrap());
        click(&mut app, "reverse");
        assert!(app.ui.timeline().unwrap().is_reversed());
        assert!(!app.ui.timeline().unwrap().is_playing());
        click(&mut app, "play");
        app.advance(Duration::from_millis(200));
        assert!(app.ui.timeline().unwrap().progress() < 0.5);
        click(&mut app, "reset");
        assert_eq!(app.ui.timeline().unwrap().position(), 0.);
        assert!(!app.ui.timeline().unwrap().is_reversed());
    }
    #[cfg(feature = "timeline")]
    #[test]
    fn runtime_binding_retains_css_and_hit_testing() {
        use sprig_native::motion::{Timeline, Tween};
        let mut app = Studio::new();
        app.sync();
        let (g, _) = Graphics::mapped_bitmap(1040, 700).unwrap();
        let page = app.layout(&g, 1040, 700.).unwrap();
        let before = app.ui.bounds(&page, "play").unwrap();
        let animation = Timeline::new()
            .to("#play", Tween::new().x(-24.).opacity(0.65).duration(1.))
            .at(0.25, "#play", Tween::new().y(-5.).duration(0.5));
        app.ui.set_timeline(animation).unwrap().seek(1.);
        assert!(!app.sync());
        app.paint(&g, &page, 700.).unwrap();
        let end = app.ui.bounds(&page, "play").unwrap();
        assert_eq!((end.x, end.y), (before.x - 24., before.y - 5.));
        assert!(app.ui.event(&page, before.x - 8., before.y + 4.).is_some());
        assert!(
            app.ui
                .set_timeline(Timeline::new().to("#missing", Tween::new().scale(2.)))
                .is_err()
        );
        assert_eq!(app.ui.timeline().unwrap().position(), 1.);
        app.ui.clear_timeline();
        app.ui.draw_dirty(&g, &page, 700., None);
        assert_eq!(app.ui.bounds(&page, "play").unwrap(), before);
    }
    #[cfg(feature = "scroll")]
    #[test]
    fn scrolling_seeks_the_card() {
        let mut app = Studio::new();
        app.sync();
        let (g, _) = Graphics::mapped_bitmap(410, 400).unwrap();
        let page = app.layout(&g, 410, 400.).unwrap();
        app.ui
            .set_scroll_trigger(sprig_native::motion::ScrollTrigger::new(0., 180.));
        app.scroll_by(&page, 400., -90.);
        assert_eq!(app.ui.timeline().unwrap().progress(), 0.5);
        app.scroll_by(&page, 400., 90.);
        assert_eq!(app.ui.timeline().unwrap().progress(), 0.);
        app.ui.set_scroll_trigger(None);
        app.scroll_by(&page, 400., -90.);
        assert_eq!(app.ui.timeline().unwrap().progress(), 0.);
    }
    #[test]
    fn stress() {
        let mut app = Studio::new();
        app.sync();
        let (g, bitmap) = Graphics::mapped_bitmap(1040, 700).unwrap();
        let p = app.layout(&g, 1040, 700.).unwrap();
        let mut times = Vec::with_capacity(121);
        for i in 0..131 {
            ALLOCATIONS.set(0);
            let start = Instant::now();
            app.advance(Duration::from_secs_f32(1. / 60.));
            assert!(!app.sync());
            app.paint(&g, &p, 700.).unwrap();
            if i >= 10 {
                times.push(start.elapsed().as_micros());
                assert_eq!(ALLOCATIONS.get(), 0, "allocation at frame {i}");
            }
        }
        times.sort_unstable();
        println!(
            "288 tiles + card median={}us p95={}us p99={}us",
            times[60], times[114], times[119]
        );
        let mut bytes = vec![0; 1040 * 700 * 4];
        unsafe {
            bitmap
                .CopyPixels(std::ptr::null(), 4160, &mut bytes)
                .unwrap();
        }
        std::fs::write("target/studio.bgra", bytes).unwrap();
    }
}
