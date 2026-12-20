use super::document::{Document, Element};
use crate::{
    graphics::{Box2, Graphics},
    host::Application,
    style::{self, number},
};
use taffy::prelude::*;
use windows::{Win32::Graphics::DirectWrite::*, core::Result};

pub struct Viewer {
    doc: Document,
    scroll: f32,
    pub bindings: std::collections::HashMap<String, String>,
    pub selected: Option<String>,
}
impl Viewer {
    pub fn new(doc: Document) -> Self {
        Self {
            doc,
            scroll: 0.,
            bindings: Default::default(),
            selected: None,
        }
    }
}

fn color(value: &str) -> Option<u32> {
    match value.trim() {
        "white" => Some(0xffffff),
        "black" => Some(0),
        "red" => Some(0xff0000),
        "blue" => Some(0xff),
        "green" => Some(0x008000),
        "gray" | "grey" => Some(0x808080),
        "navy" => Some(0x80),
        "orange" => Some(0xffa500),
        v if v.starts_with("rgb(") => {
            let mut rgb = v
                .strip_prefix("rgb(")?
                .strip_suffix(')')?
                .split([',', ' '])
                .filter(|s| !s.is_empty())
                .map(|s| s.parse::<u8>().ok().map(u32::from));
            Some((rgb.next()?? << 16) | (rgb.next()?? << 8) | rgb.next()??)
        }
        v => {
            let hex = v.strip_prefix('#')?;
            let n = u32::from_str_radix(hex, 16).ok()?;
            match hex.len() {
                6 => Some(n),
                3 => Some(((n & 0xf00) << 8 | (n & 0xf0) << 4 | n & 15) * 17),
                _ => None,
            }
        }
    }
}
fn background(n: Element) -> Option<u32> {
    color(n.css("background-color")).or_else(|| color(n.css("background")))
}
fn is_inline(n: Element) -> bool {
    match n.css("display") {
        "inline" => true,
        "" => matches!(
            n.tag(),
            "" | "span"
                | "b"
                | "strong"
                | "em"
                | "i"
                | "a"
                | "u"
                | "small"
                | "br"
                | "code"
                | "label"
                | "s"
                | "mark"
                | "output"
        ),
        _ => false,
    }
}
#[derive(Default)]
struct Runs<'a> {
    text: Vec<u16>,
    spans: Vec<(Element<'a>, DWRITE_TEXT_RANGE)>,
    space: bool,
}
impl<'a> Runs<'a> {
    fn push(&mut self, n: Element<'a>, text: &str) {
        let start = self.text.len();
        for c in text.chars() {
            if c.is_ascii_whitespace() {
                self.space = true;
                continue;
            }
            if self.space && !self.text.is_empty() && self.text.last() != Some(&10) {
                self.text.push(32);
            }
            self.space = false;
            self.text.extend_from_slice(c.encode_utf16(&mut [0; 2]));
        }
        if self.text.len() > start {
            self.spans.push((
                n,
                DWRITE_TEXT_RANGE {
                    startPosition: start as u32,
                    length: (self.text.len() - start) as u32,
                },
            ));
        }
    }
    fn append(&mut self, n: Element<'a>, parent: Element<'a>, depth: usize) {
        if depth > 128 || !n.visible() {
            return;
        }
        match n.tag() {
            "" => self.push(parent, n.text()),
            "br" => {
                self.text.push(10);
                self.space = false;
            }
            _ => {
                for c in n.children() {
                    self.append(c, n, depth + 1)
                }
            }
        }
    }
    fn make(self, g: &Graphics, parent: Element) -> Result<IDWriteTextLayout> {
        let layout = g.paragraph(&self.text)?;
        unsafe {
            layout.SetTextAlignment(match parent.css("text-align") {
                "center" => DWRITE_TEXT_ALIGNMENT_CENTER,
                "right" | "end" => DWRITE_TEXT_ALIGNMENT_TRAILING,
                _ => DWRITE_TEXT_ALIGNMENT_LEADING,
            })?;
            for (n, range) in self.spans {
                let font = n.css("font");
                let sz = if n.css("font-size").is_empty() {
                    font.split_whitespace()
                        .find(|s| s.ends_with("px"))
                        .unwrap_or("")
                } else {
                    n.css("font-size")
                };
                let size = if sz.ends_with("px") {
                    number(sz)
                } else {
                    match n.tag() {
                        "h1" => 32.,
                        "h2" => 24.,
                        "h3" => 20.,
                        "small" => 13.,
                        _ => 16.,
                    }
                };
                layout.SetFontSize(size.clamp(1., 1024.), range)?;
                let weight = match n.css("font-weight") {
                    "bold" => 700,
                    "" if matches!(n.tag(), "h1" | "h2" | "h3" | "h4" | "b" | "strong") => 700,
                    s => s.parse::<i32>().unwrap_or(400).clamp(1, 999),
                };
                if weight != 400 {
                    layout.SetFontWeight(DWRITE_FONT_WEIGHT(weight), range)?;
                }
                if matches!(n.tag(), "em" | "i") || n.css("font-style") == "italic" {
                    layout.SetFontStyle(DWRITE_FONT_STYLE_ITALIC, range)?;
                }
                if n.tag() == "u" || n.css("text-decoration") == "underline" {
                    layout.SetUnderline(true, range)?;
                }
                let family = if n.css("font-family").is_empty() {
                    font.split_once("px ").map(|(_, v)| v).unwrap_or("")
                } else {
                    n.css("font-family")
                };
                let family = family
                    .split(',')
                    .next()
                    .unwrap_or("")
                    .trim()
                    .trim_matches(['"', '\'']);
                let family = match family {
                    "serif" => "Georgia",
                    "monospace" => "Consolas",
                    "sans-serif" | "system-ui" => "Segoe UI",
                    other => other,
                };
                if !family.is_empty() && family != "Segoe UI" {
                    g.apply_family(&layout, range, family)?;
                }
                if let Some(c) = color(n.css("color")) {
                    g.colored_run(&layout, range, c)?;
                }
            }
        }
        Ok(layout)
    }
}

