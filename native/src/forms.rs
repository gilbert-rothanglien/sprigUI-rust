//! Static widget descriptors emitted by the HTML compiler.
#[derive(PartialEq, Eq, Clone, Copy)]
pub enum Kind {
    Text,
    Area,
    Check,
    Radio,
    Select,
    Button,
    Painted,
    Editor,
}
pub struct Field {
    pub node: usize,
    pub looks: &'static [(u32, Look)],
    pub group: &'static str,
    pub id: &'static str,
    pub kind: Kind,
    pub value: &'static str,
    pub label: &'static str,
    pub disabled: bool,
    pub readonly: bool,
    pub options: &'static [(&'static str, &'static str)],
    pub states: &'static [(u32, [u32; 4])],
}
impl Field {
    pub(crate) fn painted(&self) -> bool {
        matches!(self.kind, Kind::Painted | Kind::Editor)
    }
    pub(crate) fn look(&self, width: u32) -> Look {
        self.looks
            .iter()
            .rev()
            .find(|(w, _)| *w <= width)
            .map(|v| v.1)
            .unwrap_or_default()
    }
    pub(crate) fn ring(&self, width: u32, focus: bool, hover: bool, value: &str) -> Option<u32> {
        let colors = self.states.iter().rev().find(|s| s.0 <= width)?.1;
        let checked = match self.kind {
            Kind::Check => value == "1",
            Kind::Radio => value == self.value,
            _ => false,
        };
        [hover, focus, checked, self.disabled]
            .into_iter()
            .zip(colors)
            .filter(|&(active, c)| active && c != u32::MAX)
            .map(|(_, c)| c)
            .next_back()
    }
}
macro_rules! hooks {
    () => {
        fn document_scroll(&self, _: &Self::Page) -> (f32, f32) {
            (0., 0.)
        }
        fn form_fields(&self) -> &'static [$crate::forms::Field] {
            &[]
        }
        fn form_value(&self, _: usize, _: usize) -> &str {
            ""
        }
        fn form_change(&mut self, _: usize, _: usize, _: &str) {}
        fn form_key(&self, _: usize, _: usize) -> &str {
            ""
        }
        fn flow<'a>(&'a self, _: &'a Self::Page) -> Option<&'a $crate::forms::Flow> {
            None
        }
    };
}
pub(crate) use hooks;

