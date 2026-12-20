#![cfg(all(feature = "reactive", feature = "probe", not(feature = "live")))]
use sprig_native::{graphics::Graphics, host::Application};
use std::time::Instant;
include!(concat!(env!("OUT_DIR"), "/milestone.rs"));

#[test]
fn workload() {
    let (g, bitmap) = Graphics::mapped_bitmap(640, 480).unwrap();
    let mut ui = sprig_viewer();
    let mut state = SprigState::default();
    let mut rows: Vec<_> = (0..15)
        .map(|i| (format!("k{i}"), format!("Row {i}")))
        .collect();
    state.items = rows.clone();
    state.title = "alpha".into();
    state.sync(&mut ui);
    let mut page = ui.layout(&g, 640, 480.).unwrap();
    ui.paint(&g, &page, 480.).unwrap();
    let mut pixels = vec![0; 640 * 480 * 4];
    for mode in ["text", "rotate", "rename", "paint"] {
        let mut samples = Vec::new();
        for i in 0..111 {
            let start = Instant::now();
            let label = if i % 2 == 0 { "beta" } else { "alpha" };
            match mode {
                "text" => state.title = label.into(),
                "rotate" => {
                    rows.rotate_left(1);
                    state.items = rows.clone();
                }
                "rename" => {
                    rows[0].1 = label.into();
                    state.items = rows.clone();
                }
                _ => ui.paint(&g, &page, 480.).unwrap(),
            }
            if state.sync(&mut ui) {
                page = ui.layout(&g, 640, 480.).unwrap();
            }
            if i >= 10 {
                samples.push(start.elapsed().as_nanos());
            }
            if mode == "rotate" {
                let b = ui.bounds(&page, &rows[0].0).unwrap();
                assert_eq!(ui.event(&page, b.x + 2., b.y + 2.).unwrap().row, Some(0));
            }
        }
        samples.sort_unstable();
        ui.paint(&g, &page, 480.).unwrap();
        unsafe {
            bitmap
                .CopyPixels(std::ptr::null(), 640 * 4, &mut pixels)
                .unwrap();
        }
        let checksum = pixels
            .iter()
            .fold(0u64, |a, &b| a.wrapping_mul(31).wrapping_add(b as u64));
        println!("sample,{mode},{},{checksum}", samples[50]);
    }
}

struct App {
    ui: sprig_native::viewer::Viewer,
    state: SprigState,
}
impl Application for App {
    type Page = sprig_native::viewer::Page;
    sprig_model!();
    fn layout(&self, g: &Graphics, w: u32, h: f32) -> windows::core::Result<Self::Page> {
        self.ui.layout(g, w, h)
    }
    fn paint(&self, g: &Graphics, p: &Self::Page, h: f32) -> windows::core::Result<()> {
        self.ui.paint(g, p, h)
    }
    fn scroll_by(&mut self, p: &Self::Page, h: f32, dy: f32) {
        self.ui.scroll_by(p, h, dy)
    }
}
#[test]
fn input_and_model() {
    let mut app = App {
        ui: sprig_viewer(),
        state: SprigState::default(),
    };
    let (g, _) = Graphics::mapped_bitmap(640, 480).unwrap();
    app.state.title = "Hi".into();
    assert!(app.sync());
    let p = app.layout(&g, 640, 480.).unwrap();
    assert!(!app.sync());
    assert!(!app.character('a'));
    let b = app.ui.bounds(&p, "edit").unwrap();
    app.focus_at(&p, b.x + 1., b.y + 1.);
    assert!(app.character('🌱'));
    assert_eq!(app.state.title, "Hi🌱");
    assert!(app.sync());
    app.layout(&g, 640, 480.).unwrap();
    assert!(app.character('\u{8}'));
    assert_eq!(app.state.title, "Hi");
    app.focus_at(&p, -1., -1.);
    assert!(!app.character('x'));
}

#[test]
fn inserts_removes_and_reorders_match_fresh_frames() {
    let (g, bitmap) = Graphics::mapped_bitmap(640, 480).unwrap();
    let mut ui = sprig_viewer();
    let frame = |ui: &mut sprig_native::viewer::Viewer, keys: &str| {
        ui.set_list(
            fields::ITEMS,
            keys.chars()
                .map(|c| (c.to_string(), format!("Item {c}")))
                .collect(),
        );
        let p = ui.layout(&g, 640, 480.).unwrap();
        ui.paint(&g, &p, 480.).unwrap();
        let mut pixels = vec![0; 640 * 480 * 4];
        unsafe {
            bitmap
                .CopyPixels(std::ptr::null(), 640 * 4, &mut pixels)
                .unwrap();
        }
        pixels
    };
    for keys in ["abc", "cab", "ac", "adc", "", "db", "dbe", "aa", "ab"] {
        assert!(frame(&mut ui, keys) == frame(&mut sprig_viewer(), keys));
    }
}

#[test]
fn local_edit_matches_full_redraw() {
    let (g, bitmap) = Graphics::mapped_bitmap(640, 480).unwrap();
    let pixels = || {
        let mut bytes = vec![0; 640 * 480 * 4];
        unsafe {
            bitmap
                .CopyPixels(std::ptr::null(), 640 * 4, &mut bytes)
                .unwrap();
        }
        bytes
    };
    let mut ui = sprig_viewer();
    ui.set_list(
        fields::ITEMS,
        (0..12)
            .map(|i| (i.to_string(), format!("Entry {i}")))
            .collect(),
    );
    let mut timings = [vec![], vec![]];
    for i in 0..31 {
        ui.set_text(fields::TITLE, if i % 2 == 0 { "alpha" } else { "bravo" });
        let p = ui.layout(&g, 640, 480.).unwrap();
        let t = Instant::now();
        let clip = ui.draw_dirty(&g, &p, 480., None);
        g.end().unwrap();
        if i > 0 {
            timings[0].push(t.elapsed().as_nanos());
            assert!(clip.is_some_and(|b| b.h > 0. && b.h < 200.));
        }
        let actual = pixels();
        let t = Instant::now();
        ui.draw(&g, &p, 480.);
        g.end().unwrap();
        if i > 0 {
            timings[1].push(t.elapsed().as_nanos());
        }
        assert!(actual == pixels(), "stale pixels on frame {i}");
        // Re-establish ownership of this bitmap after the reference draw.
        ui.paint(&g, &p, 480.).unwrap();
    }
    for times in &mut timings {
        times.sort_unstable();
    }
    println!(
        "changed,dirty_ns,{},full_ns,{}",
        timings[0][15], timings[1][15]
    );
}