#[derive(Default)]
struct Paint {
    fill: Option<u32>,
    stroke: Option<u32>,
    line: f32,
    bottom: Option<(f32, u32)>,
    radius: f32,
    text: Option<IDWriteTextLayout>,
    id: Option<String>,
}
struct Draw {
    bounds: Box2,
    paint: Paint,
}
pub struct Page {
    draw: Vec<Draw>,
    height: f32,
    bg: u32,
}
fn text_leaf(tree: &mut TaffyTree<Paint>, g: &Graphics, n: Element, runs: Runs) -> Result<NodeId> {
    let layout = runs.make(g, n)?;
    Ok(tree
        .new_leaf_with_context(
            Style {
                min_size: Size {
                    width: length(0.),
                    height: auto(),
                },
                ..Default::default()
            },
            Paint {
                text: Some(layout),
                ..Default::default()
            },
        )
        .unwrap())
}

fn build(
    view: &Viewer,
    n: Element,
    tree: &mut TaffyTree<Paint>,
    g: &Graphics,
    h: f32,
    depth: usize,
) -> Result<NodeId> {
    let mut s = style::layout(|key| n.css(key));
    if let Some(v) = n.css("width").strip_suffix("vw") {
        s.size.width = length(n.width as f32 * number(v) / 100.);
    }
    if let Some(v) = n.css("min-height").strip_suffix("vh") {
        s.min_size.height = length(h * number(v) / 100.);
    }
    if let Some(v) = n.css("height").strip_suffix("vh") {
        s.size.height = length(h * number(v) / 100.);
    }
    let mut children = Vec::new();
    let mut runs = Runs::default();
    if n.tag() == "img"
        && let Some(alt) = n.attr("alt")
    {
        runs.push(n, alt);
    }
    if n.tag() == "input"
        && n.attr("type") != Some("password")
        && let Some(label) = n.attr("value").or_else(|| n.attr("placeholder"))
    {
        runs.push(n, label);
    }
    let flow = s.display == Display::Block;
    if depth >= 128 {
        return Err(windows::core::Error::new(
            windows::core::HRESULT(0x80070057u32 as i32),
            "HTML nesting too deep",
        ));
    }
    if let Some(value) = n.attr("data-bind").and_then(|key| view.bindings.get(key)) {
        runs.push(n, value);
    } else {
        for child in n.children().filter(|c| c.visible()) {
            if child.tag().is_empty() || (flow && is_inline(child)) {
                runs.append(child, n, depth);
                continue;
            }
            if !runs.text.is_empty() {
                children.push(text_leaf(tree, g, n, std::mem::take(&mut runs))?);
            }
            children.push(build(view, child, tree, g, h, depth + 1)?);
        }
    }
    if !runs.text.is_empty() {
        children.push(text_leaf(tree, g, n, runs)?);
    }
    let edge = |name: &str| {
        let val = n.css(name);
        let width = number(val.split_whitespace().next().unwrap_or(""));
        let c = val.split_whitespace().find_map(color)?;
        (width > 0.).then_some((width, c))
    };
    let border = edge("border");
    let selected = view
        .selected
        .as_deref()
        .is_some_and(|id| Some(id) == n.attr("id"));
    let paint = Paint {
        id: n.attr("id").map(str::to_string),
        fill: if selected {
            n.attr("data-selected")
                .and_then(color)
                .or_else(|| background(n))
        } else {
            background(n)
        },
        line: border.map_or(0., |b| b.0),
        stroke: if selected {
            n.attr("data-stroke").and_then(color)
        } else {
            border.map(|b| b.1)
        },
        bottom: edge("border-bottom"),
        radius: number(n.css("border-radius")).max(0.),
        text: None,
    };
    let key = tree.new_with_children(s, &children).unwrap();
    tree.set_node_context(key, Some(paint)).unwrap();
    Ok(key)
}

