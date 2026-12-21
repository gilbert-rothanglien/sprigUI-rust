//! Sprig Native build-time HTML and CSS compiler.
mod css;
mod tree;
pub use tree::{CompileError, DEPTH_LIMIT, Image, TABLE_LIMIT, compile, compile_file, try_compile};
mod components;
mod forms;
mod motion;
mod reactive;
mod transforms;
mod validation;

/// Add a source hint only on a failed check. No source map is shipped in the app.
pub fn checked_source(image: &Image, files: &[std::path::PathBuf]) -> Result<String, String> {
    image
        .validate_strict()
        .and_then(|_| image.reactive_rust())
        .map_err(|error| {
            let token = error
                .split('"')
                .nth(1)
                .or_else(|| error.strip_prefix("skipped CSS: "));
            if let Some(token) = token.filter(|s| !s.is_empty()) {
                let mut matches = Vec::new();
                for file in files {
                    if let Ok(text) = std::fs::read_to_string(file) {
                        for (n, line) in text.lines().enumerate() {
                            if let Some(pos) = line.find(token) {
                                matches.push(format!(
                                    "{}:{}:{}: {}",
                                    file.display(),
                                    n + 1,
                                    line[..pos].chars().count() + 1,
                                    line.trim()
                                ));
                                if matches.len() == 4 {
                                    break;
                                }
                            }
                        }
                    }
                    if matches.len() == 4 {
                        break;
                    }
                }
                if !matches.is_empty() {
                    return format!("{error}\nPossible sources:\n{}", matches.join("\n"));
                }
            }
            error
        })
}

/// Compile a portable reactive application and wire up the host at build time.
pub fn build_app(path: &str, scene: bool) -> Result<(), Box<dyn std::error::Error>> {
    let (image, files) = compile_file(path.as_ref())?;
    for file in &files {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    let mut source = checked_source(&image, &files).map_err(std::io::Error::other)?;
    let (paint, pixels) = if scene {
        (
            r#"let area=self.ui.bounds(page,"scene").ok_or(sprig_native::MISSING_VIEW)?;
            self.ui.draw_dirty(g,page,height,Some(area));
            let image=&self.model.scene;
            let result=g.preview(area,image.width(),image.height(),image.pixels());
            g.end().and(result)"#,
            r#"let image=&self.model.scene;
            Some(("scene",image.width(),image.height(),image.pixels()))"#,
        )
    } else {
        ("self.ui.paint(g,page,height)", "None")
    };
    source.push_str(
        &include_str!("entry.in")
            .replace("$paint", paint)
            .replace("$pixels", pixels),
    );
    std::fs::write(
        std::path::PathBuf::from(std::env::var_os("OUT_DIR").ok_or("missing OUT_DIR")?)
            .join("app.rs"),
        source,
    )?;
    Ok(())
}
