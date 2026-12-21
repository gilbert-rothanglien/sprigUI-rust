use cssparser::{Delimiter, ParseError, Parser, Token, parse_important};
use scraper::{ElementRef, Selector};
use selectors::parser::{ParseRelative, SelectorList};
use std::collections::BTreeMap;

pub type Style = BTreeMap<String, String>;
type Declaration = (String, String, bool);
struct Rule {
    selector: Selector,
    weight: u32,
    range: (u32, u32),
    declarations: Vec<Declaration>,
}

#[derive(Default)]
pub struct Sheet {
    rules: Vec<Rule>,
    pub keyframes: BTreeMap<String, Vec<(f32, Style)>>,
    pub skipped: Vec<String>,
    pub boundaries: Vec<u32>,
}

// A selector depends on the document, not on the active width interval.
pub struct Matches {
    indices: Vec<usize>,
    inline: Vec<Declaration>,
    dimensions: [Option<u32>; 2],
}

fn raw<'i>(p: &mut Parser<'i>) -> Result<&'i str, ParseError<()>> {
    let start = p.position();
    while p.next_including_whitespace_and_comments().is_ok() {}
    Ok(p.slice_from(start).trim())
}

fn declarations(input: &str, skipped: &mut Vec<String>) -> Vec<Declaration> {
    let mut list = Vec::new();
    let mut p = Parser::new(input);
    while !p.is_exhausted() {
        if p.try_parse(|p| p.expect_semicolon()).is_ok() {
            continue;
        }
        let start = p.position();
        let decl: Result<_, ParseError<()>> = p.parse_until_after(Delimiter::Semicolon, |part| {
            let mut name = part.expect_ident_cloned()?.to_string();
            if !name.starts_with("--") {
                name.make_ascii_lowercase();
            }
            part.expect_colon()?;
            let start = part.position();
            let mut important = false;
            let mut end = part.position();
            while !part.is_exhausted() {
                end = part.position();
                if part
                    .try_parse(|q| {
                        parse_important(q)?;
                        q.expect_exhausted()
                    })
                    .is_ok()
                {
                    important = true;
                    break;
                }
                if matches!(
                    part.next()?,
                    Token::Function(_)
                        | Token::ParenthesisBlock
                        | Token::SquareBracketBlock
                        | Token::CurlyBracketBlock
                ) {
                    part.parse_nested_block(raw)?;
                }
            }
            if !important {
                end = part.position();
            }
            Ok((name, part.slice(start..end).trim().to_owned(), important))
        });
        if let Ok(d) = decl
            && !d.1.is_empty()
        {
            list.push(d);
        } else {
            skipped.push(format!(
                "invalid declaration {:?}",
                p.slice_from(start).trim()
            ));
        }
    }
    list
}

fn media(header: &str) -> Option<(u32, u32)> {
    let lower = header.to_ascii_lowercase();
    let conditions = lower.strip_prefix("@media")?.trim();
    let (mut min, mut max) = (0, u32::MAX);
    for (i, clause) in conditions.split("and").enumerate() {
        let clause = clause.trim();
        if i == 0 && matches!(clause, "screen" | "all" | "only screen") {
            continue;
        }
        let expr = clause.strip_prefix('(')?.strip_suffix(')')?.trim();
        let (op, v) = if let Some((key, value)) = expr.split_once(':') {
            (
                match key.trim() {
                    "min-width" => ">=",
                    "max-width" => "<=",
                    "width" => "=",
                    _ => return None,
                },
                value,
            )
        } else {
            let rest = expr.strip_prefix("width")?.trim_start();
            let op = [">=", "<=", ">", "<", "="]
                .into_iter()
                .find(|op| rest.starts_with(op))?;
            (op, &rest[op.len()..])
        };
        let px = v.trim().strip_suffix("px")?.trim().parse::<u32>().ok()?;
        match op {
            ">=" => min = min.max(px),
            "<=" => max = max.min(px),
            ">" => min = min.max(px.checked_add(1)?),
            "<" => max = max.min(px.checked_sub(1)?),
            _ => {
                min = min.max(px);
                max = max.min(px);
            }
        }
    }
    Some((min, max))
}

