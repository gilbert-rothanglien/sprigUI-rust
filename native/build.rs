#[path = "bundle.rs"]
mod bundle;
use std::{env, fs, path::PathBuf};
fn read(name: &str) -> String {
    let path = format!("ui/{name}");
    println!("cargo:rerun-if-changed={path}");
    fs::read_to_string(path).unwrap()
}
fn main() {
    println!("cargo:rerun-if-changed=bundle.rs");
    let (html, parts) = bundle::expand(&read("index.html"), read);
    let css = read("style.css").replace("/* sprig:styles */", &parts);
    let image = sprig_compiler::try_compile(&html.replace("{{css}}", &css)).unwrap_or_else(|e| {
        println!("cargo:error={e}");
        std::process::exit(1)
    });
    if !image.skipped.is_empty() {
        println!(
            "cargo:warning=Native snapshot skips unsupported CSS: {:?}",
            image.skipped
        );
    }
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    if env::var_os("CARGO_FEATURE_PROBE").is_some()
        && env::var_os("CARGO_FEATURE_REACTIVE").is_some()
    {
        let (queue, inputs) =
            sprig_compiler::compile_file("examples/queue/index.html".as_ref()).unwrap();
        for path in inputs {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        fs::write(out.join("queue.rs"), queue.reactive_rust().unwrap()).unwrap();
        let (fixture, files) =
            sprig_compiler::compile_file("tests/milestone.html".as_ref()).unwrap();
        for path in files {
            println!("cargo:rerun-if-changed={}", path.display());
        }
        fs::write(out.join("milestone.rs"), fixture.reactive_rust().unwrap()).unwrap();
    }
    fs::write(out.join("dom.rs"), image.rust()).unwrap();
    println!("cargo:rerun-if-env-changed=SPRIG_HTML");
    let path = env::var_os("SPRIG_HTML")
        .map(PathBuf::from)
        .unwrap_or_else(|| "pages/index.html".into());
    let (page, inputs) = sprig_compiler::compile_file(&path).unwrap_or_else(|e| {
        println!("cargo:error={} {e}", path.display());
        std::process::exit(1)
    });
    for file in inputs {
        println!("cargo:rerun-if-changed={}", file.display());
    }
    println!("cargo:rerun-if-env-changed=SPRIG_STRICT");
    if env::var("SPRIG_STRICT").as_deref() == Ok("1")
        && let Err(e) = page.validate_strict()
    {
        println!("cargo:error={} {e}", path.display());
        std::process::exit(1);
    }
    if !page.skipped.is_empty() {
        println!("cargo:warning=Skipped viewer CSS: {:?}", page.skipped);
    }
    fs::write(out.join("viewer.rs"), page.rust()).unwrap();
}
