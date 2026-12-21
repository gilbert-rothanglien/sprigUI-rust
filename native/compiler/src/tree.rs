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

/// Compact tables reserve the all-ones index as a sentinel.
pub const TABLE_LIMIT: usize = u16::MAX as usize;
/// Number of retained element levels including html and body.
pub const DEPTH_LIMIT: usize = 128;

#[derive(Debug, PartialEq, Eq)]
pub enum CompileError {
    TableFull(&'static str),
    TooDeep,
}
impl std::fmt::Display for CompileError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::TableFull(name) => write!(f, "{name} exceeds {TABLE_LIMIT} entries"),
            Self::TooDeep => write!(f, "document exceeds {DEPTH_LIMIT} element levels"),
        }
    }
}
impl std::error::Error for CompileError {}

struct Pool<T> {
    ids: BTreeMap<T, u16>,
    name: &'static str,
}
impl<T: Ord> Pool<T> {
    fn new(name: &'static str) -> Self {
        Self {
            ids: BTreeMap::new(),
            name,
        }
    }
    fn id(&mut self, t: T) -> Result<u16, CompileError> {
        use std::collections::btree_map::Entry;
        let next = self.ids.len();
        match self.ids.entry(t) {
            Entry::Occupied(e) => Ok(*e.get()),
            Entry::Vacant(e) if next < TABLE_LIMIT => Ok(*e.insert(next as u16)),
            _ => Err(CompileError::TableFull(self.name)),
        }
    }
    fn finish(self) -> Vec<T> {
        let mut values: Vec<_> = self.ids.into_iter().collect();
        values.sort_unstable_by_key(|pair| pair.1);
        values.into_iter().map(|pair| pair.0).collect()
    }
}

impl Pool<String> {
    fn intern(&mut self, text: &str) -> Result<u16, CompileError> {
        if let Some(&id) = self.ids.get(text) {
            return Ok(id);
        }
        self.id(text.to_owned())
    }
}

/// Compatibility helper for known-good templates. Panics on compact format limits.
/// Use try_compile for fallible input.
pub fn compile(input: &str) -> Image {
    try_compile(input).expect("document exceeds Sprig format limits")
}

pub fn try_compile(input: &str) -> Result<Image, CompileError> {
    compile_with(input, |_| None)
}

fn compile_with(
    input: &str,
    mut load: impl FnMut(&str) -> Option<String>,
) -> Result<Image, CompileError> {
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
    let mut strings = Pool::new("string table");
    strings.id(String::new())?;
    let mut maps = Pool::new("map table");
    maps.id(Vec::new())?;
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
                    let end = result.nodes.len() as u16;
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
        // Only elements and text occupy slots. Check before narrowing indices.
        let parent = stack.last().map_or(u16::MAX, |&i| i as u16);
        if let Some(el) = ElementRef::wrap(node) {
            let tag = el.value().name();
            if matches!(tag, "head" | "style" | "script" | "template" | "link") {
                skip = 1;
                continue;
            }
            if stack.len() >= DEPTH_LIMIT {
                return Err(CompileError::TooDeep);
            }
            if idx >= TABLE_LIMIT {
                return Err(CompileError::TableFull("node table"));
            }
            let mut attrs: Vec<_> = el.value().attrs().filter(|(k, _)| *k != "style").collect();
            attrs.sort_unstable();
            let attrs = maps.id(attrs
                .into_iter()
                .map(|(k, v)| Ok((strings.intern(k)?, strings.intern(v)?)))
                .collect::<Result<Vec<_>, CompileError>>()?)?;
            result
                .nodes
                .push([parent, 0, strings.intern(tag)?, 0, attrs]);
            stack.push(idx);
            elements.push(Some(el));
        } else if let Some(text) = node.value().as_text() {
            if idx >= TABLE_LIMIT {
                return Err(CompileError::TableFull("node table"));
            }
            result
                .nodes
                .push([parent, (idx + 1) as u16, 0, strings.intern(text)?, 0]);
            elements.push(None);
        }
    }
    let (unmatched, matches) = sheet.prepare(&elements);
    result.unmatched = unmatched;
    drop(elements);
    drop(doc);
    for &width in &sheet.boundaries {
        let empty = Style::new();
        let mut root_font = 16.;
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
            let mut style = sheet.cascade(el, parent, width);
            let size = crate::css::lengths(&mut style, parent, root_font);
            if i == 0 {
                root_font = size;
            }
            let entries = style
                .iter()
                .filter(|(k, _)| !k.starts_with("--"))
                .map(|(k, v)| Ok((strings.intern(k)?, strings.intern(v)?)))
                .collect::<Result<Vec<_>, CompileError>>()?;
            ids.push(maps.id(entries)?);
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
    Ok(result)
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
        None => Ok((
            image.map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e))?,
            inputs,
        )),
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

#[test]
fn full_intern_pools_reuse_known_values() {
    let mut pool = Pool::new("map table");
    for i in 0..TABLE_LIMIT {
        assert_eq!(pool.id(i), Ok(i as u16))
    }
    assert_eq!(pool.id(0), Ok(0));
    assert_eq!(
        pool.id(TABLE_LIMIT),
        Err(CompileError::TableFull("map table"))
    );
    let mut strings = Pool::new("string table");
    for i in 0..TABLE_LIMIT {
        strings.intern(&i.to_string()).unwrap();
    }
    assert_eq!(strings.intern("0"), Ok(0));
    assert_eq!(
        strings.intern("new"),
        Err(CompileError::TableFull("string table"))
    );
}
