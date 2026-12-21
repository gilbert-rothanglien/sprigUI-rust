//! Win32 child controls are owned and destroyed by the parent window.
use super::*;
use crate::forms::{Field, Kind};
use windows_sys::Win32::{Graphics::Gdi::*, UI::Controls::*};

use crate::forms::{Look, Target, contains, intersect};
#[derive(Default)]
struct Child {
    hwnd: HWND,
    last: Option<String>,
    rect: Option<[i32; 4]>,
    clip: Option<[i32; 4]>,
    font: HFONT,
    brush: HBRUSH,
    look: Look,
    size: i32,
}
impl Drop for Child {
    fn drop(&mut self) {
        unsafe {
            if !self.hwnd.is_null() && IsWindow(self.hwnd) != 0 {
                DestroyWindow(self.hwnd);
            }
            if !self.font.is_null() {
                DeleteObject(self.font);
            }
            if !self.brush.is_null() {
                DeleteObject(self.brush);
            }
        }
    }
}
struct Slot {
    index: usize,
    key: String,
    target: Target,
    child: Child,
}
#[derive(Default)]
pub(super) struct Widgets {
    children: Vec<Slot>,
    hover: Option<usize>,
    painted: Option<usize>,
}
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain([0]).collect()
}

impl Widgets {
    fn create(parent: HWND, f: &Field, index: usize) -> windows::core::Result<Child> {
        let (class, style) = match f.kind {
            Kind::Painted | Kind::Editor => return Ok(Child::default()),
            Kind::Area => (
                w!("EDIT"),
                WS_VSCROLL | (ES_AUTOVSCROLL | ES_MULTILINE | ES_WANTRETURN) as u32,
            ),
            Kind::Text => (w!("EDIT"), ES_AUTOHSCROLL as u32),
            Kind::Check => (w!("BUTTON"), BS_AUTOCHECKBOX as u32),
            Kind::Radio => (w!("BUTTON"), BS_RADIOBUTTON as u32),
            Kind::Button => (w!("BUTTON"), BS_PUSHBUTTON as u32),
            Kind::Select => (w!("COMBOBOX"), CBS_DROPDOWNLIST as u32 | WS_VSCROLL),
        };
        unsafe {
            let hwnd = CreateWindowExW(
                0,
                class,
                null(),
                WS_CHILD | WS_TABSTOP | style,
                0,
                0,
                0,
                0,
                parent,
                (1000 + index) as _,
                GetModuleHandleW(null()),
                null(),
            );
            if hwnd.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            SendMessageW(
                hwnd,
                WM_SETFONT,
                GetStockObject(DEFAULT_GUI_FONT) as usize,
                0,
            );
            if f.disabled {
                EnableWindow(hwnd, 0);
            }
            match f.kind {
                Kind::Text | Kind::Area => {
                    SendMessageW(hwnd, EM_SETREADONLY, f.readonly as usize, 0);
                    SendMessageW(hwnd, EM_SETLIMITTEXT, 8 * 1024 * 1024, 0);
                    if f.kind == Kind::Text {
                        SendMessageW(hwnd, EM_SETCUEBANNER, 0, wide(f.label).as_ptr() as isize);
                    }
                }
                Kind::Select => {
                    for (_, name) in f.options {
                        SendMessageW(hwnd, CB_ADDSTRING, 0, wide(name).as_ptr() as isize);
                    }
                }
                _ => {
                    SetWindowTextW(hwnd, wide(f.label).as_ptr());
                }
            }
            let mut child = Child::default();
            child.hwnd = hwnd;
            Ok(child)
        }
    }
    pub(super) fn colors(&self, hwnd: HWND, dc: HDC) -> Option<isize> {
        let c = &self.children.iter().find(|c| c.child.hwnd == hwnd)?.child;
        if c.brush.is_null() {
            return None;
        }
        unsafe {
            if let Some(fg) = c.look.fg {
                SetTextColor(dc, fg.swap_bytes() >> 8);
            }
            SetBkColor(dc, c.look.bg.unwrap_or(0xffffff).swap_bytes() >> 8);
        }
        Some(c.brush as isize)
    }
    pub(super) fn draw<A: Application>(
        &mut self,
        parent: HWND,
        dc: HDC,
        app: &A,
        p: &A::Page,
        scale: f32,
        width: u32,
    ) -> windows::core::Result<()> {
        if app.form_fields().is_empty() {
            return Ok(());
        }
        let Some(flow) = app.flow(p) else {
            return Ok(());
        };
        let fields = app.form_fields();
        let offset = app.document_scroll(p).0;
        let same = flow
            .sequence(fields)
            .map(|(id, t)| (id, app.form_key(id, t.row)))
            .eq(self.children.iter().map(|c| (c.index, c.key.as_str())));
        if !same {
            let focused = self
                .painted
                .and_then(|i| self.children.get(i))
                .map(|s| (s.index, s.key.clone()));
            let mut old = std::mem::take(&mut self.children);
            let mut keyed: std::collections::BTreeMap<_, _> =
                old.drain(..).map(|s| ((s.index, s.key), s.child)).collect();
            self.painted = None;
            self.hover = None;
            for (index, target) in flow.sequence(fields) {
                let key = app.form_key(index, target.row).to_owned();
                let child = match keyed.remove(&(index, key.clone())) {
                    Some(c) => {
                        if !c.hwnd.is_null() {
                            unsafe {
                                SetWindowLongPtrW(
                                    c.hwnd,
                                    GWLP_ID,
                                    (1000 + self.children.len()) as isize,
                                );
                            }
                        }
                        c
                    }
                    None => Self::create(parent, &fields[index], self.children.len())?,
                };
                if focused
                    .as_ref()
                    .is_some_and(|(id, k)| *id == index && *k == key)
                {
                    self.painted = Some(self.children.len());
                }
                self.children.push(Slot {
                    index,
                    target,
                    key,
                    child,
                });
            }
        }
        for (i, (slot, (_, t))) in self
            .children
            .iter_mut()
            .zip(flow.sequence(fields))
            .enumerate()
        {
            slot.target = t;
            let f = &fields[slot.index];
            let value = app.form_value(slot.index, t.row);
            let child = &mut slot.child;
            let hwnd = child.hwnd;
            let (bounds, clip) = flow.geometry(t.parent, t.rect, offset);
            let visible = intersect(bounds, clip);
            let viewport = visible.map(|x| (x * scale).round() as i32);
            unsafe {
                if visible[2] <= 0. || visible[3] <= 0. {
                    if child.rect.take().is_some() && !hwnd.is_null() {
                        ShowWindow(hwnd, SW_HIDE);
                    }
                    continue;
                }
                if f.painted() {
                    if self.painted == Some(i) && GetFocus() == parent {
                        let [x, y, w, h] = viewport;
                        FrameRect(
                            dc,
                            &RECT {
                                left: x,
                                top: y,
                                right: x + w,
                                bottom: y + h,
                            },
                            GetSysColorBrush(COLOR_HIGHLIGHT),
                        );
                    }
                    continue;
                }
                let look = f.look((width as f32 / scale) as u32);
                let size =
                    (if look.size > 0 { look.size } else { 16 } as f32 * scale).round() as i32;
                if child.size != size || child.look != look {
                    let font = CreateFontW(
                        -size,
                        0,
                        0,
                        0,
                        if look.bold { 700 } else { 400 },
                        0,
                        0,
                        0,
                        DEFAULT_CHARSET as u32,
                        0,
                        0,
                        CLEARTYPE_QUALITY as u32,
                        0,
                        w!("Segoe UI"),
                    );
                    if !font.is_null() {
                        SendMessageW(hwnd, WM_SETFONT, font as usize, 1);
                        if !child.font.is_null() {
                            DeleteObject(child.font);
                        }
                        child.font = font;
                    }
                    if !child.brush.is_null() {
                        DeleteObject(child.brush);
                    }
                    child.brush = CreateSolidBrush(look.bg.unwrap_or(0xffffff).swap_bytes() >> 8);
                    child.size = size;
                    child.look = look;
                    child.rect = None;
                    InvalidateRect(hwnd, null(), 1);
                }
                let rect = bounds.map(|x| (x * scale).round() as i32);
                let [x, y, w, h] = rect;
                if child.rect != Some(rect) {
                    let height = if f.kind == Kind::Select {
                        h + 180
                    } else {
                        h - 4
                    };
                    SetWindowPos(
                        hwnd,
                        null_mut(),
                        x + 2,
                        y + 2,
                        w - 4,
                        height,
                        SWP_NOACTIVATE | SWP_NOZORDER | SWP_SHOWWINDOW,
                    );
                    if f.kind == Kind::Select {
                        SendMessageW(
                            hwnd,
                            CB_SETITEMHEIGHT,
                            usize::MAX,
                            (h - 10).max(10) as isize,
                        );
                    }
                    if matches!(f.kind, Kind::Text | Kind::Area) {
                        SendMessageW(hwnd, EM_SETMARGINS, 3, {
                            let pad = (look.padding as f32 * scale).round() as isize;
                            (pad << 16) | pad
                        });
                    }
                    child.rect = Some(rect);
                }
                let [l, top, vw, vh] = viewport;
                let region = [l - x - 2, top - y - 2, l + vw - x - 2, top + vh - y - 2];
                let next = (viewport != rect).then_some(region);
                if child.clip != next {
                    let handle = next.map_or(null_mut(), |r| CreateRectRgn(r[0], r[1], r[2], r[3]));
                    if SetWindowRgn(hwnd, handle, 1) == 0 && !handle.is_null() {
                        DeleteObject(handle);
                    }
                    child.clip = next;
                }
                if child.last.as_deref() != Some(value) {
                    match f.kind {
                        Kind::Text | Kind::Area => {
                            let text = if f.kind == Kind::Area {
                                value.replace("\r\n", "\n").replace('\n', "\r\n")
                            } else {
                                value.to_owned()
                            };
                            SetWindowTextW(hwnd, wide(&text).as_ptr());
                        }
                        Kind::Check | Kind::Radio => {
                            let checked = if f.kind == Kind::Check {
                                value == "1"
                            } else {
                                value == f.value
                            };
                            SendMessageW(hwnd, BM_SETCHECK, checked as usize, 0);
                        }
                        Kind::Select => {
                            SendMessageW(
                                hwnd,
                                CB_SETCURSEL,
                                f.options
                                    .iter()
                                    .position(|o| o.0 == value)
                                    .unwrap_or(usize::MAX),
                                0,
                            );
                        }
                        _ => {}
                    }
                    child.last = Some(value.into());
                }
                if let Some(c) = f.ring(
                    (width as f32 / scale) as u32,
                    GetFocus() == hwnd,
                    self.hover == Some(i),
                    value,
                ) {
                    let brush = CreateSolidBrush(c.swap_bytes() >> 8);
                    let [x, y, w, h] = viewport;
                    for inset in 0..2 {
                        FrameRect(
                            dc,
                            &RECT {
                                left: x + inset,
                                top: y + inset,
                                right: x + w - inset,
                                bottom: y + h - inset,
                            },
                            brush,
                        );
                    }
                    DeleteObject(brush);
                }
            }
        }
        Ok(())
    }
    pub(super) fn command<A: Application>(
        &mut self,
        app: &mut A,
        p: &A::Page,
        hwnd: HWND,
        code: u16,
    ) {
        let Some(i) = self.children.iter().position(|c| c.child.hwnd == hwnd) else {
            return;
        };
        let slot = &self.children[i];
        let f = &app.form_fields()[slot.index];
        if app.form_key(slot.index, slot.target.row) != slot.key {
            return;
        }
        if f.disabled {
            return;
        }
        unsafe {
            let value = match f.kind {
                Kind::Text | Kind::Area if code == EN_CHANGE as u16 && !f.readonly => {
                    let mut buf = vec![0u16; GetWindowTextLengthW(hwnd) as usize + 1];
                    let len = GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
                    String::from_utf16_lossy(&buf[..len as usize]).replace("\r\n", "\n")
                }
                Kind::Select if code == CBN_SELCHANGE as u16 => {
                    let i = SendMessageW(hwnd, CB_GETCURSEL, 0, 0) as usize;
                    let Some((value, _)) = f.options.get(i) else {
                        return;
                    };
                    value.to_string()
                }
                Kind::Check if code == 0 => {
                    if SendMessageW(hwnd, BM_GETCHECK, 0, 0) == 1 {
                        "1".into()
                    } else {
                        "0".into()
                    }
                }
                Kind::Radio if code == 0 => f.value.into(),
                Kind::Button if code == 0 => {
                    if let Some(flow) = app.flow(p) {
                        let [x, y, w, h] = slot.target.visible(flow, app.document_scroll(p).0);
                        app.click(p, x + w / 2., y + h / 2.);
                    }
                    return;
                }
                _ => return,
            };
            app.form_change(slot.index, slot.target.row, &value);
            if f.kind != Kind::Radio {
                self.children[i].child.last = Some(value);
            }
        }
    }
}

