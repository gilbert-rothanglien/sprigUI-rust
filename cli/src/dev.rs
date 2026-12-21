//! Development only. The generated application has no watcher or reload protocol.
use std::{
    collections::BTreeMap,
    env, fs, io,
    path::{Path, PathBuf},
    process::{Child, Command},
    thread,
    time::{Duration, SystemTime},
};

type Snapshot = BTreeMap<PathBuf, (SystemTime, u64)>;

fn collect(path: &Path, out: &mut Snapshot) -> io::Result<()> {
    let metadata = match path.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(()),
        other => other?,
    };
    if metadata.is_dir() {
        for entry in fs::read_dir(path)? {
            collect(&entry?.path(), out)?;
        }
    } else if metadata.is_file() {
        out.insert(path.into(), (metadata.modified()?, metadata.len()));
    }
    Ok(())
}

fn snapshot() -> io::Result<Snapshot> {
    let mut out = Snapshot::new();
    for path in ["ui", "src", "build.rs", "Cargo.toml"] {
        collect(Path::new(path), &mut out)?;
    }
    Ok(out)
}

#[derive(Default)]
struct Preview(Option<Child>, Option<PathBuf>);
impl Drop for Preview {
    fn drop(&mut self) {
        if let Some(child) = self.0.as_mut() {
            let _ = child.kill();
            let _ = child.wait();
        }
        if let Some(path) = self.1.take() {
            let _ = fs::remove_file(path);
        }
    }
}

fn rebuild(target: &Path, preview: &mut Preview) -> super::Result<()> {
    // Generated projects have a single binary named after the package.
    let manifest = fs::read_to_string("Cargo.toml")?;
    let name = manifest
        .lines()
        .skip_while(|l| l.trim() != "[package]")
        .skip(1)
        .take_while(|l| !l.trim_start().starts_with('['))
        .filter_map(|l| l.split_once('='))
        .find(|(k, _)| k.trim() == "name")
        .map(|(_, v)| v.trim().trim_matches(['"', '\'']))
        .ok_or("expected a generated package name")?;
    if super::package(Path::new(name))? != name {
        return Err("invalid binary name".into());
    }
    let status = Command::new("cargo")
        .args(["build", "--bin", name, "--target-dir"])
        .arg(target)
        .status()?;
    if !status.success() {
        return Err("build failed".into());
    }
    let exe = target
        .join("debug")
        .join(format!("{name}{}", env::consts::EXE_SUFFIX));
    // Windows locks running executables. Keep Cargo's output free for the next link.
    let mut next = Preview::default();
    #[cfg(windows)]
    let exe = {
        let copy = exe.with_file_name(format!(
            "sprig-preview-{}-{}.exe",
            std::process::id(),
            SystemTime::now()
                .duration_since(SystemTime::UNIX_EPOCH)?
                .as_nanos()
        ));
        let mut dest = fs::File::create_new(&copy)?;
        next.1 = Some(copy.clone());
        io::copy(&mut fs::File::open(exe)?, &mut dest)?;
        copy
    };
    next.0 = Some(Command::new(exe).spawn()?);
    *preview = next;
    eprintln!("Preview started. Close its window to stop watching.");
    Ok(())
}

pub(super) fn watch() -> super::Result<()> {
    if !Path::new("Cargo.toml").is_file() || !Path::new("ui").is_dir() {
        return Err("run sprig dev in a generated project".into());
    }
    let target = env::var_os("CARGO_TARGET_DIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| "target".into());
    let mut preview = Preview::default();
    let mut last = None;
    let mut dirty = true;
    loop {
        if let Some(child) = preview.0.as_mut()
            && let Some(status) = child.try_wait()?
        {
            if status.success() {
                return Ok(());
            }
            eprintln!("Preview exited with {status}. Waiting for edits.");
            preview.0 = None;
        }
        let current = snapshot()?;
        if last.as_ref() != Some(&current) {
            last = Some(current);
            dirty = true;
        } else if dirty {
            dirty = false;
            if let Err(e) = rebuild(&target, &mut preview) {
                eprintln!("{e}. Waiting for edits.");
            }
        }
        thread::sleep(Duration::from_millis(250));
    }
}
