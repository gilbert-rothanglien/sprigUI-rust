use sprig_native::{
    graphics::Graphics,
    host::Application,
    viewer::{Click, Page, Viewer},
};
include!(concat!(env!("OUT_DIR"), "/queue.rs"));

struct Queue {
    ui: Viewer,
    state: SprigState,
    next: u64,
}
impl Queue {
    fn new() -> Self {
        let mut app = Self {
            ui: sprig_viewer(),
            state: SprigState::default(),
            next: 0,
        };
        for title in [
            "The Rust Programming Language",
            "The CSS Box Model",
            "Designing for High DPI",
        ] {
            app.add(title.into());
        }
        app
    }
    fn add(&mut self, title: String) {
        self.next += 1;
        self.state
            .entries
            .push((format!("book-{}", self.next), title));
        self.state.empty = false;
    }
    fn on_add(&mut self, _: Click) {
        if !self.state.draft.trim().is_empty() {
            let title = std::mem::take(&mut self.state.draft);
            self.add(title);
        }
    }
    fn on_clear(&mut self, _: Click) {
        self.state.entries.clear();
        self.state.empty = true;
    }
    fn on_reverse(&mut self, _: Click) {
        self.state.entries.reverse();
    }
    fn on_remove(&mut self, event: Click) {
        if let Some(index) = event.row.filter(|&i| i < self.state.entries.len()) {
            self.state.entries.remove(index);
            self.state.empty = self.state.entries.is_empty();
        }
    }
}
impl Application for Queue {
    type Page = Page;
    sprig_model!();
    fn click(&mut self, page: &Page, x: f32, y: f32) {
        sprig_click!(self, page, x, y);
    }
    fn relayout_on_click(&self) -> bool {
        true
    }
    fn layout(&self, g: &Graphics, w: u32, h: f32) -> windows::core::Result<Page> {
        self.ui.layout(g, w, h)
    }
    fn paint(&self, g: &Graphics, p: &Page, h: f32) -> windows::core::Result<()> {
        self.ui.paint(g, p, h)
    }
    fn scroll_by(&mut self, p: &Page, h: f32, dy: f32) {
        self.ui.scroll_by(p, h, dy);
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    #[cfg(not(feature = "live"))]
    use sprig_native::compact::run;
    #[cfg(feature = "live")]
    use sprig_native::host::run;
    run(Queue::new(), "Sprig Queue", std::time::Instant::now())
}

#[test]
#[cfg(not(feature = "live"))]
fn queue_workflow() {
    let (g, _) = Graphics::mapped_bitmap(1040, 700).unwrap();
    let mut app = Queue::new();
    let click = |app: &mut Queue, id: &str| {
        app.sync();
        let p = app.layout(&g, 1040, 700.).unwrap();
        app.paint(&g, &p, 700.).unwrap();
        let b = app.ui.bounds(&p, id).unwrap();
        let (x, y) = (b.x + b.w * 0.5, b.y + b.h * 0.5);
        app.focus_at(&p, x, y);
        app.click(&p, x, y);
    };
    click(&mut app, "title");
    for c in "A new title".chars() {
        assert!(app.character(c));
    }
    click(&mut app, "add");
    assert!(app.state.draft.is_empty());
    click(&mut app, "reverse");
    assert_eq!(app.state.entries[0].1, "A new title");
    click(&mut app, "book-4");
    assert_eq!(app.state.entries.len(), 3);
    click(&mut app, "clear");
    assert!(app.state.empty);
    click(&mut app, "title");
    assert!(app.state.entries.is_empty());
}

#[cfg(all(test, feature = "text-input", not(feature = "live")))]
#[test]
fn select_and_replace_words() {
    let (g, _) = Graphics::mapped_bitmap(1040, 700).unwrap();
    let mut app = Queue::new();
    app.state.draft = "Sprig Native".into();
    app.sync();
    let p = app.layout(&g, 1040, 700.).unwrap();
    let b = app.ui.bounds(&p, "title").unwrap();
    app.focus_at(&p, b.x + 22., b.y + 10.);
    assert!(app.input_pointer(&p, b.x + 22., false, true));
    assert!(app.character('X'));
    assert_eq!(app.state.draft, "X Native");
    assert!(app.character('\x01'));
    assert!(app.character('é'));
    assert!(app.character('🦀'));
    assert_eq!(app.state.draft, "é🦀");
    assert!(app.input_blink(false));
    assert!(app.input_blink(true));
    assert!(!app.character('x'));
}
