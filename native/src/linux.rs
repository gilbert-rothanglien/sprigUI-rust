//! Linux starter backend. The same generated tables and Taffy style adapter
//! feed a GTK drawing area. Layout is reused between model changes.
use crate::style;
use gtk::{cairo, gdk, glib::Propagation, prelude::*};
use std::{cell::RefCell, rc::Rc};
use taffy::prelude::*;

pub mod viewer {
    use super::*;
    pub struct Tables {
        pub strings: &'static [&'static str],
        pub nodes: &'static [[u16; 5]],
        pub maps: &'static [&'static [(u16, u16)]],
        pub widths: &'static [(u32, &'static [u16])],
    }
    impl Tables {
        pub(super) fn get(&self, map: u16, key: &str) -> &'static str {
            self.maps[map as usize]
                .iter()
                .find(|(k, _)| self.strings[*k as usize] == key)
                .map_or("", |(_, v)| self.strings[*v as usize])
        }
    }
    #[derive(Clone, Copy)]
    pub struct Text(pub u16);
    #[derive(Clone, Copy)]
    pub struct Flag(pub u16);
    #[derive(Clone, Copy)]
    pub struct List(pub u16);
    #[derive(Default)]
    pub(super) enum Value {
        #[default]
        Empty,
        Text(String),
        Flag(bool),
        List(Vec<(String, String)>),
    }
    pub struct Viewer {
        pub(super) tables: Tables,
        pub(super) plan: &'static [[u16; 5]],
        pub(super) slots: Vec<Value>,
        pub(super) focus: u16,
        pub(super) editor: std::cell::Cell<crate::edit::Edit>,
        dirty: bool,
    }
    pub struct Click {
        pub handler: u16,
        pub row: Option<usize>,
        pub x: f32,
        pub y: f32,
        pub bounds: Bounds,
    }
    pub fn edit_text(text: &mut String, c: char) -> bool {
        match c {
            '\u{8}' => text.pop().is_some(),
            c if !c.is_control() => {
                text.push(c);
                true
            }
            _ => false,
        }
    }
    pub trait Application: 'static {
        type Page;
        #[cfg(feature = "forms")]
        crate::forms::hooks!();
        fn ui(&self) -> &Viewer;
        fn sync(&mut self) -> bool;
        fn focus_at(&mut self, page: &Self::Page, x: f32, y: f32);
        fn click(&mut self, page: &Self::Page, x: f32, y: f32);
        fn input_pointer(&mut self, _: &Self::Page, _: f32, _: bool, _: bool) -> bool {
            false
        }
        fn input_blink(&mut self, _: bool) -> bool {
            false
        }
        fn editor_focused(&self) -> bool {
            false
        }
        fn clipboard(&mut self, _paste: Option<&str>) -> Option<String> {
            None
        }
        fn input_nav(&mut self, _: &str, _: bool) -> bool {
            false
        }
        fn character(&mut self, _: char) -> bool {
            false
        }
        fn image(&self) -> Option<(&str, u32, u32, &[u8])> {
            None
        }
    }
    impl Viewer {
        pub fn compiled(tables: Tables, plan: &'static [[u16; 5]], uses: &[u16]) -> Self {
            Self {
                tables,
                plan,
                slots: (0..uses.len()).map(|_| Value::Empty).collect(),
                focus: 0,
                editor: Default::default(),
                dirty: true,
            }
        }
        pub fn sync_text(&mut self, id: Text, value: &str) {
            let slot = &mut self.slots[id.0 as usize];
            if !matches!(slot,Value::Text(t) if t==value) {
                *slot = Value::Text(value.into());
                self.dirty = true;
            }
        }
        pub fn sync_flag(&mut self, id: Flag, value: &bool) {
            let slot = &mut self.slots[id.0 as usize];
            if !matches!(slot,Value::Flag(t) if t==value) {
                *slot = Value::Flag(*value);
                self.dirty = true;
            }
        }
        pub fn sync_list(&mut self, id: List, value: &[(String, String)]) {
            let slot = &mut self.slots[id.0 as usize];
            if !matches!(slot,Value::List(t) if t==value) {
                *slot = Value::List(value.to_vec());
                self.dirty = true;
            }
        }
        pub fn needs_layout(&mut self) -> bool {
            std::mem::take(&mut self.dirty)
        }
        pub fn focused(&self) -> u16 {
            self.focus
        }
        pub fn focus_at(&mut self, page: &Page, x: f32, y: f32) {
            let next = page.hit(x, y).map_or(0, |e| e.input);
            if self.focus != next {
                self.focus = next;
                self.editor.set(Default::default());
            }
        }
        pub(super) fn value(&self) -> &str {
            match self.slots.get(self.focus as usize) {
                Some(Value::Text(s)) => s,
                _ => "",
            }
        }
        pub fn edit_clipboard(&mut self, text: &mut String, paste: Option<&str>) -> Option<String> {
            self.editor.get_mut().clipboard(text, paste)
        }
        pub fn edit_character(&mut self, text: &mut String, c: char) -> bool {
            self.editor.get_mut().insert(text, c)
        }
        pub fn input_nav(&mut self, key: &str, shift: bool) -> bool {
            if self.focus == 0 {
                return false;
            }
            let mut e = self.editor.get();
            let changed = e.navigate(self.value(), key, shift);
            self.editor.set(e);
            changed
        }
        pub fn input_blink(&mut self, blur: bool) -> bool {
            if self.focus == 0 {
                return false;
            }
            if blur {
                self.focus = 0;
                return true;
            }
            let e = self.editor.get_mut();
            if e.anchor != e.head {
                return false;
            }
            e.visible = !e.visible;
            true
        }
        pub fn input_pointer(&mut self, page: &Page, x: f32, drag: bool, word: bool) -> bool {
            if self.focus == 0 {
                return false;
            }
            let Some(item) = page.items.iter().find(|i| i.input == self.focus) else {
                return false;
            };
            let Some(font) = &item.input_font else {
                return false;
            };
            let text = self.value();
            let mut edit = self.editor.get();
            let x = (x - item.rect.x - item.text_origin.0 + edit.offset) as f64;
            let (mut lo, mut hi) = (0, text.len());
            while lo < hi {
                let mid = text.floor_char_boundary(lo + (hi - lo) / 2);
                let end = text.ceil_char_boundary(mid + 1);
                let right = font.text_extents(&text[..end]).x_advance();
                let cut = if word {
                    right
                } else {
                    (font.text_extents(&text[..mid]).x_advance() + right) * 0.5
                };
                if x < cut {
                    hi = mid;
                } else {
                    lo = end;
                }
            }
            edit.place(text, lo, drag, word);
            self.editor.set(edit);
            true
        }
        #[cfg(feature = "forms")]
        pub fn document_scroll(&self, page: &Page) -> (f32, f32) {
            (page.scroll, page.height)
        }
        #[cfg(feature = "forms")]
        pub fn bounds(&self, page: &Page, id: &str) -> Option<Bounds> {
            page.items.iter().find(|e| e.id == id).map(|e| {
                let mut b = e.rect;
                b.y -= page.scroll;
                b
            })
        }
        pub fn event(&self, page: &Page, x: f32, y: f32) -> Option<Click> {
            let item = page.hit(x, y)?;
            (item.handler != 0).then_some(Click {
                handler: item.handler,
                row: item.row,
                x,
                y,
                bounds: item.rect,
            })
        }
    }
    #[derive(Default, Copy, Clone)]
    pub struct Bounds {
        pub x: f32,
        pub y: f32,
        pub w: f32,
        pub h: f32,
    }
    #[derive(Default)]
    pub struct Page {
        #[cfg(feature = "forms")]
        pub flow: crate::forms::Flow,
        pub(super) items: Vec<Item>,
        pub(super) width: i32,
        pub(super) height: f32,
        pub(super) scroll: f32,
    }
    impl Page {
        fn hit(&self, x: f32, y: f32) -> Option<&Item> {
            self.items.iter().rev().find(|e| {
                let b = e.rect;
                #[cfg(feature = "forms")]
                let b = {
                    let (v, c) = self.flow.geometry(e.pane, [b.x, b.y, b.w, b.h], 0.);
                    if !crate::forms::contains(c, x, y) {
                        return false;
                    }
                    Bounds {
                        x: v[0],
                        y: v[1],
                        w: v[2],
                        h: v[3],
                    }
                };
                (e.handler != 0 || e.input != 0)
                    && x >= b.x
                    && x < b.x + b.w
                    && y >= b.y
                    && y < b.y + b.h
            })
        }
    }
}
use viewer::*;
#[cfg(feature = "forms")]
#[path = "gtk_forms.rs"]
mod widgets;

