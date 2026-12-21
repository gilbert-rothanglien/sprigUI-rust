use crate::graphics::Graphics;
pub trait Application: 'static {
    type Page;
    #[cfg(feature = "forms")]
    crate::forms::hooks!();
    #[cfg(feature = "gpu3d")]
    fn presentation_device(&self) -> Option<windows::Win32::Graphics::Direct3D11::ID3D11Device> {
        None
    }
    /// Called by the compact host after releasing a lost GPU surface.
    /// Return true if the app discarded its device and can paint without it.
    #[cfg(feature = "gpu3d")]
    fn graphics_device_lost(&mut self) -> bool {
        false
    }
    /// Keep drop registration for existing applications, including wrappers around Viewer.
    fn accepts_file_drops(&self) -> bool {
        true
    }
    /// Keep Windows input methods available for interactive apps and dialogs.
    fn needs_ime(&self) -> bool {
        true
    }
    fn attach(&mut self, _wake: std::sync::Arc<dyn Fn() + Send + Sync>) {}
    fn update(&mut self) {}
    #[cfg(feature = "animation")]
    fn pointer(&mut self, _page: &Self::Page, _x: f32, _y: f32) -> bool {
        false
    }
    /// Compact host only. Return true to request timed frames after a paint.
    #[cfg(feature = "animation")]
    fn animating(&self) -> bool {
        false
    }
    /// Advance by wall-clock time. Request a new layout via sync only if needed.
    #[cfg(feature = "animation")]
    fn advance(&mut self, _elapsed: std::time::Duration) {}
    fn input_pointer(&mut self, _page: &Self::Page, _x: f32, _drag: bool, _word: bool) -> bool {
        false
    }
    fn input_blink(&mut self, _blur: bool) -> bool {
        false
    }
    fn editor_focused(&self) -> bool {
        false
    }
    fn clipboard(&mut self, _paste: Option<&str>) -> Option<String> {
        None
    }
    fn input_nav(&mut self, _key: &str, _shift: bool) -> bool {
        false
    }
    fn character(&mut self, _c: char) -> bool {
        false
    }
    fn focus_at(&mut self, _page: &Self::Page, _x: f32, _y: f32) {}
    /// Runs before drawing, coalescing mutations across input and worker callbacks.
    fn sync(&mut self) -> bool {
        false
    }
    fn relayout_on_update(&self) -> bool {
        true
    }
    fn file_dropped(&mut self, _path: std::path::PathBuf) {}
    fn relayout_on_click(&self) -> bool {
        false
    }
    fn layout(&self, g: &Graphics, width: u32, height: f32) -> windows::core::Result<Self::Page>;
    fn paint(&self, g: &Graphics, page: &Self::Page, height: f32) -> windows::core::Result<()>;
    fn scroll_by(&mut self, page: &Self::Page, height: f32, delta: f32);
    fn slide(&mut self, _x: f32) -> bool {
        false
    }
    fn click(&mut self, _page: &Self::Page, _x: f32, _y: f32) {}
    fn release(&mut self) {}
}
use tao::{
    dpi::LogicalSize,
    event::{ElementState, Event, MouseButton, MouseScrollDelta, WindowEvent},
    event_loop::{ControlFlow, EventLoop},
    platform::windows::{WindowBuilderExtWindows, WindowExtWindows},
    window::WindowBuilder,
};

