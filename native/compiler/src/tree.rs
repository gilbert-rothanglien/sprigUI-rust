use crate::css::{Sheet, Style};
use ego_tree::iter::Edge;
use scraper::{ElementRef, Html, Selector};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct Image {
    pub strings: Vec<String>,
    pub nodes: Vec<[u16; 5]>, // parent, subtree end, tag, text, attributes
    pub maps: Vec<Vec<(u16, u16)>>,
    pub variants: Vec<(u32, Vec<u16>)>,
    pub skipped: Vec<String>,
    pub keyframes: BTreeMap<String, Vec<(f32, Style)>>,
    pub unmatched: usize,
}

fn small(n: usize) -> u16 {
    u16::try_from(n).expect("static DOM table exceeds 65535 entries")
}
#[derive(Default)]
struct Pool<T> {
    ids: BTreeMap<T, u16>,
}
impl<T: Ord> Pool<T> {
    fn id(&mut self, t: T) -> u16 {
        let next = small(self.ids.len());
        *self.ids.entry(t).or_insert(next)
    }
    fn finish(self) -> Vec<T> {
        let mut values: Vec<_> = self.ids.into_iter().collect();
        values.sort_unstable_by_key(|pair| pair.1);
        values.into_iter().map(|pair| pair.0).collect()
    }
}

impl Pool<String> {
    fn intern(&mut self, text: &str) -> u16 {
        if let Some(&id) = self.ids.get(text) {
            return id;
        }
        self.id(text.to_owned())
    }
}

pub fn compile(input: &str) -> Image {
    compile_with(input, |_| None)
}

fn compile_with(input: &str, mut load: impl FnMut(&str) -> Option<String>) -> Image {
    let doc = Html::parse_document(input);
    let mut sheet = Sheet::default();
    for style in doc.select(&Selector::parse("style, link[href]").unwrap()) {
        if style.value().name() == "style" {
            sheet.parse(&style.text().collect::<String>());
        } else if style
            .attr("rel")
            .is_some_and(|r| r.eq_ignore_ascii_case("stylesheet"))
            && let Some(css) = load(style.attr("href").unwrap())
        {
            sheet.parse(&css);
        }
    }
    let mut result = Image::default();
    let mut strings = Pool::default();
    strings.id(String::new());
    let mut maps = Pool::default();
    maps.id(Vec::new());
    let mut stack = Vec::new();
    let mut elements = Vec::new();
    let mut skip = 0;
    for edge in doc.root_element().traverse() {
        let node = match edge {
            Edge::Close(n) => {
                if skip > 0 {
                    skip -= 1;
                } else if n.value().is_element() {
                    let i: usize = stack.pop().unwrap();
                    let end = small(result.nodes.len());
                    result.nodes[i][1] = end;
                }
                continue;
            }
            Edge::Open(n) => n,
        };
        if skip > 0 {
            skip += 1;
            continue;
        }
        let idx = result.nodes.len();
        let parent = stack.last().copied().map(small).unwrap_or(u16::MAX);
        if let Some(el) = ElementRef::wrap(node) {
            let tag = el.value().name();
            if matches!(tag, "head" | "style" | "script" | "template" | "link") {
                skip = 1;
                continue;
            }
            let mut attrs: Vec<_> = el.value().attrs().filter(|(k, _)| *k != "style").collect();
            attrs.sort_unstable();
            let attrs = maps.id(attrs
                .into_iter()
                .map(|(k, v)| (strings.intern(k), strings.intern(v)))
                .collect());
            result
                .nodes
                .push([parent, 0, strings.intern(tag), 0, attrs]);
            stack.push(idx);
            elements.push(Some(el));
        } else if let Some(text) = node.value().as_text() {
            result
                .nodes
                .push([parent, small(idx + 1), 0, strings.intern(text), 0]);
            elements.push(None);
        }
    }
    let (unmatched, matches) = sheet.prepare(&elements);
    result.unmatched = unmatched;
    drop(elements);
    drop(doc);
    for &width in &sheet.boundaries {
        let empty = Style::new();
        // Children only need their live ancestors, even on very wide trees.
        let mut styles: Vec<(usize, Style)> = Vec::new();
        let mut ids = Vec::with_capacity(matches.len());
        for (i, el) in matches.iter().enumerate() {
            while styles.last().is_some_and(|(end, _)| i >= *end) {
                styles.pop();
            }
            let parent = styles.last().map(|(_, style)| style).unwrap_or(&empty);
            let Some(el) = el else {
                ids.push(0);
                continue;
            };
            let style = sheet.cascade(el, parent, width);
            let entries = style
                .iter()
                .filter(|(k, _)| !k.starts_with("--"))
                .map(|(k, v)| (strings.intern(k), strings.intern(v)))
                .collect();
            ids.push(maps.id(entries));
            let end = result.nodes[i][1] as usize;
            if end > i + 1 {
                styles.push((end, style));
            }
        }
        if result.variants.last().is_none_or(|(_, prev)| *prev != ids) {
            result.variants.push((width, ids));
        }
    }
    result.strings = strings.finish();
    result.maps = maps.finish();
    result.keyframes = sheet.keyframes;
    result.skipped = sheet.skipped;
    result
}