struct Item {
    #[cfg(feature = "forms")]
    dom: usize,
    #[cfg(feature = "forms")]
    pane: Option<usize>,
    #[cfg(feature = "forms")]
    inside: Option<usize>,
    id: &'static str,
    handler: u16,
    input: u16,
    input_font: Option<cairo::ScaledFont>,
    row: Option<usize>,
    rect: Bounds,
    label: String,
    size: f32,
    bold: bool,
    center: bool,
    background: Option<u32>,
    radius: f32,
    color: u32,
    node: NodeId,
    parent: Option<usize>,
    text_origin: (f32, f32),
}
fn rgb(value: &str) -> Option<u32> {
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
fn source(ctx: &cairo::Context, c: u32) {
    ctx.set_source_rgb(
        ((c >> 16) & 255) as f64 / 255.,
        ((c >> 8) & 255) as f64 / 255.,
        (c & 255) as f64 / 255.,
    );
}
fn font(ctx: &cairo::Context, bold: bool, size: f32) {
    ctx.select_font_face(
        "Sans",
        cairo::FontSlant::Normal,
        if bold {
            cairo::FontWeight::Bold
        } else {
            cairo::FontWeight::Normal
        },
    );
    ctx.set_font_size(size as f64);
}
struct LayoutBuilder<'a> {
    ctx: &'a cairo::Context,
    ui: &'a Viewer,
    styles: &'static [u16],
    tree: TaffyTree<Size<f32>>,
    items: Vec<Item>,
}
impl LayoutBuilder<'_> {
    fn add(
        &mut self,
        i: usize,
        parent: Option<usize>,
        row: Option<(usize, &str)>,
    ) -> Result<Option<NodeId>, Box<dyn std::error::Error>> {
        let t = &self.ui.tables;
        let [_, end, tag, _, attrs] = t.nodes[i];
        let tag = t.strings[tag as usize];
        let [slot, visible, _, handler, flags] = self.ui.plan[i];
        let attr = |k| t.get(attrs, k);
        let css = |k: &str| t.get(self.styles[i], k);
        if css("display") == "none"
            || (tag == "input" && attr("type") == "hidden")
            || t.maps[attrs as usize]
                .iter()
                .any(|&(k, _)| t.strings[k as usize] == "hidden")
            || (visible != 0 && !matches!(self.ui.slots[visible as usize], Value::Flag(true)))
        {
            return Ok(None);
        }
        let mut st = style::layout(css);
        let mut label = if slot == u16::MAX {
            row.map_or("", |(_, text)| text).to_string()
        } else if let Value::Text(s) = &self.ui.slots[slot as usize] {
            s.clone()
        } else {
            String::new()
        };
        let mut children = Vec::new();
        let native = flags & 8 != 0;
        if native && css("height").is_empty() {
            st.size.height = length(if tag == "textarea" { 112. } else { 40. });
        }
        let mut j = if native { end as usize } else { i + 1 };
        while j < end as usize {
            let n = t.nodes[j];
            if n[2] == 0 {
                if slot == 0 {
                    label.push_str(t.strings[n[3] as usize].trim());
                }
            } else {
                children.push(j);
            }
            j = n[1] as usize;
        }
        if tag == "img" && label.is_empty() {
            label.push_str(attr("alt"));
        }
        if !native && tag == "input" && slot == 0 && attr("type") != "password" {
            label.push_str(attr("value"));
        }
        if !native && tag == "input" && label.is_empty() {
            label = attr("placeholder").into()
        }
        let bold = tag == "h1" || matches!(css("font-weight"), "bold" | "600" | "700" | "800");
        let size = style::number(css("font-size")).clamp(0., 512.);
        let size = if size > 0. { size } else { 16. };
        let text = if !label.is_empty() || tag == "input" {
            font(self.ctx, bold, size);
            Some(Size {
                width: self.ctx.text_extents(&label)?.x_advance().ceil() as f32,
                height: (size * 1.35).ceil(),
            })
        } else {
            None
        };
        if parent.is_none() {
            st.size.width = percent(1.)
        }
        let node = if let Some(size) = text {
            self.tree.new_leaf_with_context(st, size)?
        } else {
            self.tree.new_leaf(st)?
        };
        let idx = self.items.len();
        self.items.push(Item {
            #[cfg(feature = "forms")]
            dom: i,
            #[cfg(feature = "forms")]
            pane: None,
            #[cfg(feature = "forms")]
            inside: None,
            id: attr("id"),
            handler,
            input_font: (flags & 4 != 0).then(|| self.ctx.scaled_font()),
            input: if flags & 4 != 0 { slot } else { 0 },
            row: row.map(|r| r.0),
            rect: Bounds::default(),
            label,
            size,
            bold,
            center: tag == "button" || css("text-align") == "center",
            radius: style::number(css("border-radius")),
            background: rgb(css("background-color")).or_else(|| rgb(css("background"))),
            color: rgb(css("color")).unwrap_or(0x202530),
            node,
            parent,
            text_origin: (0., 0.),
        });
        for j in children {
            let list = self.ui.plan[j][2];
            if list == 0 {
                if let Some(child) = self.add(j, Some(idx), row)? {
                    self.tree.add_child(node, child)?;
                }
            } else if let Value::List(entries) = &self.ui.slots[list as usize] {
                for (index, (_, value)) in entries.iter().enumerate() {
                    if let Some(child) = self.add(j, Some(idx), Some((index, value)))? {
                        self.tree.add_child(node, child)?;
                    }
                }
            }
        }
        Ok(Some(node))
    }
}

