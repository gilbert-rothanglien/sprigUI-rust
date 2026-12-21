mod dev;
mod examples;
use std::{
    env, fs,
    io::{self, Write},
    path::{Path, PathBuf},
    process::Command,
};

const USAGE: &str =
    "sprig new <directory|.> [--template counter|scene|input|forms|image-converter|kinetic|motion-studio] [--sdk <checkout>] [--name <package>]
sprig check [ui/index.html]
sprig dev
sprig run [Cargo options] [-- app arguments]
sprig build [Cargo options]";

type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

fn package(path: &Path) -> Result<String> {
    let name = path
        .file_name()
        .and_then(|s| s.to_str())
        .ok_or("expected a project directory")?;
    if !name.starts_with(|c: char| c.is_ascii_alphabetic())
        || !name
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'_' | b'-'))
        || matches!(
            name.to_ascii_lowercase().as_str(),
            "test" | "build" | "deps" | "examples" | "con" | "nul" | "prn" | "aux" | "incremental"
        )
    {
        return Err("use a Cargo package name starting with an ASCII letter, using only letters, digits, dashes or underscores, and avoid reserved names".into());
    }
    Ok(name.to_owned())
}

fn in_place_name(dir: &Path) -> String {
    let mut slug = String::new();
    let mut separator = false;
    if let Some(label) = dir.file_name() {
        for c in label.to_string_lossy().chars() {
            if c.is_ascii_alphanumeric() {
                if separator && !slug.is_empty() {
                    slug.push('-');
                }
                slug.push(c.to_ascii_lowercase());
                separator = false;
            } else {
                separator = true;
            }
        }
    }
    if slug.is_empty() {
        return "sprig-app".into();
    }
    if package(Path::new(&slug)).is_err() {
        slug.insert_str(0, "app-");
    }
    slug
}

// Only the explicit dot form may use a directory that already exists.
fn ensure_destination(dir: &Path, in_place: bool) -> Result<()> {
    if in_place {
        return Ok(());
    }
    if let Some(parent) = dir.parent().filter(|p| !p.as_os_str().is_empty()) {
        fs::create_dir_all(parent)?;
    }
    fs::create_dir(dir).map_err(|e| {
        format!(
            "cannot create {} ({e}). Choose a new directory",
            dir.display()
        )
    })?;
    Ok(())
}

// Preflight every generated path before writing to an existing directory.
fn check_in_place<'a>(dir: &Path, files: impl IntoIterator<Item = &'a str>) -> Result<()> {
    for file in files {
        let target = dir.join(file);
        for (depth, path) in target.ancestors().take_while(|p| *p != dir).enumerate() {
            match fs::symlink_metadata(path) {
                Ok(metadata) => {
                    #[cfg(windows)]
                    let redirected = {
                        use std::os::windows::fs::MetadataExt;
                        metadata.file_attributes() & 0x400 != 0
                    };
                    #[cfg(not(windows))]
                    let redirected = metadata.file_type().is_symlink();
                    if depth == 0 || !metadata.is_dir() || redirected {
                        return Err(format!(
                            "cannot scaffold in place: {} already exists or is not a normal directory; no files were changed",
                            path.display()
                        ).into());
                    }
                }
                Err(e) if e.kind() == io::ErrorKind::NotFound => {}
                Err(e) => return Err(e.into()),
            }
        }
    }
    Ok(())
}

fn write_new(dir: &Path, file: &str, contents: &[u8]) -> io::Result<()> {
    let dest = dir.join(file);
    fs::create_dir_all(dest.parent().expect("generated path has a parent"))?;
    fs::OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(dest)?
        .write_all(contents)
}

