//! Single-line selection. Endpoints are byte offsets on UTF-8 boundaries. The text-input feature also preserves grapheme clusters.
use std::ops::Range;

#[derive(Default, Clone, Copy)]
pub(crate) struct Edit {
    pub anchor: usize,
    pub head: usize,
    pub visible: bool,
    pub offset: f32,
}

fn previous(s: &str, pos: usize) -> usize {
    #[cfg(feature = "text-input")]
    {
        use unicode_segmentation::UnicodeSegmentation;
        s[..pos]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }
    #[cfg(not(feature = "text-input"))]
    {
        s.floor_char_boundary(pos.saturating_sub(1))
    }
}
fn next(s: &str, pos: usize) -> usize {
    #[cfg(feature = "text-input")]
    {
        use unicode_segmentation::UnicodeSegmentation;
        pos + s[pos..].graphemes(true).next().map_or(0, str::len)
    }
    #[cfg(not(feature = "text-input"))]
    {
        s.ceil_char_boundary((pos + 1).min(s.len()))
    }
}
impl Edit {
    pub fn clipboard(&mut self, text: &mut String, paste: Option<&str>) -> Option<String> {
        self.clamp(text);
        let range = self.range();
        match paste {
            None if !range.is_empty() => Some(text[range].to_owned()),
            None => None,
            Some(data) => {
                let cleaned: String = data.chars().filter(|c| !c.is_control()).collect();
                if cleaned.is_empty() {
                    return None;
                }
                let pos = range.start + cleaned.len();
                text.replace_range(range, &cleaned);
                self.place(text, pos, false, false);
                Some(String::new())
            }
        }
    }
    pub fn clamp(&mut self, text: &str) {
        for pos in [&mut self.head, &mut self.anchor] {
            *pos = text.floor_char_boundary((*pos).min(text.len()));
        }
    }
    pub fn range(&self) -> Range<usize> {
        self.head.min(self.anchor)..self.head.max(self.anchor)
    }
    pub fn place(&mut self, text: &str, pos: usize, extend: bool, word: bool) {
        self.head = text.floor_char_boundary(pos.min(text.len()));
        if !extend {
            self.anchor = self.head;
        }
        self.visible = true;
        if word && !text.is_empty() {
            let class = |c: char| (c.is_alphanumeric() || c == '_', c.is_whitespace());
            let start = text.floor_char_boundary(self.head.min(text.len() - 1));
            let kind = class(text[start..].chars().next().unwrap());
            self.anchor = text[..start]
                .char_indices()
                .rev()
                .find(|(_, c)| class(*c) != kind)
                .map_or(0, |(i, c)| i + c.len_utf8());
            self.head = start
                + text[start..]
                    .find(|c: char| class(c) != kind)
                    .unwrap_or(text.len() - start);
        }
        self.clamp(text);
        #[cfg(feature = "text-input")]
        for p in [&mut self.head, &mut self.anchor] {
            if *p > 0 && *p < text.len() {
                let start = previous(text, *p);
                if next(text, start) > *p {
                    *p = start;
                }
            }
        }
    }
    pub fn navigate(&mut self, text: &str, key: &str, extend: bool) -> bool {
        self.clamp(text);
        let range = self.range();
        let pos = match key {
            "Home" => 0,
            "End" => text.len(),
            "Left" if !extend && !range.is_empty() => range.start,
            "Right" if !extend && !range.is_empty() => range.end,
            "Left" => previous(text, self.head),
            "Right" => next(text, self.head),
            _ => return false,
        };
        self.place(text, pos, extend, false);
        true
    }
    pub fn insert(&mut self, text: &mut String, c: char) -> bool {
        self.clamp(text);
        let mut range = self.range();
        match c {
            '\x01' => {
                self.anchor = 0;
                self.head = text.len();
                self.visible = true;
                return true;
            }
            '\x08' | '\x7f' => {
                if range.is_empty() {
                    if c == '\x08' {
                        range.start = previous(text, range.start);
                    } else {
                        range.end = next(text, range.end);
                    }
                }
                if range.is_empty() {
                    return false;
                }
                self.head = range.start;
                text.replace_range(range, "");
            }
            c if !c.is_control() => {
                self.head = range.start + c.len_utf8();
                text.replace_range(range, c.encode_utf8(&mut [0; 4]));
            }
            _ => return false,
        }
        self.anchor = self.head;
        self.visible = true;
        true
    }
    pub fn reveal(&mut self, x: f32, width: f32) {
        self.offset = self.offset.min(x).max(x - width + 2.).max(0.);
    }
}

#[test]
fn edit_selection() {
    let mut e = Edit::default();
    let mut s = String::from("one café 🦀");
    e.place(&s, 6, false, true);
    assert_eq!(&s[e.range()], "café");
    e.insert(&mut s, 'x');
    assert_eq!(s, "one x 🦀");
    e.place(&s, s.len(), false, false);
    e.place(&s, 4, true, false);
    e.insert(&mut s, 'é');
    assert_eq!(s, "one é");
    e.navigate(&s, "Left", true);
    e.insert(&mut s, '\x7f');
    assert_eq!(s, "one ");
    e.insert(&mut s, '\x01');
    e.insert(&mut s, '🦀');
    assert_eq!(s, "🦀");
    e.insert(&mut s, '\x08');
    assert_eq!(s, "");
}

#[cfg(all(test, feature = "text-input"))]
#[test]
fn clipboard_and_clusters() {
    let mut e = Edit::default();
    let mut s = String::from("old");
    e.insert(&mut s, '\x01');
    assert_eq!(e.clipboard(&mut s, None).as_deref(), Some("old"));
    e.clipboard(&mut s, Some("a\u{301}\r\n👨‍👩‍👧"));
    e.insert(&mut s, '\x08');
    assert_eq!(s, "a\u{301}");
    e.insert(&mut s, '\x08');
    assert!(s.is_empty());
}