/// Load a trusted local document. Stylesheets must stay in the document directory tree.
pub fn compile_file(path: &std::path::Path) -> std::io::Result<(Image, Vec<std::path::PathBuf>)> {
    use std::{fs, io};
    let path = path.canonicalize()?;
    let base = path
        .parent()
        .ok_or_else(|| io::Error::other("expected an HTML file"))?;
    let mut inputs = vec![path.clone()];
    let mut error = None;
    let html = crate::components::expand(&fs::read_to_string(&path)?, base, &mut inputs)?;
    let image = compile_with(&html, |href| {
        let load = || -> io::Result<_> {
            let relative = std::path::Path::new(href);
            if relative.components().any(|part| {
                !matches!(
                    part,
                    std::path::Component::Normal(_) | std::path::Component::CurDir
                )
            }) {
                return Err(io::Error::other("expected a relative CSS file"));
            }
            let file = base.join(relative).canonicalize()?;
            if !file.starts_with(base) {
                return Err(io::Error::other("stylesheet outside document folder"));
            }
            Ok((fs::read_to_string(&file)?, file))
        };
        match load() {
            Ok((css, file)) => {
                inputs.push(file);
                Some(css)
            }
            Err(e) => {
                error = Some(io::Error::other(format!("{href}: {e}")));
                None
            }
        }
    });
    match error {
        Some(e) => Err(e),
        None => Ok((image, inputs)),
    }
}

impl Image {
    pub fn rust(&self) -> String {
        use std::fmt::Write;
        let mut source = format!(
            "static STRINGS:&[&str]=&{:?}; static NODES:&[[u16;5]]=&{:?}; static MAPS:&[&[(u16,u16)]]=&[",
            self.strings, self.nodes
        );
        for map in &self.maps {
            write!(source, "&{map:?},").unwrap();
        }
        source.push_str(" ];");
        // A later media query can restore a previous row. Share only exact matches.
        let mut rows = BTreeMap::new();
        if self.variants.len() > 2 {
            for (i, (_, row)) in self.variants.iter().enumerate() {
                let (_, count) = rows.entry(row.as_slice()).or_insert((i, 0usize));
                *count += 1;
            }
            for (row, &(i, count)) in &rows {
                if count > 1 {
                    write!(source, "static R{i}:&[u16]=&{row:?};").unwrap();
                }
            }
        }
        source.push_str("static WIDTHS:&[(u32,&[u16])]=&[");
        for (w, row) in &self.variants {
            match rows.get(row.as_slice()) {
                Some((i, 2..)) => write!(source, "({w},R{i}),"),
                _ => write!(source, "({w},&{row:?}),"),
            }
            .unwrap();
        }
        source.push_str("];");
        source
    }
}
#[test]
fn repeated_width_rows_are_emitted_once() {
    let image = compile(
        "<style>p{padding:8px}@media(min-width:500px){p{padding:16px}}@media(min-width:901px){p{padding:8px}}</style><p>test</p>",
    );
    assert_eq!(image.variants.len(), 3);
    let source = image.rust();
    assert_eq!(source.matches("static R0:").count(), 1);
    assert!(source.contains("(0,R0)"));
    assert!(source.contains("(901,R0)"));
}
