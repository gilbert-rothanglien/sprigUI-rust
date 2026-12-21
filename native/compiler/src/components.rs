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

fn part(s: &str) -> bool {
    s.split('/').all(ident)
}

fn accepts(kind: &str, value: &str) -> bool {
    match kind {
        "ident" => ident(value),
        "binding" => crate::reactive::name(value).is_ok(),
        "bool" => matches!(value, "true" | "false"),
        "u32" => value.bytes().all(|c| c.is_ascii_digit()) && value.parse::<u32>().is_ok(),
        "i32" => ident(value) && value.parse::<i32>().is_ok(),
        "slot" => part(value),
        _ => false,
    }
}

pub fn expand(input: &str, base: &Path, inputs: &mut Vec<PathBuf>) -> io::Result<String> {
    if !input.contains("<sprig-use ") {
        return Ok(input.to_owned());
    }
    let mut resolver = Resolver {
        base,
        inputs,
        cache: BTreeMap::new(),
        stack: Vec::new(),
        scope: String::new(),
        scopes: Default::default(),
        output: String::new(),
    };
    resolver.expand(input)?;
    Ok(resolver.output)
}

struct Resolver<'a> {
    base: &'a Path,
    inputs: &'a mut Vec<PathBuf>,
    cache: BTreeMap<String, std::rc::Rc<str>>,
    stack: Vec<String>,
    scope: String,
    scopes: std::collections::BTreeSet<String>,
    output: String,
}
impl Resolver<'_> {
    fn append(&mut self, part: &str) -> io::Result<()> {
        if self.output.len().saturating_add(part.len()) > 16 * 1024 * 1024 {
            return Err(io::Error::other("component output exceeds 16 MiB"));
        }
        self.output.push_str(part);
        Ok(())
    }
    fn expand(&mut self, input: &str) -> io::Result<()> {
        for (index, line) in input.split_inclusive('\n').enumerate() {
            let tag = line.trim();
            if !tag.starts_with("<sprig-use ") {
                self.append(line)?;
                continue;
            }
            if self.stack.len() >= 32 {
                return Err(io::Error::other("component nesting exceeds 32"));
            }
            self.component(tag).map_err(|e| {
                let file = self
                    .stack
                    .last()
                    .map(|n| format!("parts/{n}.html"))
                    .unwrap_or_else(|| {
                        self.inputs
                            .first()
                            .map(|p| p.display().to_string())
                            .unwrap_or_default()
                    });
                io::Error::other(format!("{file}:{}: {e}", index + 1))
            })?;
            if line.ends_with('\n') {
                self.append("\n")?;
            }
        }
        Ok(())
    }
    fn component(&mut self, tag: &str) -> io::Result<()> {
        let base = self.base;
        let cache = &mut self.cache;
        let inputs = &mut self.inputs;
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
            .filter(|s| part(s))
            .ok_or_else(|| io::Error::other("invalid component name"))?;
        if self.stack.iter().any(|s| s == name) {
            return Err(io::Error::other(format!(
                "component cycle: {} -> {name}",
                self.stack.join(" -> ")
            )));
        }
        if !cache.contains_key(name) {
            let path = base
                .join("parts")
                .join(format!("{name}.html"))
                .canonicalize()
                .map_err(|e| io::Error::other(format!("parts/{name}.html: {e}")))?;
            if !path.starts_with(base) {
                return Err(io::Error::other("component outside document directory"));
            }
            let html = fs::read_to_string(&path)?;
            cache.insert(name.to_owned(), html.into());
            inputs.push(path);
        }
        // Values are identifiers, never executable HTML or arbitrary source.
        // A scope is a compile-time namespace, not a runtime map. Children
        // inherit it unless they declare a nested scope of their own.
        let parent = self.scope.len();
        if let Some(scope) = el.attr("scope") {
            let scope = crate::reactive::name(scope).map_err(io::Error::other)?;
            if !self.scope.is_empty() {
                self.scope.push('_');
            }
            self.scope.push_str(scope);
            if !self.scopes.insert(self.scope.clone()) {
                return Err(io::Error::other(format!(
                    "duplicate component scope {}",
                    self.scope
                )));
            }
        }
        let html = cache[name].clone();
        let mut rest = html.as_ref();
        let mut output = String::new();
        while let Some((prefix, tail)) = rest.split_once("{{") {
            let location = || {
                let line = html[..html.len() - tail.len()]
                    .bytes()
                    .filter(|&c| c == b'\n')
                    .count()
                    + 1;
                format!("parts/{name}.html:{line}")
            };
            let (prop, next) = tail.split_once("}}").ok_or_else(|| {
                io::Error::other(format!("{}: unterminated component prop", location()))
            })?;
            output.push_str(prefix);
            if let Some(local) = prop.strip_prefix('@') {
                if self.scope.is_empty() {
                    return Err(io::Error::other(format!(
                        "missing scope for {name}.{local}"
                    )));
                }
                output.push_str(&self.scope);
                output.push('_');
                output.push_str(crate::reactive::name(local).map_err(io::Error::other)?);
            } else {
                let (key, kind) = prop.split_once(':').unwrap_or((prop, "ident"));
                let value = el.attr(key).filter(|v| accepts(kind, v)).ok_or_else(|| {
                    io::Error::other(format!(
                        "{}: missing or invalid {name}.{key}, expected {kind}",
                        location()
                    ))
                })?;
                output.push_str(value);
            }
            if output.len() > 16 * 1024 * 1024 {
                return Err(io::Error::other("component expansion exceeds 16 MiB"));
            }
            rest = next;
        }
        output.push_str(rest.trim_end_matches(['\r', '\n']));
        self.stack.push(name.to_owned());
        self.expand(&output)?;
        self.stack.pop();
        self.scope.truncate(parent);
        Ok(())
    }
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
