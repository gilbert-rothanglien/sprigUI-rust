//! Single-window host for the static document viewer only. Interactive
//! applications continue to use host::run, including its user event proxy.
use sprig_native::{
    graphics::Graphics,
    host::Application,
    viewer::{Page, Viewer},
};
use std::{
    cell::RefCell,
    io,
    ptr::{null, null_mut},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, UpdateWindow},
        System::LibraryLoader::GetModuleHandleW,
        UI::{HiDpi::*, WindowsAndMessaging::*},
    },
    core::w,
};

struct Window {
    viewer: Viewer,
    graphics: Option<Graphics>,
    bitmap: Option<windows::Win32::Graphics::Imaging::IWICBitmap>,
    use_hwnd: bool,
    page: Option<Page>,
    size: (u32, u32, u32),
    measure: Option<Instant>,
    failed: bool,
}

thread_local! {
    static STATE:RefCell<Option<Window>>=const { RefCell::new(None) };
}

impl Window {
    fn paint(
        &mut self,
        hwnd: HWND,
        hdc: windows_sys::Win32::Graphics::Gdi::HDC,
        width: u32,
        height: u32,
        dpi: u32,
    ) -> windows::core::Result<()> {
        let size = (width, height, dpi);
        if self.graphics.is_none() || (!self.use_hwnd && self.size != size) {
            self.page = None;
            self.graphics = None;
            self.bitmap = None;
            if self.use_hwnd {
                self.graphics = Some(Graphics::new(hwnd as isize, width, height)?);
            } else {
                let (g, bitmap) = Graphics::mapped_bitmap(width, height)?;
                self.graphics = Some(g);
                self.bitmap = Some(bitmap);
            }
        }
        let g = self.graphics.as_ref().unwrap();
        let scale = dpi as f32 / 96.;
        let h = height as f32 / scale;
        if self.page.is_none() || self.size != size {
            g.resize(width, height, dpi as f32)?;
            let page = self
                .viewer
                .layout(g, (width as f32 / scale).round() as u32, h)?;
            self.viewer.scroll_by(&page, h, 0.);
            self.page = Some(page);
            self.size = size;
        }
        self.viewer.paint(g, self.page.as_ref().unwrap(), h)?;
        if let Some(bitmap) = &self.bitmap {
            use windows_sys::Win32::Graphics::Gdi::*;
            unsafe {
                // Keep the read lock through the synchronous GDI copy.
                let lock = bitmap.Lock(
                    null(),
                    windows::Win32::Graphics::Imaging::WICBitmapLockRead.0 as u32,
                )?;
                let mut data = null_mut();
                let mut bytes = 0;
                lock.GetDataPointer(&mut bytes, &mut data)?;
                let mut info = BITMAPINFO::default();
                info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
                info.bmiHeader.biWidth = width as i32;
                info.bmiHeader.biHeight = -(height as i32);
                info.bmiHeader.biPlanes = 1;
                info.bmiHeader.biBitCount = 32;
                if data.is_null()
                    || lock.GetStride()? != width * 4
                    || u64::from(bytes) < u64::from(width) * u64::from(height) * 4
                {
                    return Err(windows::Win32::Foundation::E_FAIL.into());
                }
                if SetDIBitsToDevice(
                    hdc,
                    0,
                    0,
                    width,
                    height,
                    0,
                    0,
                    0,
                    height,
                    data.cast(),
                    &info,
                    DIB_RGB_COLORS,
                ) == 0
                {
                    return Err(windows::Win32::Foundation::E_FAIL.into());
                }
            }
        }
        Ok(())
    }
}

fn outer_size(width: i32, height: i32, dpi: u32) -> (i32, i32) {
    let px = |v: i32| (v * dpi as i32 + 48) / 96;
    let mut rect = RECT {
        right: px(width),
        bottom: px(height),
        ..Default::default()
    };
    unsafe {
        AdjustWindowRectExForDpi(&mut rect, WS_OVERLAPPEDWINDOW, 0, 0, dpi);
    }
    (rect.right - rect.left, rect.bottom - rect.top)
}

