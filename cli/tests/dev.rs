use std::{
    fs,
    process::Command,
    thread,
    time::{Duration, Instant},
};

#[test]
fn watch_recovers_from_bad_edits_and_stops_on_exit() {
    let dir = std::env::temp_dir().join(format!(
        "sprig-watch-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&dir).unwrap();
    for path in ["src", "ui"] {
        fs::create_dir(dir.join(path)).unwrap();
    }
    fs::write(
        dir.join("Cargo.toml"),
        "[package]\nname = \"watchprobe\"\nversion = \"0.1.0\"\nedition = \"2024\"\n[workspace]\n",
    )
    .unwrap();
    fs::write(
        dir.join("src/main.rs"),
        r#"
fn main(){
    let val=include_str!("../ui/style.css");
    std::fs::write(val,"running").unwrap();
    for _ in 0..300{
        if std::path::Path::new("done").exists(){return}
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}"#,
    )
    .unwrap();
    let css = dir.join("ui/style.css");
    fs::write(&css, "first").unwrap();
    let mut watch = Command::new(env!("CARGO_BIN_EXE_sprig"))
        .arg("dev")
        .env_remove("CARGO_TARGET_DIR")
        .env("CARGO_NET_OFFLINE", "true")
        .current_dir(&dir)
        .stderr(fs::File::create(dir.join("log")).unwrap())
        .spawn()
        .unwrap();
    let wait = |mut check: Box<dyn FnMut() -> bool + '_>| {
        let start = Instant::now();
        while !check() {
            assert!(
                start.elapsed() < Duration::from_secs(25),
                "{:?}",
                fs::read_to_string(dir.join("log"))
            );
            thread::sleep(Duration::from_millis(100));
        }
    };
    wait(Box::new(|| dir.join("first").exists()));
    fs::remove_file(&css).unwrap();
    wait(Box::new(|| {
        fs::read_to_string(dir.join("log"))
            .unwrap()
            .contains("build failed")
    }));
    fs::write(css, "second").unwrap();
    wait(Box::new(|| dir.join("second").exists()));
    fs::write(dir.join("done"), "").unwrap();
    wait(Box::new(|| watch.try_wait().unwrap().is_some()));
    assert!(watch.wait().unwrap().success());
    fs::remove_dir_all(dir).unwrap();
}
