use super::*;
#[cfg(test)]
use crate::viewer::Viewer;
use windows_sys::Win32::Graphics::Gdi::*;

fn pixels(hwnd: HWND, w: i32, h: i32) -> Vec<u32> {
    unsafe {
        let dc = GetDC(hwnd);
        assert!(!dc.is_null());
        let memory = CreateCompatibleDC(dc);
        let mut info = BITMAPINFO::default();
        info.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        info.bmiHeader.biWidth = w;
        info.bmiHeader.biHeight = -h;
        info.bmiHeader.biPlanes = 1;
        info.bmiHeader.biBitCount = 32;
        let mut ptr = null_mut();
        let bitmap = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut ptr, null_mut(), 0);
        assert!(!bitmap.is_null());
        let previous = SelectObject(memory, bitmap);
        assert_ne!(BitBlt(memory, 0, 0, w, h, dc, 0, 0, SRCCOPY), 0);
        GdiFlush();
        let rgb = std::slice::from_raw_parts(ptr.cast::<u32>(), (w * h) as usize)
            .iter()
            .map(|p| p & 0xffffff)
            .collect();
        SelectObject(memory, previous);
        DeleteObject(bitmap);
        DeleteDC(memory);
        ReleaseDC(hwnd, dc);
        rgb
    }
}

// Only read this process's own test client. Never persist its pixels.
#[test]
#[ignore = "opens a temporary test window on an interactive Windows desktop"]
fn compare_window_pixels() {
    compare(|| Viewer::new(Default::default()));
}

/// Compare the original HWND target and mapped presentation with identical application state.
pub fn compare<A: Application>(create: impl Fn() -> A) {
    unsafe {
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let hwnd = CreateWindowExW(
            WS_EX_NOACTIVATE,
            w!("STATIC"),
            w!(""),
            WS_POPUP | WS_VISIBLE,
            0,
            0,
            1040,
            700,
            null_mut(),
            null_mut(),
            GetModuleHandleW(null()),
            null(),
        );
        assert!(!hwnd.is_null());
        let make = |use_hwnd| Window {
            surrogate: None,
            viewer: create(),
            graphics: None,
            bitmap: None,
            use_hwnd,
            page: None,
            size: (0, 0, 0),
            measure: None,
            #[cfg(feature = "animation")]
            tick: None,
            #[cfg(feature = "animation")]
            clock: super::FrameClock::new(hwnd),
            #[cfg(feature = "gpu3d")]
            disable_swap: use_hwnd,
            #[cfg(feature = "gpu3d")]
            reclaim_pending: false,
            failed: false,
        };
        // The existing HWND path uses software unless --gpu was supplied.
        let mut original = make(true);
        let mut candidate = make(false);
        for (width, dpi) in [(1040, 96), (410, 96), (1040, 144), (1040, 96)] {
            SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                width,
                700,
                SWP_NOACTIVATE | SWP_NOZORDER,
            );
            UpdateWindow(hwnd);
            let dc = GetDC(hwnd);
            for delta in [100000., -240., -100000.] {
                let draw = |s: &mut Window<A>| {
                    if let Some(p) = &s.page {
                        s.viewer.scroll_by(p, 700. * 96. / dpi as f32, delta);
                    }
                    s.paint(hwnd, dc, width as u32, 700, dpi).unwrap();
                    pixels(hwnd, width, 700)
                };
                let a = draw(&mut original);
                assert!(a.iter().any(|&x| x != a[0]));
                // Clear before the second paint so a missing presentation cannot pass.
                PatBlt(dc, 0, 0, width, 700, BLACKNESS);
                let b = draw(&mut candidate);
                let diff = a.iter().zip(&b).filter(|(x, y)| x != y).count();
                assert_eq!(diff, 0, "{width} at {dpi} DPI, delta {delta}");
            }
            ReleaseDC(hwnd, dc);
        }
        drop((original, candidate));
        DestroyWindow(hwnd);
    }
}
