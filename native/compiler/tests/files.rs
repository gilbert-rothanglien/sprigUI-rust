use sprig_compiler::compile_file;

#[test]
fn local_styles_follow_document_order() {
    let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data");
    let (image, paths) = compile_file(&base.join("sample.html")).unwrap();
    assert_eq!(paths.len(), 2);
    assert_eq!(image.variants.len(), 2);
    assert!(image.skipped.is_empty());
    assert_eq!(image.unmatched, 1);
    let markup = image.rust();
    assert!(!markup.contains("unused"));
    assert!(!markup.contains("overridden"));
    assert!(markup.contains("#336699"));
    assert!(markup.contains("1fr 1fr"));
    assert!(markup.contains("1fr"));
    assert!(compile_file(&base.join("escape.html")).is_err());
}

#[test]
fn sibling_custom_properties_do_not_leak() {
    let image = sprig_compiler::compile(
        "<style>:root{--tone:red}section{--tone:green}p{color:var(--tone)}</style><section><p>one</p></section><p>two</p>",
    );
    let values = image
        .nodes
        .iter()
        .enumerate()
        .filter(|(_, n)| image.strings[n[2] as usize] == "p")
        .map(|(i, _)| {
            let pairs = &image.maps[image.variants[0].1[i] as usize];
            image.strings[pairs[0].1 as usize].as_str()
        })
        .collect::<Vec<_>>();
    assert_eq!(values, ["green", "red"]);
}
