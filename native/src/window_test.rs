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

fn test_window<A: Application>(viewer: A, _hwnd: HWND, use_hwnd: bool) -> Window<A> {
    Window {
        #[cfg(feature = "forms")]
        fields: Default::default(),
        surrogate: None,
        viewer,
        graphics: None,
        bitmap: None,
        use_hwnd,
        page: None,
        size: (0, 0, 0),
        measure: None,
        #[cfg(feature = "animation")]
        tick: None,
        #[cfg(feature = "animation")]
        clock: super::FrameClock::new(_hwnd),
        #[cfg(feature = "gpu3d")]
        disable_swap: use_hwnd,
        #[cfg(feature = "gpu3d")]
        reclaim_pending: false,
        failed: false,
    }
}

// This policy test runs on headless CI. The ignored tests below also exercise
// actual message delivery and rendering with an interactive desktop.
#[test]
fn target_retries_are_bounded() {
    use windows::Win32::Foundation::{D2DERR_RECREATE_TARGET, E_FAIL};
    let mut window = test_window(Viewer::new(Default::default()), null_mut(), false);
    assert!(window.recover(D2DERR_RECREATE_TARGET));
    assert!(!window.use_hwnd);
    assert!(window.recover(D2DERR_RECREATE_TARGET));
    assert!(window.use_hwnd);
    assert!(!window.recover(D2DERR_RECREATE_TARGET));
    let mut mapped = test_window(Viewer::new(Default::default()), null_mut(), false);
    assert!(mapped.recover(E_FAIL));
    assert!(mapped.use_hwnd);
    assert!(!mapped.recover(E_FAIL));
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
        let make = |use_hwnd| test_window(create(), hwnd, use_hwnd);
        // The existing HWND path uses software unless --gpu was supplied.
        let mut original = make(true);
        let mut candidate = make(false);
        for (width, dpi) in [
            (1040, 96),
            (410, 96),
            (1040, 120),
            (1040, 144),
            (1040, 168),
            (1040, 192),
            (1040, 96),
        ] {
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

#[test]
#[ignore = "opens temporary windows on an interactive Windows desktop"]
fn sequential_windows_after_failure() {
    use std::{cell::Cell, rc::Rc};
    struct Probe {
        fail: bool,
        transient: bool,
        #[cfg(feature = "gpu3d")]
        reset: Rc<Cell<usize>>,
        paints: Rc<Cell<usize>>,
        drops: Rc<Cell<usize>>,
    }
    impl Drop for Probe {
        fn drop(&mut self) {
            self.drops.set(self.drops.get() + 1);
        }
    }
    impl Application for Probe {
        type Page = ();
        #[cfg(feature = "gpu3d")]
        fn graphics_device_lost(&mut self) -> bool {
            self.reset.set(self.reset.get() + 1);
            true
        }
        fn layout(&self, _: &Graphics, _: u32, _: f32) -> windows::core::Result<()> {
            Ok(())
        }
        fn scroll_by(&mut self, _: &(), _: f32, _: f32) {}
        fn paint(&self, _: &Graphics, _: &(), _: f32) -> windows::core::Result<()> {
            self.paints.set(self.paints.get() + 1);
            if self.transient {
                if self.paints.get() == 1 {
                    return Err(windows::Win32::Foundation::D2DERR_RECREATE_TARGET.into());
                }
                #[cfg(feature = "gpu3d")]
                if self.paints.get() == 2 {
                    return Err(windows::Win32::Graphics::Dxgi::DXGI_ERROR_DEVICE_RESET.into());
                }
            }
            if self.fail {
                return Err(windows::Win32::Foundation::E_FAIL.into());
            }
            unsafe {
                PostQuitMessage(0);
            }
            Ok(())
        }
    }
    let drops = Rc::new(Cell::new(0));
    for (i, fail) in [true, false, false].into_iter().enumerate() {
        #[cfg(feature = "gpu3d")]
        let reset = Rc::new(Cell::new(0));
        let paints = Rc::new(Cell::new(0));
        let result = run(
            Probe {
                fail,
                transient: i == 1,
                #[cfg(feature = "gpu3d")]
                reset: reset.clone(),
                paints: paints.clone(),
                drops: drops.clone(),
            },
            "Sprig lifecycle test",
            Instant::now(),
        );
        assert_eq!(result.is_err(), fail, "{result:?}");
        assert!(paints.get() >= if fail { 2 } else { 1 });
        #[cfg(feature = "gpu3d")]
        if i == 1 {
            assert_eq!(reset.get(), 1);
            assert!(paints.get() >= 3);
        }
        assert_eq!(drops.get(), i + 1);
        assert!(STATE.take().is_none());
        assert!(!DEFERRED.get());
        let mut msg = MSG::default();
        assert_eq!(
            unsafe { PeekMessageW(&mut msg, null_mut(), WM_QUIT, WM_QUIT, PM_REMOVE) },
            0
        );
    }
}
