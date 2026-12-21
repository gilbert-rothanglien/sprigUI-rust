use sprig_compiler::{CompileError, DEPTH_LIMIT, TABLE_LIMIT, try_compile};

#[test]
fn compact_boundary_and_wide_documents() {
    // html5ever supplies html and body. The skipped head consumes no slot.
    for n in [1000, 10_000, TABLE_LIMIT - 2] {
        let image = try_compile(&"<br>".repeat(n)).unwrap();
        assert_eq!(image.nodes.len(), n + 2);
        assert_eq!(image.nodes[0][1] as usize, n + 2);
        assert_eq!(image.variants[0].1.len(), n + 2);
    }
    for n in [TABLE_LIMIT - 1, 100_000] {
        assert_eq!(
            try_compile(&"<br>".repeat(n)).err(),
            Some(CompileError::TableFull("node table"))
        );
    }
    let mut html = "<br>".repeat(TABLE_LIMIT - 2);
    html.push('x');
    assert!(matches!(
        try_compile(&html),
        Err(CompileError::TableFull("node table"))
    ));
}

#[test]
fn nested_documents_and_skipped_subtrees() {
    let html = "<div>".repeat(DEPTH_LIMIT - 2);
    assert_eq!(try_compile(&html).unwrap().nodes.len(), DEPTH_LIMIT);
    assert_eq!(
        try_compile(&(html + "<p>")).err(),
        Some(CompileError::TooDeep)
    );
    let doc = try_compile("<template><b>hidden</b></template><p>visible").unwrap();
    assert!(doc.strings.iter().any(|v| v == "visible"));
    assert!(!doc.strings.iter().any(|v| v == "hidden"));
}

#[test]
fn html_recovery_keeps_table_references_in_range() {
    for html in [
        "",
        "<p><b>x</p>y",
        "<!--",
        "<table><td>x<div>",
        "<svg><g></svg>",
        "<div style='width:; color:red'>",
        "<script>if(x < y){",
        "<style>broken{</style>",
    ] {
        let image = try_compile(html).unwrap();
        for (i, &[parent, end, tag, text, attrs]) in image.nodes.iter().enumerate() {
            assert!(parent == u16::MAX || (parent as usize) < i);
            assert!((i + 1..=image.nodes.len()).contains(&(end as usize)));
            assert!((tag as usize) < image.strings.len() && (text as usize) < image.strings.len());
            assert!((attrs as usize) < image.maps.len());
        }
    }
}

#[test]
fn strict_validation_is_explicit() {
    for (html, why) in [
        ("<div id=x></div><p id=x>", "duplicate id"),
        ("<input bind:valu=draft>", "unsupported directive"),
        ("<p on:clik=save>", "unsupported directive"),
        ("<p style='width 50px'>", "invalid declaration"),
        ("<style>p{width:}</style><p>", "invalid declaration"),
        ("<p style='height:1e100px'>", "non-finite"),
        (
            "<style>@media (min-width:600px){p{widht:2px}}</style><p>",
            "widht",
        ),
        ("<style>@keyframes pulse{to{opacty:0}}</style>", "opacty"),
        ("<style>p::before{color:red}</style><p>", "skipped CSS"),
    ] {
        let page = try_compile(html).unwrap();
        let reason = page.validate_strict().unwrap_err();
        assert!(reason.contains(why), "{html}: {reason}");
    }
    let html = r#"<style>p{;;--tone:#123;color:var(--tone);}</style><p id="card">{title}</p><button on:click="save">Save</button>"#;
    let page = try_compile(html).unwrap();
    let source = page.reactive_rust().unwrap();
    page.validate_strict().unwrap();
    assert_eq!(source, page.reactive_rust().unwrap());
}

#[test]
fn file_limit_is_an_invalid_data_error() {
    let dir = std::env::temp_dir().join(format!("sprig-depth-{}", std::process::id()));
    std::fs::create_dir(&dir).unwrap();
    let file = dir.join("deep.html");
    std::fs::write(&file, "<div>".repeat(DEPTH_LIMIT)).unwrap();
    let result = sprig_compiler::compile_file(&file);
    std::fs::remove_file(file).unwrap();
    std::fs::remove_dir(dir).unwrap();
    let err = result.err().expect("expected document depth error");
    assert_eq!(err.kind(), std::io::ErrorKind::InvalidData);
    assert_eq!(
        err.get_ref().and_then(|e| e.downcast_ref::<CompileError>()),
        Some(&CompileError::TooDeep)
    );
}

#[test]
fn responsive_relative_lengths_and_html_dimensions() {
    let image = try_compile(
        r#"<style>
    :root{font-size:20px}
    body{font-size: 125%}
    img{padding:1em 2rem;box-sizing:content-box;aspect-ratio:2 / 1}
    @media screen and (width >= 500px) and (width < 800px){img{width:10rem}}
    </style><img width="42" height="21" alt="example">"#,
    )
    .unwrap();
    image.validate_strict().unwrap();
    let node = image
        .nodes
        .iter()
        .position(|n| image.strings[n[2] as usize] == "img")
        .unwrap();
    let prop = |i: usize, name: &str| {
        let id = image.variants[i].1[node];
        let &(_, v) = image.maps[id as usize]
            .iter()
            .find(|(k, _)| image.strings[*k as usize] == name)
            .unwrap();
        image.strings[v as usize].as_str()
    };
    assert_eq!(
        image.variants.iter().map(|v| v.0).collect::<Vec<_>>(),
        [0, 500, 800]
    );
    assert_eq!(prop(0, "font-size"), "25px");
    assert_eq!(prop(0, "padding"), "25px 40px");
    assert_eq!(prop(0, "width"), "42px");
    assert_eq!(prop(1, "width"), "200px");
    assert_eq!(prop(2, "width"), "42px");
    assert_eq!(prop(1, "height"), "21px");
}

#[test]
fn native_bindings_and_styles_are_checked() {
    let html = r##"<style>textarea:focus{border-color:#078}input:checked{border-color:#ff0000}</style>
        <textarea id="notes" bind:value="notes"></textarea><input type="checkbox" id="flag" bind:checked="publish">
        <select id="edition" bind:value="edition"><option value="beta">Beta</option></select>"##;
    let app = try_compile(html).unwrap();
    let code = sprig_compiler::checked_source(&app, &[]).unwrap();
    assert!(
        code.contains("pub r#publish:bool")
            && code.contains("Kind::Area")
            && code.contains("Kind::Select")
    );
    for invalid in [
        r#"<textarea bind:value="a"></textarea>"#,
        r#"<input id="bad" bind:checked="test">"#,
        r#"<input id="bad" type="radio" bind:value="a">"#,
        r#"<select id="bad" bind:value="a"></select>"#,
        r#"<input type="checkbox" id="a" bind:checked="same"><textarea id="b" bind:value="same"></textarea>"#,
    ] {
        assert!(
            try_compile(invalid).unwrap().reactive_rust().is_err(),
            "{invalid}"
        );
    }
}

#[test]
fn keyed_form_controls_bind_to_the_repeated_item() {
    let html = r##"<style>input{color:#123456;font-size:19px}</style>
    <button on:click="add">Add</button>
    <div for="line in lines"><input native bind:value="line"><button native on:click="remove">Remove</button></div>"##;
    let src = try_compile(html).unwrap().reactive_rust().unwrap();
    assert!(
        src.contains("Kind::Painted") && src.contains("form_key") && src.contains("get_mut(row)")
    );
    assert!(
        try_compile(&html.replace("bind:value=\"line", "bind:value=\"other"))
            .unwrap()
            .reactive_rust()
            .is_err()
    );
}
