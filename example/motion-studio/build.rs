use std::{env, fmt::Write, fs, path::PathBuf};
fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("cargo:rerun-if-changed=ui");
    let mut cells = String::new();
    for y in 0..12 {
        for x in 0..24 {
            let phase = (x * 3 + y * 2) % 48;
            let tint = (x + 2 * y) / 6;
            write!(cells,r#"<div class="tile shade{tint}" style="animation:wave 3.6s ease-in-out -{}ms infinite"></div>"#,phase*75).unwrap();
        }
    }
    let html = include_str!("ui/index.html")
        .replace("/*style*/", include_str!("ui/style.css"))
        .replace("<!--cells-->", &cells);
    #[cfg(feature = "timeline")]
    let html = html
        .replace("<!--timeline-->", include_str!("ui/timeline.html"))
        .replace(
            "</style>",
            concat!(include_str!("ui/timeline.css"), "</style>"),
        );
    let page = sprig_compiler::try_compile(&html)?;
    page.validate_strict()?;
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("studio.rs"),
        page.reactive_rust_with_transforms()?,
    )?;
    Ok(())
}
