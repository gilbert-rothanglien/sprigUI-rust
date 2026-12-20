use super::document::{Document, Element};
use crate::{
    graphics::{Box2, Graphics},
    host::Application,
    style::{self, number},
};
use taffy::prelude::*;
use windows::{Win32::Graphics::DirectWrite::*, core::Result};

pub struct Viewer {
    #[cfg(feature = "reactive")]
    pub(super) state: super::reactive::State,
    doc: Document,
    scroll: f32,
    pub bindings: std::collections::HashMap<String, String>,
    pub selected: Option<String>,
}
impl Viewer {
    fn children<'a>(&'a self, n: Element<'a>) -> impl Iterator<Item = Element<'a>> {
        let children = n.children().filter(|c| c.visible());
        #[cfg(feature = "reactive")]
        let children = children.flat_map(|c| self.state.expand(c));
        children
    }
    fn inline(&self, n: Element) -> bool {
        #[cfg(feature = "reactive")]
        if self.state.record(n)[3] != 0 {
            return false;
        }
        is_inline(n)
    }
    fn value(&self, n: Element) -> Option<&str> {
        #[cfg(feature = "reactive")]
        if self.state.active() {
            return self.state.label(n);
        }
        n.attr("data-bind")
            .and_then(|key| self.bindings.get(key).map(String::as_str))
    }
    pub fn new(doc: Document) -> Self {
        Self {
            #[cfg(feature = "reactive")]
            state: Default::default(),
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
    fn append(&mut self, view: &'a Viewer, n: Element<'a>, parent: Element<'a>, depth: usize) {
        if depth > 128 || !n.visible() {
            return;
        }
        if let Some(value) = view.value(n) {
            self.push(n, value);
            return;
        }
        match n.tag() {
            "" => self.push(parent, n.text()),
            "br" => {
                self.text.push(10);
                self.space = false;
            }
            _ => {
                for c in view.children(n) {
                    self.append(view, c, n, depth + 1)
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

#[cfg(feature = "reactive")]
pub(super) struct Cache {
    size: (usize, u32, f32),
    tree: TaffyTree<Paint>,
    root: NodeId,
}
#[derive(Default, Clone)]
struct Paint {
    #[cfg(feature = "reactive")]
    action: (u16, Option<usize>),
    #[cfg(feature = "reactive")]
    highlight: Option<(Option<u32>, Option<u32>)>,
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
    if let Some(value) = view.value(n) {
        runs.push(n, value);
    } else {
        for child in view.children(n) {
            if child.tag().is_empty() || (flow && view.inline(child)) {
                runs.append(view, child, n, depth);
                continue;
            }
            if !runs.text.is_empty() {
                children.push(text_leaf(tree, g, n, std::mem::take(&mut runs))?);
            }
            children.push(build(view, child, tree, g, h, depth + 1)?);
        }
    }
    if !runs.text.is_empty() {
        let leaf = text_leaf(tree, g, n, runs)?;
        #[cfg(feature = "reactive")]
        {
            let slot = view.state.record(n)[0];
            if slot != 0
                && slot != u16::MAX
                && n.row.is_none()
                && view.value(n).is_some()
                && !matches!(n.tag(), "input" | "img")
            {
                view.state.leaves.borrow_mut().push((slot, n.index, leaf));
            }
        }
        children.push(leaf);
    }
    let edge = |name: &str| {
        let val = n.css(name);
        let width = number(val.split_whitespace().next().unwrap_or(""));
        let c = val.split_whitespace().find_map(color)?;
        (width > 0.).then_some((width, c))
    };
    let border = edge("border");
    #[cfg(feature = "reactive")]
    let id = view.state.key(n);
    #[cfg(not(feature = "reactive"))]
    let id = n.attr("id");
    let selected = view.selected.as_deref().is_some_and(|key| Some(key) == id);
    #[cfg(feature = "reactive")]
    let selected = selected && !view.state.active();
    let paint = Paint {
        id: id.map(str::to_string),
        #[cfg(feature = "reactive")]
        action: (view.state.record(n)[3], n.row.map(|(_, i)| i)),
        #[cfg(feature = "reactive")]
        highlight: (view.state.active() && id.is_some()).then(|| {
            (
                n.attr("data-selected").and_then(color),
                n.attr("data-stroke").and_then(color),
            )
        }),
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
    #[cfg(feature = "reactive")]
    let paint = tree.get_node_context(key).cloned().unwrap_or_default();
    #[cfg(not(feature = "reactive"))]
    let paint = tree
        .get_node_context_mut(key)
        .map(std::mem::take)
        .unwrap_or_default();
    if let Some(t) = &paint.text {
        unsafe {
            t.SetMaxWidth(b.w.max(1.))?;
        }
    }
    #[cfg(feature = "reactive")]
    let clickable = paint.action.0 != 0;
    #[cfg(not(feature = "reactive"))]
    let clickable = false;
    if clickable
        || paint.id.is_some()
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
        #[cfg(feature = "reactive")]
        if !self.state.visible(html) || !self.state.visible(body) {
            return Ok(page);
        }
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
        #[cfg(feature = "reactive")]
        let size = (g.generation, w, h);
        #[cfg(feature = "reactive")]
        let retained = self
            .state
            .cache
            .take()
            .filter(|cache| cache.size == size && !self.state.rebuild.get());
        #[cfg(feature = "reactive")]
        let mut previous = None;
        #[cfg(feature = "reactive")]
        if let Some(mut cache) = retained
            && self.patch(&mut cache.tree, g, html)?
        {
            previous = Some((cache.tree, cache.root));
        }
        #[cfg(not(feature = "reactive"))]
        let previous = None;
        let (mut tree, root) = if let Some(pair) = previous {
            pair
        } else {
            #[cfg(feature = "reactive")]
            self.state.leaves.borrow_mut().clear();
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
            (tree, root)
        };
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
        #[cfg(feature = "reactive")]
        if self.state.active() {
            self.state.cache.replace(Some(Cache { size, tree, root }));
            for dirty in &self.state.dirty {
                dirty.set(false);
            }
            self.state.rebuild.set(false);
        }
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
    // Only replace changed DirectWrite layouts. Taffy propagates dirtiness up
    // the affected paths and keeps cached measurements of unaffected siblings.
    #[cfg(feature = "reactive")]
    fn patch(&self, tree: &mut TaffyTree<Paint>, g: &Graphics, html: Element) -> Result<bool> {
        let leaves = self.state.leaves.borrow();
        for (slot, dirty) in self.state.dirty.iter().enumerate() {
            if !dirty.get() {
                continue;
            }
            let slot = slot as u16;
            let mut patched = 0;
            for &(_, index, key) in leaves.iter().filter(|item| item.0 == slot) {
                let n = html.at(index);
                let mut runs = Runs::default();
                runs.push(n, self.value(n).unwrap_or(""));
                if runs.text.is_empty() {
                    return Ok(false);
                }
                tree.get_node_context_mut(key).unwrap().text = Some(runs.make(g, n)?);
                tree.mark_dirty(key).unwrap();
                patched += 1;
            }
            if patched != self.state.uses(slot) {
                return Ok(false);
            }
        }
        Ok(true)
    }
    #[cfg(feature = "reactive")]
    pub fn event(&self, page: &Page, x: f32, y: f32) -> Option<super::Click> {
        page.draw.iter().rev().find_map(|draw| {
            let (handler, row) = draw.paint.action;
            let mut bounds = draw.bounds;
            bounds.y -= self.scroll;
            (handler != 0 && bounds.contains((x, y))).then_some(super::Click {
                handler,
                row,
                x,
                y,
                bounds,
            })
        })
    }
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
            let (fill, stroke) = (p.fill, p.stroke);
            #[cfg(feature = "reactive")]
            let (fill, stroke) = match p.highlight {
                Some((f, s)) if p.id == self.selected => (f.or(fill), s),
                _ => (fill, stroke),
            };
            g.panel(b, p.radius, fill, stroke, p.line);
            if let Some((size, c)) = p.bottom {
                g.rect(Box2::new(b.x, b.y + b.h - size, b.w, size), 0., c, None);
            }
        }
    }
}
