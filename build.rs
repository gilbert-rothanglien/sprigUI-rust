mod bundle;
use base64::prelude::*;
use sha2::{Digest, Sha256};
use std::{env, fs, path::PathBuf};

fn read(name: &str) -> String {
    let path = format!("ui/{name}");
    println!("cargo:rerun-if-changed={path}");
    fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("{path}: {e}"))
        .replace("\r\n", "\n")
        .replace('\r', "\n")
}
fn hash(text: &str) -> String {
    BASE64_STANDARD.encode(Sha256::digest(text.as_bytes()))
}

fn main() {
    let (page, parts) = bundle::expand(&read("index.html"), read);
    let css = read("style.css").replace("/* sprig:styles */", &parts);
    let js = read("app.js");
    assert!(!css.to_ascii_lowercase().contains("</style"));
    assert!(!js.to_ascii_lowercase().contains("</script"));
    let output = page
        .replace("{{css_hash}}", &hash(&css))
        .replace("{{js_hash}}", &hash(&js))
        .replacen("{{css}}", &css, 1)
        .replacen("{{js}}", &js, 1);
    let out = PathBuf::from(env::var_os("OUT_DIR").unwrap());
    fs::write(out.join("page.html"), output).unwrap();
}
