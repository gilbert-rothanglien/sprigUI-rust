use super::*;
fn ready_app() -> Converter {
    let mut app = Converter::new(None);
    let (tx, rx) = mpsc::channel();
    app.attach(Arc::new(move || {
        let _ = tx.send(());
    }));
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.task.is_some() || app.est_pending {
        rx.recv_timeout(deadline.saturating_duration_since(Instant::now()))
            .expect("preview or estimate worker failed to wake UI");
        app.update();
    }
    assert!(app.source.is_some());
    assert!(app.est_bytes.is_some());
    app
}

#[test]
fn converter_controls_and_drop() {
    use windows::Win32::System::Com::*;
    unsafe {
        CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
    }
    let mut app = ready_app();
    let (g, _bitmap) = Graphics::offscreen(1040, 700).unwrap();
    let page = app.layout(&g, 1040, 700.).unwrap();
    let click = |app: &mut Converter, id: &str| {
        let b = app.ui.bounds(&page, id).unwrap();
        app.click(&page, b.x + b.w / 2., b.y + b.h / 2.);
    };
    for (ext, _) in OUTPUTS {
        click(&mut app, ext);
        assert_eq!(app.current_ext(), ext);
    }
    click(&mut app, "png");
    click(&mut app, "dpi");
    let dpi = app.ui.bounds(&page, "dpi").unwrap();
    app.slide(dpi.x + dpi.w);
    assert_eq!(app.options.dpi, 600);
    app.release();
    click(&mut app, "webp");
    click(&mut app, "quality");
    let quality = app.ui.bounds(&page, "quality").unwrap();
    app.slide(quality.x);
    assert_eq!(app.options.quality, 10);
    app.release();
    assert!(!app.slide(quality.x + quality.w));
    click(&mut app, "scale");
    assert!(app.options.scale < 100);
    app.release();
    click(&mut app, "compress");
    assert!(!app.options.compress);
    app.paint(&g, &page, 700.).unwrap();

    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("assets/dusk.svg");
    app.file_dropped(path.clone());
    let deadline = Instant::now() + Duration::from_secs(20);
    while app.task.is_some() {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
        app.update();
    }
    assert_eq!(app.source.unwrap().source.as_ref(), Some(&path));
}

#[test]
#[ignore = "opens a temporary window to compare converter pixels"]
fn converter_pixels() {
    sprig_native::compact::window_test::compare(ready_app);
}

#[test]
fn slider_layout_equivalence() {
    let (g, bitmap) = Graphics::mapped_bitmap(1040, 700).unwrap();
    let mut app = Converter::new(None);
    app.source = Some(codec::preview(None).unwrap());
    // Drive identical inputs without a background encoder competing with paint.
    let mut frames = [vec![0u8; 1040 * 700 * 4], vec![0u8; 1040 * 700 * 4]];
    for (name, format) in [("quality", 0), ("dpi", 1), ("scale", 0)] {
        app.select(format);
        let mut pages = [
            app.layout(&g, 1040, 700.).unwrap(),
            app.layout(&g, 1040, 700.).unwrap(),
        ];
        let mut samples = [Vec::new(), Vec::new()];
        for i in 0..34 {
            let b = app.ui.bounds(&pages[0], name).unwrap();
            let x = b.x + b.w * (0.2 + 0.1 * (i % 7) as f32);
            let prior = app.options;
            for k in [i % 2, 1 - i % 2] {
                app.options = prior;
                let start = Instant::now();
                app.click(&pages[k], x, b.y + b.h / 2.);
                assert!(app.drag.is_some());
                assert!(!app.relayout_on_click());
                if k == 0 {
                    app.ui.invalidate();
                }
                if k == 0 || app.relayout_on_click() {
                    pages[k] = app.layout(&g, 1040, 700.).unwrap();
                }
                app.paint(&g, &pages[k], 700.).unwrap();
                let elapsed = start.elapsed().as_micros();
                if i >= 3 {
                    samples[k].push(elapsed);
                }
                app.release();
                unsafe {
                    bitmap
                        .CopyPixels(std::ptr::null(), 1040 * 4, &mut frames[k])
                        .unwrap();
                }
            }
            assert!(frames[0] == frames[1], "pixel difference on {name} at {i}");
        }
        for times in &mut samples {
            times.sort_unstable();
        }
        println!("slider,{name},{},{}", samples[0][15], samples[1][15]);
    }
}

