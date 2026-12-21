use super::*;
use crate::forms::{Kind, Look, Target, contains, intersect};
use std::cell::Cell;

struct Child {
    viewport: gtk::Layout,
    css: gtk::CssProvider,
    look: Cell<Option<Look>>,
    outer: gtk::Widget,
    focus: gtk::Widget,
    position: Cell<Option<[i32; 8]>>,
    update: Box<dyn Fn(&str)>,
}
struct Slot {
    id: usize,
    target: Rc<Cell<Target>>,
    key: String,
    child: Option<Child>,
}
pub(super) struct Widgets {
    canvas: gtk::DrawingArea,
    painted: Cell<Option<usize>>,
    make: Box<dyn Fn(usize, Rc<Cell<Target>>, String) -> Child>,
    scroll: gtk::Scrollbar,
    layer: gtk::Fixed,
    children: RefCell<Vec<Slot>>,
}

pub(super) fn mount<A: Application<Page = Page>>(
    window: &gtk::Window,
    area: &gtk::DrawingArea,
    shared: &Rc<RefCell<(A, Page)>>,
) -> Rc<Widgets> {
    let overlay = gtk::Overlay::new();
    let layer = gtk::Fixed::new();
    overlay.add(area);
    overlay.add_overlay(&layer);
    let row = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    let scroll = gtk::Scrollbar::new(gtk::Orientation::Vertical, gtk::Adjustment::NONE);
    scroll.set_no_show_all(true);
    row.pack_start(&overlay, true, true, 0);
    row.pack_end(&scroll, false, false, 0);
    window.add(&row);
    let target = Rc::downgrade(shared);
    let canvas = area.downgrade();
    scroll.adjustment().connect_value_changed(move |a| {
        if let Some(state) = target.upgrade()
            && let Ok(mut state) = state.try_borrow_mut()
            && let Some(canvas) = canvas.upgrade()
        {
            state.1.scroll = a.value() as f32;
            canvas.queue_draw();
        }
    });
    let fields = shared.borrow().0.form_fields();
    area.set_can_focus(true);
    let surface = gtk::CssProvider::new();
    let _ = surface.load_from_data(
        b"checkbutton, radiobutton { background-color: @theme_bg_color; padding-left: 6px; }",
    );
    let radios = RefCell::new(std::collections::HashMap::<&str, gtk::RadioButton>::new());
    let create_state = Rc::downgrade(shared);
    let create_area = area.downgrade();
    let create_layer = layer.clone();
    let make = Box::new(move |i: usize, target: Rc<Cell<Target>>, key: String| {
        let f = &fields[i];
        let layer = &create_layer;
        let state = create_state.clone();
        let canvas = create_area.clone();
        let change = move |v: &str| {
            if let Some(state) = state.upgrade()
                && let Ok(mut state) = state.try_borrow_mut()
            {
                let (app, page) = &mut *state;
                let t = target.get();
                if app.form_key(i, t.row) != key {
                    return;
                }
                if f.kind == Kind::Button {
                    let [x, y, w, h] = t.visible(&page.flow, 0.);
                    app.click(page, x + w / 2., y + h / 2.);
                } else {
                    app.form_change(i, t.row, v);
                }
                if let Some(canvas) = canvas.upgrade() {
                    canvas.queue_draw();
                }
            }
        };
        let (outer, focus, update): (gtk::Widget, gtk::Widget, Box<dyn Fn(&str)>) = match f.kind {
            Kind::Text => {
                let w = gtk::Entry::new();
                w.set_placeholder_text(Some(f.label));
                w.set_editable(!f.readonly);
                w.connect_changed(move |e| change(e.text().as_str()));
                (
                    w.clone().upcast(),
                    w.clone().upcast(),
                    Box::new(move |s| w.set_text(s)),
                )
            }
            Kind::Area => {
                let view = gtk::TextView::new();
                view.set_accepts_tab(false);
                view.set_wrap_mode(gtk::WrapMode::WordChar);
                view.set_editable(!f.readonly);
                let b = view.buffer().unwrap();
                b.connect_changed(move |b| {
                    let (a, z) = b.bounds();
                    if let Some(text) = b.text(&a, &z, true) {
                        change(text.as_str());
                    }
                });
                let scroll = gtk::ScrolledWindow::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
                scroll.set_policy(gtk::PolicyType::Never, gtk::PolicyType::Automatic);
                scroll.add(&view);
                (
                    scroll.upcast(),
                    view.upcast(),
                    Box::new(move |s| b.set_text(s)),
                )
            }
            Kind::Check => {
                let w = gtk::CheckButton::with_label(f.label);
                w.connect_toggled(move |b| change(if b.is_active() { "1" } else { "0" }));
                (
                    w.clone().upcast(),
                    w.clone().upcast(),
                    Box::new(move |s| w.set_active(s == "1")),
                )
            }
            Kind::Radio => {
                let mut radios = radios.borrow_mut();
                let w = gtk::RadioButton::with_label(f.label);
                if let Some(first) = radios.get(f.group) {
                    w.join_group(Some(first));
                } else {
                    radios.insert(f.group, w.clone());
                }
                w.connect_toggled(move |b| {
                    if b.is_active() {
                        change(f.value)
                    }
                });
                (
                    w.clone().upcast(),
                    w.clone().upcast(),
                    Box::new(move |s| {
                        if s == f.value {
                            w.set_active(true)
                        }
                    }),
                )
            }
            Kind::Select => {
                let w = gtk::ComboBoxText::new();
                for (value, label) in f.options {
                    w.append(Some(value), label);
                }
                w.connect_changed(move |b| {
                    if let Some(v) = b.active_id() {
                        change(v.as_str())
                    }
                });
                (
                    w.clone().upcast(),
                    w.clone().upcast(),
                    Box::new(move |s| {
                        w.set_active_id(Some(s));
                    }),
                )
            }
            Kind::Painted | Kind::Editor => unreachable!(),
            Kind::Button => {
                let w = gtk::Button::with_label(f.label);
                w.connect_clicked(move |_| change(""));
                (w.clone().upcast(), w.upcast(), Box::new(|_| {}))
            }
        };
        outer
            .style_context()
            .add_provider(&surface, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION);
        outer.set_sensitive(!f.disabled);
        outer.set_widget_name(f.id);
        let css = gtk::CssProvider::new();
        focus
            .style_context()
            .add_provider(&css, gtk::STYLE_PROVIDER_PRIORITY_APPLICATION + 1);
        let redraw = create_area.clone();
        focus.connect_state_flags_changed(move |_, _| {
            if let Some(w) = redraw.upgrade() {
                w.queue_draw()
            }
        });
        let viewport = gtk::Layout::new(gtk::Adjustment::NONE, gtk::Adjustment::NONE);
        viewport.set_no_show_all(true);
        viewport.put(&outer, 0, 0);
        layer.put(&viewport, 0, 0);
        let pointer_state = create_state.clone();
        let redraw = create_area.clone();
        viewport.add_events(gdk::EventMask::SCROLL_MASK);
        viewport.connect_scroll_event(move |v, ev| {
            if let Some(shared) = pointer_state.upgrade()
                && let Ok(mut s) = shared.try_borrow_mut()
                && let Some(area) = redraw.upgrade()
            {
                let delta = match ev.direction() {
                    gdk::ScrollDirection::Up => -48.,
                    gdk::ScrollDirection::Down => 48.,
                    _ => ev.delta().1 as f32 * 48.,
                };
                let (x, y) = ev.position();
                let a = v.allocation();
                if !s.1.flow.wheel(
                    x as f32 + a.x() as f32,
                    y as f32 + a.y() as f32 + s.1.scroll,
                    delta,
                ) {
                    s.1.scroll += delta;
                }
                area.queue_draw();
                return Propagation::Stop;
            }
            Propagation::Proceed
        });
        let last = RefCell::new(None::<String>);
        let widget = focus.clone();
        let update = Box::new(move |s: &str| {
            if last.borrow().as_deref() == Some(s) {
                return;
            }
            // Preserve native caret and undo history on widget-originated changes.
            let same = match f.kind {
                Kind::Text => widget.downcast_ref::<gtk::Entry>().unwrap().text().as_str() == s,
                Kind::Area => {
                    let b = widget
                        .downcast_ref::<gtk::TextView>()
                        .unwrap()
                        .buffer()
                        .unwrap();
                    let (a, z) = b.bounds();
                    b.text(&a, &z, true).as_deref() == Some(s)
                }
                _ => false,
            };
            if !same {
                update(s);
            }
            last.replace(Some(s.to_owned()));
        });
        Child {
            viewport,
            css,
            look: Cell::new(None),
            outer,
            focus,
            position: Cell::new(None),
            update,
        }
    });
    let widgets = Rc::new(Widgets {
        canvas: area.clone(),
        make,
        layer,
        children: Default::default(),
        scroll,
        painted: Cell::new(None),
    });
    let marker = widgets.clone();
    let state = shared.clone();
    area.connect_button_press_event(move |canvas, ev| {
        let state = state.borrow();
        let (x, y) = ev.position();
        let page = &state.1;
        marker
            .painted
            .set(marker.children.borrow().iter().rposition(|c| {
                c.child.is_none()
                    && contains(
                        c.target.get().visible(&page.flow, page.scroll),
                        x as f32,
                        y as f32,
                    )
            }));
        canvas.grab_focus();
        Propagation::Proceed
    });
    let controls = widgets.clone();
    let state = shared.clone();
    let canvas = area.downgrade();
    window.connect_key_press_event(move |window, ev| {
        use gdk::keys::constants as k;
        let key = ev.keyval();
        let Some(canvas) = canvas.upgrade() else {
            return Propagation::Proceed;
        };
        let mut state = state.borrow_mut();
        let (app, page) = &mut *state;
        let height = canvas.allocated_height() as f32;
        let children = controls.children.borrow();
        let current = if canvas.is_focus() {
            controls.painted.get()
        } else {
            window.focused_widget().and_then(|w| {
                children.iter().position(|slot| {
                    slot.child
                        .as_ref()
                        .is_some_and(|c| w == c.focus || w.is_ancestor(&c.outer))
                })
            })
        };
        if key == k::Tab || key == k::ISO_Left_Tab {
            let reverse =
                key == k::ISO_Left_Tab || ev.state().contains(gdk::ModifierType::SHIFT_MASK);
            let n = children.len();
            for j in 1..=n {
                let i = if reverse {
                    (current.unwrap_or(0) + n - j) % n
                } else {
                    (current.unwrap_or(n - 1) + j) % n
                };
                let slot = &children[i];
                if fields[slot.id].disabled {
                    continue;
                }
                let t = slot.target.get();
                page.flow.reveal(t);
                let [x, y, w, h] = t.visible(&page.flow, page.scroll);
                if h <= 0. || w <= 0. {
                    continue;
                }
                if y < 0. {
                    page.scroll += y - 8.;
                } else if y + h > height {
                    page.scroll += y + h - height + 8.;
                }
                if let Some(c) = &slot.child {
                    controls.painted.set(None);
                    app.input_blink(true);
                    if !c.viewport.is_visible() {
                        c.viewport.show();
                    }
                    c.focus.grab_focus();
                } else {
                    controls.painted.set(Some(i));
                    let [_, top, _, _] = t.visible(&page.flow, 0.);
                    app.focus_at(page, x + w / 2., top + h / 2.);
                    canvas.grab_focus();
                }
                canvas.queue_draw();
                return Propagation::Stop;
            }
        } else if matches!(key, k::Return | k::space)
            && let Some(i) = current
            && fields[children[i].id].kind == Kind::Painted
        {
            let [x, y, w, h] = children[i].target.get().visible(&page.flow, 0.);
            app.click(page, x + w / 2., y + h / 2.);
            canvas.queue_draw();
            return Propagation::Stop;
        } else if matches!(key, k::Page_Down | k::Page_Up)
            && current
                .is_none_or(|i| !matches!(fields[children[i].id].kind, Kind::Area | Kind::Select))
        {
            page.scroll += if key == k::Page_Down {
                height * 0.9
            } else {
                -height * 0.9
            };
            canvas.queue_draw();
            return Propagation::Stop;
        }
        Propagation::Proceed
    });
    widgets
}

