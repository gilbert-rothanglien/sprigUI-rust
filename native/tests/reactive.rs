#![cfg(all(feature = "reactive", not(feature = "live")))]
use sprig_native::{
    graphics::Graphics,
    host::Application,
    viewer::{Tables, Text, Viewer},
};

// Two independent blocks display one field. A third block has its own field.
fn document() -> Viewer {
    let tables = Tables {
        strings: &["", "html", "body", "p"],
        nodes: &[
            [u16::MAX, 5, 1, 0, 0],
            [0, 5, 2, 0, 0],
            [1, 3, 3, 0, 0],
            [1, 4, 3, 0, 0],
            [1, 5, 3, 0, 0],
        ],
        maps: &[&[]],
        widths: &[(0, &[0; 5])],
    };
    Viewer::compiled(
        tables,
        &[
            [0; 5],
            [0; 5],
            [1, 0, 0, 0, 0],
            [2, 0, 0, 0, 0],
            [1, 0, 0, 0, 0],
        ],
        &[0, 2, 1],
    )
}

#[test]
fn repeated_bindings_match_fresh_layout_even_after_surface_change() {
    let mut cached = document();
    cached.set_text(Text(2), "stable");
    for _ in 0..2 {
        let (g, bitmap) = Graphics::mapped_bitmap(250, 180).unwrap();
        let render = |ui: &Viewer| {
            let page = ui.layout(&g, 250, 180.).unwrap();
            ui.paint(&g, &page, 180.).unwrap();
            let mut pixels = vec![0; 250 * 180 * 4];
            unsafe {
                bitmap
                    .CopyPixels(std::ptr::null(), 1000, &mut pixels)
                    .unwrap();
            }
            pixels
        };
        let mut previous = Vec::new();
        for value in [
            "small",
            "longer text changes the position of the other blocks",
            "end",
        ] {
            let mut fresh = document();
            fresh.set_text(Text(1), value);
            fresh.set_text(Text(2), "stable");
            cached.set_text(Text(1), value);
            let pixels = render(&cached);
            assert!(pixels == render(&fresh));
            assert!(pixels != previous);
            assert!(!cached.needs_layout());
            previous = pixels;
        }
    }
}