fn flatten(
    tree: &mut TaffyTree<Paint>,
    key: NodeId,
    x: f32,
    y: f32,
    page: &mut Page,
) -> Result<()> {
    let l = tree.layout(key).unwrap();
    let b = Box2::new(
        x + l.location.x,
        y + l.location.y,
        l.size.width,
        l.size.height,
    );
    page.height = page.height.max(b.y + b.h);
    let paint = tree
        .get_node_context_mut(key)
        .map(std::mem::take)
        .unwrap_or_default();
    if let Some(t) = &paint.text {
        unsafe {
            t.SetMaxWidth(b.w.max(1.))?;
        }
    }
    if paint.id.is_some()
        || paint.text.is_some()
        || paint.fill.is_some()
        || paint.stroke.is_some()
        || paint.bottom.is_some()
    {
        page.draw.push(Draw { bounds: b, paint });
    }
    // Only contexts change during traversal. Read each child directly.
    for i in 0..tree.child_count(key) {
        let child = tree.get_child_id(key, i);
        flatten(tree, child, b.x, b.y, page)?;
    }
    Ok(())
}

impl Application for Viewer {
    type Page = Page;
    // The standalone document viewer has no drop handler.
    fn needs_ime(&self) -> bool {
        false
    }
    fn accepts_file_drops(&self) -> bool {
        false
    }
    fn layout(&self, g: &Graphics, w: u32, h: f32) -> Result<Page> {
        let html = self.doc.root(w);
        let body = html.children().find(|n| n.tag() == "body").unwrap_or(html);
        let mut page = Page {
            height: h,
            bg: background(html)
                .or_else(|| background(body))
                .unwrap_or(0xffffff),
            draw: Vec::new(),
        };
        if !html.visible() || !body.visible() {
            return Ok(page);
        }
        // Inline and hidden descendants may collapse into fewer layout nodes.
        // Bound the initial reservation only. Larger trees still grow normally.
        // Keep the default 16 slots on small documents.
        let capacity = match body.subtree_len() {
            0..=31 => 16,
            nodes => (nodes + 1).min(144),
        };
        let mut tree = TaffyTree::with_capacity(capacity);
        let key = build(self, body, &mut tree, g, h, 0)?;
        let root = tree
            .new_with_children(
                Style {
                    display: Display::Block,
                    size: Size {
                        width: length(w as f32),
                        height: auto(),
                    },
                    ..Default::default()
                },
                &[key],
            )
            .unwrap();
        tree.compute_layout_with_measure(
            root,
            Size {
                width: length(w as f32),
                height: AvailableSpace::MaxContent,
            },
            |inputs, _, ctx, s| {
                taffy::compute_leaf_layout(
                    inputs,
                    s,
                    |_, _| 0.,
                    |known, available| {
                        let Some(t) = ctx.as_ref().and_then(|c| c.text.as_ref()) else {
                            return Size::ZERO;
                        };
                        let width = known.width.unwrap_or(match available.width {
                            AvailableSpace::Definite(v) => v,
                            AvailableSpace::MaxContent => 65536.,
                            AvailableSpace::MinContent => 1.,
                        });
                        let mut m = DWRITE_TEXT_METRICS::default();
                        unsafe {
                            if t.SetMaxWidth(width.max(1.)).is_err()
                                || t.GetMetrics(&mut m).is_err()
                            {
                                return Size::ZERO;
                            }
                        }
                        Size {
                            width: known.width.unwrap_or(m.width.ceil()),
                            height: known.height.unwrap_or(m.height.ceil()),
                        }
                    },
                )
            },
        )
        .unwrap();
        flatten(&mut tree, root, 0., 0., &mut page)?;
        Ok(page)
    }
    fn scroll_by(&mut self, page: &Page, h: f32, dy: f32) {
        self.scroll = (self.scroll - dy).clamp(0., (page.height - h).max(0.));
    }
    fn paint(&self, g: &Graphics, page: &Page, h: f32) -> Result<()> {
        self.draw(g, page, h);
        g.end()
    }
}
impl Viewer {
    pub fn bounds(&self, page: &Page, id: &str) -> Option<Box2> {
        page.draw
            .iter()
            .find(|d| d.paint.id.as_deref() == Some(id))
            .map(|d| {
                let mut b = d.bounds;
                b.y -= self.scroll;
                b
            })
    }
    pub fn hit<'a>(&self, page: &'a Page, x: f32, y: f32) -> Option<&'a str> {
        page.draw.iter().rev().find_map(|d| {
            if d.bounds.contains((x, y + self.scroll)) {
                d.paint.id.as_deref()
            } else {
                None
            }
        })
    }
    pub fn draw(&self, g: &Graphics, page: &Page, h: f32) {
        g.begin(page.bg);
        for draw in &page.draw {
            let mut b = draw.bounds;
            b.y -= self.scroll;
            if b.y > h || b.y + b.h < 0. {
                continue;
            }
            let p = &draw.paint;
            if let Some(text) = &p.text {
                g.draw_paragraph(b.x, b.y, text);
                continue;
            }
            g.panel(b, p.radius, p.fill, p.stroke, p.line);
            if let Some((size, c)) = p.bottom {
                g.rect(Box2::new(b.x, b.y + b.h - size, b.w, size), 0., c, None);
            }
        }
    }
}
