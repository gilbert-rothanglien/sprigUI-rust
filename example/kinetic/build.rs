use std::{env, fs, path::PathBuf};
fn main() {
    let (page, files) = sprig_compiler::compile_file("ui/index.html".as_ref()).unwrap();
    for f in files {
        println!("cargo:rerun-if-changed={}", f.display());
    }
    assert!(
        page.skipped.is_empty(),
        "Unsupported selectors {:?}",
        page.skipped
    );
    fs::write(
        PathBuf::from(env::var_os("OUT_DIR").unwrap()).join("kinetic.rs"),
        page.reactive_rust().unwrap(),
    )
    .unwrap();
}
