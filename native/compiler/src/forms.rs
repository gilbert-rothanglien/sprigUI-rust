use crate::Image;
use std::fmt::Write;

#[derive(Default)]
pub(crate) struct Forms {
    keys: String,
    fields: String,
    values: String,
    updates: String,
    count: usize,
}

impl Forms {
    pub fn add(
        &mut self,
        img: &Image,
        i: usize,
        list: Option<&str>,
        painted: bool,
    ) -> Result<(), String> {
        let attr = |node: usize, key: &str| {
            img.maps[img.nodes[node][4] as usize]
                .iter()
                .find(|(k, _)| img.strings[*k as usize] == key)
                .map(|(_, v)| img.strings[*v as usize].as_str())
        };
        let get = |k: &str| attr(i, k);
        let tag = |n: usize| img.strings[img.nodes[n][2] as usize].as_str();
        let range = |n: usize| n + 1..img.nodes[n][1] as usize;
        let text = |n: usize| {
            range(n)
                .filter(|&j| img.nodes[j][2] == 0)
                .map(|j| img.strings[img.nodes[j][3] as usize].as_str())
                .collect::<String>()
                .trim()
                .to_owned()
        };
        let id = if painted || list.is_some() {
            get("id").unwrap_or("")
        } else {
            get("id")
                .filter(|v| !v.is_empty())
                .ok_or("native controls need an id")?
        };
        let kind = if painted {
            if get("bind:value").is_some() {
                "Editor"
            } else {
                "Painted"
            }
        } else {
            match (tag(i), get("type")) {
                ("input", None | Some("text" | "search")) => "Text",
                ("textarea", _) => "Area",
                ("input", Some("checkbox")) => "Check",
                ("input", Some("radio")) => "Radio",
                ("select", _) if get("multiple").is_none() => "Select",
                ("button", _) => "Button",
                _ => return Err(format!("unsupported native control {id}")),
            }
        };
        let index = self.count;
        self.count += 1;
        let group = get("bind:value").unwrap_or("");
        let value = get("value").unwrap_or("");
        let label = get("aria-label")
            .or(get("placeholder"))
            .map(str::to_owned)
            .unwrap_or_else(|| text(i));
        let disabled = get("disabled").is_some();
        let readonly = get("readonly").is_some();
        let mut options = Vec::new();
        if kind == "Select" {
            for j in range(i).filter(|&n| tag(n) == "option") {
                let name = text(j);
                options.push((attr(j, "value").unwrap_or(&name).to_string(), name));
            }
            if options.is_empty() {
                return Err(format!("empty native select {id}"));
            }
        }
        if kind == "Radio" && value.is_empty() {
            return Err("radio requires a value".into());
        }
        if let Some(list) = list {
            write!(
                self.keys,
                "{index}=>self.state.r#{list}.get(row).map_or(\"\",|r|r.0.as_str()),"
            )
            .unwrap();
        }
        if painted {
        } else if kind == "Button" {
            if get("on:click").is_none() {
                return Err("native button requires on:click".into());
            }
            if get("bind:value").is_some() {
                return Err("button does not accept bind:value".into());
            }
        } else if let Some(list) = list {
            if kind == "Radio" {
                return Err("repeated radio groups need separate bindings".into());
            }
            let binding = if kind == "Check" {
                "bind:checked"
            } else {
                "bind:value"
            };
            if get(binding).is_none() {
                return Err(format!("{id} requires {binding}"));
            }
            write!(
                self.values,
                "{index}=>self.state.r#{list}.get(row).map_or(\"\",|r|r.1.as_str()),"
            )
            .unwrap();
            write!(
                self.updates,
                "{index}=>if let Some(r)=self.state.r#{list}.get_mut(row){{r.1=value.to_owned()}},"
            )
            .unwrap();
        } else {
            let binding = if kind == "Check" {
                "bind:checked"
            } else {
                "bind:value"
            };
            let key = get(binding).ok_or_else(|| format!("{id} needs {binding}"))?;
            if kind == "Check" {
                write!(
                    self.values,
                    "{index}=>if self.state.r#{key}{{\"1\"}}else{{\"0\"}},"
                )
                .unwrap();
                write!(self.updates, "{index}=>self.state.r#{key}=value==\"1\",").unwrap();
            } else {
                write!(self.values, "{index}=>&self.state.r#{key},").unwrap();
                write!(
                    self.updates,
                    "{index}=>self.state.r#{key}=value.to_owned(),"
                )
                .unwrap();
            }
        }
        let mut states = Vec::new();
        let mut looks = String::new();
        for (width, styles) in &img.variants {
            let props = &img.maps[styles[i] as usize];
            let get = |key: &str| {
                props
                    .iter()
                    .find(|(k, _)| img.strings[*k as usize] == key)
                    .map(|(_, v)| img.strings[*v as usize].as_str())
                    .unwrap_or("")
            };
            let px = |v: &str| {
                v.trim_end_matches("px")
                    .parse::<u16>()
                    .unwrap_or(0)
                    .min(256)
            };
            let color = |v: &str| crate::motion::value("color", v);
            let fg = color(get("color"));
            let bg = color(get("background-color")).or_else(|| color(get("background")));
            let size = px(get("font-size"));
            let bold = matches!(get("font-weight"), "bold" | "600" | "700" | "800" | "900");
            let padding = px(get("padding")
                .split_whitespace()
                .nth(1)
                .unwrap_or(get("padding")));
            write!(looks,"({width},sprig_native::forms::Look{{fg:{fg:?},bg:{bg:?},size:{size},bold:{bold},padding:{padding}}}),").unwrap();
            let mut colors = [u32::MAX; 4];
            for (j, key) in ["hover", "focus", "checked", "disabled"].iter().enumerate() {
                let property = format!("-sprig-{key}-border-color");
                if let Some((_, v)) = props
                    .iter()
                    .find(|(k, _)| img.strings[*k as usize] == property)
                {
                    let hex = img.strings[*v as usize]
                        .strip_prefix('#')
                        .ok_or("form state border requires #RRGGBB")?;
                    colors[j] = match hex.len() {
                        6 => {
                            u32::from_str_radix(hex, 16).map_err(|_| "invalid form state color")?
                        }
                        3 => {
                            let n = u32::from_str_radix(hex, 16)
                                .map_err(|_| "invalid form state color")?;
                            ((n & 0xf00) << 8 | (n & 0xf0) << 4 | n & 15) * 17
                        }
                        _ => return Err("form state border requires #RGB or #RRGGBB".into()),
                    };
                }
            }
            if states.last().is_none_or(|&(_, c)| c != colors) {
                states.push((*width, colors));
            }
        }
        write!(self.fields,"Field{{node:{i},looks:&[{looks}],id:{id:?},group:{group:?},kind:Kind::{kind},value:{value:?},label:{label:?},disabled:{disabled},readonly:{readonly},options:&{options:?},states:&{states:?}}},").unwrap();
        Ok(())
    }
    pub fn emit(self, source: &mut String) {
        if self.count == 0 {
            return;
        }
        write!(source,"fn form_fields(&self)->&'static [sprig_native::forms::Field]{{use sprig_native::forms::{{Field,Kind}};&[{}]}}
          fn form_key(&self,index:usize,row:usize)->&str{{match index{{{}_=>\"\"}}}}
          fn form_value(&self,index:usize,row:usize)->&str{{match index{{{}_=>\"\"}}}}
          fn form_change(&mut self,index:usize,row:usize,value:&str){{match index{{{}_=>{{}}}}}}
          fn document_scroll(&self,page:&Self::Page)->(f32,f32){{self.ui.document_scroll(page)}}
          fn flow<'a>(&'a self,p:&'a Self::Page)->Option<&'a sprig_native::forms::Flow>{{Some(&p.flow)}}",self.fields,self.keys,self.values,self.updates).unwrap();
    }
}