impl Widgets {
    pub fn draw<A: Application<Page = Page>>(
        &self,
        app: &A,
        page: &Page,
        ctx: &cairo::Context,
        height: i32,
    ) -> Result<(), cairo::Error> {
        let h = height as f64;
        let needed = page.height > height as f32;
        if needed != self.scroll.is_visible() {
            self.scroll.set_visible(needed);
        }
        if needed {
            let adj = self.scroll.adjustment();
            if adj.page_size() != h || adj.upper() != page.height as f64 {
                adj.configure(page.scroll as f64, 0., page.height as f64, 36., h * 0.9, h);
            } else if adj.value() != page.scroll as f64 {
                adj.set_value(page.scroll as f64);
            }
        }
        let fields = app.form_fields();
        let mut slots = self.children.borrow_mut();
        let flow = &page.flow;
        if !flow
            .sequence(fields)
            .map(|(i, t)| (i, app.form_key(i, t.row)))
            .eq(slots.iter().map(|s| (s.id, s.key.as_str())))
        {
            let focused = self
                .painted
                .get()
                .and_then(|i| slots.get(i))
                .map(|s| (s.id, s.key.clone()));
            let mut old: std::collections::BTreeMap<_, _> = slots
                .drain(..)
                .map(|s| ((s.id, s.key.clone()), s))
                .collect();
            self.painted.set(None);
            for (id, t) in flow.sequence(fields) {
                let key = app.form_key(id, t.row).to_string();
                let slot = old.remove(&(id, key.clone())).unwrap_or_else(|| {
                    let target = Rc::new(Cell::new(t));
                    let child = (!fields[id].painted())
                        .then(|| (self.make)(id, target.clone(), key.clone()));
                    Slot {
                        id,
                        target,
                        key,
                        child,
                    }
                });
                if focused
                    .as_ref()
                    .is_some_and(|(id, key)| *id == slot.id && *key == slot.key)
                {
                    self.painted.set(Some(slots.len()));
                }
                slots.push(slot);
            }
            for slot in old.into_values() {
                if let Some(c) = slot.child {
                    if c.focus.is_focus() {
                        self.canvas.grab_focus();
                    }
                    self.layer.remove(&c.viewport);
                }
            }
        }
        for (index, (slot, (i, t))) in slots.iter().zip(flow.sequence(fields)).enumerate() {
            slot.target.set(t);
            let f = &fields[i];
            let (bounds, clip) = flow.geometry(t.parent, t.rect, page.scroll);
            let visible = intersect(bounds, clip);
            let [x, y, w, h] = visible.map(|v| v.round() as i32);
            let Some(child) = slot.child.as_ref() else {
                if self.painted.get() == Some(index) && w > 0 && h > 0 {
                    source(ctx, 0x168bd6);
                    ctx.set_line_width(2.);
                    ctx.new_path();
                    ctx.rectangle(
                        x as f64 + 1.,
                        (y as f32 + page.scroll) as f64 + 1.,
                        w as f64 - 2.,
                        h as f64 - 2.,
                    );
                    ctx.stroke()?;
                }
                continue;
            };
            if w <= 4 || h <= 4 {
                if child.position.take().is_some() {
                    child.viewport.hide();
                }
                continue;
            }
            let [a, b, c, d] = bounds.map(|v| v.round() as i32);
            let coords = [x, y, w, h, a, b, c, d];
            if child.position.replace(Some(coords)) != Some(coords) {
                child.outer.set_size_request(c - 4, d - 4);
                child.viewport.set_size_request(w - 4, h - 4);
                child.viewport.move_(&child.outer, a - x, b - y);
                self.layer.move_(&child.viewport, x + 2, y + 2);
                child.outer.show_all();
                child.viewport.show();
            }
            let look = f.look(page.width as u32);
            if child.look.replace(Some(look)) != Some(look) {
                let mut css = String::from("* {background-image:none;");
                if let Some(c) = look.fg {
                    css.push_str(&format!("color:#{c:06x};"));
                }
                if let Some(c) = look.bg {
                    css.push_str(&format!("background-color:#{c:06x};"));
                }
                if look.size > 0 {
                    css.push_str(&format!("font-size:{}px;", look.size));
                }
                if look.bold {
                    css.push_str("font-weight:bold;");
                }
                css.push_str(&format!("padding:0 {}px;}}", look.padding));
                if let Err(err) = child.css.load_from_data(css.as_bytes()) {
                    eprintln!("GTK control style: {err}");
                }
                if f.kind == Kind::Area {
                    let view = child.focus.downcast_ref::<gtk::TextView>().unwrap();
                    view.set_left_margin(look.padding as i32);
                    view.set_right_margin(look.padding as i32);
                }
            }
            let value = app.form_value(i, t.row);
            (child.update)(value);
            if let Some(c) = f.ring(
                page.width as u32,
                child.focus.is_focus()
                    || child
                        .outer
                        .toplevel()
                        .and_then(|w| w.downcast::<gtk::Window>().ok())
                        .and_then(|w| w.focused_widget())
                        .is_some_and(|w| w.is_ancestor(&child.outer)),
                child
                    .focus
                    .state_flags()
                    .contains(gtk::StateFlags::PRELIGHT),
                value,
            ) {
                source(ctx, c);
                ctx.new_path();
                ctx.set_line_width(2.);
                ctx.rectangle(
                    x as f64 + 1.,
                    (y as f32 + page.scroll) as f64 + 1.,
                    w as f64 - 2.,
                    h as f64 - 2.,
                );
                ctx.stroke()?;
            }
        }
        Ok(())
    }
}
