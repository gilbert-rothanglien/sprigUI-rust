//! A single Win32 window for applications with embedded tables.
//! Rendering and input stay on the UI thread. Workers post wakeups only.
use crate::{graphics::Graphics, host::Application};
use std::{
    cell::RefCell,
    io,
    os::windows::ffi::OsStringExt,
    ptr::{null, null_mut},
    sync::{Arc, Mutex},
    time::Instant,
};
use windows_sys::{
    Win32::{
        Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
        Graphics::Gdi::{BeginPaint, EndPaint, InvalidateRect, PAINTSTRUCT, UpdateWindow},
        System::LibraryLoader::GetModuleHandleW,
        UI::{
            HiDpi::*,
            Input::KeyboardAndMouse::*,
            Shell::{DragAcceptFiles, DragFinish, DragQueryFileW},
            WindowsAndMessaging::*,
        },
    },
    core::w,
};

struct Window<A: Application> {
    viewer: A,
    surrogate: Option<u16>,
    graphics: Option<Graphics>,
    bitmap: Option<windows::Win32::Graphics::Imaging::IWICBitmap>,
    #[cfg(feature = "gpu3d")]
    disable_swap: bool,
    #[cfg(feature = "gpu3d")]
    reclaim_pending: bool,
    use_hwnd: bool,
    page: Option<A::Page>,
    size: (u32, u32, u32),
    measure: Option<Instant>,
    #[cfg(feature = "animation")]
    tick: Option<Instant>,
    #[cfg(feature = "animation")]
    clock: FrameClock,
    failed: bool,
}

#[cfg(feature = "animation")]
struct FrameClock {
    timer: windows_sys::Win32::Foundation::HANDLE,
    deadline: Instant,
    interval: std::time::Duration,
}
#[cfg(feature = "animation")]
impl FrameClock {
    fn new(hwnd: HWND) -> Self {
        use windows_sys::Win32::System::Threading::*;
        let timer = unsafe {
            CreateWaitableTimerExW(
                null(),
                null(),
                CREATE_WAITABLE_TIMER_HIGH_RESOLUTION,
                TIMER_ALL_ACCESS,
            )
        };
        let mut clock = Self {
            timer,
            deadline: Instant::now(),
            interval: Default::default(),
        };
        clock.refresh(hwnd);
        clock
    }
    fn refresh(&mut self, hwnd: HWND) {
        use windows_sys::Win32::Graphics::Gdi::*;
        let mut info = MONITORINFOEXW::default();
        info.monitorInfo.cbSize = std::mem::size_of::<MONITORINFOEXW>() as u32;
        let mut mode = DEVMODEW {
            dmSize: std::mem::size_of::<DEVMODEW>() as u16,
            ..Default::default()
        };
        let hz = unsafe {
            if GetMonitorInfoW(
                MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST),
                &mut info.monitorInfo,
            ) != 0
                && EnumDisplaySettingsW(info.szDevice.as_ptr(), ENUM_CURRENT_SETTINGS, &mut mode)
                    != 0
                && (20..=1000).contains(&mode.dmDisplayFrequency)
            {
                mode.dmDisplayFrequency
            } else {
                60
            }
        };
        self.interval = std::time::Duration::from_secs_f64(1. / hz as f64);
        self.deadline = Instant::now() + self.interval;
    }
    fn arm(&mut self, hwnd: HWND) {
        use windows_sys::Win32::System::Threading::*;
        let now = Instant::now();
        // Keep phase across timer jitter. Drop missed frames after a stall.
        if self.deadline <= now {
            self.deadline += self.interval;
        }
        if self.deadline <= now {
            self.deadline = now + self.interval;
        }
        let due = -((self.deadline.duration_since(now).as_nanos() / 100).max(1) as i64);
        unsafe {
            if !self.timer.is_null() {
                if SetWaitableTimer(self.timer, &due, 0, None, null(), 0) != 0 {
                    return;
                }
                self.close();
            }
            if SetTimer(hwnd, 2, self.interval.as_millis() as u32, None) == 0 {
                PostQuitMessage(1);
            }
        }
    }
    fn close(&mut self) {
        if !self.timer.is_null() {
            unsafe {
                windows_sys::Win32::Foundation::CloseHandle(self.timer);
            }
            self.timer = null_mut();
        }
    }
}
#[cfg(feature = "animation")]
impl Drop for FrameClock {
    fn drop(&mut self) {
        self.close();
    }
}

