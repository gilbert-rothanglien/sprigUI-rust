use taffy::prelude::*;
pub fn number(s: &str) -> f32 {
    s.trim_end_matches("px")
        .parse::<f32>()
        .ok()
        .filter(|v| v.is_finite())
        .unwrap_or_default()
}
fn dim(s: &str) -> Dimension {
    if let Some(p) = s.strip_suffix('%') {
        percent(number(p) / 100.)
    } else if s.ends_with("px") || s == "0" {
        length(number(s))
    } else {
        auto()
    }
}
fn dist(s: &str) -> LengthPercentage {
    if let Some(p) = s.strip_suffix('%') {
        percent(number(p) / 100.)
    } else {
        length(number(s))
    }
}
fn edges<T: Copy>(s: &str, f: impl Fn(&str) -> T) -> Rect<T> {
    let mut iter = s.split_whitespace().map(&f);
    let top = iter.next().unwrap_or_else(|| f("0"));
    let right = iter.next().unwrap_or(top);
    let bottom = iter.next().unwrap_or(top);
    let left = iter.next().unwrap_or(right);
    Rect {
        top,
        right,
        bottom,
        left,
    }
}
pub fn layout<'a>(get: impl Fn(&str) -> &'a str) -> Style {
    let tracks = |s: &str| {
        let (count, pattern) = s
            .strip_prefix("repeat(")
            .and_then(|s| s.strip_suffix(')'))
            .and_then(|s| s.split_once(','))
            .and_then(|(count, pattern)| {
                Some((count.trim().parse::<usize>().ok()?.clamp(1, 256), pattern))
            })
            .unwrap_or((1, s));
        (0..count)
            .flat_map(|_| pattern.split_whitespace())
            .take(1024)
            .map(|v| {
                if let Some(num) = v.strip_suffix("fr") {
                    fr(number(num).max(0.))
                } else if let Some(p) = v.strip_suffix('%') {
                    percent(number(p) / 100.)
                } else if v.ends_with("px") {
                    length(number(v))
                } else {
                    auto()
                }
            })
            .collect()
    };
    let mut gap = get("gap").split_whitespace();
    let row = gap.next().unwrap_or("0");
    let col = gap.next().unwrap_or(row);
    #[cfg(feature = "layout-extras")]
    let (row, col) = (
        match get("row-gap") {
            "" => row,
            v => v,
        },
        match get("column-gap") {
            "" => col,
            v => v,
        },
    );
    let mut s = Style {
        display: match get("display") {
            "grid" => Display::Grid,
            "flex" => Display::Flex,
            "none" => Display::None,
            _ => Display::Block,
        },
        size: Size {
            width: dim(get("width")),
            height: dim(get("height")),
        },
        min_size: Size {
            width: length(0.),
            height: if get("min-height").ends_with("px") {
                length(number(get("min-height")))
            } else {
                auto()
            },
        },
        padding: edges(get("padding"), dist),
        margin: edges(get("margin"), |v| {
            if v == "auto" {
                auto()
            } else {
                length(number(v))
            }
        }),
        gap: Size {
            width: dist(col),
            height: dist(row),
        },
        grid_template_columns: tracks(get("grid-template-columns")),
        grid_template_rows: tracks(get("grid-template-rows")),
        ..Default::default()
    };
    let len = |v: &str| -> LengthPercentageAuto {
        if v == "auto" || v.is_empty() {
            auto()
        } else if let Some(p) = v.strip_suffix('%') {
            percent(number(p) / 100.)
        } else {
            length(number(v))
        }
    };
    s.max_size = Size {
        width: len(get("max-width")),
        height: len(get("max-height")),
    };
    if !get("min-width").is_empty() {
        s.min_size.width = len(get("min-width"));
    }
    macro_rules! side {
        ($field:ident,$edge:literal) => {
            let v = get(concat!("margin-", $edge));
            if !v.is_empty() {
                s.margin.$field = len(v);
            }
            let v = get(concat!("padding-", $edge));
            if !v.is_empty() {
                s.padding.$field = dist(v);
            }
        };
    }
    side!(left, "left");
    side!(top, "top");
    side!(right, "right");
    side!(bottom, "bottom");
    #[cfg(feature = "layout-extras")]
    {
        if get("box-sizing") == "content-box" {
            s.box_sizing = taffy::style::BoxSizing::ContentBox;
        }
        let ratio = get("aspect-ratio");
        if !ratio.is_empty() && ratio != "auto" {
            let (a, b) = ratio.split_once('/').unwrap_or((ratio, "1"));
            if let (Ok(a), Ok(b)) = (a.trim().parse::<f32>(), b.trim().parse::<f32>())
                && a > 0.
                && b > 0.
                && (a / b).is_finite()
            {
                s.aspect_ratio = Some(a / b);
            }
        }
        if get("position") == "absolute" {
            s.position = Position::Absolute;
        }
        if matches!(get("position"), "absolute" | "relative") {
            let mut inset = edges(get("inset"), len);
            macro_rules! offset {
                ($side:ident) => {
                    if !get(stringify!($side)).is_empty() {
                        inset.$side = len(get(stringify!($side)));
                    }
                };
            }
            if get("inset").is_empty() {
                inset = Rect {
                    left: auto(),
                    right: auto(),
                    top: auto(),
                    bottom: auto(),
                };
            }
            offset!(top);
            offset!(right);
            offset!(bottom);
            offset!(left);
            s.inset = inset;
        }
    }
    s.flex_direction = match get("flex-direction") {
        "column" => FlexDirection::Column,
        "column-reverse" => FlexDirection::ColumnReverse,
        "row-reverse" => FlexDirection::RowReverse,
        _ => FlexDirection::Row,
    };
    if get("flex-wrap") == "wrap" {
        s.flex_wrap = FlexWrap::Wrap;
    }
    s.flex_grow = number(get("flex-grow")).max(0.);
    if !get("flex-shrink").is_empty() {
        s.flex_shrink = number(get("flex-shrink")).max(0.);
    }
    if !get("flex-basis").is_empty() {
        s.flex_basis = dim(get("flex-basis"));
    }
    if let Ok(grow) = get("flex").parse::<f32>()
        && grow.is_finite()
    {
        s.flex_grow = grow.max(0.);
        s.flex_basis = percent(0.);
    }
    if get("align-items") == "flex-start" {
        s.align_items = AlignItems::START;
    }
    if get("align-items") == "flex-end" {
        s.align_items = AlignItems::END;
    }
    if get("justify-content") == "flex-end" {
        s.justify_content = JustifyContent::END;
    }
    if get("justify-content") == "space-around" {
        s.justify_content = JustifyContent::SPACE_AROUND;
    }
    if get("align-self") == "center" {
        s.align_self = Some(AlignSelf::CENTER);
    }
    if get("align-items") == "center" {
        s.align_items = AlignItems::CENTER;
    }
    match get("justify-content") {
        #[cfg(feature = "layout-extras")]
        "space-evenly" => s.justify_content = JustifyContent::SPACE_EVENLY,
        "space-between" => s.justify_content = JustifyContent::SPACE_BETWEEN,
        "center" => s.justify_content = JustifyContent::CENTER,
        _ => {}
    }
    let border = |v: &str| length(number(v.split_whitespace().next().unwrap_or("")));
    s.border = Rect {
        left: border(get("border")),
        right: border(get("border")),
        top: border(get("border")),
        bottom: border(get("border")),
    };
    if !get("border-bottom").is_empty() {
        s.border.bottom = border(get("border-bottom"));
    }
    s
}

