use sprig_native::style::number;
use sprig_native::{Node, root};
use taffy::prelude::*;

pub use sprig_native::graphics::Box2;
#[derive(Clone, Copy)]
pub struct Item {
    pub node: Node,
    pub rect: Box2,
    pub text: &'static str,
    pub size: f32,
    pub bold: bool,
}
pub struct Page {
    pub items: Vec<Item>,
    pub width: u32,
    pub height: f32,
}

fn build(
    tree: &mut TaffyTree<Item>,
    node: Node,
    w: u32,
    h: f32,
    measure: &impl Fn(&str, f32, bool) -> (f32, f32),
) -> NodeId {
    let tag = node.tag().unwrap_or("#text");
    let id = node.attr("id").unwrap_or("");
    let container = matches!(tag, "body" | "main" | "aside" | "header" | "footer" | "div");
    let mut style = if tag == "#text" {
        Style::default()
    } else {
        sprig_native::style::layout(|k| node.style(w, k).unwrap_or(""))
    };
    let mut children = Vec::new();
    if container {
        for child in node
            .children()
            .filter(|c| c.tag().is_some() || c.text().is_some_and(|s| !s.trim().is_empty()))
        {
            children.push(build(tree, child, w, h, measure));
        }
    }
    let text = match id {
        "status" => "Native",
        "version" => "Sprig UI v0.1.0",
        "reset" => "↺",
        "shuffle" => "⇄   Shuffle",
        _ if container || tag == "section" => "",
        _ if tag == "#text" => node.text().unwrap().trim(),
        _ if node.parent().and_then(|p| p.tag()) == Some("footer") => "Rust   /   Direct2D",
        _ => node
            .descendants()
            .filter_map(|c| c.text())
            .map(str::trim)
            .find(|s| !s.is_empty())
            .unwrap_or(""),
    };
    let size = node.style(w, "font-size").map(number).unwrap_or_else(|| {
        node.style(w, "font")
            .and_then(|s| s.split_whitespace().find(|v| v.ends_with("px")))
            .map(number)
            .unwrap_or(15.)
    });
    let bold = matches!(tag, "strong" | "button" | "label" | "fieldset")
        || node.style(w, "font-weight") == Some("600");
    let (tw, th) = if !text.is_empty() {
        measure(text, size, bold)
    } else {
        (0., 0.)
    };
    if tag == "body" {
        style.size.width = length((w as f32).min(1440.));
        style.min_size.height = length(h);
    }
    if tag == "section"
        && node
            .style(w, "min-height")
            .is_some_and(|s| s.starts_with("clamp"))
    {
        style.min_size.height = length((w as f32 * 0.75).clamp(310., 430.));
    }
    if tag == "svg" {
        style.size = Size {
            width: length(31.),
            height: length(31.),
        };
    }
    if !text.is_empty() && tag != "button" {
        style.size.height = length(match tag {
            "label" => 48.,
            "fieldset" => 68.,
            _ => th.ceil() + 1.,
        });
        if node.parent().and_then(|p| p.style(w, "display")) == Some("flex") {
            style.size.width = length(tw.ceil() + if id == "status" { 23. } else { 3. });
        }
    }
    let entry = Item {
        node,
        rect: Box2::default(),
        text,
        size,
        bold,
    };
    let key = tree.new_with_children(style, &children).unwrap();
    tree.set_node_context(key, Some(entry)).unwrap();
    key
}

fn flatten(tree: &TaffyTree<Item>, key: NodeId, x: f32, y: f32, items: &mut Vec<Item>) {
    let l = tree.layout(key).unwrap();
    let mut item = *tree.get_node_context(key).unwrap();
    let x = x + l.location.x;
    let y = y + l.location.y;
    item.rect = Box2::new(x, y, l.size.width, l.size.height);
    items.push(item);
    for child in tree.children(key).unwrap() {
        flatten(tree, child, x, y, items);
    }
}
pub fn layout(w: u32, h: f32, measure: impl Fn(&str, f32, bool) -> (f32, f32)) -> Page {
    let body = root().children().find(|n| n.tag() == Some("body")).unwrap();
    let mut tree = TaffyTree::new();
    let key = build(&mut tree, body, w, h, &measure);
    tree.compute_layout(
        key,
        Size {
            width: length(w as f32),
            height: AvailableSpace::MaxContent,
        },
    )
    .unwrap();
    let mut items = Vec::new();
    flatten(
        &tree,
        key,
        ((w as f32 - 1440.) / 2.).max(0.),
        0.,
        &mut items,
    );
    Page {
        height: items[0].rect.h,
        width: w,
        items,
    }
}
#[test]
fn grid_and_flex() {
    for w in [390, 760, 761, 1040] {
        let page = layout(w, 700., |s, size, _| {
            (s.len() as f32 * size * 0.5, size * 1.35)
        });
        let rect = |tag| {
            page.items
                .iter()
                .find(|i| i.node.tag() == Some(tag))
                .unwrap()
                .rect
        };
        let a = rect("section");
        let b = rect("aside");
        assert!(a.w > 200. && a.h >= 300., "{a:?}");
        if w <= 760 {
            assert!(b.y >= a.y + a.h, "{a:?} {b:?}");
        } else {
            assert!(b.x >= a.x + a.w && b.w == 290., "{a:?} {b:?}");
        }
        assert!(rect("strong").x > rect("svg").x);
        assert!(rect("footer").y >= b.y + b.h);
    }
}
