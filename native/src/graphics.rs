#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Box2 {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}
impl Box2 {
    pub fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        Self { x, y, w, h }
    }
    pub fn union(self, b: Self) -> Self {
        let x = self.x.min(b.x);
        let y = self.y.min(b.y);
        Self::new(
            x,
            y,
            (self.x + self.w).max(b.x + b.w) - x,
            (self.y + self.h).max(b.y + b.h) - y,
        )
    }
    pub fn intersects(self, b: Self) -> bool {
        self.x < b.x + b.w && self.x + self.w > b.x && self.y < b.y + b.h && self.y + self.h > b.y
    }
    pub fn contains(self, (x, y): (f32, f32)) -> bool {
        x >= self.x && x <= self.x + self.w && y >= self.y && y <= self.y + self.h
    }
}

use std::{cell::RefCell, collections::HashMap};
use windows::{
    Win32::{
        Foundation::HWND,
        Graphics::{
            Direct2D::{Common::*, *},
            DirectWrite::*,
        },
    },
    core::{Result, w},
};
use windows_numerics::{Matrix3x2, Vector2};

fn point(x: f32, y: f32) -> Vector2 {
    Vector2 { X: x, Y: y }
}
fn color(c: u32, a: f32) -> D2D1_COLOR_F {
    D2D1_COLOR_F {
        r: ((c >> 16) & 255) as f32 / 255.,
        g: ((c >> 8) & 255) as f32 / 255.,
        b: (c & 255) as f32 / 255.,
        a,
    }
}
pub struct Graphics {
    #[cfg(feature = "reactive")]
    pub(crate) generation: usize,
    #[cfg(feature = "reactive")]
    pub(crate) frame: std::cell::Cell<u64>,
    #[cfg(feature = "reactive")]
    pub(crate) retained: bool,
    #[cfg(feature = "reactive")]
    clipped: std::cell::Cell<bool>,
    factory: ID2D1Factory,
    surface: ID2D1RenderTarget,
    ink: ID2D1SolidColorBrush,
    write: IDWriteFactory,
    // Small surface-local caches. Layouts retain their own COM references.
    colors: RefCell<Vec<(u32, ID2D1SolidColorBrush)>>,
    families: RefCell<Vec<windows::core::HSTRING>>,
    paragraph_format: std::cell::OnceCell<IDWriteTextFormat>,
    formats: RefCell<HashMap<(u32, bool), IDWriteTextFormat>>,
}
impl Graphics {
    /// Draw tightly packed premultiplied BGRA pixels, preserving the aspect ratio.
    pub fn preview(&self, area: Box2, width: u32, height: u32, pixels: &[u8]) -> Result<()> {
        use windows::Win32::Graphics::Dxgi::Common::DXGI_FORMAT_B8G8R8A8_UNORM;
        if width == 0
            || height == 0
            || width
                .checked_mul(4)
                .and_then(|s| s.checked_mul(height))
                .map(|v| v as usize)
                != Some(pixels.len())
        {
            return Err(windows::core::Error::new(
                windows::core::HRESULT(0x80070057u32 as i32),
                "Invalid pixel buffer",
            ));
        }
        let scale = (area.w / width as f32).min(area.h / height as f32);
        let w = width as f32 * scale;
        let h = height as f32 * scale;
        let left = area.x + (area.w - w) * 0.5;
        let top = area.y + (area.h - h) * 0.5;
        unsafe {
            let bitmap = self.surface.CreateBitmap(
                D2D_SIZE_U { width, height },
                Some(pixels.as_ptr().cast()),
                width * 4,
                &D2D1_BITMAP_PROPERTIES {
                    pixelFormat: D2D1_PIXEL_FORMAT {
                        format: DXGI_FORMAT_B8G8R8A8_UNORM,
                        alphaMode: D2D1_ALPHA_MODE_PREMULTIPLIED,
                    },
                    dpiX: 96.,
                    dpiY: 96.,
                },
            )?;
            self.surface.DrawBitmap(
                &bitmap,
                Some(&D2D_RECT_F {
                    left,
                    top,
                    right: left + w,
                    bottom: top + h,
                }),
                1.,
                D2D1_BITMAP_INTERPOLATION_MODE_LINEAR,
                None,
            );
        }
        Ok(())
    }
    // The caller keeps the window alive and uses this renderer only on its UI thread.
    pub fn new(hwnd: isize, width: u32, height: u32) -> Result<Self> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let write: IDWriteFactory = DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?;
            let surface = factory.CreateHwndRenderTarget(
                &D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: if std::env::args().any(|s| s == "--gpu") {
                        D2D1_RENDER_TARGET_TYPE_DEFAULT
                    } else {
                        D2D1_RENDER_TARGET_TYPE_SOFTWARE
                    },
                    ..Default::default()
                },
                &D2D1_HWND_RENDER_TARGET_PROPERTIES {
                    hwnd: HWND(hwnd as _),
                    pixelSize: D2D_SIZE_U { width, height },
                    ..Default::default()
                },
            )?;
            let surface: ID2D1RenderTarget = surface.into();
            Self::assemble(factory, write, surface, false)
        }
    }
    fn assemble(
        factory: ID2D1Factory,
        write: IDWriteFactory,
        surface: ID2D1RenderTarget,
        _retained: bool,
    ) -> Result<Self> {
        unsafe {
            let ink = surface.CreateSolidColorBrush(&color(0, 1.), None)?;
            Ok(Self {
                #[cfg(feature = "reactive")]
                retained: _retained,
                #[cfg(feature = "reactive")]
                frame: Default::default(),
                #[cfg(feature = "reactive")]
                clipped: Default::default(),
                #[cfg(feature = "reactive")]
                generation: {
                    use std::sync::atomic::{AtomicUsize, Ordering};
                    static NEXT: AtomicUsize = AtomicUsize::new(1);
                    NEXT.fetch_add(1, Ordering::Relaxed)
                },
                factory,
                write,
                surface,
                ink,
                colors: RefCell::default(),
                families: RefCell::default(),
                paragraph_format: Default::default(),
                formats: RefCell::new(HashMap::new()),
            })
        }
    }
    pub fn resize(&self, width: u32, height: u32, dpi: f32) -> Result<()> {
        unsafe {
            #[cfg(feature = "reactive")]
            {
                let (mut x, mut y) = (0., 0.);
                self.surface.GetDpi(&mut x, &mut y);
                if x != dpi || y != dpi {
                    self.frame.set(self.frame.get().wrapping_add(1));
                }
            }
            self.surface.SetDpi(dpi, dpi);
            let current = self.surface.GetPixelSize();
            if current.width == width && current.height == height {
                return Ok(());
            }
            let target = windows::core::Interface::cast::<ID2D1HwndRenderTarget>(&self.surface)?;
            target.Resize(&D2D_SIZE_U { width, height })
        }
    }
    #[cfg(feature = "reactive")]
    pub(crate) fn begin_region(&self, bg: u32, b: Box2) {
        unsafe {
            self.surface.BeginDraw();
            self.surface.PushAxisAlignedClip(
                &D2D_RECT_F {
                    left: b.x,
                    top: b.y,
                    right: b.x + b.w,
                    bottom: b.y + b.h,
                },
                D2D1_ANTIALIAS_MODE_ALIASED,
            );
            self.clipped.set(true);
            self.surface.Clear(Some(&color(bg, 1.)));
        }
    }
    pub fn begin(&self, bg: u32) {
        unsafe {
            self.surface.BeginDraw();
            self.surface.Clear(Some(&color(bg, 1.)));
        }
    }
    pub fn end(&self) -> Result<()> {
        #[cfg(feature = "reactive")]
        {
            if self.clipped.replace(false) {
                unsafe {
                    self.surface.PopAxisAlignedClip();
                }
            }
            self.frame.set(self.frame.get().wrapping_add(1));
        }
        unsafe { self.surface.EndDraw(None, None) }
    }
    fn brush(&self, c: u32) -> &ID2D1SolidColorBrush {
        unsafe {
            self.ink.SetColor(&color(c, 1.));
        }
        &self.ink
    }
    pub fn rect(&self, b: Box2, r: f32, fill: u32, border: Option<u32>) {
        self.panel(b, r, Some(fill), border, 1.);
    }
    pub fn panel(&self, b: Box2, r: f32, fill: Option<u32>, border: Option<u32>, width: f32) {
        unsafe {
            let shape = D2D1_ROUNDED_RECT {
                rect: D2D_RECT_F {
                    left: b.x,
                    top: b.y,
                    right: b.x + b.w,
                    bottom: b.y + b.h,
                },
                radiusX: r,
                radiusY: r,
            };
            if let Some(fill) = fill {
                self.surface.FillRoundedRectangle(&shape, self.brush(fill));
            }
            if let Some(line) = border {
                self.surface
                    .DrawRoundedRectangle(&shape, self.brush(line), width, None);
            }
        }
    }
    pub fn dot(&self, x: f32, y: f32, r: f32, c: u32) {
        unsafe {
            self.surface.FillEllipse(
                &D2D1_ELLIPSE {
                    point: point(x, y),
                    radiusX: r,
                    radiusY: r,
                },
                self.brush(c),
            );
        }
    }
    fn text_layout(&self, text: &str, size: f32, bold: bool) -> Result<IDWriteTextLayout> {
        unsafe {
            let mut formats = self.formats.borrow_mut();
            let key = (size.to_bits(), bold);
            let format = match formats.entry(key) {
                std::collections::hash_map::Entry::Occupied(e) => e.into_mut(),
                std::collections::hash_map::Entry::Vacant(e) => {
                    e.insert(self.write.CreateTextFormat(
                        if size >= 40. {
                            w!("Georgia")
                        } else if size == 12. {
                            w!("Consolas")
                        } else {
                            w!("Segoe UI")
                        },
                        None,
                        if bold {
                            DWRITE_FONT_WEIGHT_SEMI_BOLD
                        } else {
                            DWRITE_FONT_WEIGHT_NORMAL
                        },
                        DWRITE_FONT_STYLE_NORMAL,
                        DWRITE_FONT_STRETCH_NORMAL,
                        size,
                        w!("en-US"),
                    )?)
                }
            };
            self.write.CreateTextLayout(
                &text.encode_utf16().collect::<Vec<_>>(),
                &*format,
                4096.,
                512.,
            )
        }
    }
    pub fn paragraph(&self, text: &[u16]) -> Result<IDWriteTextLayout> {
        unsafe {
            // Every HTML paragraph starts with the same format. Span overrides
            // belong to the new layout, so the base stays immutable.
            if self.paragraph_format.get().is_none() {
                let base = self.write.CreateTextFormat(
                    w!("Segoe UI"),
                    None,
                    DWRITE_FONT_WEIGHT_NORMAL,
                    DWRITE_FONT_STYLE_NORMAL,
                    DWRITE_FONT_STRETCH_NORMAL,
                    16.,
                    w!("en-US"),
                )?;
                let _ = self.paragraph_format.set(base);
            }
            self.write.CreateTextLayout(
                text,
                self.paragraph_format.get().unwrap(),
                65536.,
                1_000_000.,
            )
        }
    }
    pub(crate) fn apply_family(
        &self,
        layout: &IDWriteTextLayout,
        range: DWRITE_TEXT_RANGE,
        name: &str,
    ) -> Result<()> {
        let mut names = self.families.borrow_mut();
        if let Some(family) = names.iter().find(|s| *s == name) {
            return unsafe { layout.SetFontFamilyName(family, range) };
        }
        let family = windows::core::HSTRING::from(name);
        unsafe {
            layout.SetFontFamilyName(&family, range)?;
        }
        if names.len() < 16 {
            names.push(family);
        }
        Ok(())
    }
    pub fn colored_run(
        &self,
        layout: &IDWriteTextLayout,
        range: DWRITE_TEXT_RANGE,
        c: u32,
    ) -> Result<()> {
        unsafe {
            let mut colors = self.colors.borrow_mut();
            if let Some((_, brush)) = colors.iter().find(|(key, _)| *key == c) {
                return layout.SetDrawingEffect(brush, range);
            }
            let ink = self.surface.CreateSolidColorBrush(&color(c, 1.), None)?;
            layout.SetDrawingEffect(&ink, range)?;
            if colors.len() < 32 {
                colors.push((c, ink));
            }
            Ok(())
        }
    }
    pub fn draw_paragraph(&self, x: f32, y: f32, layout: &IDWriteTextLayout) {
        unsafe {
            self.surface.DrawTextLayout(
                point(x, y),
                layout,
                self.brush(0),
                D2D1_DRAW_TEXT_OPTIONS_NONE,
            );
        }
    }
    pub fn measure(&self, text: &str, size: f32, bold: bool) -> (f32, f32) {
        let mut metrics = DWRITE_TEXT_METRICS::default();
        if let Ok(layout) = self.text_layout(text, size, bold) {
            unsafe {
                let _ = layout.GetMetrics(&mut metrics);
            }
        }
        (metrics.width, metrics.height)
    }
    pub fn text(&self, b: Box2, text: &str, size: f32, bold: bool, c: u32, align: f32) {
        unsafe {
            if let Ok(layout) = self.text_layout(text, size, bold) {
                let mut metrics = DWRITE_TEXT_METRICS::default();
                if layout.GetMetrics(&mut metrics).is_ok() {
                    self.surface.DrawTextLayout(
                        point(
                            b.x + (b.w - metrics.width) * align,
                            b.y + (b.h - metrics.height) * 0.5,
                        ),
                        &layout,
                        self.brush(c),
                        D2D1_DRAW_TEXT_OPTIONS_NONE,
                    );
                }
            }
        }
    }
    pub fn flower(&self, b: Box2, values: [i32; 3], palette: [u32; 3]) -> Result<()> {
        unsafe {
            let [dark, mid, light] = palette;
            let [count, twist, width] = values;
            let bend = twist as f32 * 1.15;
            let span = width as f32 * 1.12;
            let path = self.factory.CreatePathGeometry()?;
            let sink = path.Open()?;
            sink.BeginFigure(point(0., 0.), D2D1_FIGURE_BEGIN_FILLED);
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: point(bend - span, -64.),
                point2: point(-span, -188.),
                point3: point(0., -214.),
            });
            sink.AddBezier(&D2D1_BEZIER_SEGMENT {
                point1: point(span, -188.),
                point2: point(bend + span, -64.),
                point3: point(0., 0.),
            });
            sink.EndFigure(D2D1_FIGURE_END_CLOSED);
            sink.Close()?;
            let stops = self.surface.CreateGradientStopCollection(
                &[
                    D2D1_GRADIENT_STOP {
                        position: 0.,
                        color: color(dark, 1.),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 0.52,
                        color: color(mid, 0.75),
                    },
                    D2D1_GRADIENT_STOP {
                        position: 1.,
                        color: color(light, 0.72),
                    },
                ],
                D2D1_GAMMA_2_2,
                D2D1_EXTEND_MODE_CLAMP,
            )?;
            let brush = self.surface.CreateLinearGradientBrush(
                &D2D1_LINEAR_GRADIENT_BRUSH_PROPERTIES {
                    startPoint: point(0., 0.),
                    endPoint: point(0., -214.),
                },
                None,
                &stops,
            )?;
            self.ink.SetColor(&color(dark, 0.4));
            let (x, y, unit) = (b.x + b.w / 2., b.y + b.h / 2., b.w.min(b.h) / 510.);
            for layer in 0..3 {
                let scale = unit * 0.71_f32.powi(layer);
                for i in 1..=count {
                    let (sin, cos) =
                        (std::f32::consts::PI * (2 * i + layer) as f32 / count as f32).sin_cos();
                    self.surface.SetTransform(&Matrix3x2 {
                        M11: cos * scale,
                        M12: sin * scale,
                        M21: -sin * scale,
                        M22: cos * scale,
                        M31: x,
                        M32: y,
                    });
                    self.surface.FillGeometry(&path, &brush, None);
                    self.surface.DrawGeometry(&path, &self.ink, 1., None);
                }
            }
            self.surface.SetTransform(&Matrix3x2 {
                M11: 1.,
                M22: 1.,
                ..Default::default()
            });
            self.dot(x, y, 29. * unit, dark);
            for i in 1..=96 {
                let r = 2.6 * (i as f32).sqrt() * unit;
                let (sin, cos) = (i as f32 * 2.4).sin_cos();
                self.dot(x + r * cos, y + r * sin, 1.45 * unit, light);
            }
            Ok(())
        }
    }
}