pub(super) fn route<A: Application>(hwnd: HWND, msg: &MSG) -> bool {
    let mut focus = null_mut();
    let mut handled = false;
    unsafe {
        if msg.hwnd != hwnd && GetParent(msg.hwnd) != hwnd {
            return false;
        }
        if !matches!(
            msg.message,
            WM_MOUSEMOVE | WM_KEYDOWN | WM_LBUTTONDOWN | WM_MOUSEWHEEL
        ) {
            return false;
        }
        with_window::<A>(|s| {
            let ids = s.viewer.form_fields();
            if ids.is_empty() {
                return;
            }
            let Some(p) = s.page.as_ref() else { return };
            let Some(flow) = s.viewer.flow(p) else { return };
            let items = &s.fields.children;
            let n = items.len();
            let height = s.size.1 as f32 * 96. / s.size.2.max(1) as f32;
            let scroll = s.viewer.document_scroll(p).0;
            let pointer = || {
                let mut pt = msg.pt;
                ScreenToClient(hwnd, &mut pt);
                let scale = s.size.2 as f32 / 96.;
                items.iter().rposition(|slot| {
                    contains(
                        slot.target.visible(flow, scroll),
                        pt.x as f32 / scale,
                        pt.y as f32 / scale,
                    )
                })
            };
            if msg.message == WM_MOUSEMOVE {
                let hover = pointer();
                if s.fields.hover != hover {
                    s.fields.hover = hover;
                    InvalidateRect(hwnd, null(), 0);
                }
                return;
            }
            if msg.message == WM_LBUTTONDOWN {
                s.fields.painted = pointer().filter(|&i| ids[items[i].index].painted());
                if msg.hwnd == hwnd {
                    focus = hwnd;
                }
                InvalidateRect(hwnd, null(), 0);
                return;
            }
            if msg.message != WM_KEYDOWN {
                return;
            }
            let current = if msg.hwnd == hwnd {
                s.fields.painted
            } else {
                items.iter().position(|s| s.child.hwnd == msg.hwnd)
            };
            let kind = current.map(|i| ids[items[i].index].kind);
            let key = msg.wParam as u16;
            if key == VK_TAB {
                let reverse = GetKeyState(VK_SHIFT as i32) < 0;
                for k in 1..=n {
                    let i = if reverse {
                        (current.unwrap_or(0) + n - k) % n
                    } else {
                        (current.unwrap_or(n - 1) + k) % n
                    };
                    let slot = &items[i];
                    let f = &ids[slot.index];
                    if f.disabled {
                        continue;
                    }
                    flow.reveal(slot.target);
                    let [x, y, w, h] = slot.target.visible(flow, scroll);
                    if w <= 0. || h <= 0. {
                        continue;
                    }
                    let delta = if y < 0. {
                        -y + 8.
                    } else if y + h > height {
                        height - y - h - 8.
                    } else {
                        0.
                    };
                    s.fields.painted = f.painted().then_some(i);
                    if f.painted() {
                        focus = hwnd;
                        s.viewer.focus_at(p, x + w / 2., y + h / 2.);
                        KillTimer(hwnd, 3);
                        if f.kind == Kind::Editor {
                            SetTimer(hwnd, 3, 500, None);
                        }
                    } else {
                        s.viewer.input_blink(true);
                        KillTimer(hwnd, 3);
                        focus = slot.child.hwnd;
                    }
                    if delta != 0. {
                        s.viewer.scroll_by(p, height, delta);
                    }
                    handled = true;
                    break;
                }
            } else if matches!(key, VK_RETURN | VK_SPACE) && kind == Some(Kind::Painted) {
                let [x, y, w, h] = items[current.unwrap()].target.visible(flow, scroll);
                s.viewer.click(p, x + w / 2., y + h / 2.);
                handled = true;
            } else if matches!(key, VK_PRIOR | VK_NEXT)
                && !matches!(kind, Some(Kind::Area | Kind::Select))
            {
                let dy = if key == VK_PRIOR {
                    height * 0.9
                } else {
                    -height * 0.9
                };
                s.viewer.scroll_by(p, height, dy);
                handled = true;
            }
        });
        if handled {
            InvalidateRect(hwnd, null(), 0);
        }
        if !focus.is_null() {
            UpdateWindow(hwnd);
            SetFocus(focus);
        }
    }
    handled
}