impl Page {
    fn layout(
        &mut self,
        ui: &Viewer,
        ctx: &cairo::Context,
        width: i32,
    ) -> Result<(), Box<dyn std::error::Error>> {
        let t = &ui.tables;
        let variant = t
            .widths
            .partition_point(|(start, _)| *start <= width as u32)
            - 1;
        let mut b = LayoutBuilder {
            ctx,
            ui,
            styles: t.widths[variant].1,
            tree: TaffyTree::new(),
            items: vec![],
        };
        let body = t
            .nodes
            .iter()
            .position(|n| t.strings[n[2] as usize] == "body")
            .ok_or("missing body")?;
        self.width = width;
        #[cfg(feature = "forms")]
        {
            self.flow = crate::forms::Flow::new(self.flow.memory.clone());
        }
        let Some(root) = b.add(body, None, None)? else {
            self.items.clear();
            self.height = 0.;
            return Ok(());
        };
        b.tree.compute_layout_with_measure(
            root,
            Size {
                width: length(width as f32),
                height: AvailableSpace::MaxContent,
            },
            |inputs, _, ctx, style| {
                taffy::compute_leaf_layout(
                    inputs,
                    style,
                    |_, _| 0.,
                    |_, _| ctx.copied().unwrap_or(Size::ZERO),
                )
            },
        )?;
        self.height = b.tree.layout(root)?.size.height;
        for i in 0..b.items.len() {
            let p = b.items[i]
                .parent
                .map(|i| b.items[i].rect)
                .unwrap_or_default();
            #[cfg(feature = "forms")]
            let pane = b.items[i].parent.and_then(|j| b.items[j].inside);
            let item = &mut b.items[i];
            let l = b.tree.layout(item.node)?;
            item.rect = Bounds {
                x: p.x + l.location.x,
                y: p.y + l.location.y,
                w: l.size.width,
                h: l.size.height,
            };
            #[cfg(feature = "forms")]
            {
                item.pane = pane;
                let css = |name| t.get(b.styles[item.dom], name);
                let r = item.rect;
                item.inside = self.flow.add(
                    crate::forms::Target {
                        node: item.dom,
                        row: item.row.unwrap_or(0),
                        parent: pane,
                        rect: [r.x, r.y, r.w, r.h],
                    },
                    crate::forms::Overflow::parse(css("overflow-y"), css("overflow")),
                    item.handler != 0 || item.input != 0 || ui.plan[item.dom][4] & 8 != 0,
                );
            }
            item.text_origin = (l.padding.left, l.padding.top);
        }
        #[cfg(feature = "forms")]
        self.flow.finish();
        self.items = b.items;
        Ok(())
    }
    fn paint(
        &mut self,
        ctx: &cairo::Context,
        height: f32,
        ui: &Viewer,
        image: Option<(&str, u32, u32, &[u8])>,
    ) -> Result<(), cairo::Error> {
        self.scroll = self.scroll.clamp(0., (self.height - height).max(0.));
        source(
            ctx,
            self.items
                .first()
                .and_then(|v| v.background)
                .unwrap_or(0xffffff),
        );
        ctx.paint()?;
        ctx.translate(0., -f64::from(self.scroll));
        for e in &self.items {
            let b = e.rect;
            #[cfg(feature = "forms")]
            let (b, clip) = {
                let (v, c) = self.flow.geometry(e.pane, [b.x, b.y, b.w, b.h], 0.);
                (
                    Bounds {
                        x: v[0],
                        y: v[1],
                        w: v[2],
                        h: v[3],
                    },
                    c,
                )
            };
            if b.y + b.h < self.scroll || b.y > self.scroll + height || b.w <= 0. || b.h <= 0. {
                continue;
            }
            let (x, y, w, h) = (b.x as f64, b.y as f64, b.w as f64, b.h as f64);
            #[cfg(feature = "forms")]
            if e.pane.is_some() {
                ctx.save()?;
                ctx.new_path();
                ctx.rectangle(
                    clip[0] as f64,
                    clip[1] as f64,
                    clip[2] as f64,
                    clip[3] as f64,
                );
                ctx.clip();
            }
            if let Some(c) = e.background {
                source(ctx, c);
                // show_text leaves a current point. Never connect it to the next arc.
                ctx.new_path();
                let r = (e.radius as f64).clamp(0., w.min(h) * 0.5);
                let q = std::f64::consts::FRAC_PI_2;
                for (n, (cx, cy)) in [
                    (x + w - r, y + r),
                    (x + w - r, y + h - r),
                    (x + r, y + h - r),
                    (x + r, y + r),
                ]
                .into_iter()
                .enumerate()
                {
                    ctx.arc(cx, cy, r, (n as f64 - 1.) * q, n as f64 * q);
                }
                ctx.close_path();
                ctx.fill()?;
            }
            if let Some((id, iw, ih, data)) = image
                && e.id == id
            {
                let surface = cairo::ImageSurface::create_for_data(
                    data.to_vec(),
                    cairo::Format::ARgb32,
                    iw as i32,
                    ih as i32,
                    iw as i32 * 4,
                )?;
                ctx.save()?;
                // Match the Windows preview's centered contain fit.
                let scale = (w / iw as f64).min(h / ih as f64);
                let left = x + (w - iw as f64 * scale) * 0.5;
                let top = y + (h - ih as f64 * scale) * 0.5;
                ctx.translate(left.round(), top.round());
                ctx.scale(scale, scale);
                ctx.set_source_surface(&surface, 0., 0.)?;
                ctx.paint()?;
                ctx.restore()?;
            }
            if e.input != 0 {
                ctx.save()?;
                font(ctx, e.bold, e.size);
                let left = x + e.text_origin.0 as f64;
                let top = y + e.text_origin.1 as f64;
                let width = (w - 2. * e.text_origin.0 as f64).max(1.);
                let height = f64::from(e.size) * 1.25;
                ctx.new_path();
                ctx.rectangle(left, y, width, h);
                ctx.clip();
                let mut offset = 0.;
                let mut caret = None;
                if ui.focus == e.input {
                    let mut edit = ui.editor.get();
                    let value = ui.value();
                    edit.clamp(value);
                    let head = ctx.text_extents(&value[..edit.head])?.x_advance();
                    edit.reveal(head as f32, width as f32);
                    ui.editor.set(edit);
                    offset = f64::from(edit.offset);
                    if edit.anchor != edit.head {
                        let anchor = ctx.text_extents(&value[..edit.anchor])?.x_advance();
                        source(ctx, 0x86bdf6);
                        ctx.rectangle(
                            left + anchor.min(head) - offset,
                            top,
                            (anchor - head).abs(),
                            height,
                        );
                        ctx.fill()?;
                    } else if edit.visible {
                        caret = Some(left + head - offset);
                    }
                }
                source(ctx, e.color);
                ctx.move_to(left - offset, top + f64::from(e.size));
                ctx.show_text(&e.label)?;
                if let Some(cx) = caret {
                    source(ctx, 0x168bd6);
                    ctx.rectangle(cx, top, 1.5, height);
                    ctx.fill()?;
                }
                ctx.restore()?;
                #[cfg(feature = "forms")]
                if e.pane.is_some() {
                    ctx.restore()?;
                }
                continue;
            }
            if !e.label.is_empty() {
                source(ctx, e.color);
                font(ctx, e.bold, e.size);
                let left = if e.center {
                    (w - ctx.text_extents(&e.label)?.x_advance()) / 2.
                } else {
                    e.text_origin.0 as f64
                };
                ctx.move_to(x + left, y + f64::from(e.text_origin.1 + e.size));
                ctx.show_text(&e.label)?;
            }
            #[cfg(feature = "forms")]
            if e.pane.is_some() {
                ctx.restore()?;
            }
        }
        Ok(())
    }
}