pub fn run<A: Application>(
    mut app: A,
    title: &str,
    started: std::time::Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut measure = std::env::args().any(|s| s == "--measure");
    let mut deadline = None;
    let events = EventLoop::new();
    let proxy = events.create_proxy();
    app.attach(std::sync::Arc::new(move || {
        let _ = proxy.send_event(());
    }));
    let narrow = std::env::args().any(|a| a == "--narrow");
    let window = WindowBuilder::new()
        .with_drag_and_drop(app.accepts_file_drops())
        .with_title(title)
        .with_inner_size(LogicalSize::new(if narrow { 410 } else { 1040 }, 700))
        .with_min_inner_size(LogicalSize::new(360, 440))
        .build(&events)?;

    let mut surface = None;
    let mut page: Option<A::Page> = None;
    let mut mouse = (0., 0.);
    #[cfg(feature = "text-input")]
    let (mut dragging, mut last, mut blink) = (
        false,
        None::<(std::time::Instant, f32, f32)>,
        None::<std::time::Instant>,
    );
    let mut failed = false;
    let mut scale = window.scale_factor();
    let mut size = window.inner_size();
    window.request_redraw();
    events.run(move |event, _, flow| {
        if let Some(time) = deadline {
            if std::time::Instant::now() >= time {
                *flow = ControlFlow::Exit;
                return;
            }
            *flow = ControlFlow::WaitUntil(time);
        } else {
            *flow = ControlFlow::Wait;
        }
        #[cfg(feature = "text-input")]
        if let Some(time) = blink {
            if time <= std::time::Instant::now() {
                if app.input_blink(false) {
                    window.request_redraw();
                }
                blink = Some(std::time::Instant::now() + std::time::Duration::from_millis(500));
            }
            if deadline.is_none() {
                *flow = ControlFlow::WaitUntil(blink.unwrap());
            }
        }
        if let Event::UserEvent(()) = event {
            app.update();
            if app.relayout_on_update() {
                page = None;
            }
            window.request_redraw();
            return;
        }
        if !matches!(event, Event::WindowEvent { .. } | Event::RedrawRequested(_)) {
            return;
        }
        if matches!(
            event,
            Event::WindowEvent {
                event: WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. },
                ..
            }
        ) {
            scale = window.scale_factor();
            size = window.inner_size();
        }
        let logical = size.to_logical::<f32>(scale);
        let h = logical.height;
        match event {
            Event::WindowEvent { event, .. } => match event {
                WindowEvent::CloseRequested => *flow = ControlFlow::Exit,
                WindowEvent::DroppedFile(path) => {
                    app.file_dropped(path);
                    page = None;
                    window.request_redraw();
                }
                WindowEvent::Resized(_) | WindowEvent::ScaleFactorChanged { .. } => {
                    page = None;
                    app.release();
                    window.request_redraw();
                }
                WindowEvent::KeyboardInput { event, .. }
                    if event.state == ElementState::Pressed =>
                {
                    if let Some(text) = event.text {
                        for c in text.chars() {
                            if app.character(c) {
                                window.request_redraw();
                            }
                        }
                    }
                }
                WindowEvent::ReceivedImeText(text) => {
                    for c in text.chars() {
                        if app.character(c) {
                            window.request_redraw();
                        }
                    }
                }
                WindowEvent::CursorMoved { position, .. } => {
                    let p = position.to_logical::<f32>(scale);
                    mouse = (p.x, p.y);
                    #[cfg(feature = "text-input")]
                    if dragging
                        && page
                            .as_ref()
                            .is_some_and(|p| app.input_pointer(p, mouse.0, true, false))
                    {
                        window.request_redraw();
                    }
                    if app.slide(mouse.0) {
                        window.request_redraw();
                    }
                }
                WindowEvent::MouseInput {
                    state,
                    button: MouseButton::Left,
                    ..
                } => {
                    if state == ElementState::Pressed {
                        if let Some(p) = &page {
                            app.focus_at(p, mouse.0, mouse.1);
                            #[cfg(feature = "text-input")]
                            {
                                let now = std::time::Instant::now();
                                let word = last.is_some_and(|(time, x, y)| {
                                    time.elapsed().as_millis() < 500
                                        && (mouse.0 - x).abs() < 5.
                                        && (mouse.1 - y).abs() < 5.
                                });
                                last = (!word).then_some((now, mouse.0, mouse.1));
                                dragging = app.input_pointer(p, mouse.0, false, word);
                                blink =
                                    dragging.then_some(now + std::time::Duration::from_millis(500));
                            }
                            app.click(p, mouse.0, mouse.1);
                            if app.relayout_on_click() {
                                page = None;
                            }
                            window.request_redraw();
                        }
                    } else {
                        #[cfg(feature = "text-input")]
                        {
                            dragging = false;
                        }
                        app.release();
                    }
                }
                WindowEvent::Focused(false) => {
                    #[cfg(feature = "text-input")]
                    {
                        dragging = false;
                        blink = None;
                        last = None;
                        if app.input_blink(true) {
                            window.request_redraw();
                        }
                    }
                    app.release()
                }
                WindowEvent::MouseWheel { delta, .. } => {
                    if let Some(p) = &page {
                        let dy = match delta {
                            MouseScrollDelta::LineDelta(_, y) => y * 48.,
                            MouseScrollDelta::PixelDelta(v) => v.to_logical::<f32>(scale).y,
                            _ => 0.,
                        };
                        app.scroll_by(p, h, dy);
                        window.request_redraw();
                    }
                }
                _ => {}
            },
            Event::RedrawRequested(_) if size.width > 0 && size.height > 0 => {
                let result = (|| -> windows::core::Result<()> {
                    if surface.is_none() {
                        surface = Some(Graphics::new(window.hwnd(), size.width, size.height)?);
                    }
                    let g = surface.as_ref().unwrap();
                    if app.sync() {
                        page = None;
                    }
                    if page.is_none() {
                        g.resize(size.width, size.height, 96. * scale as f32)?;
                        let p = app.layout(g, logical.width.round() as u32, h)?;
                        app.scroll_by(&p, h, 0.);
                        page = Some(p);
                    }
                    app.paint(g, page.as_ref().unwrap(), h)
                })();
                if let Err(error) = result {
                    eprintln!("Direct2D: {error}");
                    if failed {
                        *flow = ControlFlow::Exit;
                    } else {
                        failed = true;
                        surface = None;
                        page = None;
                        window.request_redraw();
                    }
                } else {
                    failed = false;
                    if measure {
                        measure = false;
                        println!("{}", started.elapsed().as_micros());
                        let time =
                            std::time::Instant::now() + std::time::Duration::from_millis(1500);
                        deadline = Some(time);
                        *flow = ControlFlow::WaitUntil(time);
                    }
                }
            }
            _ => {}
        }
    });
}
