//! Optional checks on the compiled document. No extra data enters the emitted tables.
use crate::Image;
use std::collections::BTreeMap;

fn property(key: &str, value: &str) -> Result<(), String> {
    let key = key.strip_prefix("-sprig-hover-").unwrap_or(key);
    if matches!(
        key,
        "-sprig-focus-border-color"
            | "-sprig-checked-border-color"
            | "-sprig-disabled-border-color"
    ) {
        return Ok(());
    }
    if key.starts_with("--") {
        return Ok(());
    }
    match key {
        "box-sizing" if !matches!(value, "content-box" | "border-box") => {
            return Err(format!("unsupported box-sizing {value:?}"));
        }
        "box-sizing" | "aspect-ratio" => {}
        "overflow" | "overflow-y"
            if matches!(value, "visible" | "auto" | "scroll" | "hidden" | "clip") => {}
        "position" if !matches!(value, "absolute" | "relative" | "static") => {
            return Err(format!("unsupported position {value:?}"));
        }
        "position"
        | "top"
        | "left"
        | "bottom"
        | "right"
        | "inset"
        | "row-gap"
        | "column-gap"
        | "display"
        | "width"
        | "height"
        | "min-height"
        | "min-width"
        | "max-height"
        | "max-width"
        | "margin"
        | "margin-top"
        | "margin-right"
        | "margin-bottom"
        | "margin-left"
        | "padding"
        | "padding-top"
        | "padding-right"
        | "padding-bottom"
        | "padding-left"
        | "align-items"
        | "align-self"
        | "justify-content"
        | "gap"
        | "grid-template-columns"
        | "grid-template-rows"
        | "flex"
        | "flex-direction"
        | "flex-wrap"
        | "flex-grow"
        | "flex-shrink"
        | "flex-basis"
        | "font"
        | "font-family"
        | "font-weight"
        | "font-size"
        | "font-style"
        | "text-align"
        | "text-decoration"
        | "color"
        | "background"
        | "background-color"
        | "border"
        | "border-bottom"
        | "border-color"
        | "border-radius"
        | "transform"
        | "transform-origin"
        | "opacity"
        | "perspective"
        | "animation"
        | "transition" => {}
        _ => return Err(format!("unsupported CSS property {key:?}")),
    }
    if !matches!(key, "font-family" | "font" | "animation" | "transition") {
        for part in value.split(|c: char| c.is_whitespace() || matches!(c, ',' | '(' | ')')) {
            let raw = ["px", "%", "deg", "rad", "turn", "fr"]
                .iter()
                .find_map(|unit| part.strip_suffix(unit))
                .unwrap_or(part);
            if raw.parse::<f32>().is_ok_and(|n| !n.is_finite()) {
                return Err(format!("non-finite CSS value {value:?} for {key}"));
            }
        }
    }
    Ok(())
}

impl Image {
    /// Check IDs, directive names and retained CSS before code generation.
    /// Reactive slot types and animation grammar are checked by the code generator.
    pub fn validate_strict(&self) -> Result<(), String> {
        if let Some(issue) = self.skipped.first() {
            return Err(format!("skipped CSS: {issue}"));
        }
        let mut ids = BTreeMap::new();
        for (index, node) in self.nodes.iter().enumerate() {
            for &(k, v) in &self.maps[node[4] as usize] {
                let key = self.strings[k as usize].as_str();
                let value = self.strings[v as usize].as_str();
                match key {
                    "id" if value.is_empty() || value.chars().any(|c| c.is_ascii_whitespace()) => {
                        return Err(format!("invalid id {value:?} at node {index}"));
                    }
                    "id" if !value.starts_with('{') => {
                        if let Some(first) = ids.insert(value, index) {
                            return Err(format!(
                                "duplicate id {value:?} at nodes {first} and {index}"
                            ));
                        }
                    }
                    "on:click" | "bind:value" | "bind:checked" => {}
                    _ if key.starts_with("on:") || key.starts_with("bind:") => {
                        return Err(format!("unsupported directive {key:?} at node {index}"));
                    }
                    _ => {}
                }
            }
        }
        let mut seen = vec![false; self.maps.len()];
        for (width, styles) in &self.variants {
            for (node, &id) in styles.iter().enumerate() {
                if std::mem::replace(&mut seen[id as usize], true) {
                    continue;
                }
                for &(k, v) in &self.maps[id as usize] {
                    property(&self.strings[k as usize], &self.strings[v as usize])
                        .map_err(|e| format!("{e} at node {node}, width {width}px"))?;
                }
            }
        }
        for (name, frames) in &self.keyframes {
            for (_, style) in frames {
                for (key, value) in style {
                    property(key, value).map_err(|e| format!("{e} in @keyframes {name}"))?;
                }
            }
        }
        Ok(())
    }
}
