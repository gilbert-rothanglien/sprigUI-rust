include!(concat!(env!("OUT_DIR"), "/viewer.rs"));

#[derive(Clone, Copy)]
pub struct Tables {
    pub strings: &'static [&'static str],
    pub nodes: &'static [[u16; 5]],
    pub maps: &'static [&'static [(u16, u16)]],
    pub widths: &'static [(u32, &'static [u16])],
}
impl Default for Tables {
    fn default() -> Self {
        Self {
            strings: STRINGS,
            nodes: NODES,
            maps: MAPS,
            widths: WIDTHS,
        }
    }
}
#[derive(Default)]
pub struct Document {
    tables: Tables,
    #[cfg(feature = "live")]
    pub live: Option<sprig_compiler::Image>,
}

#[derive(Clone, Copy)]
pub struct Element<'a> {
    doc: &'a Document,
    pub(super) index: usize,
    #[cfg(feature = "reactive")]
    pub(super) row: Option<(u16, usize)>,
    pub width: u32,
    styles: &'a [u16],
}
impl Document {
    pub fn embedded(tables: Tables) -> Self {
        Self {
            tables,
            #[cfg(feature = "live")]
            live: None,
        }
    }
    #[cfg(feature = "live")]
    pub fn from_image(image: sprig_compiler::Image) -> Self {
        Self {
            live: Some(image),
            ..Default::default()
        }
    }
    pub fn root(&self, width: u32) -> Element<'_> {
        #[cfg(feature = "live")]
        if let Some(doc) = &self.live {
            let idx = doc.variants.partition_point(|(start, _)| *start <= width) - 1;
            return Element {
                doc: self,
                index: 0,
                #[cfg(feature = "reactive")]
                row: None,
                width,
                styles: &doc.variants[idx].1,
            };
        }
        let idx = self
            .tables
            .widths
            .partition_point(|(start, _)| *start <= width)
            - 1;
        Element {
            doc: self,
            index: 0,
            #[cfg(feature = "reactive")]
            row: None,
            width,
            styles: self.tables.widths[idx].1,
        }
    }
    fn string(&self, i: u16) -> &str {
        #[cfg(feature = "live")]
        if let Some(doc) = &self.live {
            return &doc.strings[i as usize];
        }
        self.tables.strings[i as usize]
    }
    fn pairs(&self, i: u16) -> &[(u16, u16)] {
        #[cfg(feature = "live")]
        if let Some(doc) = &self.live {
            return &doc.maps[i as usize];
        }
        self.tables.maps[i as usize]
    }
    fn row(&self, i: usize) -> [u16; 5] {
        #[cfg(feature = "live")]
        if let Some(doc) = &self.live {
            return doc.nodes[i];
        }
        self.tables.nodes[i]
    }
}
impl<'a> Element<'a> {
    fn get(self, id: u16, key: &str) -> Option<&'a str> {
        self.doc
            .pairs(id)
            .iter()
            .find(|(k, _)| self.doc.string(*k) == key)
            .map(|(_, v)| self.doc.string(*v))
    }
    #[cfg(feature = "reactive")]
    pub(super) fn at(self, index: usize) -> Self {
        Self { index, ..self }
    }
    pub fn tag(self) -> &'a str {
        self.doc.string(self.doc.row(self.index)[2])
    }
    pub fn text(self) -> &'a str {
        self.doc.string(self.doc.row(self.index)[3])
    }
    pub fn attr(self, key: &str) -> Option<&'a str> {
        self.get(self.doc.row(self.index)[4], key)
    }
    #[cfg(feature = "transforms")]
    pub(super) fn style_id(self) -> usize {
        self.styles[self.index] as usize
    }
    pub fn css(self, key: &str) -> &'a str {
        self.get(self.styles[self.index], key).unwrap_or("")
    }
    pub fn visible(self) -> bool {
        self.css("display") != "none"
            && self.attr("hidden").is_none()
            && self.attr("type") != Some("hidden")
    }
    pub(super) fn subtree_len(self) -> usize {
        self.doc.row(self.index)[1] as usize - self.index
    }
    pub fn children(self) -> impl Iterator<Item = Self> {
        let end = self.doc.row(self.index)[1] as usize;
        let mut index = self.index + 1;
        std::iter::from_fn(move || {
            if index >= end {
                return None;
            }
            let child = Self { index, ..self };
            index = self.doc.row(index)[1] as usize;
            Some(child)
        })
    }
}
