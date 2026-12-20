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