fn create(dir: &Path, template: &str, root: &Path, requested_name: Option<&str>) -> Result<()> {
    let in_place = dir == Path::new(".");
    let cwd = if in_place {
        Some(env::current_dir()?.canonicalize()?)
    } else {
        None
    };
    let dir = cwd.as_deref().unwrap_or(dir);
    let name = match requested_name {
        Some(name) if package(Path::new(name))? == name => name.to_owned(),
        Some(_) => return Err("--name must be a package name, not a path".into()),
        None if in_place => in_place_name(dir),
        None => package(dir)?,
    };
    if examples::supports(template) {
        return examples::create(dir, template, root, in_place, &name);
    }
    let scene = match template {
        "counter" | "input" | "forms" => false,
        "scene" => true,
        _ => return Err("unknown template; run sprig --help for the available starters".into()),
    };
    let root = root
        .canonicalize()
        .map_err(|e| format!("SDK {}: {e}", root.display()))?;
    for dep in ["native", "native/compiler", "scene"] {
        if dep == "scene" && !scene {
            continue;
        }
        if !root.join(dep).join("Cargo.toml").is_file() {
            return Err(format!(
                "missing {dep} under {}, specify --sdk <checkout>",
                root.display()
            )
            .into());
        }
    }
    let absolute = root.to_str().ok_or("SDK path must be UTF-8")?;
    let absolute = absolute.strip_prefix(r"\\?\").unwrap_or(absolute);
    let mut root_path = absolute.replace('\\', "/");
    if root_path.contains(['"', '\n', '\r']) {
        return Err("unsupported SDK path".into());
    }
    let mut manifest = include_str!("../templates/app.toml").replace("$name", &name);
    if template == "forms" {
        manifest = manifest.replace("text-input", "forms");
    }
    if scene {
        manifest.push_str("\n[dependencies.sprig-scene]\npath = \"$sdk/scene\"\n");
    }

    if in_place {
        let common = [
            "Cargo.toml",
            ".gitignore",
            "build.rs",
            "ui/style.css",
            "ui/parts/button.html",
            "src/main.rs",
            "ui/index.html",
        ];
        let optional = ["src/counter.rs", "ui/parts/counter.html"];
        check_in_place(
            dir,
            common
                .into_iter()
                .chain(optional.into_iter().filter(|_| template == "counter")),
        )?;
    }
    ensure_destination(dir, in_place)?;
    let project = dir.canonicalize()?;
    let common = project
        .components()
        .zip(root.components())
        .take_while(|(a, b)| a == b)
        .count();
    if common > 0 {
        let mut rel = PathBuf::new();
        for _ in project.components().skip(common) {
            rel.push("..");
        }
        for segment in root.components().skip(common) {
            rel.push(segment);
        }
        root_path = rel.to_string_lossy().replace('\\', "/");
    }
    let manifest = manifest.replace("$sdk", &root_path);
    let write = |file: &str, contents: &str| write_new(dir, file, contents.as_bytes());
    write("Cargo.toml", &manifest)?;
    write(".gitignore", "/target/\n")?;
    write(
        "build.rs",
        if scene {
            r#"fn main() -> Result<(), Box<dyn std::error::Error>> {
    sprig_compiler::build_app("ui/index.html", true)
}
"#
        } else {
            r#"fn main() -> Result<(), Box<dyn std::error::Error>> {
    sprig_compiler::build_app("ui/index.html", false)
}
"#
        },
    )?;
    write("ui/style.css", include_str!("../templates/style.css"))?;
    write(
        "ui/parts/button.html",
        include_str!("../templates/button.html"),
    )?;
    if template == "forms" {
        write("src/main.rs", include_str!("../templates/forms.rs"))?;
        write("ui/index.html", include_str!("../templates/forms.html"))?;
    } else if template == "input" {
        write("src/main.rs", include_str!("../templates/input.rs"))?;
        write("ui/index.html", include_str!("../templates/input.html"))?;
    } else if scene {
        write("src/main.rs", include_str!("../templates/scene.rs"))?;
        write("ui/index.html", include_str!("../templates/scene.html"))?;
    } else {
        write("src/main.rs", include_str!("../templates/counter.rs"))?;
        write(
            "src/counter.rs",
            include_str!("../templates/counter_model.rs"),
        )?;
        write("ui/index.html", include_str!("../templates/counter.html"))?;
        write(
            "ui/parts/counter.html",
            include_str!("../templates/part.html"),
        )?;
    }
    println!(
        "Created {}. Change into that directory and run sprig run.",
        dir.display()
    );
    Ok(())
}

fn execute() -> Result<()> {
    let mut args = env::args_os().skip(1);
    match args.next().and_then(|v| v.into_string().ok()).as_deref() {
        Some("new") => {
            let dir = PathBuf::from(args.next().ok_or(USAGE)?);
            let mut template = "counter".to_string();
            let mut name = None;
            let mut sdk = env::var_os("SPRIG_SDK")
                .map(PathBuf::from)
                .unwrap_or_else(|| {
                    Path::new(env!("CARGO_MANIFEST_DIR"))
                        .parent()
                        .unwrap()
                        .into()
                });
            while let Some(key) = args.next() {
                let val = args.next().ok_or(USAGE)?;
                if key == "--sdk" {
                    sdk = val.into()
                } else if key == "--name" {
                    name = Some(
                        val.into_string()
                            .map_err(|_| "--name must be valid UTF-8")?,
                    );
                } else if key == "--template" {
                    template = val.into_string().map_err(|_| USAGE)?
                } else {
                    return Err(USAGE.into());
                }
            }
            create(&dir, &template, &sdk, name.as_deref())?;
        }
        Some("dev") if args.next().is_none() => dev::watch()?,
        Some("check") => {
            let file = PathBuf::from(args.next().unwrap_or_else(|| "ui/index.html".into()));
            if args.next().is_some() {
                return Err(USAGE.into());
            }
            let (page, files) = sprig_compiler::compile_file(&file)
                .map_err(|e| format!("{}: {e}", file.display()))?;
            sprig_compiler::checked_source(&page, &files)?;
            println!(
                "OK  {} nodes, {} source files, {} width variants",
                page.nodes.len(),
                files.len(),
                page.variants.len()
            );
        }
        Some(cmd @ ("run" | "build")) => {
            let status = Command::new("cargo").arg(cmd).args(args).status()?;
            if !status.success() {
                std::process::exit(status.code().unwrap_or(1))
            }
        }
        Some("--version") => println!("sprig {}", env!("CARGO_PKG_VERSION")),
        None | Some("--help" | "-h") => println!("{USAGE}"),
        _ => return Err(USAGE.into()),
    }
    Ok(())
}
fn main() {
    if let Err(e) = execute() {
        eprintln!("sprig: {e}");
        std::process::exit(1)
    }
}
