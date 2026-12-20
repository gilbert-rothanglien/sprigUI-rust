include!(concat!(env!("OUT_DIR"), "/dom.rs"));

#[derive(Copy, Clone, Debug, PartialEq, Eq)]
pub struct Node(u16);
fn string(id: u16) -> &'static str {
    STRINGS[id as usize]
}
fn lookup(map: u16, name: &str) -> Option<&'static str> {
    MAPS[map as usize]
        .iter()
        .find(|(k, _)| string(*k) == name)
        .map(|(_, v)| string(*v))
}

pub fn root() -> Node {
    Node(0)
}
pub fn nodes() -> impl ExactSizeIterator<Item = Node> {
    (0..NODES.len() as u16).map(Node)
}
pub fn by_id(id: &str) -> Option<Node> {
    nodes().find(|n| n.attr("id") == Some(id))
}
impl Node {
    fn row(self) -> [u16; 5] {
        NODES[self.0 as usize]
    }
    pub fn parent(self) -> Option<Node> {
        let id = self.row()[0];
        (id != u16::MAX).then_some(Node(id))
    }
    pub fn descendants(self) -> impl Iterator<Item = Node> {
        (self.0 + 1..self.row()[1]).map(Node)
    }
    pub fn children(self) -> impl Iterator<Item = Node> {
        let mut i = self.0 + 1;
        let end = self.row()[1];
        std::iter::from_fn(move || {
            if i >= end {
                return None;
            }
            let n = Node(i);
            i = n.row()[1];
            Some(n)
        })
    }
    pub fn tag(self) -> Option<&'static str> {
        let id = self.row()[2];
        (id != 0).then(|| string(id))
    }
    pub fn text(self) -> Option<&'static str> {
        let id = self.row()[3];
        (id != 0).then(|| string(id))
    }
    pub fn attr(self, name: &str) -> Option<&'static str> {
        lookup(self.row()[4], name)
    }
    pub fn style(self, width: u32, property: &str) -> Option<&'static str> {
        let variant = WIDTHS.partition_point(|(start, _)| *start <= width) - 1;
        let element = if self.tag().is_some() {
            self
        } else {
            self.parent()?
        };
        lookup(WIDTHS[variant].1[element.0 as usize], property)
    }
}
/// Static payload including slice descriptors, excluding alignment and program code.
pub fn table_bytes() -> usize {
    use std::mem::size_of_val;
    size_of_val(NODES)
        + size_of_val(STRINGS)
        + size_of_val(MAPS)
        + size_of_val(WIDTHS)
        + STRINGS.iter().map(|s| s.len()).sum::<usize>()
        + MAPS.iter().map(|m| size_of_val(*m)).sum::<usize>()
        + WIDTHS.iter().map(|(_, v)| size_of_val(*v)).sum::<usize>()
}

#[test]
fn demo() {
    assert_eq!(root().tag(), Some("html"));
    assert_eq!(root().descendants().count() + 1, nodes().len());
    let main = nodes().find(|n| n.tag() == Some("main")).unwrap();
    assert_eq!(main.style(760, "grid-template-columns"), Some("1fr"));
    assert_eq!(main.style(761, "grid-template-columns"), Some("1fr 290px"));
    assert_eq!(main.style(800, "color"), Some("#193d33"));
    let shuffle = by_id("shuffle").unwrap();
    assert_eq!(shuffle.parent().unwrap().tag(), Some("aside"));
    assert!(
        shuffle
            .children()
            .any(|n| n.text().is_some_and(|s| s.contains("Shuffle")))
    );
    assert!(nodes().all(|n| !matches!(n.tag(), Some("script" | "style"))));
}
