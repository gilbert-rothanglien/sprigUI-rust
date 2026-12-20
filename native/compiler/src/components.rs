//! Explicit local HTML fragments. Expand before CSS matching and binding compilation.
use scraper::{Html, Selector};
use std::{
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
};

fn ident(s: &str) -> bool {
    !s.is_empty()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
}

pub fn expand(input: &str, base: &Path, inputs: &mut Vec<PathBuf>) -> io::Result<String> {
    let mut cache = BTreeMap::new();
    let mut output = String::new();
    for line in input.split_inclusive('\n') {
        let tag = line.trim();
        if !tag.starts_with("<sprig-use ") {
            output.push_str(line);
            continue;
        }
        if !tag.ends_with("></sprig-use>") || tag.matches('<').count() != 2 {
            return Err(io::Error::other(
                "sprig-use must be empty and occupy its own line",
            ));
        }
        let doc = Html::parse_fragment(tag);
        let selector = Selector::parse("sprig-use").unwrap();
        let el = doc
            .select(&selector)
            .next()
            .ok_or_else(|| io::Error::other("malformed component"))?;
        let name = el
            .attr("src")
            .filter(|s| ident(s))
            .ok_or_else(|| io::Error::other("invalid component name"))?;
        if !cache.contains_key(name) {
            let path = base
                .join("parts")
                .join(format!("{name}.html"))
                .canonicalize()?;
            if !path.starts_with(base) {
                return Err(io::Error::other("component outside document directory"));
            }
            let html = fs::read_to_string(&path)?;
            if html.contains("<sprig-use ") {
                return Err(io::Error::other("nested components are unsupported"));
            }
            cache.insert(name.to_owned(), html);
            inputs.push(path);
        }
        // Values are identifiers, never executable HTML or arbitrary source.
        let mut rest = cache[name].as_str();
        while let Some((prefix, tail)) = rest.split_once("{{") {
            let (prop, next) = tail
                .split_once("}}")
                .ok_or_else(|| io::Error::other("unterminated component prop"))?;
            let value = el
                .attr(prop)
                .filter(|v| ident(v))
                .ok_or_else(|| io::Error::other(format!("missing or invalid {name}.{prop}")))?;
            output.push_str(prefix);
            output.push_str(value);
            rest = next;
        }
        output.push_str(rest.trim_end_matches(['\r', '\n']));
        if line.ends_with('\n') {
            output.push('\n');
        }
    }
    Ok(output)
}
#[test]
fn paths_are_local() {
    assert!(
        expand(
            r#"<sprig-use src="../bad"></sprig-use>"#,
            Path::new("."),
            &mut vec![]
        )
        .is_err()
    );
}