// All callbacks run on the creating thread. The system owns message pointers
// for the duration of the corresponding callback. Avoid borrowing state across
// calls to DefWindowProc or SetWindowPos, which may dispatch nested messages.
unsafe extern "system" fn procedure(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_GETMINMAXINFO => {
                let (x, y) = outer_size(360, 440, GetDpiForWindow(hwnd));
                let info = &mut *(lp as *mut MINMAXINFO);
                info.ptMinTrackSize.x = x;
                info.ptMinTrackSize.y = y;
            }
            WM_DPICHANGED => {
                let r = *(lp as *const RECT);
                SetWindowPos(
                    hwnd,
                    null_mut(),
                    r.left,
                    r.top,
                    r.right - r.left,
                    r.bottom - r.top,
                    SWP_NOACTIVATE | SWP_NOZORDER,
                );
                InvalidateRect(hwnd, null(), 0);
            }
            WM_SIZE => {
                InvalidateRect(hwnd, null(), 0);
            }
            WM_MOUSEWHEEL => {
                STATE.with(|cell| {
                    if let Ok(mut state) = cell.try_borrow_mut()
                        && let Some(s) = state.as_mut()
                        && let Some(page) = &s.page
                    {
                        let dy = (wp >> 16) as i16 as f32 * 48. / 120.;
                        s.viewer
                            .scroll_by(page, s.size.1 as f32 * 96. / s.size.2 as f32, dy);
                    }
                });
                InvalidateRect(hwnd, null(), 0);
            }
            WM_PAINT => {
                let mut ps = PAINTSTRUCT::default();
                BeginPaint(hwnd, &mut ps);
                let mut r = RECT::default();
                if !ps.hdc.is_null()
                    && GetClientRect(hwnd, &mut r) != 0
                    && r.right > 0
                    && r.bottom > 0
                {
                    STATE.with(|cell| {
                        let Ok(mut state) = cell.try_borrow_mut() else {
                            return;
                        };
                        let Some(s) = state.as_mut() else { return };
                        match s.paint(
                            hwnd,
                            ps.hdc,
                            r.right as u32,
                            r.bottom as u32,
                            GetDpiForWindow(hwnd),
                        ) {
                            Ok(()) => {
                                s.failed = false;
                                if let Some(start) = s.measure.take() {
                                    println!("{}", start.elapsed().as_micros());
                                    if SetTimer(hwnd, 1, 1500, None) == 0 {
                                        PostQuitMessage(1);
                                    }
                                }
                            }
                            Err(e) => {
                                eprintln!("Direct2D: {e}");
                                s.page = None;
                                s.graphics = None;
                                s.bitmap = None;
                                // Fall back to the original target for drivers that reject bitmap presentation.
                                s.use_hwnd = true;
                                if s.failed {
                                    PostQuitMessage(1);
                                } else {
                                    s.failed = true;
                                    InvalidateRect(hwnd, null(), 0);
                                }
                            }
                        }
                    });
                }
                EndPaint(hwnd, &ps);
            }
            WM_TIMER if wp == 1 => {
                DestroyWindow(hwnd);
            }
            WM_DESTROY => {
                PostQuitMessage(0);
            }
            _ => return DefWindowProcW(hwnd, msg, wp, lp),
        }
        0
    }
}

pub(super) fn run(viewer: Viewer, start: Instant) -> Result<(), Box<dyn std::error::Error>> {
    let mut width = 1040;
    let mut use_hwnd = false;
    let mut measure = None;
    for arg in std::env::args_os().skip(1) {
        if arg == "--measure" {
            measure = Some(start);
        } else if arg == "--gpu" {
            use_hwnd = true;
        } else if arg == "--narrow" {
            width = 410;
        } else if !arg.as_encoded_bytes().starts_with(b"--") {
            return Err(format!("{} requires the live viewer", arg.to_string_lossy()).into());
        }
    }
    unsafe {
        // This standalone viewer never edits text. Scope the opt-out to its UI thread.
        windows_sys::Win32::UI::Input::Ime::ImmDisableIME(0);
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("SprigEmbedded"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let (w, h) = outer_size(width, 700, GetDpiForSystem());
        let hwnd = CreateWindowExW(
            0,
            class.lpszClassName,
            w!("Sprig Native"),
            WS_OVERLAPPEDWINDOW,
            CW_USEDEFAULT,
            CW_USEDEFAULT,
            w,
            h,
            null_mut(),
            null_mut(),
            class.hInstance,
            null(),
        );
        if hwnd.is_null() {
            return Err(io::Error::last_os_error().into());
        }
        STATE.set(Some(Window {
            viewer,
            graphics: None,
            bitmap: None,
            use_hwnd,
            page: None,
            size: (0, 0, 0),
            measure,
            failed: false,
        }));
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        let mut msg = MSG::default();
        loop {
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err(io::Error::last_os_error().into()),
                0 => break,
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        STATE.set(None);
        if msg.wParam != 0 {
            return Err("Window rendering failed".into());
        }
    }
    Ok(())
}

#[cfg(test)]
#[path = "window_test.rs"]
mod window_test;
