#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod codec;
use codec::{OUTPUTS, Options, Preview};
use sprig_native::{
    graphics::{Box2, Graphics},
    host::Application,
    viewer::{Click, Page, Viewer},
};
use std::{
    path::{Path, PathBuf},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicU64, Ordering},
        mpsc,
    },
    time::{Duration, Instant},
};
use windows::core::Result as WinResult;
include!(concat!(env!("OUT_DIR"), "/convert.rs"));

const ACCENT: u32 = 0x086954;
const INK: u32 = 0x193633;
const MUTED: u32 = 0x516961;
const DISABLED_INK: u32 = 0x879993;
const TRACK: u32 = 0xd3ddd9;
const SWITCH_OFF: u32 = 0xc2ceca;
const WHITE: u32 = 0xffffff;
const DPI_STOPS: [u16; 6] = [72, 96, 150, 200, 300, 600];

#[derive(Clone, Copy)]
enum Slider {
    Quality,
    Dpi,
    Scale,
}

struct EstJob {
    seq: u64,
    img: Arc<image::DynamicImage>,
    ext: &'static str,
    opts: Options,
}
struct Estimate {
    seq: u64,
    bytes: Option<u64>,
}
enum Done {
    Opened(Preview),
    Saved(PathBuf, u64),
}
type Response = Result<Done, String>;
struct Converter {
    ui: Viewer,
    source: Option<Preview>,
    selected: usize,
    options: Options,
    drag: Option<(Slider, Box2)>,
    task: Option<mpsc::Receiver<Response>>,
    est_slot: Arc<(Mutex<Option<EstJob>>, Condvar)>,
    est_latest: Arc<AtomicU64>,
    est_gen: u64,
    est_bytes: Option<u64>,
    est_pending: bool,
    est_tx: mpsc::Sender<Estimate>,
    est_rx: mpsc::Receiver<Estimate>,
    wake: Option<Arc<dyn Fn() + Send + Sync>>,
    initial: Option<PathBuf>,
}
fn size(bytes: u64) -> String {
    if bytes < 1024 {
        format!("{bytes} B")
    } else if bytes < 1_048_576 {
        format!("{:.1} KB", bytes as f64 / 1024.)
    } else {
        format!("{:.2} MB", bytes as f64 / 1_048_576.)
    }
}
fn label(ext: &str) -> String {
    match ext {
        "webp" => "WebP".into(),
        "jpg" => "JPEG".into(),
        _ => ext.to_ascii_uppercase(),
    }
}
fn display_name(path: &Path) -> String {
    path.file_name()
        .unwrap_or_default()
        .to_string_lossy()
        .into_owned()
}
impl Converter {
    fn new(initial: Option<PathBuf>) -> Self {
        let (est_tx, est_rx) = mpsc::channel();
        let mut app = Self {
            ui: sprig_viewer(),
            source: None,
            selected: 0,
            options: Options::default(),
            drag: None,
            task: None,
            est_slot: Arc::new((Mutex::new(None), Condvar::new())),
            est_latest: Arc::new(AtomicU64::new(0)),
            est_gen: 0,
            est_bytes: None,
            est_pending: false,
            est_tx,
            est_rx,
            wake: None,
            initial,
        };
        app.ui.set_list(
            fields::FORMATS,
            OUTPUTS
                .iter()
                .map(|&(ext, _)| (ext.to_string(), label(ext)))
                .collect(),
        );
        app.select(0);
        app
    }
    fn on_open(&mut self, _: Click) {
        self.choose()
    }
    fn on_sample(&mut self, _: Click) {
        self.open(None)
    }
    fn on_save(&mut self, _: Click) {
        self.save()
    }
    fn on_format(&mut self, e: Click) {
        self.select(e.row.unwrap())
    }
    fn on_compress(&mut self, _: Click) {
        self.options.compress = !self.options.compress;
        self.request_estimate();
    }
    fn start_slide(&mut self, slider: Slider, e: Click) {
        self.drag = Some((slider, e.bounds));
        self.slide(e.x);
    }
    fn on_quality(&mut self, e: Click) {
        if self.options.compress && codec::supports_quality(self.current_ext()) {
            self.start_slide(Slider::Quality, e);
        }
    }
    fn on_dpi(&mut self, e: Click) {
        if codec::supports_dpi(self.current_ext()) {
            self.start_slide(Slider::Dpi, e);
        }
    }
    fn on_scale(&mut self, e: Click) {
        if self.options.compress {
            self.start_slide(Slider::Scale, e);
        }
    }
    fn request_estimate(&mut self) {
        self.est_gen = self.est_gen.wrapping_add(1);
        let seq = self.est_gen;
        self.est_latest.store(seq, Ordering::Relaxed);
        let Some(img) = self.source.as_ref().and_then(|s| s.cached.clone()) else {
            self.est_bytes = None;
            self.est_pending = false;
            return;
        };
        let ext = self.current_ext();
        let opts = self.options;
        self.est_pending = true;
        if let Ok(mut guard) = self.est_slot.0.lock() {
            *guard = Some(EstJob {
                seq,
                img,
                ext,
                opts,
            });
            self.est_slot.1.notify_one();
        }
    }
    fn spawn_estimator(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        let slot = self.est_slot.clone();
        let latest = self.est_latest.clone();
        let tx = self.est_tx.clone();
        let _ = std::thread::Builder::new()
            .name("size-estimator".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                loop {
                    let mut job = {
                        let Ok(mut guard) = slot.0.lock() else {
                            return;
                        };
                        while guard.is_none() {
                            guard = match slot.1.wait(guard) {
                                Ok(g) => g,
                                Err(_) => return,
                            };
                        }
                        guard.take().unwrap()
                    };
                    // Debounce rapid slider drags and coalesce to the newest job.
                    loop {
                        let wait = Duration::from_millis(90);
                        let Ok(guard) = slot.0.lock() else {
                            return;
                        };
                        let (mut guard, _) = match slot.1.wait_timeout(guard, wait) {
                            Ok(res) => res,
                            Err(_) => return,
                        };
                        if let Some(newer) = guard.take() {
                            job = newer;
                            continue;
                        }
                        break;
                    }
                    if job.seq != latest.load(Ordering::Relaxed) {
                        continue;
                    }
                    let bytes = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        codec::encode_bytes(job.img.as_ref().clone(), job.ext, job.opts)
                            .ok()
                            .map(|v| v.len() as u64)
                    }))
                    .ok()
                    .flatten();
                    if job.seq != latest.load(Ordering::Relaxed) {
                        continue;
                    }
                    if tx
                        .send(Estimate {
                            seq: job.seq,
                            bytes,
                        })
                        .is_err()
                    {
                        return;
                    }
                    wake();
                }
            });
    }
    fn select(&mut self, i: usize) {
        // A clip crossing a scaled preview can change Direct2D interpolation.
        // Format changes span both columns, so repaint the entire frame.
        if self.selected != i {
            self.ui.invalidate();
        }
        self.selected = i;
        let (ext, hint) = OUTPUTS[i];
        self.ui.selected = Some(ext.to_owned());
        self.ui.set_text(fields::HINT, hint);
        self.ui
            .set_text(fields::ACTION, format!("Convert to {}   →", label(ext)));
        if self.source.is_some() {
            self.request_estimate();
        }
    }
    fn start(&mut self, work: impl FnOnce() -> Response + Send + 'static) {
        let (tx, rx) = mpsc::channel();
        let wake = self.wake.as_ref().unwrap().clone();
        match std::thread::Builder::new()
            .name("image-worker".into())
            .stack_size(8 * 1024 * 1024)
            .spawn(move || {
                let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work))
                    .unwrap_or_else(|_| Err("The codec could not process this image.".into()));
                let _ = tx.send(result);
                wake();
            }) {
            Ok(_) => self.task = Some(rx),
            Err(e) => {
                self.select(self.selected);
                self.ui.set_text(fields::STATUS, e.to_string());
            }
        }
    }
    fn open(&mut self, path: Option<PathBuf>) {
        if self.task.is_some() {
            return;
        }
        self.ui.set_text(fields::STATUS, "Opening image…");
        self.ui.set_text(fields::ACTION, "Loading…");
        self.start(move || codec::preview(path).map(Done::Opened));
    }
    fn choose(&mut self) {
        if let Some(p) = rfd::FileDialog::new()
            .set_title("Choose an image")
            .add_filter("Images", codec::INPUTS)
            .add_filter("All files", &["*"])
            .pick_file()
        {
            self.open(Some(p));
        }
    }
    fn save(&mut self) {
        let Some(source) = &self.source else {
            self.choose();
            return;
        };
        let input = source.source.clone();
        let ext = OUTPUTS[self.selected].0;
        let name = input
            .as_deref()
            .and_then(Path::file_stem)
            .unwrap_or_else(|| std::ffi::OsStr::new("Dusk"))
            .to_string_lossy();
        let mut dialog = rfd::FileDialog::new()
            .set_title("Save a new image")
            .add_filter(label(ext), &[ext])
            .set_file_name(format!("{name}-converted.{ext}"));
        if let Some(dir) = input.as_deref().and_then(Path::parent) {
            dialog = dialog.set_directory(dir);
        }
        let Some(mut file) = dialog.save_file() else {
            return;
        };
        if file.extension().is_none() {
            file.set_extension(ext);
        }
        let suffix = file
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        if suffix != ext && !matches!((ext, suffix.as_str()), ("jpg", "jpeg") | ("tiff", "tif")) {
            self.ui.set_text(
                fields::STATUS,
                format!("Please use a .{ext} filename for this format."),
            );
            return;
        }
        if file.exists() {
            self.ui.set_text(
                fields::STATUS,
                "That name already exists. Save with a new name.",
            );
            return;
        }
        self.ui.set_text(fields::ACTION, "Converting…");
        self.ui.set_text(fields::STATUS, "Writing a new file…");
        let options = self.options;
        self.start(move || {
            let image = codec::read(input.as_deref())?;
            let bytes = codec::export(image, &file, ext, options)?;
            Ok(Done::Saved(file, bytes))
        });
    }
    fn current_ext(&self) -> &'static str {
        OUTPUTS[self.selected].0
    }
    fn draw_toggle(&self, g: &Graphics, b: Box2) {
        let on = self.options.compress;
        let text_w = (b.w - 58.).max(0.);
        g.text(
            Box2::new(b.x, b.y, text_w, 18.),
            "Compress",
            14.,
            true,
            INK,
            0.,
        );
        let subtitle = if on {
            "On  ·  Smaller output where supported"
        } else {
            "Off  ·  Full size & maximum quality"
        };
        g.text(
            Box2::new(b.x, b.y + 16., text_w, 16.),
            subtitle,
            12.,
            false,
            MUTED,
            0.,
        );
        let sw = 42.;
        let sh = 24.;
        let sx = b.x + b.w - sw;
        let sy = b.y + (b.h - sh) * 0.5 - 2.;
        g.rect(
            Box2::new(sx, sy, sw, sh),
            sh * 0.5,
            if on { ACCENT } else { SWITCH_OFF },
            None,
        );
        let knob_x = if on { sx + sw - 12. } else { sx + 12. };
        g.dot(knob_x, sy + sh * 0.5, 9., WHITE);
        g.rect(Box2::new(b.x, b.y + b.h - 1., b.w, 1.), 0., TRACK, None);
    }
    fn draw_slider(
        &self,
        g: &Graphics,
        b: Box2,
        title: &str,
        value: &str,
        fraction: f32,
        active: bool,
    ) {
        let title_col = if active { INK } else { DISABLED_INK };
        let val_col = if active { ACCENT } else { DISABLED_INK };
        let fill_col = if active { ACCENT } else { TRACK };
        let knob_col = if active { ACCENT } else { 0xa8b6b1 };
        let head = Box2::new(b.x, b.y, b.w, 20.);
        g.text(head, title, 13., true, title_col, 0.);
        g.text(head, value, 13., false, val_col, 1.);
        let usable = (b.w - 16.).max(1.);
        let cx = b.x + 8. + usable * fraction.clamp(0., 1.);
        let ty = b.y + 30.;
        g.rect(Box2::new(b.x, ty, b.w, 6.), 3., TRACK, None);
        if active {
            g.rect(Box2::new(b.x, ty, cx - b.x, 6.), 3., fill_col, None);
        }
        g.dot(cx, ty + 3., 8., knob_col);
        g.dot(cx, ty + 3., 3., WHITE);
    }
    fn draw_specs(&self, g: &Graphics, b: Box2) {
        let ext = self.current_ext();
        let opts = self.options;
        let inner = Box2::new(b.x + 12., b.y + 8., (b.w - 24.).max(0.), 18.);
        let (line1, size_label, size_col) = if let Some(src) = &self.source {
            let (tw, th) = opts.target_size(src.w, src.h);
            let (tw, th) = if ext == "ico" && (tw > 256 || th > 256) {
                let s = (256. / tw as f32).min(256. / th as f32);
                (
                    (tw as f32 * s).round().max(1.) as u32,
                    (th as f32 * s).round().max(1.) as u32,
                )
            } else {
                (tw, th)
            };
            let est = if self.est_pending {
                ("Calculating…".into(), MUTED)
            } else if let Some(bytes) = self.est_bytes {
                (format!("~{}", size(bytes)), ACCENT)
            } else if src.cached.is_none() {
                ("Est. on save".into(), MUTED)
            } else {
                ("—".into(), MUTED)
            };
            (format!("Output: {} × {} px", tw, th), est.0, est.1)
        } else {
            ("Output: awaiting image".into(), String::new(), MUTED)
        };
        let line2 = if let Some(src) = &self.source {
            let (tw, th) = opts.target_size(src.w, src.h);
            let iw = tw as f32 / opts.dpi.max(1) as f32;
            let ih = th as f32 / opts.dpi.max(1) as f32;
            let mode = if !opts.compress {
                if ext == "webp" {
                    "lossless".into()
                } else {
                    "uncompressed".into()
                }
            } else if matches!(ext, "webp" | "jpg" | "avif") {
                format!("q{}", opts.quality)
            } else if ext == "png" {
                format!("Lv {}", opts.png_level())
            } else if ext == "tiff" {
                "deflate".into()
            } else if codec::is_lossless(ext) {
                "lossless".into()
            } else {
                "uncompressed".into()
            };
            if codec::supports_dpi(ext) {
                format!("{:.1} × {:.1} in  ·  {} dpi  ·  {}", iw, ih, opts.dpi, mode)
            } else {
                format!("{:.1} × {:.1} in  ·  {}", iw, ih, mode)
            }
        } else {
            "Drag an image into this window to start.".into()
        };
        g.text(inner, &line1, 13., true, INK, 0.);
        if !size_label.is_empty() {
            g.text(inner, &size_label, 13., true, size_col, 1.);
        }
        g.text(
            Box2::new(inner.x, inner.y + 19., inner.w, 18.),
            &line2,
            12.,
            false,
            MUTED,
            0.,
        );
    }
}
impl Application for Converter {
    type Page = Page;
    fn attach(&mut self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.spawn_estimator(wake.clone());
        self.wake = Some(wake);
        let initial = self.initial.take();
        self.open(initial);
    }
    fn update(&mut self) {
        let task_result = match self.task.as_ref().map(|rx| rx.try_recv()) {
            Some(Ok(res)) => {
                self.task = None;
                Some(res)
            }
            Some(Err(mpsc::TryRecvError::Disconnected)) => {
                self.task = None;
                Some(Err("Image worker stopped.".into()))
            }
            Some(Err(mpsc::TryRecvError::Empty)) | None => None,
        };
        if let Some(res) = task_result {
            let (ext, hint) = OUTPUTS[self.selected];
            self.ui.selected = Some(ext.to_owned());
            self.ui.set_text(fields::HINT, hint);
            self.ui
                .set_text(fields::ACTION, format!("Convert to {}   →", label(ext)));
            match res {
                Ok(Done::Opened(preview)) => {
                    let sample = preview.source.is_none();
                    let name = preview
                        .source
                        .as_deref()
                        .map(display_name)
                        .unwrap_or_else(|| "Dusk.svg   ·   Sample".into());
                    self.ui.set_text(fields::FILENAME, name);
                    self.ui.show(fields::HAS_DETAILS, true);
                    self.ui.set_text(
                        fields::DETAILS,
                        format!(
                            "{} × {} px   /   {}",
                            preview.w,
                            preview.h,
                            size(preview.bytes)
                        ),
                    );
                    self.ui.set_text(
                        fields::STATUS,
                        if sample {
                            "Sample loaded. Try a conversion or choose your own image."
                        } else {
                            "Ready to convert."
                        },
                    );
                    self.ui.invalidate();
                    self.source = Some(preview);
                    self.request_estimate();
                }
                Ok(Done::Saved(path, bytes)) => self.ui.set_text(
                    fields::STATUS,
                    format!("Saved {}   ·   {}", display_name(&path), size(bytes)),
                ),
                Err(err) => self.ui.set_text(
                    fields::STATUS,
                    format!(
                        "Could not process the image. {}",
                        err.chars().take(140).collect::<String>()
                    ),
                ),
            }
        }
        while let Ok(est) = self.est_rx.try_recv() {
            if est.seq == self.est_gen {
                self.est_bytes = est.bytes;
                self.est_pending = false;
            }
        }
    }
    fn file_dropped(&mut self, p: PathBuf) {
        self.open(Some(p));
    }
    fn relayout_on_click(&self) -> bool {
        self.ui.needs_layout()
    }
    fn relayout_on_update(&self) -> bool {
        self.ui.needs_layout()
    }
    fn layout(&self, g: &Graphics, w: u32, h: f32) -> WinResult<Page> {
        self.ui.layout(g, w, h)
    }
    fn scroll_by(&mut self, page: &Page, h: f32, delta: f32) {
        self.ui.scroll_by(page, h, delta);
    }
    fn slide(&mut self, x: f32) -> bool {
        let Some((slider, b)) = self.drag else {
            return false;
        };
        let t = ((x - b.x - 8.) / (b.w - 16.).max(1.)).clamp(0., 1.);
        match slider {
            Slider::Quality => {
                let v = (10. + t * 90.).round() as u8;
                let changed = self.options.quality != v;
                self.options.quality = v;
                if changed {
                    self.request_estimate();
                }
                changed
            }
            Slider::Dpi => {
                let mut v = (72. + t * 528.).round() as u16;
                for stop in DPI_STOPS {
                    if v.abs_diff(stop) <= 6 {
                        v = stop;
                        break;
                    }
                }
                let changed = self.options.dpi != v;
                self.options.dpi = v;
                changed
            }
            Slider::Scale => {
                let v = (10. + t * 90.).round() as u8;
                let changed = self.options.scale != v;
                self.options.scale = v;
                if changed {
                    self.request_estimate();
                }
                changed
            }
        }
    }
    fn release(&mut self) {
        self.drag = None;
    }
    fn click(&mut self, page: &Page, x: f32, y: f32) {
        if self.task.is_some() {
            return;
        }
        sprig_click!(self, page, x, y);
    }
    fn paint(&self, g: &Graphics, page: &Page, h: f32) -> WinResult<()> {
        // Custom control pixels can change without changing the HTML layout.
        let overlays = ["compress", "quality", "dpi", "scale", "specs"]
            .iter()
            .filter_map(|id| self.ui.bounds(page, id))
            .reduce(Box2::union);
        let clip = self.ui.draw_dirty(g, page, h, overlays);
        let ext = self.current_ext();
        let opts = self.options;
        let visible = |b: Box2| b.y < h && b.y + b.h > 0. && clip.is_none_or(|c| c.intersects(b));
        if let Some(b) = self.ui.bounds(page, "compress")
            && visible(b)
        {
            self.draw_toggle(g, b);
        }
        if let Some(b) = self.ui.bounds(page, "quality")
            && visible(b)
        {
            let has_q = codec::supports_quality(ext);
            let active = opts.compress && has_q;
            let title = if ext == "png" { "Effort" } else { "Quality" };
            let val = if !has_q {
                if codec::is_lossless(ext) {
                    "Lossless".into()
                } else {
                    "Fixed".into()
                }
            } else if !opts.compress {
                if ext == "webp" {
                    "Lossless".into()
                } else if ext == "png" {
                    "Off".into()
                } else {
                    "Max".into()
                }
            } else if ext == "png" {
                format!("Lv {}", opts.png_level())
            } else {
                format!("{}%", opts.quality)
            };
            let frac = if active {
                (f32::from(opts.quality) - 10.) / 90.
            } else {
                0.
            };
            self.draw_slider(g, b, title, &val, frac, active);
        }
        if let Some(b) = self.ui.bounds(page, "dpi")
            && visible(b)
        {
            let has_dpi = codec::supports_dpi(ext);
            let val = if has_dpi {
                format!("{} dpi", opts.dpi)
            } else {
                "—".into()
            };
            let frac = if has_dpi {
                (f32::from(opts.dpi) - 72.) / 528.
            } else {
                0.
            };
            self.draw_slider(g, b, "DPI", &val, frac, has_dpi);
        }
        if let Some(b) = self.ui.bounds(page, "scale")
            && visible(b)
        {
            let val = if opts.compress {
                format!("{}%", opts.scale)
            } else {
                "100%".into()
            };
            let frac = if opts.compress {
                (f32::from(opts.scale) - 10.) / 90.
            } else {
                1.
            };
            self.draw_slider(g, b, "Scale", &val, frac, opts.compress);
        }
        if let Some(b) = self.ui.bounds(page, "specs")
            && visible(b)
        {
            self.draw_specs(g, b);
        }
        let mut result = Ok(());
        if let Some(img) = &self.source
            && let Some(b) = self.ui.bounds(page, "preview")
            && visible(b)
        {
            let thumb = &img.pixels;
            result = g.preview(
                Box2::new(b.x + 8., b.y + 8., b.w - 16., b.h - 16.),
                thumb.width(),
                thumb.height(),
                thumb.as_raw(),
            );
        }
        g.end().and(result)
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let path = std::env::args_os()
        .skip(1)
        .find(|s| !s.to_string_lossy().starts_with("--"))
        .map(PathBuf::from);
    sprig_native::compact::run(
        Converter::new(path),
        "Sprig Convert  •  Image converter",
        start,
    )
}

#[cfg(test)]
mod ui_tests;
