use std::{fs, path::Path};

const IMAGE: &[&str] = &[
    "assets/dusk.svg",
    "src/codec.rs",
    "src/main.rs",
    "src/ui_tests.rs",
    "ui/index.html",
    "ui/parts/slider.html",
    "ui/style.css",
];
const KINETIC: &[&str] = &[
    "src/main.rs",
    "src/scene.hlsl",
    "src/scene.rs",
    "ui/index.html",
    "ui/style.css",
];
const MOTION: &[&str] = &[
    "src/main.rs",
    "ui/index.html",
    "ui/style.css",
    "ui/timeline.css",
    "ui/timeline.html",
];

fn files(template: &str) -> Option<(&'static str, &'static [&'static str])> {
    match template {
        "image-converter" => Some(("sprig-convert", IMAGE)),
        "kinetic" => Some(("sprig-kinetic", KINETIC)),
        "motion-studio" => Some(("sprig-motion-studio", MOTION)),
        _ => None,
    }
}

pub(super) fn supports(template: &str) -> bool {
    files(template).is_some()
}

pub(super) fn create(
    dir: &Path,
    template: &str,
    sdk: &Path,
    in_place: bool,
    name: &str,
) -> super::Result<()> {
    let (original_name, paths) = files(template).ok_or("unknown example template")?;
    let sdk = sdk.canonicalize()?;
    let source = sdk.join("example").join(template);
    for dep in ["native", "native/compiler"] {
        if !sdk.join(dep).join("Cargo.toml").is_file() {
            return Err(format!(
                "missing {dep} under {}; specify --sdk <checkout>",
                sdk.display()
            )
            .into());
        }
    }
    let sdk_path = sdk.to_str().ok_or("SDK path must be UTF-8")?;
    let sdk_path = sdk_path.strip_prefix(r"\\?\").unwrap_or(sdk_path);
    if sdk_path.starts_with(r"UNC\") || sdk_path.contains(['"', '\r', '\n']) {
        return Err("unsupported SDK path".into());
    }
    let sdk_path = sdk_path.replace('\\', "/");
    let manifest = fs::read_to_string(source.join("Cargo.toml"))?;
    let rename = |line: &str| match line.split_once('=') {
        Some((key, value))
            if key.trim() == "name" && value.trim().trim_matches('"') == original_name =>
        {
            format!("name = \"{name}\"")
        }
        _ => line.replace(
            &format!("[profile.release.package.{original_name}]"),
            &format!("[profile.release.package.{name}]"),
        ),
    };
    let manifest = manifest.lines().map(rename).collect::<Vec<_>>().join("\n");
    if !manifest.contains(&format!("name = \"{name}\"")) || !manifest.contains("../../native") {
        return Err(format!("unexpected manifest structure in {}", source.display()).into());
    }
    let manifest = manifest.replace("../../native", &format!("{sdk_path}/native"));
    let lock = fs::read_to_string(source.join("Cargo.lock"))?;
    let lock = lock.lines().map(rename).collect::<Vec<_>>().join("\n");
    // Read every required file before creating anything. Copy only application
    // sources, assets and the license, never build outputs or benchmark tools.
    let mut contents = paths
        .iter()
        .copied()
        .chain(["build.rs"])
        .map(|path| fs::read(source.join(path)).map(|bytes| (path, bytes)))
        .collect::<Result<Vec<_>, _>>()?;
    contents.push(("LICENSE", fs::read(sdk.join("LICENSE"))?));
    contents.push(("Cargo.toml", format!("{manifest}\n").into_bytes()));
    contents.push(("Cargo.lock", format!("{lock}\n").into_bytes()));
    contents.push((".gitignore", b"/target/\n".to_vec()));
    if in_place {
        super::check_in_place(dir, contents.iter().map(|(path, _)| *path))?;
    }
    super::ensure_destination(dir, in_place)?;
    for (path, content) in contents {
        super::write_new(dir, path, &content)?;
    }
    println!(
        "Created {}. Change into that directory and run sprig run.",
        dir.display()
    );
    Ok(())
}
