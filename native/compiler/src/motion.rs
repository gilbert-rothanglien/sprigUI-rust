//! Compile the supported CSS shorthands to numeric paint tracks.
use crate::Image;
use std::fmt::Write;

pub(crate) const PROPS: [&str; 3] = ["background-color", "border-color", "border-radius"];
pub(crate) fn value(prop: &str, s: &str) -> Option<u32> {
    if prop == "border-radius" {
        return s.strip_suffix("px").unwrap_or(s).parse().ok();
    }
    let hex = s.strip_prefix('#')?;
    let n = u32::from_str_radix(hex, 16).ok()?;
    match hex.len() {
        6 => Some(n),
        3 => Some(((n & 0xf00) << 8 | (n & 0xf0) << 4 | n & 15) * 17),
        _ => None,
    }
}
fn seconds(s: &str) -> Option<f32> {
    let v = if let Some(ms) = s.strip_suffix("ms") {
        ms.parse::<f32>().ok()? / 1000.
    } else {
        s.strip_suffix('s')?.parse().ok()?
    };
    v.is_finite().then_some(v)
}
pub(crate) type Timing<'a> = (&'a str, f32, f32, u8, u32, bool, bool);
pub(crate) fn timing<'a>(kind: &str, part: &'a str) -> Option<Timing<'a>> {
    let mut words = part.split_whitespace();
    let name = words.next()?;
    let duration = words.next().and_then(seconds).filter(|t| *t > 0.)?;
    let (mut delay, mut curve, mut repeat, mut alternate, mut keep) = (0., 1, 1u32, false, false);
    for word in words {
        match word {
            "linear" => curve = 0,
            "ease" => curve = 1,
            "ease-in" => curve = 2,
            "ease-out" => curve = 3,
            "ease-in-out" => curve = 4,
            "infinite" if kind == "animation" => repeat = 0,
            "alternate" if kind == "animation" => alternate = true,
            "forwards" if kind == "animation" => keep = true,
            _ if seconds(word).is_some() => delay = seconds(word).unwrap(),
            _ if kind == "animation" => repeat = word.parse::<u32>().ok().filter(|n| *n > 0)?,
            _ => return None,
        }
    }
    Some((name, duration, delay, curve, repeat, alternate, keep))
}
impl Image {
    pub(crate) fn motion(&self) -> Result<String, String> {
        let get = |m: u16, k: &str| {
            self.maps[m as usize]
                .iter()
                .find(|&&(key, _)| self.strings[key as usize] == k)
                .map(|&(_, v)| self.strings[v as usize].as_str())
        };
        let mut out = String::new();
        for (i, (width, row)) in self.variants.iter().enumerate() {
            let end = self.variants.get(i + 1).map_or(u32::MAX, |next| next.0 - 1);
            for (index, &map) in row.iter().enumerate() {
                for kind in ["transition", "animation"] {
                    let Some(spec) = get(map, kind).filter(|s| *s != "none") else {
                        continue;
                    };
                    let Some(id) = get(self.nodes[index][4], "id").filter(|s| !s.contains('{'))
                    else {
                        continue;
                    };
                    for part in spec.split(',') {
                        let bad = || format!("unsupported {kind} on #{id}: {part}");
                        let (name, duration, delay, curve, repeat, alternate, keep) =
                            timing(kind, part).ok_or_else(bad)?;
                        for (property, prop) in PROPS.iter().enumerate() {
                            let mut stops = Vec::new();
                            if kind == "animation" {
                                for (at, style) in self.keyframes.get(name).ok_or_else(bad)? {
                                    if let Some(v) = style.get(*prop) {
                                        stops.push((*at, value(prop, v).ok_or_else(bad)?));
                                    }
                                }
                                if stops.is_empty() {
                                    continue;
                                }
                                if stops.first().unwrap().0 != 0. || stops.last().unwrap().0 != 1. {
                                    return Err(bad());
                                }
                            } else if name != *prop && name != "all" {
                                continue;
                            }
                            let hover = get(map, &format!("-sprig-hover-{prop}"))
                                .map(|v| value(prop, v).ok_or_else(bad))
                                .transpose()?;
                            write!(out,"sprig_native::motion::Track{{id:{id:?},min:{width},max:{end},property:{property},duration:{duration:?},delay:{delay:?},curve:{curve},repeat:{repeat},alternate:{alternate},keep:{keep},hover:{hover:?},stops:&{stops:?}}},").unwrap();
                        }
                    }
                }
            }
        }
        Ok(if out.is_empty() {
            out
        } else {
            format!(".with_motion(&[{out}])")
        })
    }
}

#[test]
fn only_referenced_motion() {
    let src = crate::compile(
        r#"<style>
    #a {transition:background-color 250ms ease-out; animation:pulse 1.5s infinite}
    #a:hover {background-color:#abc}
    @keyframes pulse {to {border-radius:3px} from {border-radius:1px} 50% {border-radius:7px}}
    @keyframes unused {from {border-radius:999px}}
    </style><button id="a"></button>"#,
    )
    .reactive_rust()
    .unwrap();
    assert!(src.contains("duration:0.25") && src.contains("hover:Some(11189196)"));
    assert!(src.contains("[(0.0, 1), (0.5, 7), (1.0, 3)]"));
    assert!(!src.contains("999px"));
}