#[test]
fn repeated_tracks_and_gap() {
    let s = layout(|key| match key {
        "grid-template-columns" => "repeat(3, 1fr)",
        "gap" => "8px 20px",
        _ => "",
    });
    assert_eq!(s.grid_template_columns.len(), 3);
    assert_eq!(s.gap.width, length(20.));
    assert_eq!(s.gap.height, length(8.));
}

#[test]
#[cfg(feature = "layout-extras")]
fn offsets_and_gap_overrides() {
    let s = layout(|k| match k {
        "position" => "absolute",
        "inset" => "8px 12px",
        "left" => "5%",
        "gap" => "9px",
        "column-gap" => "7px",
        _ => "",
    });
    assert_eq!(s.position, Position::Absolute);
    assert_eq!(s.inset.left, percent(0.05));
    assert_eq!(s.inset.top, length(8.));
    assert_eq!(s.gap.width, length(7.));
    assert_eq!(s.gap.height, length(9.));
}

#[cfg(feature = "layout-extras")]
#[test]
fn content_box_and_ratio() {
    let s = layout(|k| match k {
        "box-sizing" => "content-box",
        "aspect-ratio" => "16 / 9",
        _ => "",
    });
    assert_eq!(s.box_sizing, taffy::style::BoxSizing::ContentBox);
    assert_eq!(s.aspect_ratio, Some(16. / 9.));
}
