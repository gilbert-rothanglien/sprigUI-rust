#[path = "../bundle.rs"]
mod bundle;
use std::{env, fs, path::PathBuf};
fn read(name: &str) -> String {
    let path = format!("../ui/{name}");
    println!("cargo:rerun-if-changed={path}");
    fs::read_to_string(path).unwrap()
}
fn main() {
    println!("cargo:rerun-if-changed=../bundle.rs");
    let (html, parts) = bundle::expand(&read("index.html"), read);
    let css = read("style.css").replace("/* sprig:styles */", &parts);
    let image = sprig_compiler::compile(&html.replace("{{css}}", &css));
    if !image.skipped.is_empty() {
        println!(
            "cargo:warning=Native snapshot skips unsupported CSS: {:?}",
            image.skipped
        );
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("dom.rs"), image.rust()).unwrap();
    println!("cargo:rerun-if-env-changed=SPRIG_HTML");
    let path = env::var_os("SPRIG_HTML")
        .map(PathBuf::from)
        .unwrap_or_else(|| "pages/index.html".into());
    let (page, inputs) =
        sprig_compiler::compile_file(&path).expect("failed to compile viewer page");
    for file in inputs {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    if !page.skipped.is_empty() {
        println!("cargo:warning=Skipped viewer CSS: {:?}", page.skipped);
    }
    fs::write(out.join("viewer.rs"), page.rust()).unwrap();
}
