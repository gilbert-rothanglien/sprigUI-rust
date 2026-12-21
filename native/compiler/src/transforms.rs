//! Compile once per distinct cascaded style, including responsive variants.
use crate::{Image, motion::timing};
type Op = (u8, [f32; 5]);
fn scalar(v: &str) -> Option<f32> {
    v.parse().ok().filter(|x: &f32| x.is_finite())
}
fn px(v: &str) -> Option<f32> {
    if v == "0" {
        Some(0.)
    } else {
        scalar(v.strip_suffix("px")?)
    }
}
fn len(v: &str) -> Option<(f32, f32)> {
    if let Some(p) = v.strip_suffix('%') {
        Some((0., scalar(p)? / 100.))
    } else {
        Some((px(v)?, 0.))
    }
}
fn angle(v: &str) -> Option<f32> {
    if v == "0" {
        return Some(0.);
    }
    if let Some(n) = v.strip_suffix("deg") {
        return Some(scalar(n)?.to_radians());
    }
    if let Some(n) = v.strip_suffix("turn") {
        return Some(scalar(n)? * std::f32::consts::TAU);
    }
    scalar(v.strip_suffix("rad")?)
}
fn opacity(v: &str) -> Option<f32> {
    Some(
        if let Some(n) = v.strip_suffix('%') {
            scalar(n)? / 100.
        } else {
            scalar(v)?
        }
        .clamp(0., 1.),
    )
}
fn list(mut value: &str) -> Option<Vec<Op>> {
    let mut ops = vec![];
    if value == "none" {
        return Some(ops);
    }
    while !value.trim().is_empty() {
        let (name, rest) = value.trim().split_once('(')?;
        let (args, tail) = rest.split_once(')')?;
        value = tail;
        let mut p = [0.; 5];
        let args: Vec<_> = args.split(',').map(str::trim).collect();
        let name = name.to_ascii_lowercase();
        let kind = match (name.as_str(), args.as_slice()) {
            ("translate" | "translatex", [x]) => {
                (p[0], p[3]) = len(x)?;
                0
            }
            ("translatey", [y]) => {
                (p[1], p[4]) = len(y)?;
                0
            }
            ("translatez", [z]) => {
                p[2] = px(z)?;
                0
            }
            ("translate", [x, y]) | ("translate3d", [x, y, _]) => {
                (p[0], p[3]) = len(x)?;
                (p[1], p[4]) = len(y)?;
                if args.len() == 3 {
                    p[2] = px(args[2])?;
                }
                0
            }
            ("scale" | "scalex" | "scaley" | "scalez", [v]) => {
                p[..3].fill(1.);
                let n = scalar(v)?;
                match name.as_str() {
                    "scalex" => p[0] = n,
                    "scaley" => p[1] = n,
                    "scalez" => p[2] = n,
                    _ => p[..2].fill(n),
                }
                1
            }
            ("scale", [x, y]) | ("scale3d", [x, y, _]) => {
                p[0] = scalar(x)?;
                p[1] = scalar(y)?;
                p[2] = if args.len() == 3 {
                    scalar(args[2])?
                } else {
                    1.
                };
                1
            }
            ("rotate" | "rotatex" | "rotatey" | "rotatez", [v]) => {
                p[0] = angle(v)?;
                match name.as_str() {
                    "rotatex" => 2,
                    "rotatey" => 3,
                    _ => 4,
                }
            }
            ("skewx" | "skew", [v]) => {
                p[0] = angle(v)?;
                5
            }
            ("skewy", [v]) => {
                p[1] = angle(v)?;
                5
            }
            ("skew", [x, y]) => {
                p[0] = angle(x)?;
                p[1] = angle(y)?;
                5
            }
            ("perspective", [v]) => {
                let d = px(v)?;
                if d <= 0. {
                    return None;
                }
                p[0] = -1. / d;
                6
            }
            _ => return None,
        };
        ops.push((kind, p));
    }
    Some(ops)
}
fn origin(s: &str) -> Option<[f32; 5]> {
    let mut a = s.split_whitespace();
    let mut x = a.next()?;
    let mut y = a.next().unwrap_or("center");
    if matches!(x, "top" | "bottom") || matches!(y, "left" | "right") {
        std::mem::swap(&mut x, &mut y);
    }
    let pos = |v| match v {
        "left" | "top" => Some((0., 0.)),
        "center" => Some((0., 0.5)),
        "right" | "bottom" => Some((0., 1.)),
        _ => len(v),
    };
    let (x, u) = pos(x)?;
    let (y, v) = pos(y)?;
    let z = px(a.next().unwrap_or("0"))?;
    a.next().is_none().then_some([x, y, z, u, v])
}
impl Image {
    pub(crate) fn transforms(&self) -> Result<String, String> {
        let mut rows = String::new();
        for (index, map) in self.maps.iter().enumerate() {
            let get = |name: &str| {
                map.iter()
                    .find(|&&(k, _)| self.strings[k as usize] == name)
                    .map(|&(_, v)| self.strings[v as usize].as_str())
            };
            let bad = || format!("unsupported CSS transform or timing in style {index}");
            let mut transition = [(0f32, 0f32, 0u8); 2];
            let mut animation = (0f32, 0f32, 0u8, 0u32, false, false);
            let mut transforms = String::new();
            let mut alpha = Vec::new();
            for kind in ["transition", "animation"] {
                if let Some(spec) = get(kind).filter(|s| *s != "none") {
                    for part in spec.split(',') {
                        let (name, d, delay, c, r, alt, keep) =
                            timing(kind, part).ok_or_else(bad)?;
                        if kind == "transition" {
                            for (i, prop) in ["transform", "opacity"].iter().enumerate() {
                                if name == *prop || name == "all" {
                                    transition[i] = (d, delay, c);
                                }
                            }
                        } else if let Some(frames) = self.keyframes.get(name) {
                            if !frames.iter().any(|(_, s)| {
                                s.contains_key("transform") || s.contains_key("opacity")
                            }) {
                                continue;
                            }
                            if animation.0 > 0. {
                                return Err(
                                    "one transform/opacity animation per style is supported".into(),
                                );
                            }
                            animation = (d, delay, c, r, alt, keep);
                            for (at, style) in frames {
                                if let Some(s) = style.get("transform") {
                                    let ops = list(s).ok_or_else(bad)?;
                                    transforms.push_str(&format!("({at:?},&{ops:?}),"));
                                }
                                if let Some(s) = style.get("opacity") {
                                    alpha.push((*at, opacity(s).ok_or_else(bad)?));
                                }
                            }
                        }
                    }
                }
            }
            if transforms.is_empty()
                && alpha.is_empty()
                && [
                    "transform",
                    "transform-origin",
                    "opacity",
                    "perspective",
                    "-sprig-hover-transform",
                    "-sprig-hover-opacity",
                ]
                .iter()
                .all(|p| get(p).is_none())
            {
                continue;
            }
            let base = get("transform").unwrap_or("none");
            let hover = list(get("-sprig-hover-transform").unwrap_or(base)).ok_or_else(bad)?;
            let base = list(base).ok_or_else(bad)?;
            let a = get("opacity").unwrap_or("1");
            let opacity = [
                opacity(a).ok_or_else(bad)?,
                opacity(get("-sprig-hover-opacity").unwrap_or(a)).ok_or_else(bad)?,
            ];
            let pivot = origin(get("transform-origin").unwrap_or("center")).ok_or_else(bad)?;
            let depth = match get("perspective") {
                None | Some("none") => 0.,
                Some(s) => px(s).filter(|x| *x > 0.).ok_or_else(bad)?,
            };
            rows.push_str(&format!("({index},sprig_native::transform::Spec{{base:&{base:?},hover:&{hover:?},opacity:{opacity:?},pivot:{pivot:?},depth:{depth:?},transition:{transition:?},animation:{animation:?},transforms:&[{transforms}],alpha:&{alpha:?}}}),"));
        }
        Ok(if rows.is_empty() {
            rows
        } else {
            format!(".with_transforms(&[{rows}])")
        })
    }
}
#[test]
fn css_transform_program() {
    assert!(
        list("perspective(500px) translate3d(20%, 2px, -4px) rotateY(.5turn) skewX(0) scale(2)")
            .is_some()
    );
    assert!(list("scale(NaN)").is_none());
    assert_eq!(origin("bottom left"), Some([0., 0., 0., 0., 1.]));
    let s = crate::compile(
        "<style>button:hover{transform:rotate(30deg);opacity:45%}</style><button id='a'>A</button>",
    );
    assert!(
        s.reactive_rust_with_transforms()
            .unwrap()
            .contains("with_transforms")
    );
    assert!(!s.reactive_rust().unwrap().contains("with_transforms"));
}
