use std::{env, fs, path::PathBuf};
fn main() {
    #[cfg(feature = "gpu")]
    shaders();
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

#[cfg(feature = "gpu")]
fn shaders() {
    use windows::{
        Win32::Graphics::Direct3D::Fxc::D3DCompile,
        core::{PCSTR, s},
    };
    println!("cargo:rerun-if-changed=src/scene.hlsl");
    let bytes = fs::read("src/scene.hlsl").unwrap();
    for (entry, profile, file) in [
        (s!("vertex"), s!("vs_5_0"), "vs.cso"),
        (s!("pixel"), s!("ps_5_0"), "ps.cso"),
    ] {
        let (mut code, mut log) = (None, None);
        unsafe {
            let result = D3DCompile(
                bytes.as_ptr().cast(),
                bytes.len(),
                PCSTR::null(),
                None,
                None,
                entry,
                profile,
                0,
                0,
                &mut code,
                Some(&mut log),
            );
            if let Some(log) = log {
                let msg =
                    std::slice::from_raw_parts(log.GetBufferPointer().cast(), log.GetBufferSize());
                eprintln!("{}", String::from_utf8_lossy(msg));
            }
            result.unwrap();
            let code = code.unwrap();
            let blob = std::slice::from_raw_parts(
                code.GetBufferPointer().cast::<u8>(),
                code.GetBufferSize(),
            );
            fs::write(
                PathBuf::from(env::var_os("OUT_DIR").unwrap()).join(file),
                blob,
            )
            .unwrap();
        }
    }
}
