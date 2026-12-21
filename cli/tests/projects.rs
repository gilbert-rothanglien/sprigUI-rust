use std::{fs, path::PathBuf, process::Command};

#[test]
fn generate_validate_and_protect_projects() {
    let temp = std::env::temp_dir().join(format!(
        "sprig-test-{}-{}",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_nanos()
    ));
    fs::create_dir(&temp).unwrap();
    let invoke = |args: &[&str], ok: bool| {
        let out = Command::new(env!("CARGO_BIN_EXE_sprig"))
            .current_dir(&temp)
            .env_remove("SPRIG_SDK")
            .args(args)
            .output()
            .unwrap();
        assert_eq!(out.status.success(), ok, "{args:?} {out:?}");
    };
    invoke(&["new", "bad", "--template", "unknown"], false);
    assert!(!temp.join("bad").exists());
    for name in ["counter", "scene", "input", "forms"] {
        let create = ["new", name, "--template", name];
        invoke(&create, true);
        let root = temp.join(name);
        let manifest = fs::read_to_string(root.join("Cargo.toml")).unwrap();
        assert_eq!(manifest.contains("sprig-scene"), name == "scene");
        invoke(&["check", &format!("{name}/ui/index.html")], true);
        fs::write(root.join("src/main.rs"), "user edits").unwrap();
        invoke(&create, false);
        assert_eq!(
            fs::read_to_string(root.join("src/main.rs")).unwrap(),
            "user edits"
        );
    }
    let file: PathBuf = temp.join("counter/ui/index.html");
    let part = file.parent().unwrap().join("parts/counter.html");
    let check = ["check", "counter/ui/index.html"];
    let daily = r#"<sprig-use src="counter" scope="daily"></sprig-use>"#;
    fs::write(&part, r#"<p data-bind="{{@total}}"></p>"#).unwrap();
    fs::write(
        &file,
        format!("{daily}\n{}", daily.replace("daily", "weekly")),
    )
    .unwrap();
    let (page, _) = sprig_compiler::compile_file(&file).unwrap();
    let code = page.reactive_rust().unwrap();
    assert!(code.contains("daily_total") && code.contains("weekly_total"));
    fs::write(&file, format!("{daily}\n{daily}")).unwrap();
    invoke(&check, false);
    fs::write(&file, r#"<sprig-use src="counter"></sprig-use>"#).unwrap();
    invoke(&check, false);
    fs::write(&part, r#"<sprig-use src="counter"></sprig-use>"#).unwrap();
    invoke(&check, false);
    fs::write(&part, "<p>{{required}}</p>").unwrap();
    invoke(&check, false);
    let kit = part.parent().unwrap().join("kit");
    fs::create_dir(&kit).unwrap();
    fs::write(
        kit.join("label.html"),
        "<p>{{amount:u32}} {{active:bool}}</p>",
    )
    .unwrap();
    fs::write(
        &part,
        r#"<sprig-use src="{{body:slot}}" amount="{{count}}" active="true"></sprig-use>"#,
    )
    .unwrap();
    let valid = r#"<sprig-use src="counter" body="kit/label" count="5"></sprig-use>"#;
    fs::write(&file, valid).unwrap();
    invoke(&check, true);
    for invalid in [
        valid.replace("5", "-2"),
        valid.replace("kit/label", "../label"),
        valid.replace("5", "4294967296"),
    ] {
        fs::write(&file, invalid).unwrap();
        invoke(&check, false);
    }
    let err = sprig_compiler::compile_file(&file)
        .err()
        .unwrap()
        .to_string();
    assert!(
        err.contains("parts/kit/label.html:1") && err.contains("expected u32"),
        "{err}"
    );
    fs::write(&file, "<style>\np { unknown-style: 1; }\n</style><p>Hi</p>").unwrap();
    let (page, files) = sprig_compiler::compile_file(&file).unwrap();
    assert!(
        sprig_compiler::checked_source(&page, &files)
            .unwrap_err()
            .contains("index.html:2:")
    );
    fs::remove_dir_all(temp).unwrap();
}
