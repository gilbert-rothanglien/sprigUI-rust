//! Single-window Windows host for trusted, self-contained HTML documents.
use tao::{
    dpi::LogicalSize,
    event::{Event, WindowEvent},
    event_loop::{ControlFlow, EventLoopBuilder},
    window::WindowBuilder,
};
use wry::{MemoryUsageLevel, WebViewExtWindows};
use wry::{NewWindowResponse, WebViewBuilder, WebViewBuilderExtWindows, http::Response};

type Asset = (&'static str, &'static str, &'static [u8]);

fn lookup(files: &[Asset], path: &str) -> (u16, &'static str, &'static [u8]) {
    match files.iter().find(|item| item.0 == path) {
        Some(&(_, mime, bytes)) => (200, mime, bytes),
        None => (404, "text/plain", b"Not found"),
    }
}

pub use serde_json::{Value, json};
pub type Result = std::result::Result<(), Box<dyn std::error::Error>>;

pub struct App {
    title: String,
    files: Vec<Asset>,
    size: (u32, u32),
}

fn command(input: &str) -> bool {
    (1..=64).contains(&input.len())
        && input
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || c == b'_')
}

impl App {
    pub fn new(title: impl Into<String>, html: &'static str) -> Self {
        Self {
            title: title.into(),
            files: vec![("/", "text/html; charset=utf-8", html.as_bytes())],
            size: (1000, 680),
        }
    }

    pub fn asset(mut self, path: &'static str, mime: &'static str, bytes: &'static [u8]) -> Self {
        self.files.push((path, mime, bytes));
        self
    }

    pub fn size(mut self, width: u32, height: u32) -> Self {
        self.size = (width, height);
        self
    }

    /// Run on the main thread. Handlers must return quickly. Return None to ignore a command.
    /// JS sends window.ipc.postMessage("name") and listens for "sprig" events.
    pub fn run(self, mut handle: impl FnMut(&str) -> Option<Value> + 'static) -> Result {
        let events = EventLoopBuilder::<String>::with_user_event().build();
        let proxy = events.create_proxy();
        #[cfg(feature = "benchmark")]
        let stop = proxy.clone();
        let window = WindowBuilder::new()
            .with_title(self.title)
            .with_inner_size(LogicalSize::new(self.size.0, self.size.1))
            .with_min_inner_size(LogicalSize::new(360, 440))
            .build(&events)?;
        let view = WebViewBuilder::new()
            .with_background_color((249, 249, 245, 255))
            .with_https_scheme(true)
            .with_custom_protocol("sprig".into(), move |_, request| {
                let (status, mime, bytes) = lookup(&self.files, request.uri().path());
                Response::builder()
                    .status(status)
                    .header("Content-Type", mime)
                    .header("Cache-Control", "no-store")
                    .header("X-Content-Type-Options", "nosniff")
                    .body(bytes.into())
                    .expect("invalid asset MIME type")
            })
            .with_url("sprig://localhost/")
            .with_navigation_handler(|url| {
                matches!(
                    url.as_str(),
                    "https://sprig.localhost/" | "sprig://localhost/"
                )
            })
            .with_new_window_req_handler(|_, _| NewWindowResponse::Deny)
            .with_ipc_handler(move |request| {
                if command(request.body()) {
                    let _ = proxy.send_event(request.into_body());
                }
            })
            .build(&window)?;
        let mut minimized = false;
        events.run(move |event, _, flow| {
            *flow = ControlFlow::Wait;
            match event {
                Event::WindowEvent {
                    event: WindowEvent::Resized(_) | WindowEvent::Focused(_),
                    ..
                } => {
                    let next = window.is_minimized();
                    if next != minimized {
                        minimized = next;
                        let level = if minimized {
                            MemoryUsageLevel::Low
                        } else {
                            MemoryUsageLevel::Normal
                        };
                        // Older runtimes may lack this optional hint.
                        let _ = view.set_memory_usage_level(level);
                    }
                }
                Event::WindowEvent {
                    window_id,
                    event: WindowEvent::CloseRequested,
                    ..
                } if window_id == window.id() => *flow = ControlFlow::Exit,
                Event::UserEvent(name) => {
                    #[cfg(feature = "benchmark")]
                    if name == ":exit" {
                        *flow = ControlFlow::Exit;
                        return;
                    }
                    #[cfg(feature = "benchmark")]
                    if name == "ready" {
                        let stop = stop.clone();
                        std::thread::spawn(move || {
                            std::thread::sleep(std::time::Duration::from_secs(4));
                            let _ = stop.send_event(":exit".into());
                        });
                    }
                    if let Some(data) = handle(&name) {
                        let detail = json!({"name": name, "data": data});
                        let script = format!(
                            "window.dispatchEvent(new CustomEvent('sprig',{{detail:{detail}}}))"
                        );
                        if let Err(error) = view.evaluate_script(&script) {
                            eprintln!("WebView reply failed: {error}");
                        }
                    }
                }
                _ => {}
            }
        })
    }
}

#[test]
fn only_registered_assets_are_served() {
    let app = App::new("test", "demo").asset("/a.js", "text/javascript", b"ok");
    assert_eq!(lookup(&app.files, "/").2, b"demo");
    assert_eq!(lookup(&app.files, "/a.js").1, "text/javascript");
    assert_eq!(lookup(&app.files, "/../Cargo.toml").0, 404);
}

#[test]
fn accepts_only_bounded_command_names() {
    assert!(command("new_seed2"));
    for invalid in ["", "../read", "a b", "foo();", &"a".repeat(65)] {
        assert!(!command(invalid));
    }
}
