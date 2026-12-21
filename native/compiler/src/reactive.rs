use crate::Image;
use std::{collections::BTreeMap, fmt::Write};

pub(crate) fn name(s: &str) -> Result<&str, String> {
    if !s.starts_with(|c: char| c.is_ascii_lowercase())
        || !s
            .bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'_')
    {
        return Err(format!("expected a lowercase identifier, got {s:?}"));
    }
    Ok(s)
}

impl Image {
    /// Generate one dependency record per DOM node. Zero denotes no directive.
    pub fn reactive_rust(&self) -> Result<String, String> {
        self.emit_reactive(false)
    }
    /// Emit numeric transform programs for the optional transforms feature.
    pub fn reactive_rust_with_transforms(&self) -> Result<String, String> {
        self.emit_reactive(true)
    }
    fn emit_reactive(&self, transforms: bool) -> Result<String, String> {
        let mut source = self.rust();
        let mut slots = BTreeMap::new();
        let mut forms = crate::forms::Forms::default();
        let mut clicks = BTreeMap::new();
        // [text slot, visibility flag, row source, handler, flags].
        // Flag 1 binds the row key, flag 2 suppresses a literal {field} fallback.
        let mut plan = vec![[0u16; 5]; self.nodes.len()];
        let mut scope = None;
        let mut list_key = "";
        let has_forms = self.nodes.iter().any(|n| {
            let has = |key: &str| {
                self.maps[n[4] as usize]
                    .iter()
                    .any(|(k, _)| self.strings[*k as usize] == key)
            };
            has("native")
                || has("bind:checked")
                || has("bind:value")
                    && (matches!(self.strings[n[2] as usize].as_str(), "textarea" | "select")
                        || self.maps[n[4] as usize].iter().any(|(k, v)| {
                            self.strings[*k as usize] == "type"
                                && self.strings[*v as usize] == "radio"
                        }))
        }) || self
            .strings
            .iter()
            .any(|s| matches!(s.as_str(), "overflow" | "overflow-y"));
        for (i, &[_, end, tag, _, attrs]) in self.nodes.iter().enumerate() {
            if tag == 0 {
                continue;
            }
            if scope.is_some_and(|(limit, _)| i >= limit) {
                scope = None;
            }
            let attr = |k: &str| {
                self.maps[attrs as usize]
                    .iter()
                    .find(|(a, _)| self.strings[*a as usize] == k)
                    .map(|(_, v)| self.strings[*v as usize].as_str())
            };
            let mut slot = |s: &str, kind: &'static str| -> Result<u16, String> {
                let key = name(s)?.to_owned();
                let next = slots.len() + 1;
                if next >= u16::MAX as usize {
                    return Err("too many bindings".into());
                }
                let (id, prior) = *slots.entry(key).or_insert((next as u16, kind));
                if kind != prior {
                    return Err(format!("conflicting types for {s}"));
                }
                Ok(id)
            };
            if let Some(expr) = attr("for").filter(|_| {
                self.strings[tag as usize] != "label" && self.strings[tag as usize] != "output"
            }) {
                if !expr.contains(" in ") {
                    return Err(format!("expected 'item in list', got {expr:?}"));
                }
                if self.strings[tag as usize] == "body" || self.strings[tag as usize] == "html" {
                    return Err("cannot repeat the document root".into());
                }
                if scope.is_some() {
                    return Err("nested lists are unsupported".into());
                }
                let (item, list) = expr.split_once(" in ").unwrap();
                list_key = name(list)?;
                scope = Some((end as usize, name(item)?));
                plan[i][2] = slot(list, "List")?;
            }
            if let Some(key) = attr("if") {
                plan[i][1] = slot(key, "Flag")?;
            }
            if let Some(method) = attr("on:click") {
                let next = clicks.len() as u16 + 1;
                plan[i][3] = *clicks.entry(name(method)?).or_insert(next);
            }
            if let Some((_, item)) = scope
                && attr("id") == Some(format!("{{{item}.key}}").as_str())
            {
                plan[i][4] = 1;
            }
            let node = self.strings[tag as usize].as_str();
            let checked = attr("bind:checked");
            if checked.is_some()
                && (node != "input"
                    || attr("type") != Some("checkbox")
                    || attr("bind:value").is_some())
            {
                return Err("bind:checked requires a checkbox".into());
            }
            if attr("native").is_some()
                || checked.is_some()
                || matches!(node, "textarea" | "select") && attr("bind:value").is_some()
                || node == "input" && attr("type") == Some("radio") && attr("bind:value").is_some()
            {
                if attr("data-bind").is_some() {
                    return Err("native controls cannot use data-bind".into());
                }
                if let Some(key) = checked.or_else(|| attr("bind:value")) {
                    if let Some((_, item)) = scope {
                        if key != item {
                            return Err(format!("bind repeated controls to {item}"));
                        }
                    } else {
                        slot(key, if checked.is_some() { "Flag" } else { "Text" })?;
                    }
                }
                plan[i][4] |= 8;
                forms.add(self, i, scope.map(|_| list_key), false)?;
                continue;
            }
            if has_forms && (attr("on:click").is_some() || attr("bind:value").is_some()) {
                forms.add(self, i, scope.map(|_| list_key), true)?;
            }
            let mut binding = attr("data-bind");
            if let Some(key) = attr("bind:value") {
                if binding.is_some()
                    || self.strings[tag as usize] != "input"
                    || !matches!(attr("type"), None | Some("text" | "search"))
                    || scope.is_some()
                    || attr("readonly").is_some()
                    || attr("disabled").is_some()
                {
                    return Err("bind:value requires an editable text input outside a list".into());
                }
                plan[i][4] |= 4;
                binding = Some(key);
            }
            if end as usize == i + 2 {
                let text = self.strings[self.nodes[i + 1][3] as usize].trim();
                if let Some(key) = text.strip_prefix('{').and_then(|s| s.strip_suffix('}')) {
                    if binding.is_some() {
                        return Err("duplicate binding".into());
                    }
                    plan[i][4] |= 2;
                    binding = Some(key);
                }
            }
            if let Some(key) = binding {
                plan[i][0] = if scope.is_some_and(|(_, item)| item == key) {
                    u16::MAX
                } else {
                    slot(key, "Text")?
                };
            }
        }
        let mut uses = vec![0u16; slots.len() + 1];
        for &[id, ..] in &plan {
            if id != 0 && id != u16::MAX {
                uses[id as usize] += 1;
            }
        }
        writeln!(source, "static PLAN:&[[u16;5]]=&{plan:?};pub mod fields {{").unwrap();
        for (key, (id, kind)) in &slots {
            writeln!(
                source,
                "pub const {}:sprig_native::viewer::{kind}=sprig_native::viewer::{kind}({id});",
                key.to_ascii_uppercase()
            )
            .unwrap();
        }
        source.push_str("} #[allow(dead_code)] #[derive(Default)] pub struct SprigState {");
        let mut sync = String::new();
        let mut edits = String::new();
        for (key, (_, kind)) in &slots {
            if matches!(key.as_str(), "self" | "super" | "crate") {
                return Err(format!("reserved state field {key}"));
            }
            let field = key.to_ascii_uppercase();
            let id = slots[key].0;
            if plan.iter().any(|r| r[0] == id && r[4] & 4 != 0) {
                write!(edits, "{id}=>&mut self.state.r#{key},").unwrap();
            }
            let (ty, op) = match *kind {
                "Text" => ("String", "sync_text"),
                "Flag" => ("bool", "sync_flag"),
                _ => ("Vec<(String,String)>", "sync_list"),
            };
            write!(source, "pub r#{key}:{ty},").unwrap();
            write!(sync, "ui.{op}(fields::{field},&self.r#{key});").unwrap();
        }
        writeln!(source,"}} impl SprigState {{pub fn sync(&self,ui:&mut sprig_native::viewer::Viewer)->bool{{{sync}ui.needs_layout()}}}}").unwrap();
        source.push_str("#[allow(unused_macros)] macro_rules! sprig_model {()=>{fn sync(&mut self)->bool{self.state.sync(&mut self.ui)} fn focus_at(&mut self,page:&Self::Page,x:f32,y:f32){self.ui.focus_at(page,x,y);}");
        if !edits.is_empty() {
            source.push_str("fn editor_focused(&self)->bool{self.ui.focused()!=0}");
            write!(source,"fn clipboard(&mut self,paste:Option<&str>)->Option<String>{{let target=match self.ui.focused(){{{edits}_=>return None}};self.ui.edit_clipboard(target,paste)}}").unwrap();
            write!(source,"fn character(&mut self,c:char)->bool{{let target=match self.ui.focused(){{{edits}_=>return false}};self.ui.edit_character(target,c)}}").unwrap();
        }
        if !edits.is_empty() {
            source.push_str("fn input_pointer(&mut self,p:&Self::Page,x:f32,drag:bool,word:bool)->bool{self.ui.input_pointer(p,x,drag,word)} fn input_blink(&mut self,blur:bool)->bool{self.ui.input_blink(blur)} fn input_nav(&mut self,key:&str,shift:bool)->bool{self.ui.input_nav(key,shift)}");
        }
        forms.emit(&mut source);
        source.push_str("};}");
        let mut motion = self.motion()?;
        if transforms {
            motion.push_str(&self.transforms()?);
        }
        writeln!(source,"fn sprig_viewer()->sprig_native::viewer::Viewer{{use sprig_native::viewer::*; Viewer::compiled(Tables{{strings:STRINGS,nodes:NODES,maps:MAPS,widths:WIDTHS}},PLAN,&{uses:?}){motion}}}").unwrap();
        source.push_str("#[allow(unused_macros)] macro_rules! sprig_click { ($app:ident,$page:expr,$x:expr,$y:expr)=>{if let Some(event)=$app.ui.event($page,$x,$y){match event.handler{");
        for (method, id) in clicks {
            write!(source, "{id}=>$app.on_{method}(event),").unwrap();
        }
        source.push_str("_=>{} }}}; }");
        Ok(source)
    }
}

#[test]
fn validates_directives() {
    for html in [
        r#"<p on:click="go()"></p>"#,
        r#"<p if="a">{a}</p>"#,
        r#"<div for="a in items"><p for="b in more"></p></div>"#,
    ] {
        assert!(crate::compile(html).reactive_rust().is_err());
    }
    let src = crate::compile(r#"<p>{count}</p><button on:click="go">{count}</button>"#)
        .reactive_rust()
        .unwrap();
    assert_eq!(src.matches("const COUNT:").count(), 1);
    assert!(src.contains("on_go(event)"));
}