// Resolve font-relative lengths once per compiled width variant.
pub fn lengths(style: &mut Style, parent: &Style, root: f32) -> f32 {
    fn pixels(v: &str) -> Option<f32> {
        v.strip_suffix("px")?
            .parse::<f32>()
            .ok()
            .filter(|n| n.is_finite())
    }
    fn relative(v: &str, em: f32, rem: f32, font: bool) -> Option<f32> {
        let (number, unit) = if let Some(n) = v.strip_suffix("rem") {
            (n, rem)
        } else if let Some(n) = v.strip_suffix("em") {
            (n, em)
        } else if font {
            (v.strip_suffix('%')?, em / 100.)
        } else {
            return None;
        };
        let result = number.parse::<f32>().ok()? * unit;
        result.is_finite().then_some(result)
    }
    let parent_size = parent
        .get("font-size")
        .and_then(|s| pixels(s))
        .unwrap_or(16.);
    if let Some(value) = style.get_mut("font-size")
        && let Some(px) = relative(value, parent_size, root, true)
    {
        *value = format!("{px}px");
    }
    let size = style
        .get("font-size")
        .and_then(|s| pixels(s))
        .unwrap_or(parent_size);
    for (name, v) in style.iter_mut() {
        if !v.contains("em")
            || !matches!(
                name.as_str(),
                "padding"
                    | "padding-top"
                    | "padding-bottom"
                    | "padding-left"
                    | "padding-right"
                    | "margin"
                    | "margin-top"
                    | "margin-bottom"
                    | "margin-left"
                    | "margin-right"
                    | "width"
                    | "height"
                    | "min-width"
                    | "min-height"
                    | "max-width"
                    | "max-height"
                    | "gap"
                    | "row-gap"
                    | "column-gap"
                    | "top"
                    | "left"
                    | "right"
                    | "bottom"
                    | "inset"
                    | "border-radius"
                    | "flex-basis"
            )
        {
            continue;
        }
        *v = v
            .split_whitespace()
            .map(|part| {
                relative(part, size, root, false)
                    .map_or_else(|| part.to_string(), |n| format!("{n}px"))
            })
            .collect::<Vec<_>>()
            .join(" ");
    }
    size
}

