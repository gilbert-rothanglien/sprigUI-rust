use sprig_compiler::compile;
#[test]
fn cascade_and_pruning() {
    let image = compile(
        r#"<style>
 :root{--brand:green;--dead:unusedVariable}
 .missing{color:unusedRule}
 div, #other {color:red}
 .box {color:blue}
 .box > span[data-x] {background:var(--brand);border:1px solid var(--missing, red)}
 #item {padding:3px!important}
 span{padding:4px;display:block;display:flex}
 </style><div class=box><span id=item data-x style="padding:1px">A &amp; B</span></div>"#,
    );
    assert!(image.skipped.is_empty());
    assert_eq!(image.unmatched, 2);
    let output = image.rust();
    assert!(!output.contains("unused"));
    assert!(output.contains("A & B"));
    let idx = image
        .nodes
        .iter()
        .position(|n| image.strings[n[2] as usize] == "span")
        .unwrap();
    let map = &image.maps[image.variants[0].1[idx] as usize];
    for (name, value) in [
        ("padding", "3px"),
        ("color", "blue"),
        ("display", "flex"),
        ("background", "green"),
        ("border", "1px solid red"),
    ] {
        assert!(
            map.iter()
                .any(|&(k, v)| image.strings[k as usize] == name
                    && image.strings[v as usize] == value),
            "{name}: {output}"
        );
    }
}
#[test]
fn css_boundaries_and_recovery() {
    let image = compile(
        r#"<style>p {content:"a;b}";color:red} @media(min-width:500px){p{color:blue}} p:hover{color:pink}</style><p>One<p>Two"#,
    );
    assert_eq!(image.variants.len(), 2);
    assert_eq!(image.variants[1].0, 500);
    assert_eq!(image.skipped, ["p:hover"]);
    assert!(image.strings.iter().any(|v| v == r#""a;b}""#));
    assert_eq!(
        image
            .nodes
            .iter()
            .filter(|n| image.strings[n[2] as usize] == "p")
            .count(),
        2
    );
}