thread_local! {
    static STATE:RefCell<Option<Box<dyn std::any::Any>>>=const { RefCell::new(None) };
static DEFERRED:std::cell::Cell<bool>=const {std::cell::Cell::new(false)};

}

const WAKE: u32 = WM_APP + 1;

fn with_window<A: Application>(f: impl FnOnce(&mut Window<A>)) {
    STATE.with(|cell| {
        let Ok(mut state) = cell.try_borrow_mut() else {
            return;
        };
        if let Some(window) = state
            .as_deref_mut()
            .and_then(|s| s.downcast_mut::<Window<A>>())
        {
            f(window);
        }
    });
}

impl<A: Application> Window<A> {
    fn paint(
        &mut self,
        hwnd: HWND,
        hdc: windows_sys::Win32::Graphics::Gdi::HDC,
        width: u32,
        height: u32,
        dpi: u32,
    ) -> windows::core::Result<()> {
        let size = (width, height, dpi);
        #[cfg(feature = "gpu3d")]
        let handoff = self.bitmap.is_some();
        #[cfg(feature = "gpu3d")]
        if !self.disable_swap {
            let device = self.viewer.presentation_device();
            if self.graphics.as_ref().is_some_and(Graphics::native) != device.is_some()
                || self.size != size && device.is_some()
            {
                self.graphics = None;
                self.page = None;
                self.bitmap = None;
                if let Some(device) = device {
                    self.graphics = Some(Graphics::swap(
                        windows::Win32::Foundation::HWND(hwnd),
                        width,
                        height,
                        &device,
                    )?);
                    self.size = size;
                }
            }
        }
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
        if self.viewer.sync() {
            self.page = None;
        }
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
        #[cfg(feature = "gpu3d")]
        if let Some(chain) = &g.chain {
            unsafe {
                chain
                    .Present(0, windows::Win32::Graphics::Dxgi::DXGI_PRESENT(0))
                    .ok()?;
                if handoff {
                    // The startup bitmap, its software renderer and upload scratch
                    // have been released. Discard redundant driver caches once.
                    use windows::core::Interface;
                    if let Some(device) = self.viewer.presentation_device()
                        && let Ok(dx) =
                            device.cast::<windows::Win32::Graphics::Dxgi::IDXGIDevice3>()
                    {
                        dx.Trim();
                    }
                    // Leave the costly first present alone. A process-wide residency
                    // change is opt-in and only follows a successful switch to DXGI.
                    self.reclaim_pending = std::env::args_os().any(|a| a == "--compact-memory");
                } else if std::mem::take(&mut self.reclaim_pending) {
                    use windows_sys::Win32::System::{
                        ProcessStatus::K32EmptyWorkingSet, Threading::GetCurrentProcess,
                    };
                    if K32EmptyWorkingSet(GetCurrentProcess()) == 0 {
                        eprintln!("Working set request failed: {}", io::Error::last_os_error());
                    }
                }
            }
        }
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
unsafe extern "system" fn procedure<A: Application>(
    hwnd: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
) -> LRESULT {
    unsafe {
        match msg {
            WM_GETMINMAXINFO => {
                let (x, y) = outer_size(360, 440, GetDpiForWindow(hwnd));
                let info = &mut *(lp as *mut MINMAXINFO);
                info.ptMinTrackSize.x = x;
                info.ptMinTrackSize.y = y;
            }
            #[cfg(feature = "animation")]
            WM_MOVE | WM_DISPLAYCHANGE => {
                with_window::<A>(|s| {
                    s.clock.refresh(hwnd);
                    if s.tick.is_some() {
                        s.clock.arm(hwnd);
                    }
                });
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
                #[cfg(feature = "animation")]
                if wp == SIZE_MINIMIZED as usize {
                    KillTimer(hwnd, 2);
                    with_window::<A>(|s| s.tick = None);
                }
                with_window::<A>(|s| s.viewer.release());
                InvalidateRect(hwnd, null(), 0);
            }
            WM_CHAR => {
                with_window::<A>(|s| {
                    let unit = wp as u16;
                    if (0xd800..=0xdbff).contains(&unit) {
                        s.surrogate = Some(unit);
                        return;
                    }
                    for c in
                        char::decode_utf16(s.surrogate.take().into_iter().chain([unit])).flatten()
                    {
                        if s.viewer.character(c) {
                            InvalidateRect(hwnd, null(), 0);
                        }
                    }
                });
            }
            WM_MOUSEWHEEL => {
                with_window::<A>(|s| {
                    if let Some(page) = &s.page {
                        let dy = (wp >> 16) as i16 as f32 * 48. / 120.;
                        s.viewer
                            .scroll_by(page, s.size.1 as f32 * 96. / s.size.2 as f32, dy);
                    }
                });
                InvalidateRect(hwnd, null(), 0);
            }
            WAKE => {
                // Native file dialogs pump a nested message loop while click holds
                // the app. Deliver completions once that borrow has ended.
                DEFERRED.set(true);
                with_window::<A>(|s| {
                    DEFERRED.set(false);
                    s.viewer.update();
                    if s.viewer.relayout_on_update() {
                        s.page = None;
                    }
                    InvalidateRect(hwnd, null(), 0);
                });
            }
            #[cfg(feature = "animation")]
            0x02A3 => {
                // WM_MOUSELEAVE
                with_window::<A>(|s| {
                    if let Some(p) = &s.page
                        && s.viewer.pointer(p, f32::NEG_INFINITY, f32::NEG_INFINITY)
                    {
                        InvalidateRect(hwnd, null(), 0);
                    }
                });
            }
            WM_LBUTTONDOWN | WM_MOUSEMOVE => {
                let scale = GetDpiForWindow(hwnd) as f32 / 96.;
                let x = lp as i16 as f32 / scale;
                let y = (lp >> 16) as i16 as f32 / scale;
                with_window::<A>(|s| {
                    #[cfg(feature = "animation")]
                    if let Some(page) = &s.page
                        && s.viewer.pointer(page, x, y)
                    {
                        TrackMouseEvent(&mut TRACKMOUSEEVENT {
                            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
                            dwFlags: TME_LEAVE,
                            hwndTrack: hwnd,
                            dwHoverTime: 0,
                        });
                        InvalidateRect(hwnd, null(), 0);
                    }
                    if msg == WM_LBUTTONDOWN {
                        if let Some(page) = &s.page {
                            SetCapture(hwnd);
                            s.viewer.focus_at(page, x, y);
                            s.viewer.click(page, x, y);
                            if GetCapture() != hwnd {
                                s.viewer.release();
                            }
                            if s.viewer.relayout_on_click() {
                                s.page = None;
                            }
                            InvalidateRect(hwnd, null(), 0);
                        }
                    } else if s.viewer.slide(x) {
                        InvalidateRect(hwnd, null(), 0);
                    }
                });
                if DEFERRED.replace(false) {
                    PostMessageW(hwnd, WAKE, 0, 0);
                }
            }
            WM_CAPTURECHANGED | WM_KILLFOCUS | WM_LBUTTONUP | WM_CANCELMODE => {
                if GetCapture() == hwnd && msg != WM_CAPTURECHANGED {
                    ReleaseCapture();
                } else {
                    with_window::<A>(|s| s.viewer.release());
                }
            }
            WM_DROPFILES => {
                let handle = wp as *mut std::ffi::c_void;
                for index in 0..DragQueryFileW(handle, u32::MAX, null_mut(), 0) {
                    let n = DragQueryFileW(handle, index, null_mut(), 0);
                    let mut buf = vec![0; n as usize + 1];
                    let len = DragQueryFileW(handle, index, buf.as_mut_ptr(), n + 1);
                    if len > 0 {
                        let path = std::ffi::OsString::from_wide(&buf[..len as usize]);
                        with_window::<A>(|s| {
                            s.viewer.file_dropped(path.into());
                            s.page = None;
                        });
                    }
                }
                DragFinish(handle);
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
                    with_window::<A>(|s| {
                        match s.paint(
                            hwnd,
                            ps.hdc,
                            r.right as u32,
                            r.bottom as u32,
                            GetDpiForWindow(hwnd),
                        ) {
                            Ok(()) => {
                                s.failed = false;
                                #[cfg(feature = "animation")]
                                if s.viewer.animating() && IsIconic(hwnd) == 0 {
                                    if s.tick.is_none() {
                                        s.clock.deadline = Instant::now() + s.clock.interval;
                                        s.clock.arm(hwnd);
                                        s.tick = Some(Instant::now());
                                    }
                                } else if s.tick.take().is_some() {
                                    KillTimer(hwnd, 2);
                                }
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
                                #[cfg(feature = "gpu3d")]
                                {
                                    s.disable_swap = true;
                                }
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
            #[cfg(feature = "animation")]
            WM_TIMER if wp == 2 => {
                with_window::<A>(|s| {
                    if let Some(last) = s.tick.as_mut()
                        && s.viewer.animating()
                    {
                        let now = Instant::now();
                        let elapsed = now.duration_since(*last);
                        *last = now;
                        s.clock.deadline += s.clock.interval;
                        s.clock.arm(hwnd);
                        s.viewer.advance(elapsed);
                        InvalidateRect(hwnd, null(), 0);
                    }
                });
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

pub fn run<A: Application>(
    mut viewer: A,
    title: &str,
    start: Instant,
) -> Result<(), Box<dyn std::error::Error>> {
    let mut width = 1040;
    let mut use_hwnd = false;
    let mut measure = None;
    for arg in std::env::args_os().skip(1) {
        if arg == "--measure" {
            measure = Some(start);
        } else if arg == "--gpu" || arg == "--hwnd" {
            use_hwnd = true;
        } else if arg == "--narrow" {
            width = 410;
        }
    }
    unsafe {
        if !viewer.needs_ime() {
            windows_sys::Win32::UI::Input::Ime::ImmDisableIME(0);
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let class = WNDCLASSW {
            lpfnWndProc: Some(procedure::<A>),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: w!("SprigEmbedded"),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..Default::default()
        };
        if RegisterClassW(&class) == 0 {
            return Err(io::Error::last_os_error().into());
        }
        let (w, h) = outer_size(width, 700, GetDpiForSystem());
        let title: Vec<u16> = title.encode_utf16().chain([0]).collect();
        let hwnd = CreateWindowExW(
            0,
            class.lpszClassName,
            title.as_ptr(),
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
        if viewer.accepts_file_drops() {
            DragAcceptFiles(hwnd, 1);
        }
        let destination = Arc::new(Mutex::new(Some(hwnd as isize)));
        let worker = destination.clone();
        viewer.attach(Arc::new(move || {
            let guard = worker.lock().unwrap();
            if let Some(address) = *guard {
                PostMessageW(address as HWND, WAKE, 0, 0);
            }
        }));
        STATE.set(Some(Box::new(Window {
            viewer,
            surrogate: None,
            graphics: None,
            bitmap: None,
            #[cfg(feature = "gpu3d")]
            reclaim_pending: false,
            #[cfg(feature = "gpu3d")]
            disable_swap: use_hwnd || std::env::args_os().any(|a| a == "--readback"),
            use_hwnd,
            page: None,
            size: (0, 0, 0),
            measure,
            #[cfg(feature = "animation")]
            tick: None,
            #[cfg(feature = "animation")]
            clock: FrameClock::new(hwnd),
            failed: false,
        })));
        ShowWindow(hwnd, SW_SHOW);
        UpdateWindow(hwnd);
        let mut msg = MSG::default();
        loop {
            #[cfg(feature = "animation")]
            {
                let mut timer = null_mut();
                with_window::<A>(|s| {
                    if s.tick.is_some() {
                        timer = s.clock.timer;
                    }
                });
                if !timer.is_null() && PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE) == 0 {
                    // Return to the pump for input, paint, worker messages and quit.
                    match MsgWaitForMultipleObjectsEx(
                        1,
                        &timer,
                        u32::MAX,
                        QS_ALLINPUT,
                        MWMO_INPUTAVAILABLE,
                    ) {
                        0 => {
                            SendMessageW(hwnd, WM_TIMER, 2, 0);
                            continue;
                        }
                        1 => continue,
                        _ => return Err(io::Error::last_os_error().into()),
                    }
                }
            }
            match GetMessageW(&mut msg, null_mut(), 0, 0) {
                -1 => return Err(io::Error::last_os_error().into()),
                0 => break,
                _ => {
                    TranslateMessage(&msg);
                    DispatchMessageW(&msg);
                }
            }
        }
        *destination.lock().unwrap() = None;
        STATE.set(None);
        if msg.wParam != 0 {
            return Err("Window rendering failed".into());
        }
    }
    Ok(())
}

#[cfg(any(test, feature = "probe"))]
#[path = "window_test.rs"]
pub mod window_test;