impl Graphics {
    #[cfg(feature = "probe")]
    pub fn offscreen(
        width: u32,
        height: u32,
    ) -> Result<(Self, windows::Win32::Graphics::Imaging::IWICBitmap)> {
        use windows::Win32::{Graphics::Imaging::*, System::Com::*};
        unsafe {
            let wic: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let bitmap = wic.CreateBitmap(
                width,
                height,
                &GUID_WICPixelFormat32bppPBGRA,
                WICBitmapCacheOnLoad,
            )?;

            Self::from_bitmap(bitmap)
        }
    }
    /// One anonymous, top-down BGRX buffer shared by WIC and the presenter.
    /// The WIC view retains the mapped pages after the section handle closes.
    #[cfg(not(feature = "live"))]
    pub fn mapped_bitmap(
        width: u32,
        height: u32,
    ) -> Result<(Self, windows::Win32::Graphics::Imaging::IWICBitmap)> {
        use windows::Win32::{Foundation::HANDLE, Graphics::Imaging::*};
        use windows_sys::Win32::{
            Foundation::{CloseHandle, INVALID_HANDLE_VALUE},
            System::Memory::*,
        };
        unsafe {
            let bytes = width
                .checked_mul(4)
                .and_then(|s| s.checked_mul(height))
                .ok_or_else(|| {
                    windows::core::Error::from_hresult(windows::Win32::Foundation::E_INVALIDARG)
                })?;
            let section = CreateFileMappingW(
                INVALID_HANDLE_VALUE,
                std::ptr::null(),
                PAGE_READWRITE,
                0,
                bytes,
                std::ptr::null(),
            );
            if section.is_null() {
                return Err(windows::core::Error::from_thread());
            }
            let bitmap = WICCreateBitmapFromSectionEx(
                width,
                height,
                &GUID_WICPixelFormat32bppBGR,
                HANDLE(section),
                width * 4,
                0,
                WICSectionAccessLevelReadWrite,
            );
            CloseHandle(section);
            let bitmap = bitmap?;

            Self::from_bitmap(bitmap)
        }
    }
    #[cfg(any(not(feature = "live"), feature = "probe"))]
    fn from_bitmap(
        bitmap: windows::Win32::Graphics::Imaging::IWICBitmap,
    ) -> Result<(Self, windows::Win32::Graphics::Imaging::IWICBitmap)> {
        unsafe {
            let factory: ID2D1Factory = D2D1CreateFactory(D2D1_FACTORY_TYPE_SINGLE_THREADED, None)?;
            let surface = factory.CreateWicBitmapRenderTarget(
                &bitmap,
                &D2D1_RENDER_TARGET_PROPERTIES {
                    r#type: D2D1_RENDER_TARGET_TYPE_SOFTWARE,
                    dpiX: 96.,
                    dpiY: 96.,
                    ..Default::default()
                },
            )?;
            Ok((
                Self::assemble(
                    factory,
                    DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)?,
                    surface,
                    true,
                )?,
                bitmap,
            ))
        }
    }
}
