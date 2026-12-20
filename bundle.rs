use std::collections::HashSet;

// Resolve explicit, one-level includes. Preserve CSS order and every dynamic selector.
pub fn expand(template: &str, mut read: impl FnMut(&str) -> String) -> (String, String) {
    let mut seen = HashSet::new();
    let mut html = String::new();
    let mut css = String::new();
    for line in template.lines() {
        if let Some(part) = line.trim().strip_prefix("<!--sprig:") {
            let name = part
                .strip_suffix("-->")
                .expect("include must occupy one line");
            assert!(
                !name.is_empty()
                    && name
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_'),
                "invalid part name"
            );
            let fragment = read(&format!("parts/{name}.html"));
            assert!(
                !fragment.contains("<!--sprig:"),
                "nested parts are unsupported"
            );
            html.push_str(&fragment);
            if seen.insert(name) {
                css.push_str(&read(&format!("parts/{name}.css")));
                css.push('\n');
            }
        } else {
            html.push_str(line);
        }
        html.push('\n');
    }
    (html, css)
}