// Use this same body against the baseline to compare format changes.
#[test]
fn format_frames() {
    let (g, bitmap) = Graphics::mapped_bitmap(1040, 700).unwrap();
    let mut app = Converter::new(None);
    app.source = Some(codec::preview(None).unwrap());
    let mut page = app.layout(&g, 1040, 700.).unwrap();
    let mut frame = vec![0u8; 1040 * 700 * 4];
    let mut times = Vec::new();
    for i in 0..75 {
        let index = (i + 1) % OUTPUTS.len();
        let b = app.ui.bounds(&page, OUTPUTS[index].0).unwrap();
        let start = Instant::now();
        app.click(&page, b.x + b.w / 2., b.y + b.h / 2.);
        assert_eq!(app.current_ext(), OUTPUTS[index].0);
        if app.relayout_on_click() {
            page = app.layout(&g, 1040, 700.).unwrap();
        }
        let layout = start.elapsed();
        app.paint(&g, &page, 700.).unwrap();
        if i >= 15 {
            times.push((layout.as_micros(), start.elapsed().as_micros()));
        }
        if i < 15 {
            unsafe {
                bitmap
                    .CopyPixels(std::ptr::null(), 1040 * 4, &mut frame)
                    .unwrap();
            }
            if let Some(dir) = std::env::var_os("SPRIG_FRAMES") {
                std::fs::write(PathBuf::from(dir).join(format!("{index}.bgra")), &frame).unwrap();
            }
        }
    }
    times.sort_unstable();
    let layout = times[30].0;
    times.sort_unstable_by_key(|t| t.1);
    println!("formats,{layout},{}", times[30].1);
}

#[test]
fn conditional_rows_and_dirty_state() {
    let (g, _) = Graphics::mapped_bitmap(1040, 700).unwrap();
    let mut ui = sprig_viewer();
    ui.set_text(fields::DETAILS, "640 x 480");
    ui.show(fields::HAS_DETAILS, true);
    let items = || {
        vec![
            ("one".into(), "First".into()),
            ("two".into(), "Second".into()),
        ]
    };
    ui.set_list(fields::FORMATS, items());
    let page = ui.layout(&g, 1040, 700.).unwrap();
    ui.set_text(fields::DETAILS, "640 x 480");
    ui.show(fields::HAS_DETAILS, true);
    ui.set_list(fields::FORMATS, items());
    assert!(!ui.needs_layout());
    let second = ui.bounds(&page, "two").unwrap();
    assert_eq!(
        ui.event(&page, second.x + 1., second.y + 1.).unwrap().row,
        Some(1)
    );
    assert!(ui.bounds(&page, "details").unwrap().w > 0.);
    ui.show(fields::HAS_DETAILS, false);
    ui.set_list(fields::FORMATS, vec![]);
    assert!(ui.needs_layout());
    let empty = ui.layout(&g, 1040, 700.).unwrap();
    for id in ["details", "one", "two"] {
        assert!(ui.bounds(&empty, id).is_none());
    }
    let mut reversed = items();
    reversed.reverse();
    ui.set_list(fields::FORMATS, reversed);
    let page = ui.layout(&g, 1040, 700.).unwrap();
    let first = ui.bounds(&page, "two").unwrap();
    assert_eq!(
        ui.event(&page, first.x + 1., first.y + 1.).unwrap().row,
        Some(0)
    );
}

#[test]
fn changed_text_matches_fresh_layout() {
    let (g, bitmap) = Graphics::mapped_bitmap(1040, 700).unwrap();
    let mut app = Converter::new(None);
    let frame = |ui: &Viewer, width| {
        let page = ui.layout(&g, width, 700.).unwrap();
        ui.paint(&g, &page, 700.).unwrap();
        let mut bytes = vec![0; 1040 * 700 * 4];
        unsafe {
            bitmap
                .CopyPixels(std::ptr::null(), 1040 * 4, &mut bytes)
                .unwrap();
        }
        bytes
    };
    for (width, text) in [
        (1040, "Ready"),
        (
            1040,
            "This is a longer message that should wrap across multiple lines as the available width changes. More text for testing wrapping.",
        ),
        (1040, ""),
        (880, "Test ✓"),
        (1040, "Ready"),
    ] {
        let mut fresh = Converter::new(None);
        fresh.ui.set_text(fields::HINT, text);
        app.ui.set_text(fields::HINT, text);
        assert!(
            frame(&app.ui, width) == frame(&fresh.ui, width),
            "stale layout for {text}"
        );
        assert!(!app.relayout_on_update());
    }
}
