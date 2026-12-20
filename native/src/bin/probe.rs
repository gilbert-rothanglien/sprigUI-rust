use sprig_native::{
    graphics::Graphics,
    host::Application,
    viewer::{Document, Viewer},
};
use std::{
    alloc::{GlobalAlloc, Layout, System},
    sync::atomic::{AtomicUsize, Ordering::Relaxed},
    time::Instant,
};
use windows::Win32::System::Com::*;
struct Counter;
static CALLS: AtomicUsize = AtomicUsize::new(0);
static BYTES: AtomicUsize = AtomicUsize::new(0);
fn count(n: usize) {
    CALLS.fetch_add(1, Relaxed);
    BYTES.fetch_add(n, Relaxed);
}
// Forward every request unchanged to the system allocator.
unsafe impl GlobalAlloc for Counter {
    unsafe fn alloc(&self, l: Layout) -> *mut u8 {
        count(l.size());
        unsafe { System.alloc(l) }
    }
    unsafe fn alloc_zeroed(&self, l: Layout) -> *mut u8 {
        count(l.size());
        unsafe { System.alloc_zeroed(l) }
    }
    unsafe fn realloc(&self, p: *mut u8, l: Layout, n: usize) -> *mut u8 {
        count(n);
        unsafe { System.realloc(p, l, n) }
    }
    unsafe fn dealloc(&self, p: *mut u8, l: Layout) {
        unsafe { System.dealloc(p, l) }
    }
}
#[global_allocator]
static GLOBAL: Counter = Counter;
fn main() -> Result<(), Box<dyn std::error::Error>> {
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let mut args = std::env::args_os().skip(1);
    let file = std::path::PathBuf::from(args.next().unwrap());
    #[cfg(not(feature = "live"))]
    if file != std::path::Path::new("pages/index.html") || option_env!("SPRIG_HTML").is_some() {
        return Err("Embedded benchmark requires the default journal with SPRIG_HTML unset".into());
    }
    let w: u32 = args.next().unwrap().to_str().unwrap().parse()?;
    let out = args.next().unwrap();
    let (g, bitmap) = Graphics::offscreen(w, 700)?;
    let mut pixels = vec![0; w as usize * 4 * 700];
    for i in 0..17 {
        CALLS.store(0, Relaxed);
        BYTES.store(0, Relaxed);
        let start = Instant::now();
        #[cfg(feature = "live")]
        let document = Document::from_image(sprig_compiler::compile_file(&file)?.0);
        #[cfg(not(feature = "live"))]
        let document = Document::default();
        let mut v = Viewer::new(document);
        let compiled = Instant::now();
        let page = v.layout(&g, w, 700.)?;
        let laid = Instant::now();
        v.paint(&g, &page, 700.)?;
        let end = Instant::now();
        let calls = CALLS.load(Relaxed);
        let bytes = BYTES.load(Relaxed);
        if i >= 2 {
            println!(
                "{},{},{},{},{}",
                (compiled - start).as_nanos(),
                (laid - compiled).as_nanos(),
                (end - laid).as_nanos(),
                calls,
                bytes
            );
        }
        if i == 16 {
            let mut f = std::fs::File::create(&out)?;
            for _ in 0..2 {
                unsafe { bitmap.CopyPixels(std::ptr::null(), 4 * w, &mut pixels)? };
                use std::io::Write;
                f.write_all(&pixels)?;
                v.scroll_by(&page, 700., -100000.);
                v.paint(&g, &page, 700.)?;
            }
        }
    }
    Ok(())
}