#[derive(Clone, Copy, Default, PartialEq, Eq)]
pub struct Look {
    pub fg: Option<u32>,
    pub bg: Option<u32>,
    pub size: u16,
    pub bold: bool,
    pub padding: u16,
}
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    rc::Rc,
};
pub type Rect = [f32; 4];
pub fn intersect(a: Rect, b: Rect) -> Rect {
    let x = a[0].max(b[0]);
    let y = a[1].max(b[1]);
    [
        x,
        y,
        ((a[0] + a[2]).min(b[0] + b[2]) - x).max(0.),
        ((a[1] + a[3]).min(b[1] + b[3]) - y).max(0.),
    ]
}
pub fn contains(r: Rect, x: f32, y: f32) -> bool {
    x >= r[0] && y >= r[1] && x < r[0] + r[2] && y < r[1] + r[3]
}
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Target {
    pub node: usize,
    pub row: usize,
    pub parent: Option<usize>,
    pub rect: Rect,
}
impl Target {
    pub fn visible(self, flow: &Flow, scroll: f32) -> Rect {
        let (b, c) = flow.geometry(self.parent, self.rect, scroll);
        intersect(b, c)
    }
}
#[derive(Clone, Copy, Default, PartialEq)]
pub(crate) enum Overflow {
    #[default]
    Visible,
    Hidden,
    Scroll,
}
impl Overflow {
    pub fn parse(y: &str, all: &str) -> Self {
        match if y.is_empty() {
            all.split_whitespace().next_back().unwrap_or("")
        } else {
            y
        } {
            "auto" | "scroll" => Self::Scroll,
            "hidden" | "clip" => Self::Hidden,
            _ => Self::Visible,
        }
    }
}
struct Pane {
    rect: Rect,
    parent: Option<usize>,
    max: f32,
    offset: Cell<f32>,
    key: (usize, usize),
    scrollable: bool,
}
pub(crate) type Memory = Rc<RefCell<BTreeMap<(usize, usize), f32>>>;
#[derive(Default)]
pub struct Flow {
    panes: Vec<Pane>,
    pub targets: Vec<Target>,
    pub(crate) memory: Memory,
}
impl Flow {
    pub(crate) fn new(memory: Memory) -> Self {
        Self {
            memory,
            ..Default::default()
        }
    }
    pub(crate) fn add(&mut self, t: Target, mode: Overflow, control: bool) -> Option<usize> {
        if control {
            self.targets.push(t);
        }
        if let Some(parent) = t.parent {
            let p = &mut self.panes[parent];
            p.max = p.max.max(t.rect[1] + t.rect[3] - p.rect[1] - p.rect[3]);
        }
        if mode == Overflow::Visible {
            return t.parent;
        }
        let key = (t.node, t.row);
        let offset = self.memory.borrow().get(&key).copied().unwrap_or_default();
        self.panes.push(Pane {
            key,
            rect: t.rect,
            parent: t.parent,
            max: 0.,
            offset: Cell::new(offset),
            scrollable: mode == Overflow::Scroll,
        });
        Some(self.panes.len() - 1)
    }
    pub(crate) fn finish(&self) {
        let mut saved = self.memory.borrow_mut();
        saved.clear();
        for p in &self.panes {
            let offset = if p.scrollable {
                p.offset.get().min(p.max)
            } else {
                0.
            };
            p.offset.set(offset);
            if offset > 0. {
                saved.insert(p.key, offset);
            }
        }
    }
    pub fn nested(&self) -> bool {
        !self.panes.is_empty()
    }
    pub fn geometry(&self, mut parent: Option<usize>, mut rect: Rect, scroll: f32) -> (Rect, Rect) {
        let mut clip = [-1e7, -1e7, 2e7, 2e7];
        while let Some(index) = parent {
            let p = &self.panes[index];
            let delta = p.offset.get();
            rect[1] -= delta;
            clip[1] -= delta;
            clip = intersect(clip, p.rect);
            parent = p.parent;
        }
        rect[1] -= scroll;
        clip[1] -= scroll;
        (rect, clip)
    }
    fn shift(&self, i: usize, delta: f32) -> bool {
        let p = &self.panes[i];
        if !p.scrollable {
            return false;
        }
        let pos = (p.offset.get() + delta).clamp(0., p.max);
        if p.offset.replace(pos) == pos {
            return false;
        }
        self.memory.borrow_mut().insert(p.key, pos);
        true
    }
    pub fn wheel(&self, x: f32, y: f32, delta: f32) -> bool {
        let mut hit = self.panes.iter().rposition(|p| {
            let (b, c) = self.geometry(p.parent, p.rect, 0.);
            contains(intersect(b, c), x, y)
        });
        while let Some(i) = hit {
            if self.shift(i, delta) {
                return true;
            }
            hit = self.panes[i].parent;
        }
        false
    }
    pub fn reveal(&self, t: Target) {
        let mut b = t.rect;
        let mut parent = t.parent;
        while let Some(i) = parent {
            let p = &self.panes[i];
            let dy = b[1] - p.rect[1] - p.offset.get();
            self.shift(
                i,
                if dy < 0. {
                    dy
                } else {
                    (dy + b[3] - p.rect[3]).max(0.)
                },
            );
            b[1] -= p.offset.get();
            b = intersect(p.rect, b);
            parent = p.parent;
        }
    }
    pub fn sequence<'a>(
        &'a self,
        fields: &'static [Field],
    ) -> impl Iterator<Item = (usize, Target)> + 'a {
        self.targets.iter().filter_map(move |&t| {
            fields
                .binary_search_by_key(&t.node, |f| f.node)
                .ok()
                .map(|id| (id, t))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn item(node: usize, parent: Option<usize>, y: f32, h: f32) -> Target {
        Target {
            node,
            row: 0,
            parent,
            rect: [0., y, 100., h],
        }
    }
    #[test]
    fn nested_scroll_clips_chains_and_reveals() {
        let mut flow = Flow::default();
        let outer = flow.add(item(1, None, 10., 100.), Overflow::Scroll, false);
        let inner = flow.add(item(2, outer, 60., 80.), Overflow::Scroll, false);
        let row = item(3, inner, 170., 20.);
        flow.add(row, Overflow::Visible, true);
        flow.finish();
        assert_eq!(row.visible(&flow, 0.)[3], 0.);
        assert!(!flow.wheel(5., 120., 60.));
        assert!(flow.wheel(5., 85., 60.));
        assert_eq!(row.visible(&flow, 0.)[3], 0.);
        assert!(flow.wheel(5., 85., 60.));
        assert_eq!(row.visible(&flow, 10.), [0., 80., 100., 20.]);
        assert!(!flow.wheel(5., 85., 60.));
        assert!(flow.wheel(5., 85., -60.));
        assert!(flow.wheel(5., 85., -60.));
        flow.reveal(row);
        assert_eq!(row.visible(&flow, 0.), [0., 90., 100., 20.]);
    }
    #[test]
    fn hidden_clips_and_does_not_scroll() {
        let mut flow = Flow::default();
        let pane = flow.add(
            item(1, None, 0., 80.),
            Overflow::parse("", "visible hidden"),
            false,
        );
        let row = item(2, pane, 60., 50.);
        flow.add(row, Overflow::Visible, true);
        flow.finish();
        flow.reveal(row);
        assert!(!flow.wheel(1., 1., 40.));
        assert_eq!(row.visible(&flow, 0.)[3], 20.);
    }
}
