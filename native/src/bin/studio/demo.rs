use super::{
    graphics::Graphics,
    layout::{Box2, Page},
};
use sprig_native::root;
const COLORS: [[u32; 3]; 5] = [
    [0x063e38, 0x139672, 0xd9ef66],
    [0x19245d, 0x197bd2, 0x74f6f3],
    [0x39145d, 0x9756cb, 0xffbde9],
    [0x771640, 0xe34854, 0xffc478],
    [0x7c300a, 0xed8822, 0xfff392],
];
const GREEN: u32 = 0x167354;
const INK: u32 = 0x193d33;
const LINE: u32 = 0xdce3db;
const LIMITS: [(i32, i32); 3] = [(5, 32), (-80, 80), (10, 90)];
pub struct Demo {
    values: [i32; 3],
    palette: usize,
    figure: u32,
    seed: u32,
    pub scroll: f32,
    drag: Option<(usize, Box2)>,
}
impl Default for Demo {
    fn default() -> Self {
        Self {
            values: [18, 36, 54],
            palette: 0,
            figure: 1,
            seed: 0x12345678,
            scroll: 0.,
            drag: None,
        }
    }
}
fn hex(s: &str) -> Option<u32> {
    u32::from_str_radix(s.strip_prefix('#')?, 16).ok()
}
fn slider(text: &str) -> usize {
    match text {
        "Petals" => 0,
        "Twist" => 1,
        _ => 2,
    }
}
impl Demo {
    fn shuffle(&mut self) {
        self.seed = self.seed.wrapping_mul(1664525).wrapping_add(1013904223);
        let v = self.seed;
        self.figure += 1;
        self.values = [
            5 + (v % 28) as i32,
            ((v >> 8) % 161) as i32 - 80,
            10 + ((v >> 16) % 81) as i32,
        ];
        self.palette = ((v >> 24) % 5) as usize;
    }
    pub fn release(&mut self) {
        self.drag = None;
    }
    pub fn slide(&mut self, x: f32) -> bool {
        if let Some((i, b)) = self.drag {
            let (min, max) = LIMITS[i];
            let value = min
                + (((x - b.x - 8.) / (b.w - 16.)).clamp(0., 1.) * (max - min) as f32).round()
                    as i32;
            let changed = self.values[i] != value;
            self.values[i] = value;
            return changed;
        }
        false
    }
    pub fn click(&mut self, page: &Page, x: f32, y: f32) {
        let y = y + self.scroll;
        for item in &page.items {
            let b = item.rect;
            if !b.contains((x, y)) {
                continue;
            }
            match item.node.attr("id") {
                Some("shuffle") => self.shuffle(),
                Some("reset") => {
                    *self = Self {
                        scroll: self.scroll,
                        seed: self.seed,
                        ..Default::default()
                    }
                }
                _ => {}
            }
            match item.node.tag() {
                Some("label") if y > b.y + 20. => {
                    self.drag = Some((slider(item.text), b));
                    self.slide(x);
                }
                Some("fieldset") => {
                    for i in 0..5 {
                        if (x - b.x - 19. - 46. * i as f32).hypot(y - b.y - 50.) <= 20. {
                            self.palette = i;
                        }
                    }
                }
                _ => {}
            }
        }
    }
    pub fn paint(&self, g: &Graphics, page: &Page, h: f32) -> windows::core::Result<()> {
        let w = page.width;
        let bg = root()
            .style(w, "background")
            .and_then(hex)
            .unwrap_or(0xfafbf8);
        g.begin(bg);
        for item in &page.items {
            let mut b = item.rect;
            b.y -= self.scroll;
            if b.y + b.h < 0. || b.y > h {
                continue;
            }
            let n = item.node;
            let get = |k| n.style(w, k).unwrap_or("");
            let color = hex(get("color")).unwrap_or(INK);
            let radius = get("border-radius")
                .trim_end_matches("px")
                .parse()
                .unwrap_or_default();
            let border = get("border").split_whitespace().last().and_then(hex);
            let fill = hex(get("background"));
            if fill.is_some() || border.is_some() {
                g.rect(b, radius, fill.unwrap_or(bg), border);
            }
            match n.tag().unwrap_or("") {
                "header" => g.rect(Box2::new(b.x, b.y + b.h - 1., b.w, 1.), 0., LINE, None),
                "svg" => {
                    g.text(b, "⚘", 30., false, GREEN, 0.5);
                }
                "section" => {
                    g.rect(b, radius, 0xf1f5ef, border);
                    for i in 1..(b.w / 18.) as i32 {
                        for j in 1..(b.h / 18.) as i32 {
                            g.dot(b.x + i as f32 * 18., b.y + j as f32 * 18., 0.85, 0xccd9ce);
                        }
                    }
                    g.flower(b, self.values, COLORS[self.palette])?;
                    g.text(
                        Box2::new(b.x + 22., b.y + 18., 120., 18.),
                        &format!("FIG. {:02}", self.figure),
                        12.,
                        false,
                        0x526e60,
                        0.,
                    );
                    g.text(
                        Box2::new(b.x + 22., b.y + b.h - 38., 160., 18.),
                        "Botanical studies",
                        12.,
                        false,
                        0x526e60,
                        0.,
                    );
                }
                "label" => {
                    let i = slider(item.text);
                    let (min, max) = LIMITS[i];
                    let value = self.values[i];
                    let line = Box2::new(b.x, b.y, b.w, 20.);
                    g.text(line, item.text, item.size, true, color, 0.);
                    g.text(
                        line,
                        &format!("{}{}", value, ["", "°", "%"][i]),
                        14.,
                        false,
                        GREEN,
                        1.,
                    );
                    let x = 8. + (b.w - 16.) * (value - min) as f32 / (max - min) as f32;
                    g.rect(Box2::new(b.x, b.y + 35., b.w, 6.), 3., LINE, None);
                    g.rect(Box2::new(b.x, b.y + 35., x, 6.), 3., GREEN, None);
                    g.dot(b.x + x, b.y + 38., 8., GREEN);
                }
                "fieldset" => {
                    g.text(
                        Box2::new(b.x, b.y, b.w, 20.),
                        item.text,
                        14.,
                        true,
                        color,
                        0.,
                    );
                    for (i, palette) in COLORS.iter().enumerate() {
                        let x = b.x + 19. + 46. * i as f32;
                        let y = b.y + 50.;
                        if i == self.palette {
                            g.dot(x, y, 20., INK);
                            g.dot(x, y, 18., bg);
                        }
                        g.dot(x, y, 15., palette[1]);
                    }
                }
                "button" => g.text(
                    b,
                    item.text,
                    if n.attr("id") == Some("reset") {
                        22.
                    } else {
                        15.
                    },
                    true,
                    if fill.is_some() { 0xffffff } else { color },
                    0.5,
                ),
                _ if n.attr("id") == Some("status") => {
                    g.dot(b.x + 6., b.y + b.h / 2., 4., GREEN);
                    g.text(b, item.text, item.size, false, color, 1.);
                }
                _ if !item.text.is_empty() => g.text(b, item.text, item.size, item.bold, color, 0.),
                _ => {}
            }
        }
        g.end()
    }
}
#[test]
fn interaction() {
    let page = super::layout::layout(1040, 700., |_, _, _| (40., 20.));
    let mut demo = Demo::default();
    for id in ["shuffle", "reset"] {
        let b = page
            .items
            .iter()
            .find(|i| i.node.attr("id") == Some(id))
            .unwrap()
            .rect;
        demo.click(&page, b.x + 5., b.y + 5.);
        assert_eq!(demo.figure, if id == "shuffle" { 2 } else { 1 });
    }
    let b = page.items.iter().find(|i| i.text == "Petals").unwrap().rect;
    demo.click(&page, b.x + 2., b.y + 37.);
    assert_eq!(demo.values[0], 5);
    demo.slide(b.x + b.w + 5.);
    assert_eq!(demo.values[0], 32);
}