impl Sheet {
    pub fn parse(&mut self, css: &str) {
        self.read(css, (0, u32::MAX), 0);
    }
    fn read(&mut self, css: &str, range: (u32, u32), depth: u8) {
        let mut p = Parser::new(css);
        while !p.is_exhausted() {
            let Ok(pre) =
                p.parse_until_before(Delimiter::CurlyBracketBlock | Delimiter::Semicolon, raw)
            else {
                break;
            };
            if p.try_parse(|p| p.expect_semicolon()).is_ok() {
                self.skipped.push(pre.into());
                continue;
            }
            if p.expect_curly_bracket_block().is_err() {
                self.skipped.push(pre.into());
                break;
            }
            let Ok(body) = p.parse_nested_block(raw) else {
                break;
            };
            if let Some(name) = pre.strip_prefix("@keyframes ") {
                if let Some(frames) = frames(body, &mut self.skipped) {
                    self.keyframes.insert(name.trim().into(), frames);
                } else {
                    self.skipped.push(pre.into());
                }
                continue;
            }
            if pre.starts_with('@') {
                if let Some((lo, hi)) = media(pre)
                    && depth < 16
                {
                    let bounds = (lo.max(range.0), hi.min(range.1));
                    if bounds.0 <= bounds.1 {
                        self.read(body, bounds, depth + 1);
                    }
                } else {
                    self.skipped.push(pre.into());
                }
                continue;
            }
            let decls = declarations(body, &mut self.skipped);
            let Ok(parts) = Parser::new(pre).parse_comma_separated(raw) else {
                self.skipped.push(pre.into());
                continue;
            };
            for text in parts {
                // Compile terminal :hover into a separate paint-only cascade.
                let hover = text.strip_suffix(":hover");
                let state = ["focus", "checked", "disabled"]
                    .into_iter()
                    .find_map(|name| {
                        text.strip_suffix(&format!(":{name}"))
                            .map(|base| (base, name))
                    });
                let declarations = if let Some((_, state)) = state {
                    if decls.iter().any(|(k, _, _)| k != "border-color") {
                        self.skipped.push(text.into());
                    }
                    decls
                        .iter()
                        .filter(|(k, _, _)| k == "border-color")
                        .map(|(k, v, p)| (format!("-sprig-{state}-{k}"), v.clone(), *p))
                        .collect()
                } else if hover.is_some() {
                    let paint: Vec<_> = decls
                        .iter()
                        .filter(|(key, _, _)| {
                            crate::motion::PROPS.contains(&key.as_str())
                                || matches!(key.as_str(), "transform" | "opacity")
                        })
                        .map(|(key, value, important)| {
                            (format!("-sprig-hover-{key}"), value.clone(), *important)
                        })
                        .collect();
                    if paint.len() != decls.len() {
                        self.skipped.push(text.into());
                    }
                    if paint.is_empty() {
                        continue;
                    }
                    paint
                } else {
                    decls.clone()
                };
                let text = state.map(|(base, _)| base).or(hover).unwrap_or(text);
                let Ok(selector) = Selector::parse(text) else {
                    self.skipped.push(text.into());
                    continue;
                };
                let Ok(list) = SelectorList::parse(
                    &scraper::selector::Parser,
                    &mut Parser::new(text),
                    ParseRelative::No,
                ) else {
                    self.skipped.push(text.into());
                    continue;
                };
                self.rules.push(Rule {
                    selector,
                    weight: list.slice()[0].specificity(),
                    range,
                    declarations,
                });
            }
        }
    }
    pub fn prepare(
        &mut self,
        elements: &[Option<ElementRef<'_>>],
    ) -> (usize, Vec<Option<Matches>>) {
        let mut used = vec![false; self.rules.len()];
        let matches = elements
            .iter()
            .map(|el| {
                el.map(|el| {
                    let mut indices = Vec::new();
                    for (i, r) in self.rules.iter().enumerate() {
                        if r.selector.matches(&el) {
                            used[i] = true;
                            indices.push(i);
                        }
                    }
                    Matches {
                        dimensions: ["width", "height"].map(|k| {
                            if matches!(el.value().name(), "img" | "canvas" | "video") {
                                el.attr(k)?.trim().parse().ok()
                            } else {
                                None
                            }
                        }),
                        indices,
                        inline: el
                            .attr("style")
                            .map(|s| declarations(s, &mut self.skipped))
                            .unwrap_or_default(),
                    }
                })
            })
            .collect();
        self.boundaries = vec![0];
        for (r, hit) in self.rules.iter().zip(&used) {
            if !hit {
                continue;
            }
            self.boundaries.push(r.range.0);
            if let Some(end) = r.range.1.checked_add(1) {
                self.boundaries.push(end);
            }
        }
        self.boundaries.sort_unstable();
        self.boundaries.dedup();
        (used.iter().filter(|v| !**v).count(), matches)
    }

    pub fn cascade(&self, element: &Matches, parent: &Style, width: u32) -> Style {
        let mut winners = BTreeMap::new();
        let matching = element
            .indices
            .iter()
            .map(|&i| &self.rules[i])
            .filter(|r| width >= r.range.0 && width <= r.range.1)
            .map(|r| (r.weight, &r.declarations))
            .chain([(u32::MAX, &element.inline)]);
        for (weight, list) in matching {
            for (name, value, important) in list {
                let rank = (*important, weight);
                if winners.get(name).is_none_or(|(prev, _)| rank >= *prev) {
                    winners.insert(name, (rank, value));
                }
            }
        }
        let mut result = Style::new();
        for (key, dim) in ["width", "height"].into_iter().zip(element.dimensions) {
            if let Some(px) = dim
                && !winners.keys().any(|k| k.as_str() == key)
            {
                result.insert(key.to_owned(), format!("{px}px"));
            }
        }
        for (key, value) in parent {
            if inherited(key) {
                result.insert(key.clone(), value.clone());
            }
        }
        for (name, (_, value)) in winners {
            if value == "inherit" || (value == "unset" && inherited(name)) {
                if let Some(v) = parent.get(name) {
                    result.insert(name.clone(), v.clone());
                }
            } else if matches!(value.as_str(), "initial" | "unset") {
                result.remove(name);
            } else {
                result.insert(name.clone(), value.clone());
            }
        }
        if !result.values().any(|v| {
            v.as_bytes()
                .windows(4)
                .any(|w| w.eq_ignore_ascii_case(b"var("))
        }) {
            return result;
        }
        let source: Style = result
            .iter()
            .filter(|(k, _)| k.starts_with("--"))
            .map(|(k, v)| (k.clone(), v.clone()))
            .collect();
        result.retain(|key, value| {
            if !value.contains('(') {
                return true;
            }
            let mut stack = vec![key.as_str()];
            if let Some(v) = substitute(value, &source, &mut stack, 0) {
                *value = v;
                true
            } else {
                false
            }
        });
        result
    }
}

pub fn inherited(key: &str) -> bool {
    key.starts_with("--")
        || matches!(
            key,
            "color"
                | "font"
                | "font-family"
                | "font-size"
                | "font-weight"
                | "font-style"
                | "line-height"
                | "text-align"
                | "visibility"
                | "cursor"
                | "letter-spacing"
                | "white-space"
                | "direction"
        )
}

fn substitute<'a>(
    value: &str,
    source: &'a Style,
    stack: &mut Vec<&'a str>,
    depth: u8,
) -> Option<String> {
    if depth > 32 {
        return None;
    }
    if !value.contains('(') {
        return Some(value.into());
    }
    let mut p = Parser::new(value);
    let mut output = String::new();
    let mut start = p.position();
    loop {
        let before = p.position();
        let Ok(token) = p.next_including_whitespace_and_comments() else {
            break;
        };
        if let Token::Function(name) = token {
            let var = name.eq_ignore_ascii_case("var");
            let after = p.position();
            output.push_str(p.slice(start..if var { before } else { after }));
            let body = p.parse_nested_block(raw).ok()?;
            if var {
                let mut args = Parser::new(body);
                let key = args.parse_until_after(Delimiter::Comma, raw).ok()?;
                let resolved = source.get_key_value(key).and_then(|(k, v)| {
                    if stack.contains(&k.as_str()) {
                        return None;
                    }
                    stack.push(k);
                    let result = substitute(v, source, stack, depth + 1);
                    stack.pop();
                    result
                });
                let v = match resolved {
                    Some(v) => v,
                    None if !args.is_exhausted() => {
                        substitute(raw(&mut args).ok()?, source, stack, depth + 1)?
                    }
                    None => return None,
                };
                output.push_str(&v);
            } else {
                output.push_str(&substitute(body, source, stack, depth + 1)?);
                output.push(')');
            }
            if output.len() > 65536 {
                return None;
            }
            start = p.position();
        }
    }
    output.push_str(p.slice_from(start));
    Some(output)
}

fn frames(input: &str, skipped: &mut Vec<String>) -> Option<Vec<(f32, Style)>> {
    let mut p = Parser::new(input);
    let mut frames = vec![];
    while !p.is_exhausted() {
        let keys = p
            .parse_until_before(Delimiter::CurlyBracketBlock, raw)
            .ok()?;
        p.expect_curly_bracket_block().ok()?;
        let style: Style = declarations(p.parse_nested_block(raw).ok()?, skipped)
            .into_iter()
            .filter(|(_, _, important)| !*important)
            .map(|(k, v, _)| (k, v))
            .collect();
        for key in keys.split(',').map(str::trim) {
            let offset = match key {
                "from" => 0.,
                "to" => 1.,
                k => k.strip_suffix('%')?.parse::<f32>().ok()? / 100.,
            };
            if !(0.0..=1.0).contains(&offset) {
                return None;
            }
            frames.push((offset, style.clone()));
        }
    }
    frames.sort_by(|a, b| a.0.total_cmp(&b.0));
    Some(frames)
}
