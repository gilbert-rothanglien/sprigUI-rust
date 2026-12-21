use super::document::{Document, Element};
use crate::{
    graphics::{Box2, Graphics},
    host::Application,
    style::{self, number},
};
use taffy::prelude::*;
use windows::{Win32::Graphics::DirectWrite::*, core::Result};

pub struct Viewer {
    #[cfg(feature = "motion-core")]
    timeline: Option<crate::motion::Playback>,
    #[cfg(all(feature = "animation", feature = "reactive"))]
    motion: std::cell::RefCell<crate::motion::Motion>,
    #[cfg(feature = "reactive")]
    pub(super) state: super::reactive::State,
    #[cfg(feature = "reactive")]
    previous: std::cell::RefCell<Option<Frame>>,
    #[cfg(feature = "transforms")]
    effects: &'static [(usize, crate::transform::Spec)],
    #[cfg(feature = "transforms")]
    hot: Option<usize>,
    #[cfg(feature = "transforms")]
    wall: f64,
    #[cfg(feature = "transforms")]
    playing: std::cell::Cell<(bool, bool)>,
    doc: Document,
    #[cfg(feature = "motion-scroll")]
    trigger: Option<crate::motion::ScrollTrigger>,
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
            #[cfg(feature = "reactive")]
            previous: Default::default(),
            #[cfg(all(feature = "animation", feature = "reactive"))]
            motion: Default::default(),
            #[cfg(feature = "transforms")]
            effects: &[],
            #[cfg(feature = "motion-core")]
            timeline: None,
            #[cfg(feature = "transforms")]
            hot: None,
            #[cfg(feature = "transforms")]
            wall: 0.,
            #[cfg(feature = "transforms")]
            playing: Default::default(),
            doc,
            #[cfg(feature = "motion-scroll")]
            trigger: None,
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
        #[cfg(feature = "text-input")]
        if n.tag() == "input" {
            self.text.extend(text.encode_utf16());
            if text.is_empty() {
                self.text.push(0x200b);
            }
            self.spans.push((
                n,
                DWRITE_TEXT_RANGE {
                    startPosition: start as u32,
                    length: (self.text.len() - start) as u32,
                },
            ));
            return;
        }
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
            #[cfg(feature = "text-input")]
            if parent.tag() == "input" {
                layout.SetWordWrapping(DWRITE_WORD_WRAPPING_NO_WRAP)?;
            }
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
pub(super) struct Group {
    slot: u16,
    index: usize,
    start: usize,
    depth: usize,
    parent: NodeId,
    rows: Vec<(String, String)>,
}
#[cfg(feature = "reactive")]
pub(super) struct Cache {
    size: (usize, u32, f32),
    tree: TaffyTree<Paint>,
    root: NodeId,
}
#[derive(Default, Clone, PartialEq)]
struct Paint {
    #[cfg(feature = "forms")]
    dom: usize,
    #[cfg(feature = "forms")]
    native: bool,
    #[cfg(feature = "forms")]
    overflow: crate::forms::Overflow,
    #[cfg(feature = "motion-core")]
    node: Option<std::num::NonZeroU16>,
    #[cfg(feature = "reactive")]
    input: u16,
    #[cfg(feature = "text-input")]
    editor: u16,
    #[cfg(feature = "reactive")]
    action: (u16, Option<usize>),
    #[cfg(feature = "reactive")]
    highlight: Option<(Option<u32>, Option<u32>)>,
    #[cfg(feature = "transforms")]
    effect: Option<&'static crate::transform::Spec>,
    fill: Option<u32>,
    stroke: Option<u32>,
    line: f32,
    bottom: Option<(f32, u32)>,
    radius: f32,
    text: Option<IDWriteTextLayout>,
    id: Option<String>,
}
struct Draw {
    #[cfg(feature = "forms")]
    pane: Option<usize>,
    bounds: Box2,
    #[cfg(feature = "transforms")]
    parent: Option<usize>,
    #[cfg(feature = "transforms")]
    end: usize,
    #[cfg(feature = "transforms")]
    pose: std::cell::Cell<crate::transform::Pose>,
    #[cfg(feature = "transforms")]
    footprint: std::cell::Cell<Option<Box2>>,
    paint: Paint,
}
#[cfg(feature = "reactive")]
struct Frame {
    key: (usize, u64, u32, f32, f32, u32, u16),
    draw: std::rc::Rc<Vec<Draw>>,
    selected: Option<String>,
}
pub struct Page {
    #[cfg(feature = "forms")]
    pub flow: crate::forms::Flow,
    #[cfg(feature = "reactive")]
    width: u32,
    #[cfg(feature = "reactive")]
    draw: std::rc::Rc<Vec<Draw>>,
    #[cfg(not(feature = "reactive"))]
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
    #[cfg(feature = "reactive")]
    let mut repeats = Vec::new();
    let mut children = Vec::new();
    let mut runs = Runs::default();
    #[cfg(feature = "forms")]
    let native = view.state.record(n)[4] & 8 != 0;
    #[cfg(not(feature = "forms"))]
    let native = false;
    if native && n.css("height").is_empty() {
        s.size.height = length(if n.tag() == "textarea" { 112. } else { 40. });
    }
    if n.tag() == "img"
        && let Some(alt) = n.attr("alt")
    {
        runs.push(n, alt);
    }
    if !native
        && n.tag() == "input"
        && view.value(n).is_none()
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
    if native {
        // Child widgets own their text, selection and option rows.
    } else if let Some(value) = view.value(n) {
        let value = if n.tag() == "input" && value.is_empty() {
            n.attr("placeholder").unwrap_or("")
        } else {
            value
        };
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
            #[cfg(feature = "reactive")]
            if n.row.is_none()
                && let Some((slot, 0)) = child.row
            {
                repeats.push((slot, child.index, children.len()));
            }
            children.push(build(view, child, tree, g, h, depth + 1)?);
        }
    }
    if !runs.text.is_empty() {
        let leaf = text_leaf(tree, g, n, runs)?;
        #[cfg(feature = "text-input")]
        if view.state.record(n)[4] & 4 != 0 {
            tree.get_node_context_mut(leaf).unwrap().editor = view.state.record(n)[0];
            let mut style = tree.style(leaf).unwrap().clone();
            style.size.width = percent(1.);
            tree.set_style(leaf, style).unwrap();
        }
        #[cfg(feature = "reactive")]
        {
            let slot = view.state.record(n)[0];
            if slot != 0
                && slot != u16::MAX
                && n.row.is_none()
                && view.value(n).is_some()
                && n.tag() != "img"
                && !view.value(n).unwrap().trim().is_empty()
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
        #[cfg(feature = "forms")]
        dom: n.index,
        #[cfg(feature = "forms")]
        native,
        #[cfg(feature = "forms")]
        overflow: crate::forms::Overflow::parse(n.css("overflow-y"), n.css("overflow")),
        #[cfg(feature = "motion-core")]
        node: if id.is_some() || n.attr("class").is_some() {
            std::num::NonZeroU16::new(n.index as u16)
        } else {
            None
        },
        #[cfg(feature = "transforms")]
        effect: view
            .effects
            .binary_search_by_key(&n.style_id(), |v| v.0)
            .ok()
            .map(|i| &view.effects[i].1),
        id: id.map(str::to_string),
        #[cfg(feature = "reactive")]
        input: if view.state.record(n)[4] & 4 != 0 {
            view.state.record(n)[0]
        } else {
            0
        },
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
        #[cfg(feature = "text-input")]
        editor: 0,
    };
    let key = tree.new_with_children(s, &children).unwrap();
    tree.set_node_context(key, Some(paint)).unwrap();
    #[cfg(feature = "reactive")]
    for (slot, index, start) in repeats {
        view.state.groups.borrow_mut().push(Group {
            slot,
            index,
            start,
            parent: key,
            depth: depth + 1,
            rows: view.state.rows(slot).to_vec(),
        });
    }
    Ok(key)
}

#[cfg(feature = "forms")]
fn view_control(p: &Paint) -> bool {
    p.dom != 0 && p.overflow != crate::forms::Overflow::Visible
}
fn flatten(
    tree: &mut TaffyTree<Paint>,
    key: NodeId,
    x: f32,
    y: f32,
    #[cfg(feature = "transforms")] parent: Option<usize>,
    #[cfg(feature = "forms")] pane: Option<usize>,
    page: &mut Page,
) -> Result<()> {
    let l = tree.layout(key).unwrap();
    let b = Box2::new(
        x + l.location.x,
        y + l.location.y,
        l.size.width,
        l.size.height,
    );
    #[cfg(not(feature = "forms"))]
    let pane = Option::<usize>::None;
    if pane.is_none() {
        page.height = page.height.max(b.y + b.h);
    }
    #[cfg(feature = "reactive")]
    let paint = tree.get_node_context(key).cloned().unwrap_or_default();
    #[cfg(not(feature = "reactive"))]
    let paint = tree
        .get_node_context_mut(key)
        .map(std::mem::take)
        .unwrap_or_default();
    #[cfg(feature = "forms")]
    let inside = page.flow.add(
        crate::forms::Target {
            node: paint.dom,
            row: paint.action.1.unwrap_or(0),
            parent: pane,
            rect: [b.x, b.y, b.w, b.h],
        },
        paint.overflow,
        paint.input != 0 || paint.action.0 != 0 || paint.native,
    );
    if let Some(t) = &paint.text {
        unsafe {
            t.SetMaxWidth(b.w.max(1.))?;
        }
    }
    #[cfg(feature = "reactive")]
    let clickable = paint.action.0 != 0 || paint.input != 0;
    #[cfg(not(feature = "reactive"))]
    let clickable = false;
    #[cfg(feature = "transforms")]
    let clickable = clickable || paint.effect.is_some();
    #[cfg(feature = "transforms")]
    let start = page.draw.len();
    #[cfg(feature = "motion-core")]
    let clickable = clickable || paint.node.is_some();
    #[cfg(feature = "forms")]
    let clickable = clickable || view_control(&paint);
    if clickable
        || paint.id.is_some()
        || paint.text.is_some()
        || paint.fill.is_some()
        || paint.stroke.is_some()
        || paint.bottom.is_some()
    {
        #[cfg(feature = "reactive")]
        let draws = std::rc::Rc::get_mut(&mut page.draw).unwrap();
        #[cfg(not(feature = "reactive"))]
        let draws = &mut page.draw;
        draws.push(Draw {
            #[cfg(feature = "forms")]
            pane,
            bounds: b,
            paint,
            #[cfg(feature = "transforms")]
            parent,
            #[cfg(feature = "transforms")]
            end: 0,
            #[cfg(feature = "transforms")]
            pose: Default::default(),
            #[cfg(feature = "transforms")]
            footprint: std::cell::Cell::new(Some(b)),
        });
    }
    #[cfg(feature = "transforms")]
    let here = page.draw.len() > start;
    #[cfg(feature = "transforms")]
    let parent = if here { Some(start) } else { parent };
    // Only contexts change during traversal. Read each child directly.
    for i in 0..tree.child_count(key) {
        let child = tree.get_child_id(key, i);
        flatten(
            tree,
            child,
            b.x,
            b.y,
            #[cfg(feature = "transforms")]
            parent,
            #[cfg(feature = "forms")]
            inside,
            page,
        )?;
    }
    #[cfg(feature = "transforms")]
    if here {
        let end = page.draw.len();
        std::rc::Rc::get_mut(&mut page.draw).unwrap()[start].end = end;
    }
    Ok(())
}

#[cfg(feature = "transforms")]
impl Draw {
    fn visual(&self) -> Option<Box2> {
        self.footprint.get()
    }
    fn contains(&self, x: f32, y: f32) -> bool {
        self.visual().is_some()
            && crate::transform::contains(self.pose.get().world, self.bounds, x, y)
    }
}
#[cfg(feature = "transforms")]
impl Viewer {
    pub fn with_transforms(mut self, specs: &'static [(usize, crate::transform::Spec)]) -> Self {
        self.effects = specs;
        self
    }
    fn uses_transforms(&self) -> bool {
        #[cfg(feature = "motion-core")]
        if self.timeline.is_some() {
            return true;
        }
        !self.effects.is_empty()
    }
    /// Bind IDs and classes to compact element indices once. Invalid bindings
    /// leave the existing timeline intact. A new timeline starts paused.
    #[cfg(feature = "motion-core")]
    pub fn set_timeline(
        &mut self,
        timeline: crate::motion::Timeline,
    ) -> std::result::Result<&mut crate::motion::Playback, String> {
        let root = self.doc.root(0);
        let playback = timeline.bind(root.subtree_len(), |index, selector| {
            if index == 0 {
                return false;
            }
            let n = root.at(index);
            if let Some(id) = selector.strip_prefix('#') {
                !id.is_empty() && n.attr("id") == Some(id)
            } else if let Some(class) = selector.strip_prefix('.') {
                n.attr("class")
                    .is_some_and(|list| list.split_ascii_whitespace().any(|v| v == class))
            } else {
                false
            }
        })?;
        let p = self.timeline.insert(playback);
        #[cfg(feature = "motion-scroll")]
        if let Some(trigger) = self.trigger {
            trigger.scrub(p, self.scroll);
        }
        Ok(p)
    }
    /// Drive the current timeline from the document scroll offset.
    /// Detaching leaves the clock paused at its current position.
    #[cfg(feature = "motion-scroll")]
    pub fn set_scroll_trigger(&mut self, trigger: Option<crate::motion::ScrollTrigger>) {
        self.trigger = trigger;
        if let (Some(t), Some(p)) = (trigger, &mut self.timeline) {
            t.scrub(p, self.scroll);
        }
    }
    #[cfg(feature = "motion-core")]
    pub fn timeline(&self) -> Option<&crate::motion::Playback> {
        self.timeline.as_ref()
    }
    #[cfg(feature = "motion-core")]
    pub fn timeline_mut(&mut self) -> Option<&mut crate::motion::Playback> {
        self.timeline.as_mut()
    }
    #[cfg(feature = "motion-core")]
    pub fn clear_timeline(&mut self) {
        self.timeline = None;
        self.invalidate();
    }
    fn position(&self, page: &Page) -> Option<Box2> {
        use crate::transform::{ID, project};
        let mut dirty: Option<Box2> = None;
        let mut active = (false, false);
        let time = self.motion.borrow().time;
        let mut opacity_end = 0;
        for (index, item) in page.draw.iter().enumerate() {
            let parent = item.parent.map_or(ID, |i| page.draw[i].pose.get().children);
            let old = item.pose.get();
            let mut pose = old;
            if let Some(spec) = item.paint.effect {
                let hover = self.hot.is_some_and(|i| index <= i && i < item.end);
                let (a, b) = spec.sample(&mut pose, item.bounds, parent, hover, self.wall, time);
                active.0 |= a;
                active.1 |= b;
            } else {
                pose.world = parent;
                pose.children = parent;
            }
            #[cfg(feature = "motion-core")]
            {
                if item.paint.effect.is_none() {
                    pose.opacity = 1.;
                }
                if let (Some(timeline), Some(node)) = (&self.timeline, item.paint.node) {
                    timeline.apply(node.get() as usize, item.bounds, &mut pose);
                }
            }
            item.pose.set(pose);
            // Descendants can extend outside the transformed parent. Include both
            // footprints, even for a pure rotation with an unchanged bounding box.
            if pose.opacity != old.opacity {
                opacity_end = opacity_end.max(item.end);
            }
            if pose.world != old.world || index < opacity_end {
                let old_rect = item.visual();
                if pose.world != old.world {
                    item.footprint.set(project(pose.world, item.bounds));
                }
                for mut b in [old_rect, item.visual()].into_iter().flatten() {
                    b.y -= self.scroll;
                    dirty = Some(dirty.map_or(b, |prev| prev.union(b)));
                }
            }
        }
        self.playing.set(active);
        dirty
    }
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
            #[cfg(feature = "forms")]
            flow: crate::forms::Flow::new(self.state.scroll_memory.clone()),
            height: h,
            bg: background(html)
                .or_else(|| background(body))
                .unwrap_or(0xffffff),
            #[cfg(feature = "reactive")]
            width: w,
            draw: Default::default(),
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
            && self.patch(&mut cache.tree, g, html, h)?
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
            #[cfg(feature = "reactive")]
            self.state.groups.borrow_mut().clear();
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
        flatten(
            &mut tree,
            root,
            0.,
            0.,
            #[cfg(feature = "transforms")]
            None,
            #[cfg(feature = "forms")]
            None,
            &mut page,
        )?;
        #[cfg(feature = "forms")]
        page.flow.finish();
        #[cfg(feature = "transforms")]
        self.position(&page);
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
        #[cfg(feature = "motion-scroll")]
        let old = self.scroll;
        self.scroll = (self.scroll - dy).clamp(0., (page.height - h).max(0.));
        #[cfg(feature = "motion-scroll")]
        if old != self.scroll
            && let (Some(t), Some(p)) = (self.trigger, &mut self.timeline)
        {
            t.scrub(p, self.scroll);
        }
    }
    fn paint(&self, g: &Graphics, page: &Page, h: f32) -> Result<()> {
        #[cfg(feature = "reactive")]
        self.draw_dirty(g, page, h, None);
        #[cfg(not(feature = "reactive"))]
        self.draw(g, page, h);
        g.end()
    }
}
impl Viewer {
    #[cfg(feature = "reactive")]
    fn reconcile(
        &self,
        tree: &mut TaffyTree<Paint>,
        g: &Graphics,
        html: Element,
        h: f32,
        slot: u16,
    ) -> Result<bool> {
        use std::collections::{BTreeMap, BTreeSet};
        fn reindex(tree: &mut TaffyTree<Paint>, node: NodeId, row: usize) {
            if let Some(p) = tree.get_node_context_mut(node)
                && p.action.1.is_some()
            {
                p.action.1 = Some(row);
            }
            for i in 0..tree.child_count(node) {
                reindex(tree, tree.get_child_id(node, i), row);
            }
        }
        fn remove(tree: &mut TaffyTree<Paint>, node: NodeId) {
            while tree.child_count(node) > 0 {
                remove(tree, tree.get_child_id(node, 0));
            }
            tree.remove(node).unwrap();
        }
        let rows = self.state.rows(slot);
        let mut groups = self.state.groups.borrow_mut();
        if groups.iter().filter(|group| group.slot == slot).count() != self.state.list_uses(slot)
            || rows.iter().map(|row| &row.0).collect::<BTreeSet<_>>().len() != rows.len()
        {
            return Ok(false);
        }
        for k in 0..groups.len() {
            let group = &groups[k];
            if group.slot != slot {
                continue;
            }
            let (parent, start, len) = (group.parent, group.start, group.rows.len());
            let mut children = tree.children(parent).unwrap();
            let mut old: BTreeMap<_, _> = group
                .rows
                .iter()
                .zip(&children[start..start + len])
                .map(|((key, label), &node)| (key, (label, node)))
                .collect();
            if old.len() != len {
                return Ok(false);
            }
            let mut next = Vec::with_capacity(rows.len());
            for (i, (key, label)) in rows.iter().enumerate() {
                if let Some(&(prior, node)) = old.get(key)
                    && prior == label
                {
                    old.remove(key);
                    reindex(tree, node, i);
                    next.push(node);
                } else {
                    let mut template = html.at(group.index);
                    template.row = Some((slot, i));
                    next.push(build(self, template, tree, g, h, group.depth)?);
                }
            }
            for (_, node) in old.into_values() {
                remove(tree, node);
            }
            children.splice(start..start + len, next);
            tree.set_children(parent, &children).unwrap();
            groups[k].rows = rows.to_vec();
            for (j, other) in groups.iter_mut().enumerate() {
                if other.parent == parent
                    && (other.start > start || (other.start == start && j > k))
                {
                    other.start = other.start - len + rows.len();
                }
            }
        }
        Ok(true)
    }
    // Only replace changed DirectWrite layouts. Taffy propagates dirtiness up
    // the affected paths and keeps cached measurements of unaffected siblings.
    #[cfg(feature = "reactive")]
    fn patch(
        &self,
        tree: &mut TaffyTree<Paint>,
        g: &Graphics,
        html: Element,
        h: f32,
    ) -> Result<bool> {
        let leaves = self.state.leaves.borrow();
        for (slot, dirty) in self.state.dirty.iter().enumerate() {
            if !dirty.get() {
                continue;
            }
            let slot = slot as u16;
            if self.state.uses(slot) == 0 {
                if !self.reconcile(tree, g, html, h, slot)? {
                    return Ok(false);
                }
                continue;
            }
            let mut patched = 0;
            for &(_, index, key) in leaves.iter().filter(|item| item.0 == slot) {
                let n = html.at(index);
                let mut runs = Runs::default();
                #[cfg(feature = "text-input")]
                if n.tag() == "input" && self.value(n).unwrap_or("").is_empty() {
                    return Ok(false);
                }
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
    pub fn focus_at(&mut self, page: &Page, x: f32, y: f32) {
        #[cfg(feature = "text-input")]
        let old = self.state.focus;
        self.state.focus = page
            .draw
            .iter()
            .rev()
            .find(|d| {
                #[cfg(feature = "forms")]
                if d.pane.is_some() {
                    return d.paint.input != 0 && d.inside(page, x, y + self.scroll);
                }
                #[cfg(feature = "transforms")]
                return d.paint.input != 0 && d.contains(x, y + self.scroll);
                #[cfg(not(feature = "transforms"))]
                {
                    d.paint.input != 0 && d.bounds.contains((x, y + self.scroll))
                }
            })
            .map_or(0, |d| d.paint.input);
        #[cfg(feature = "text-input")]
        {
            if self.state.focus == old {
                return;
            }
            let mut e = crate::edit::Edit::default();
            let value = self.state.input_value(self.state.focus);
            e.place(value, value.len(), false, false);
            self.state.editor.set(e);
        }
    }
    #[cfg(feature = "reactive")]
    pub fn focused(&self) -> u16 {
        self.state.focus
    }
    #[cfg(feature = "reactive")]
    pub fn event(&self, page: &Page, x: f32, y: f32) -> Option<super::Click> {
        page.draw.iter().rev().find_map(|draw| {
            let (handler, row) = draw.paint.action;
            #[cfg(feature = "forms")]
            if draw.pane.is_some() {
                if handler == 0 || !draw.inside(page, x, y + self.scroll) {
                    return None;
                }
                let mut bounds = draw.placed(page);
                bounds.y -= self.scroll;
                return Some(super::Click {
                    handler,
                    row,
                    x,
                    y,
                    bounds,
                });
            }
            #[cfg(feature = "transforms")]
            if handler == 0 || !draw.contains(x, y + self.scroll) {
                return None;
            }
            #[cfg(feature = "transforms")]
            let mut bounds = draw.visual()?;
            #[cfg(not(feature = "transforms"))]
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
    #[cfg(feature = "forms")]
    pub fn document_scroll(&self, page: &Page) -> (f32, f32) {
        (self.scroll, page.height)
    }
    pub fn bounds(&self, page: &Page, id: &str) -> Option<Box2> {
        page.draw
            .iter()
            .find(|d| d.paint.id.as_deref() == Some(id))
            .map(|d| {
                #[cfg(feature = "transforms")]
                let mut b = d.visual().unwrap_or_default();
                #[cfg(not(feature = "transforms"))]
                let mut b = d.bounds;
                #[cfg(feature = "forms")]
                if d.pane.is_some() {
                    b = d.placed(page);
                }
                b.y -= self.scroll;
                b
            })
    }
    pub fn hit<'a>(&self, page: &'a Page, x: f32, y: f32) -> Option<&'a str> {
        page.draw.iter().rev().find_map(|d| {
            #[cfg(feature = "transforms")]
            let inside = d.contains(x, y + self.scroll);
            #[cfg(not(feature = "transforms"))]
            let inside = d.bounds.contains((x, y + self.scroll));
            if inside { d.paint.id.as_deref() } else { None }
        })
    }
    #[cfg(all(feature = "animation", feature = "reactive"))]
    pub fn with_motion(mut self, tracks: &'static [crate::motion::Track]) -> Self {
        self.motion.get_mut().load(tracks);
        self
    }
    #[cfg(all(feature = "animation", feature = "reactive"))]
    pub fn hover(&mut self, page: &Page, x: f32, y: f32) -> bool {
        let hit = self.hit(page, x, y);
        let changed = self.motion.get_mut().hover(hit);
        #[cfg(feature = "transforms")]
        {
            let target = page
                .draw
                .iter()
                .rposition(|d| d.paint.effect.is_some() && d.contains(x, y + self.scroll));
            if self.hot != target {
                self.hot = target;
                return true;
            }
        }
        changed
    }
    #[cfg(all(feature = "animation", feature = "reactive"))]
    pub fn advance_motion(&mut self, elapsed: std::time::Duration, play: bool) {
        #[cfg(feature = "transforms")]
        {
            self.wall += elapsed.as_secs_f64();
        }
        #[cfg(feature = "motion-core")]
        if play && let Some(timeline) = &mut self.timeline {
            timeline.advance(elapsed);
        }
        self.motion.get_mut().advance(elapsed, play);
    }
    #[cfg(all(feature = "animation", feature = "reactive"))]
    pub fn restart_motion(&mut self) {
        self.motion.get_mut().time = 0.;
        #[cfg(feature = "motion-core")]
        if let Some(timeline) = &mut self.timeline {
            timeline.seek(0.);
        }
    }
    #[cfg(all(feature = "reactive", feature = "animation"))]
    pub fn motion_running(&self, play: bool) -> bool {
        #[cfg(feature = "transforms")]
        {
            let (a, b) = self.playing.get();
            if a || play && b {
                return true;
            }
        }
        #[cfg(feature = "motion-core")]
        if play && self.timeline.as_ref().is_some_and(|t| t.is_playing()) {
            return true;
        }
        self.motion.borrow().running(play)
    }
    #[cfg(all(feature = "animation", feature = "reactive"))]
    fn prepare_motion(&self, page: &Page) -> Option<Box2> {
        #[cfg(feature = "transforms")]
        let changed = self.position(page);
        let mut m = self.motion.borrow_mut();
        let time = m.time;
        #[cfg(not(feature = "transforms"))]
        let mut damage: Option<Box2> = None;
        #[cfg(feature = "transforms")]
        let mut damage = changed;
        for p in &mut m.players {
            let Some(item) = page
                .draw
                .iter()
                .find(|d| d.paint.id.as_deref() == Some(p.track.id))
            else {
                continue;
            };
            let paint = &item.paint;
            let (fill, stroke) = paint
                .highlight
                .filter(|_| self.selected == paint.id)
                .map_or((paint.fill, paint.stroke), |(f, s)| (f.or(paint.fill), s));
            p.update(
                page.width,
                match p.track.property {
                    0 => fill,
                    1 => stroke,
                    _ => Some(paint.radius as u32),
                },
                time,
            );
            if p.changed {
                #[cfg(feature = "transforms")]
                let mut b = item.visual().unwrap_or(item.bounds);
                #[cfg(not(feature = "transforms"))]
                let mut b = item.bounds;
                b.y -= self.scroll;
                damage = Some(damage.map_or(b, |d| d.union(b)));
            }
        }
        damage
    }
    pub fn draw(&self, g: &Graphics, page: &Page, h: f32) {
        #[cfg(all(feature = "reactive", feature = "animation"))]
        self.prepare_motion(page);
        g.begin(page.bg);
        self.draw_content(g, page, h, None);
    }
    #[cfg(feature = "reactive")]
    pub fn invalidate(&self) {
        self.previous.take();
    }
    /// Include the bounds of any changed custom overlays. None returned means full repaint.
    #[cfg(feature = "reactive")]
    pub fn draw_dirty(
        &self,
        g: &Graphics,
        page: &Page,
        h: f32,
        mut damage: Option<Box2>,
    ) -> Option<Box2> {
        #[cfg(feature = "forms")]
        if page.flow.nested() {
            self.draw(g, page, h);
            return None;
        }
        if !g.retained || !self.state.active() {
            self.draw(g, page, h);
            return None;
        }
        #[cfg(feature = "animation")]
        if let Some(b) = self.prepare_motion(page) {
            damage = Some(damage.map_or(b, |d| d.union(b)));
        }
        #[cfg(feature = "text-input")]
        if self.state.focus != 0
            && let Some(d) = page.draw.iter().find(|d| d.paint.input == self.state.focus)
        {
            let mut b = d.bounds;
            b.y -= self.scroll;
            damage = Some(damage.map_or(b, |prev| prev.union(b)));
        }
        let key = (
            g.generation,
            g.frame.get(),
            page.width,
            h,
            self.scroll,
            page.bg,
            self.state.focus,
        );
        let mut next = key;
        next.1 = next.1.wrapping_add(1);
        #[cfg(feature = "transforms")]
        {
            let mut previous = self.previous.borrow_mut();
            if let Some(old) = previous.as_mut()
                && old.key == key
                && old.selected == self.selected
                && std::rc::Rc::ptr_eq(&old.draw, &page.draw)
            {
                old.key = next;
                drop(previous);
                return self.repaint_region(g, page, h, damage);
            }
        }
        let old = self.previous.replace(Some(Frame {
            key: next,
            draw: page.draw.clone(),
            selected: self.selected.clone(),
        }));
        let Some(old) = old.filter(|prev| prev.key == key && prev.draw.len() == page.draw.len())
        else {
            self.draw(g, page, h);
            return None;
        };
        #[cfg(feature = "transforms")]
        if self.uses_transforms() && !std::rc::Rc::ptr_eq(&old.draw, &page.draw) {
            self.draw(g, page, h);
            return None;
        }
        for (a, b) in old.draw.iter().zip(page.draw.iter()) {
            if a.bounds != b.bounds {
                self.draw(g, page, h);
                return None;
            }
            if a.paint != b.paint
                || (old.selected != self.selected
                    && b.paint.id.is_some()
                    && (old.selected == b.paint.id || self.selected == b.paint.id))
            {
                #[cfg(feature = "transforms")]
                let mut area = b.visual().unwrap_or(b.bounds);
                #[cfg(not(feature = "transforms"))]
                let mut area = b.bounds;
                // A thick border or an overhanging glyph may extend beyond its CSS box.
                // Use the full reference renderer when the clip margin is insufficient.
                for paint in [&a.paint, &b.paint] {
                    if paint.line > 6.
                        || paint.text.as_ref().is_some_and(|layout| {
                            let Ok(over) = (unsafe { layout.GetOverhangMetrics() }) else {
                                return true;
                            };
                            [over.top, over.bottom, over.left, over.right]
                                .iter()
                                .any(|&v| v > 3.)
                        })
                    {
                        self.draw(g, page, h);
                        return None;
                    }
                }
                area.y -= self.scroll;
                damage = Some(damage.map_or(area, |d| d.union(area)));
            }
        }
        self.repaint_region(g, page, h, damage)
    }
    #[cfg(feature = "reactive")]
    fn repaint_region(
        &self,
        g: &Graphics,
        page: &Page,
        h: f32,
        damage: Option<Box2>,
    ) -> Option<Box2> {
        let clip = damage
            .map(|b| {
                Box2::new(
                    b.x.floor() - 4.,
                    b.y.floor() - 4.,
                    b.w.ceil() + 9.,
                    b.h.ceil() + 9.,
                )
            })
            .unwrap_or_default();
        g.begin_region(page.bg, clip);
        if damage.is_some() {
            self.draw_content(g, page, h, Some(clip));
        }
        Some(clip)
    }
    fn draw_content(&self, g: &Graphics, page: &Page, h: f32, clip: Option<Box2>) {
        #[cfg(feature = "transforms")]
        if self.uses_transforms() {
            let mut layers = [0usize; 130];
            let mut depth = 0;
            for (i, draw) in page.draw.iter().enumerate() {
                while depth > 0 && layers[depth - 1] == i {
                    g.pop_alpha();
                    depth -= 1;
                }
                let pose = draw.pose.get();
                let p = &draw.paint;
                let single = p.id.is_none()
                    && p.input == 0
                    && p.stroke.is_none()
                    && p.text.is_none()
                    && p.bottom.is_none()
                    && draw.end == i + 1;
                if pose.opacity < 1. && !single {
                    g.push_alpha(pose.opacity);
                    layers[depth] = draw.end;
                    depth += 1;
                }
                let Some(mut view) = draw.visual() else {
                    continue;
                };
                view.y -= self.scroll;
                if view.y > h || view.y + view.h < 0. || clip.is_some_and(|c| !view.intersects(c)) {
                    continue;
                }
                let b = draw.bounds;
                let m = pose.world * windows_numerics::Matrix4x4::translation(0., -self.scroll, 0.);
                if single {
                    if let Some(fill) = p.fill {
                        g.transformed(m, b, |ctx| {
                            ctx.translucent_panel(b, p.radius, fill, pose.opacity)
                        });
                    }
                } else {
                    g.transformed(m, b, |ctx| self.paint_one(ctx, b, p));
                }
            }
            for _ in 0..depth {
                g.pop_alpha();
            }
            return;
        }
        for draw in page.draw.iter() {
            let mut b = draw.bounds;
            #[cfg(feature = "forms")]
            if draw.pane.is_some() {
                let (_, c) = page.flow.geometry(draw.pane, [0.; 4], self.scroll);
                b = draw.placed(page);
                b.y -= self.scroll;
                let clip = Box2::new(c[0], c[1], c[2], c[3]);
                if clip.intersects(b) {
                    g.input_clip(clip, || self.paint_one(g, b, &draw.paint));
                }
                continue;
            }
            b.y -= self.scroll;
            if b.y > h || b.y + b.h < 0. {
                continue;
            }
            let p = &draw.paint;
            if p.text.is_none() && p.line <= 1. && clip.is_some_and(|clip| !clip.intersects(b)) {
                continue;
            }
            self.paint_one(g, b, p);
        }
    }
    fn paint_one(&self, g: &Graphics, b: Box2, p: &Paint) {
        if let Some(text) = &p.text {
            #[cfg(feature = "text-input")]
            if p.editor != 0 {
                self.draw_editor(g, b, text, p.editor);
                return;
            }
            g.draw_paragraph(b.x, b.y, text);
            return;
        }
        let (fill, stroke) = (p.fill, p.stroke);
        #[cfg(feature = "reactive")]
        let (fill, stroke) = match p.highlight {
            Some((f, s)) if p.id == self.selected => (f.or(fill), s),
            _ => (fill, stroke),
        };
        #[cfg(feature = "reactive")]
        if p.input != 0 && p.input == self.state.focus {
            g.panel(b, p.radius, fill, Some(0x148064), 1.);
            return;
        }
        let radius = p.radius;
        #[cfg(all(feature = "animation", feature = "reactive"))]
        let (fill, stroke, radius) = {
            let (mut f, mut s, mut r) = (fill, stroke, radius);
            if let Some(id) = &p.id {
                for player in &self.motion.borrow().players {
                    if player.track.id == id
                        && let Some(value) = player.output
                    {
                        match player.track.property {
                            0 => f = Some(value),
                            1 => s = Some(value),
                            _ => r = value as f32,
                        }
                    }
                }
            }
            (f, s, r)
        };
        g.panel(b, radius, fill, stroke, p.line);
        if let Some((size, c)) = p.bottom {
            g.rect(Box2::new(b.x, b.y + b.h - size, b.w, size), 0., c, None);
        }
    }
}

#[cfg(feature = "text-input")]
impl Viewer {
    pub fn edit_character(&mut self, text: &mut String, c: char) -> bool {
        self.state.editor.get_mut().insert(text, c)
    }
    pub fn input_nav(&mut self, key: &str, shift: bool) -> bool {
        if self.state.focus == 0 {
            return false;
        }
        let mut edit = self.state.editor.get();
        let changed = edit.navigate(self.state.input_value(self.state.focus), key, shift);
        self.state.editor.set(edit);
        changed
    }
    pub fn input_blink(&mut self, blur: bool) -> bool {
        if self.state.focus == 0 {
            return false;
        }
        if blur {
            self.state.focus = 0;
            return true;
        }
        let e = self.state.editor.get_mut();
        if e.anchor != e.head {
            return false;
        }
        e.visible = !e.visible;
        true
    }
    pub fn input_pointer(&mut self, page: &Page, x: f32, drag: bool, word: bool) -> bool {
        let id = self.state.focus;
        if id == 0 {
            return false;
        }
        let Some(d) = page.draw.iter().find(|d| d.paint.editor == id) else {
            return false;
        };
        let Some(layout) = &d.paint.text else {
            return false;
        };
        let mut e = self.state.editor.get();
        let value = self.state.input_value(id);
        let mut hit = DWRITE_HIT_TEST_METRICS::default();
        let mut trailing = Default::default();
        let mut inside = Default::default();
        if unsafe {
            layout.HitTestPoint(
                x - d.bounds.x + e.offset,
                1.,
                &mut trailing,
                &mut inside,
                &mut hit,
            )
        }
        .is_err()
        {
            return false;
        }
        let mut units = hit.textPosition
            + if trailing.as_bool() && !word {
                hit.length
            } else {
                0
            };
        let pos = value
            .char_indices()
            .find(|(_, c)| {
                let len = c.len_utf16() as u32;
                if units < len {
                    return true;
                }
                units -= len;
                false
            })
            .map_or(value.len(), |(i, _)| i);
        e.place(value, pos, drag, word);
        self.state.editor.set(e);
        true
    }
    fn draw_editor(&self, g: &Graphics, b: Box2, layout: &IDWriteTextLayout, id: u16) {
        g.input_clip(b, || {
            if id != self.state.focus {
                g.draw_paragraph(b.x, b.y, layout);
                return;
            }
            let mut e = self.state.editor.get();
            let value = self.state.input_value(id);
            e.clamp(value);
            let x_at = |pos: usize| {
                let mut x = 0.;
                let mut y = 0.;
                let mut m = DWRITE_HIT_TEST_METRICS::default();
                let units = value[..pos].encode_utf16().count() as u32;
                unsafe {
                    let _ = layout.HitTestTextPosition(units, false, &mut x, &mut y, &mut m);
                }
                x
            };
            let x = x_at(e.head);
            e.reveal(x, b.w);
            self.state.editor.set(e);
            let left = b.x - e.offset;
            if e.head != e.anchor {
                let a = x_at(e.anchor);
                g.rect(
                    Box2::new(left + x.min(a), b.y, (x - a).abs(), b.h),
                    0.,
                    0x86bdf6,
                    None,
                );
            }
            g.draw_paragraph(left, b.y, layout);
            if e.head == e.anchor && e.visible {
                g.rect(
                    Box2::new((left + x).round(), b.y, 1.5, b.h),
                    0.,
                    0x168bd6,
                    None,
                );
            }
        });
    }
}

#[cfg(feature = "forms")]
impl Draw {
    fn placed(&self, page: &Page) -> Box2 {
        let b = self.bounds;
        let (v, _) = page.flow.geometry(self.pane, [b.x, b.y, b.w, b.h], 0.);
        Box2::new(v[0], v[1], v[2], v[3])
    }
    fn inside(&self, page: &Page, x: f32, y: f32) -> bool {
        let (_, c) = page.flow.geometry(self.pane, [0.; 4], 0.);
        crate::forms::contains(c, x, y) && self.placed(page).contains((x, y))
    }
}
