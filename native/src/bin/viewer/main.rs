#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use sprig_native::viewer::{Document, Viewer};

#[cfg(not(feature = "live"))]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = std::time::Instant::now();
    if let Some(path) = std::env::args_os()
        .skip(1)
        .find(|a| !a.as_encoded_bytes().starts_with(b"--"))
    {
        return Err(format!("{} requires the live viewer", path.to_string_lossy()).into());
    }
    sprig_native::compact::run(Viewer::new(Document::default()), "Sprig Native", start)
}

#[cfg(feature = "live")]
use sprig_native::host;
#[cfg(feature = "live")]
use std::{env, path::PathBuf, time::Instant};
#[cfg(feature = "live")]
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let start = Instant::now();
    let file = env::args_os()
        .skip(1)
        .find(|s| !s.to_string_lossy().starts_with("--"))
        .map(PathBuf::from);
    let title = match file.as_ref().and_then(|p| p.file_name()) {
        Some(name) => format!("Sprig Native  •  {}", name.to_string_lossy()),
        None => String::from("Sprig Native"),
    };
    let doc = if let Some(path) = file {
        let (image, _) = sprig_compiler::compile_file(&path)?;
        if !image.skipped.is_empty() {
            eprintln!("Skipped selectors: {:?}", image.skipped);
        }
        Document::from_image(image)
    } else {
        Document::default()
    };
    host::run(Viewer::new(doc), &title, start)
}
