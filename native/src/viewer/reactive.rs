use super::{Document, Tables, Viewer, document::Element};
use crate::graphics::Box2;
use std::cell::{Cell, RefCell};
use taffy::NodeId;

#[derive(Clone, Copy)]
pub struct Text(pub u16);
#[derive(Clone, Copy)]
pub struct Flag(pub u16);
#[derive(Clone, Copy)]
pub struct List(pub u16);
pub struct Click {
    pub handler: u16,
    pub row: Option<usize>,
    pub x: f32,
    pub y: f32,
    pub bounds: Box2,
}

#[derive(Default, PartialEq)]
enum Value {
    #[default]
    Unset,
    Label(String),
    Show(bool),
    Rows(Vec<(String, String)>),
}

#[derive(Default)]
pub(super) struct State {
    #[cfg(feature = "forms")]
    pub scroll_memory: crate::forms::Memory,
    pub focus: u16,
    #[cfg(feature = "text-input")]
    pub editor: Cell<crate::edit::Edit>,
    plan: &'static [[u16; 5]],
    uses: &'static [u16],
    values: Vec<Value>,
    pub dirty: Vec<Cell<bool>>,
    pub rebuild: Cell<bool>,
    // A slot can feed several text leaves. Missing or inline leaves need a rebuild.
    pub leaves: RefCell<Vec<(u16, usize, NodeId)>>,
    pub groups: RefCell<Vec<super::render::Group>>,
    pub cache: RefCell<Option<super::render::Cache>>,
}
impl State {
    pub fn record(&self, n: Element) -> [u16; 5] {
        self.plan.get(n.index).copied().unwrap_or_default()
    }
    #[cfg(feature = "text-input")]
    pub fn input_value(&self, id: u16) -> &str {
        match self.values.get(id as usize) {
            Some(Value::Label(s)) => s,
            _ => "",
        }
    }
    pub fn active(&self) -> bool {
        !self.plan.is_empty()
    }
    pub fn list_uses(&self, id: u16) -> usize {
        self.plan.iter().filter(|r| r[2] == id).count()
    }
    pub fn uses(&self, id: u16) -> usize {
        self.uses[id as usize] as usize
    }
    pub fn rows(&self, id: u16) -> &[(String, String)] {
        match self.values.get(id as usize) {
            Some(Value::Rows(items)) => items,
            _ => &[],
        }
    }
    pub fn key<'a>(&'a self, n: Element<'a>) -> Option<&'a str> {
        if self.record(n)[4] & 1 != 0 {
            let (list, i) = n.row?;
            return Some(&self.rows(list)[i].0);
        }
        n.attr("id")
    }
    pub fn label(&self, n: Element) -> Option<&str> {
        let slot = self.record(n)[0];
        if slot == u16::MAX {
            let (list, i) = n.row?;
            return Some(&self.rows(list)[i].1);
        }
        match self.values.get(slot as usize) {
            Some(Value::Label(s)) => Some(s),
            _ if self.record(n)[4] & 2 != 0 => Some(""),
            _ => None,
        }
    }
    pub fn visible(&self, n: Element) -> bool {
        let flag = self.record(n)[1];
        flag == 0 || matches!(self.values[flag as usize], Value::Show(true))
    }
    pub fn expand<'a>(&self, n: Element<'a>) -> impl Iterator<Item = Element<'a>> + use<'a> {
        let list = self.record(n)[2];
        let count = if !self.visible(n) {
            0
        } else if list == 0 {
            1
        } else {
            self.rows(list).len()
        };
        (0..count).map(move |i| {
            let mut child = n;
            if list != 0 {
                child.row = Some((list, i));
            }
            child
        })
    }
    fn change(&mut self, id: u16, value: Value, structural: bool) {
        let index = id as usize;
        if self.values[index] != value {
            self.values[index] = value;
            self.dirty[index].set(true);
            if structural {
                self.rebuild.set(true);
            }
        }
    }
}
impl Viewer {
    pub fn edit_clipboard(&mut self, _text: &mut String, _paste: Option<&str>) -> Option<String> {
        #[cfg(feature = "text-input")]
        {
            self.state.editor.get_mut().clipboard(_text, _paste)
        }
        #[cfg(not(feature = "text-input"))]
        {
            None
        }
    }
    pub fn compiled(tables: Tables, plan: &'static [[u16; 5]], uses: &'static [u16]) -> Self {
        let mut ui = Self::new(Document::embedded(tables));
        ui.state.plan = plan;
        ui.state.uses = uses;
        ui.state.values.resize_with(uses.len(), Value::default);
        ui.state.dirty.resize_with(uses.len(), Cell::default);
        ui
    }
    // Generated model synchronization borrows unchanged fields. No clones on clean frames.
    pub fn sync_text(&mut self, id: Text, value: &str) {
        if !matches!(&self.state.values[id.0 as usize],Value::Label(old) if old==value) {
            self.set_text(id, value);
        }
    }
    pub fn sync_flag(&mut self, id: Flag, value: &bool) {
        self.show(id, *value)
    }
    pub fn sync_list(&mut self, id: List, value: &[(String, String)]) {
        if self.state.rows(id.0) != value {
            self.set_list(id, value.to_vec());
        }
    }
    pub fn set_text(&mut self, id: Text, value: impl Into<String>) {
        self.state.change(id.0, Value::Label(value.into()), false);
    }
    pub fn show(&mut self, id: Flag, visible: bool) {
        self.state.change(id.0, Value::Show(visible), true);
    }
    pub fn set_list(&mut self, id: List, rows: Vec<(String, String)>) {
        self.state.change(id.0, Value::Rows(rows), false);
    }
    pub fn needs_layout(&self) -> bool {
        self.state.dirty.iter().any(Cell::get)
    }
}

#[cfg(not(feature = "text-input"))]
impl Viewer {
    pub fn edit_character(&mut self, text: &mut String, c: char) -> bool {
        edit_text(text, c)
    }
    pub fn input_pointer(&mut self, _: &super::Page, _: f32, _: bool, _: bool) -> bool {
        false
    }
    pub fn input_blink(&mut self, _: bool) -> bool {
        false
    }
    pub fn input_nav(&mut self, _: &str, _: bool) -> bool {
        false
    }
}

/// Single-line editing at the end of a UTF-8 string.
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