pub fn run_linux<A: Application<Page = Page>>(
    app: A,
    title: &str,
) -> Result<(), Box<dyn std::error::Error>> {
    gtk::init()?;
    let window = gtk::Window::new(gtk::WindowType::Toplevel);
    window.set_title(title);
    window.set_default_size(1040, 700);
    let area = gtk::DrawingArea::new();
    area.add_events(
        gdk::EventMask::BUTTON_PRESS_MASK
            | gdk::EventMask::BUTTON1_MOTION_MASK
            | gdk::EventMask::SCROLL_MASK,
    );
    let shared = Rc::new(RefCell::new((app, Page::default())));
    #[cfg(feature = "forms")]
    let widgets = widgets::mount(&window, &area, &shared);
    let state = shared.clone();
    let failure = Rc::new(RefCell::new(None));
    let draw_failure = failure.clone();
    area.connect_draw(move |w, ctx| {
        let (app, page) = &mut *state.borrow_mut();
        let result = (|| -> Result<(), Box<dyn std::error::Error>> {
            if app.sync() || page.width != w.allocated_width() {
                page.layout(app.ui(), ctx, w.allocated_width())?;
            }
            page.paint(ctx, w.allocated_height() as f32, app.ui(), app.image())?;
            #[cfg(feature = "forms")]
            widgets.draw(app, page, ctx, w.allocated_height())?;
            Ok(())
        })();
        if let Err(e) = result {
            *draw_failure.borrow_mut() = Some(e);
            gtk::main_quit();
        }
        Propagation::Stop
    });
    let state = shared.clone();
    let timer = Rc::new(RefCell::new(None::<gtk::glib::SourceId>));
    let blink = timer.clone();
    area.connect_button_press_event(move |w, ev| {
        if ev.button() == 1 {
            let (app, page) = &mut *state.borrow_mut();
            let (x, y) = ev.position();
            let (x, y) = (x as f32, y as f32 + page.scroll);
            app.focus_at(page, x, y);
            if let Some(old) = blink.borrow_mut().take() {
                old.remove();
            }
            if app.input_pointer(
                page,
                x,
                false,
                ev.event_type() == gdk::EventType::DoubleButtonPress,
            ) {
                let state = state.clone();
                let area = w.downgrade();
                blink.replace(Some(gtk::glib::timeout_add_local(
                    std::time::Duration::from_millis(500),
                    move || {
                        if let Some(w) = area.upgrade()
                            && state.borrow_mut().0.input_blink(false)
                        {
                            w.queue_draw();
                        }
                        gtk::glib::ControlFlow::Continue
                    },
                )));
            }
            if ev.event_type() == gdk::EventType::ButtonPress {
                app.click(page, x, y);
            }
            w.queue_draw();
        }
        Propagation::Stop
    });
    let state = shared.clone();
    area.connect_motion_notify_event(move |w, ev| {
        let (app, page) = &mut *state.borrow_mut();
        if ev.state().contains(gdk::ModifierType::BUTTON1_MASK)
            && app.input_pointer(page, ev.position().0 as f32, true, false)
        {
            w.queue_draw();
        }
        Propagation::Proceed
    });
    let state = shared.clone();
    let blur = timer.clone();
    window.connect_focus_out_event(move |w, _| {
        if let Some(old) = blur.borrow_mut().take() {
            old.remove();
        }
        if state.borrow_mut().0.input_blink(true) {
            w.queue_draw();
        }
        Propagation::Proceed
    });
    let state = shared.clone();
    area.connect_scroll_event(move |w, ev| {
        let delta = match ev.direction() {
            gdk::ScrollDirection::Up => -48.,
            gdk::ScrollDirection::Down => 48.,
            _ => ev.delta().1 as f32 * 48.,
        };
        let mut state = state.borrow_mut();
        #[cfg(feature = "forms")]
        if state.1.flow.wheel(
            ev.position().0 as f32,
            ev.position().1 as f32 + state.1.scroll,
            delta,
        ) {
            w.queue_draw();
            return Propagation::Stop;
        }
        state.1.scroll += delta;
        w.queue_draw();
        Propagation::Stop
    });
    window.connect_key_press_event(move |w, ev| {
        use gdk::keys::constants as k;
        let key = ev.keyval();
        let mut state = shared.borrow_mut();
        let shift = ev.state().contains(gdk::ModifierType::SHIFT_MASK);
        let control = ev.state().contains(gdk::ModifierType::CONTROL_MASK);
        if control
            && state.0.ui().focused() != 0
            && matches!(key, k::c | k::C | k::x | k::X | k::v | k::V)
        {
            let clipboard = gtk::Clipboard::get(&gdk::SELECTION_CLIPBOARD);
            if matches!(key, k::v | k::V) {
                let id = state.0.ui().focused();
                drop(state);
                let target = shared.clone();
                let w = w.downgrade();
                clipboard.request_text(move |_, data| {
                    if let Some(text) = data
                        && let Some(w) = w.upgrade()
                    {
                        let mut state = target.borrow_mut();
                        if state.0.ui().focused() == id && state.0.clipboard(Some(text)).is_some() {
                            w.queue_draw();
                        }
                    }
                });
            } else if let Some(text) = state.0.clipboard(None) {
                clipboard.set_text(&text);
                if matches!(key, k::x | k::X) {
                    state.0.character('\x08');
                    w.queue_draw();
                }
            }
            return Propagation::Stop;
        }
        let used = match key {
            k::Left => state.0.input_nav("Left", shift),
            k::Right => state.0.input_nav("Right", shift),
            k::Home => state.0.input_nav("Home", shift),
            k::End => state.0.input_nav("End", shift),
            k::BackSpace => state.0.character('\x08'),
            k::Delete => state.0.character('\x7f'),
            k::a | k::A if control => state.0.character('\x01'),
            _ => !control && key.to_unicode().is_some_and(|c| state.0.character(c)),
        };
        if used {
            w.queue_draw();
            return Propagation::Stop;
        }
        Propagation::Proceed
    });
    window.connect_destroy(|_| gtk::main_quit());
    #[cfg(not(feature = "forms"))]
    window.add(&area);
    window.show_all();
    gtk::main();
    if let Some(old) = timer.borrow_mut().take() {
        old.remove();
    }
    failure.borrow_mut().take().map_or(Ok(()), Err)
}
