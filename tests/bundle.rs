#[path = "../bundle.rs"]
mod bundle;

#[test]
fn only_referenced_parts_are_read_and_styles_are_unique() {
    let (html, css) = bundle::expand("<!--sprig:chip-->\n<!--sprig:chip-->", |name| match name {
        "parts/chip.html" => "<button></button>".into(),
        "parts/chip.css" => "button.live:hover {color:red}".into(),
        _ => panic!("unexpected read {name}"),
    });
    assert_eq!(html.matches("<button>").count(), 2);
    assert_eq!(css.trim(), "button.live:hover {color:red}");
}
#[test]
#[should_panic(expected = "invalid part name")]
fn rejects_path_traversal() {
    bundle::expand("<!--sprig:../file-->", |_| unreachable!());
}
