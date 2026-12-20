use image::{
    DynamicImage as Img, ImageDecoder, ImageEncoder, ImageFormat as F, ImageReader, RgbaImage,
};
use std::{
    fs,
    io::{BufWriter, Cursor, Write},
    path::{Path, PathBuf},
    sync::Arc,
};
type Result<T> = std::result::Result<T, String>;
pub const SAMPLE: &[u8] = include_bytes!("../assets/dusk.svg");
pub const OUTPUTS: [(&str, &str); 15] = [
    ("webp", "Lossy VP8  /  Uses Quality & Scale  /  Alpha"),
    ("png", "Lossless PNG  /  Uses Effort, DPI & Scale"),
    ("jpg", "JPEG 4:2:0  /  Uses Quality, DPI & Scale"),
    ("avif", "Lossy AVIF  /  Uses Quality & Scale"),
    ("gif", "Single frame  /  Up to 256 colors  /  Uses Scale"),
    ("tiff", "Deflate lossless  /  Uses DPI & Scale"),
    ("bmp", "Uncompressed RGB  /  Uses DPI & Scale"),
    ("ico", "Single icon  /  Up to 256 × 256"),
    ("tga", "Uncompressed RGBA/RGB  /  Uses Scale"),
    ("qoi", "Lossless QOI  /  Uses Scale"),
    ("exr", "OpenEXR  /  Float channels  /  Uses Scale"),
    ("hdr", "Radiance RGB  /  White bg  /  Uses Scale"),
    ("ppm", "Uncompressed RGB  /  Uses Scale"),
    ("pam", "Uncompressed RGBA  /  Uses Scale"),
    ("ff", "Uncompressed 16-bit RGBA  /  Uses Scale"),
];
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub compress: bool,
    pub quality: u8,
    pub dpi: u16,
    pub scale: u8,
}
impl Default for Options {
    fn default() -> Self {
        Self {
            compress: true,
            quality: 80,
            dpi: 96,
            scale: 100,
        }
    }
}
impl Options {
    pub fn png_level(self) -> u8 {
        if !self.compress {
            return 0;
        }
        let q = self.quality.clamp(10, 100);
        if q <= 40 {
            9
        } else if q <= 60 {
            8
        } else if q <= 80 {
            6
        } else {
            (1 + (100 - q) / 4).clamp(1, 6)
        }
    }
    pub fn target_size(self, w: u32, h: u32) -> (u32, u32) {
        if !self.compress || self.scale >= 100 {
            return (w, h);
        }
        let s = u64::from(self.scale.clamp(10, 100));
        let nw = ((u64::from(w) * s + 50) / 100).max(1) as u32;
        let nh = ((u64::from(h) * s + 50) / 100).max(1) as u32;
        (nw, nh)
    }
}
pub fn supports_quality(ext: &str) -> bool {
    matches!(ext, "webp" | "jpg" | "avif" | "png" | "gif")
}
pub fn supports_dpi(ext: &str) -> bool {
    matches!(ext, "jpg" | "png" | "tiff" | "bmp")
}
pub const INPUTS: &[&str] = &[
    "webp", "jpg", "jpeg", "jpe", "jfif", "png", "apng", "avif", "heic", "heif", "svg", "svgz",
    "gif", "bmp", "tif", "tiff", "ico", "tga", "qoi", "exr", "hdr", "ppm", "pgm", "pbm", "pnm",
    "pam", "ff", "dds",
];
const MAX_PIXELS: u64 = 80_000_000;
fn error(e: impl std::fmt::Display) -> String {
    e.to_string()
}
fn check(w: u32, h: u32) -> Result<()> {
    if w == 0 || h == 0 || u64::from(w) * u64::from(h) > MAX_PIXELS {
        return Err("Image dimensions exceed the 80 megapixel limit.".into());
    }
    Ok(())
}
fn rgba(w: u32, h: u32, data: Vec<u8>) -> Result<Img> {
    RgbaImage::from_raw(w, h, data)
        .map(Img::ImageRgba8)
        .ok_or_else(|| "Invalid pixel data".into())
}
fn svg(data: &[u8]) -> Result<Img> {
    use resvg::{tiny_skia, usvg};
    let mut opts = usvg::Options::default();
    opts.image_href_resolver.resolve_string = Box::new(|_, _| None);
    if data.windows(5).any(|w| w == b"<text") || data.starts_with(&[31, 139]) {
        opts.fontdb_mut().load_system_fonts();
    }
    let tree = usvg::Tree::from_data(data, &opts).map_err(error)?;
    let size = tree.size().to_int_size();
    let (w, h) = (size.width(), size.height());
    check(w, h)?;
    let mut pix = tiny_skia::Pixmap::new(w, h).ok_or("Cannot allocate the SVG canvas")?;
    resvg::render(&tree, tiny_skia::Transform::identity(), &mut pix.as_mut());
    let mut pixels = pix.take();
    for p in pixels.chunks_exact_mut(4) {
        let a = u32::from(p[3]);
        if a > 0 && a < 255 {
            for c in &mut p[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    rgba(w, h, pixels)
}

pub fn read(path: Option<&Path>) -> Result<Img> {
    let Some(path) = path else { return svg(SAMPLE) };
    let meta = fs::metadata(path).map_err(error)?;
    if !meta.is_file() || meta.len() > 512 * 1024 * 1024 {
        return Err("Choose an image file up to 512 MB.".into());
    }
    let ext = path
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase();
    match ext.as_str() {
        "svg" | "svgz" => svg(&fs::read(path).map_err(error)?),
        "heic" | "heif" => {
            let options = heic_rs::DecodeOptions {
                layout: heic_rs::PixelLayout::Rgba8,
                max_pixels: Some(MAX_PIXELS),
                decode_alpha: true,
                apply_transforms: true,
                ..Default::default()
            };
            let img = heic_rs::decode(&fs::read(path).map_err(error)?, &options).map_err(error)?;
            rgba(img.width, img.height, img.data)
        }
        "avif" => {
            let config = av1oxide::avif::AvifDecodeConfig {
                max_pixels: MAX_PIXELS,
                ..Default::default()
            };
            let img = av1oxide::avif::decode_with(&fs::read(path).map_err(error)?, &config)
                .map_err(error)?
                .to_rgba8()
                .map_err(error)?;
            rgba(img.width, img.height, img.pixels)
        }
        _ => {
            let mut reader = ImageReader::open(path)
                .map_err(error)?
                .with_guessed_format()
                .map_err(error)?;
            let mut limits = image::Limits::default();
            limits.max_alloc = Some(768 * 1024 * 1024);
            reader.limits(limits);
            let mut decoder = reader.into_decoder().map_err(error)?;
            let (w, h) = decoder.dimensions();
            check(w, h)?;
            let orientation = decoder.orientation().map_err(error)?;
            let mut image = Img::from_decoder(decoder).map_err(error)?;
            image.apply_orientation(orientation);
            Ok(image)
        }
    }
}

fn white(img: Img) -> Img {
    if !img.color().has_alpha() {
        return Img::ImageRgb8(img.into_rgb8());
    }
    let mut pixels = img.into_rgba8();
    for pixel in pixels.pixels_mut() {
        let a = pixel[3] as u32;
        for c in &mut pixel.0[..3] {
            *c = ((*c as u32 * a + 255 * (255 - a) + 127) / 255) as u8;
        }
    }
    Img::ImageRgb8(Img::ImageRgba8(pixels).into_rgb8())
}

fn dpi_to_ppm(dpi: u16) -> u32 {
    (f64::from(dpi.clamp(1, u16::MAX)) * 39.370_078_740_157_48).round() as u32
}
fn patch_bmp_dpi(buf: &mut [u8], dpi: u16) {
    if buf.len() < 54 || &buf[..2] != b"BM" {
        return;
    }
    let header_size = u32::from_le_bytes([buf[14], buf[15], buf[16], buf[17]]);
    if header_size < 40 {
        return;
    }
    let ppm = dpi_to_ppm(dpi).to_le_bytes();
    buf[38..42].copy_from_slice(&ppm);
    buf[42..46].copy_from_slice(&ppm);
}

pub fn is_lossless(ext: &str) -> bool {
    matches!(ext, "webp" | "png" | "tiff" | "qoi" | "ff")
}
const MAX_CACHE_PIXELS: u64 = 16_000_000;

fn strip_opaque_alpha(img: Img) -> Img {
    match img {
        Img::ImageRgba8(ref buf) if buf.pixels().all(|p| p[3] == 255) => {
            Img::ImageRgb8(img.into_rgb8())
        }
        Img::ImageRgba16(ref buf) if buf.pixels().all(|p| p[3] == u16::MAX) => {
            Img::ImageRgb16(img.into_rgb16())
        }
        other => other,
    }
}

fn encode_jpeg(img: Img, opts: Options) -> Result<Vec<u8>> {
    let rgb = white(img).into_rgb8();
    let (w, h) = (rgb.width(), rgb.height());
    let q = if opts.compress {
        opts.quality.clamp(10, 100)
    } else {
        100
    };
    let dpi = opts.dpi.clamp(1, u16::MAX);
    let mut bytes = Vec::new();
    if let (Ok(w16), Ok(h16)) = (u16::try_from(w), u16::try_from(h)) {
        use jpeg_encoder::{ColorType, Encoder, PixelDensity, SamplingFactor};
        let mut enc = Encoder::new(&mut bytes, q);
        enc.set_density(PixelDensity::dpi(dpi));
        enc.set_optimized_huffman_tables(true);
        if opts.compress && q < 95 {
            enc.set_sampling_factor(SamplingFactor::F_2_2);
            enc.set_progressive(true);
        } else {
            enc.set_sampling_factor(SamplingFactor::F_1_1);
        }
        enc.encode(rgb.as_raw(), w16, h16, ColorType::Rgb)
            .map_err(error)?;
    } else {
        let mut enc = image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, q);
        enc.set_pixel_density(image::codecs::jpeg::PixelDensity::dpi(dpi));
        enc.encode_image(&Img::ImageRgb8(rgb)).map_err(error)?;
    }
    Ok(bytes)
}

fn encode_webp(img: Img, opts: Options) -> Result<Vec<u8>> {
    let img = strip_opaque_alpha(img);
    let has_alpha = img.color().has_alpha();
    let (w, h) = (img.width(), img.height());
    let mut cfg = webp::WebPConfig::new().map_err(|_| "Could not initialize WebP encoder")?;
    if opts.compress {
        let q = opts.quality.clamp(10, 100);
        cfg.lossless = 0;
        cfg.quality = f32::from(q);
        cfg.alpha_compression = 1;
        cfg.alpha_quality = i32::from(q);
        cfg.method = 4;
    } else {
        cfg.lossless = 1;
        cfg.quality = 75.0;
        cfg.alpha_compression = 0;
        cfg.method = 4;
    }
    let encoded = if has_alpha {
        let rgba = img.into_rgba8();
        webp::Encoder::from_rgba(rgba.as_raw(), w, h).encode_advanced(&cfg)
    } else {
        let rgb = img.into_rgb8();
        webp::Encoder::from_rgb(rgb.as_raw(), w, h).encode_advanced(&cfg)
    }
    .map_err(|e| format!("WebP encode error: {e:?}"))?;
    Ok(encoded.to_vec())
}

fn encode_tiff(img: Img, opts: Options) -> Result<Vec<u8>> {
    use tiff::encoder::{Compression, DeflateLevel, Rational, TiffEncoder, colortype};
    use tiff::tags::ResolutionUnit;
    let img = strip_opaque_alpha(img);
    let (w, h) = (img.width(), img.height());
    let comp = if opts.compress {
        Compression::Deflate(DeflateLevel::Best)
    } else {
        Compression::Uncompressed
    };
    let res = Rational {
        n: u32::from(opts.dpi.clamp(1, u16::MAX)),
        d: 1,
    };
    let mut bytes = Vec::new();
    let mut enc = TiffEncoder::new(Cursor::new(&mut bytes))
        .map_err(error)?
        .with_compression(comp);
    macro_rules! write_tif {
        ($ct:ty, $raw:expr) => {{
            let mut img_enc = enc.new_image::<$ct>(w, h).map_err(error)?;
            img_enc.resolution(ResolutionUnit::Inch, res);
            img_enc.write_data($raw).map_err(error)?;
        }};
    }
    match img {
        Img::ImageLuma8(buf) => write_tif!(colortype::Gray8, buf.as_raw()),
        Img::ImageRgb8(buf) => write_tif!(colortype::RGB8, buf.as_raw()),
        Img::ImageRgba8(buf) => write_tif!(colortype::RGBA8, buf.as_raw()),
        Img::ImageLuma16(buf) => write_tif!(colortype::Gray16, buf.as_raw()),
        Img::ImageRgb16(buf) => write_tif!(colortype::RGB16, buf.as_raw()),
        Img::ImageRgba16(buf) => write_tif!(colortype::RGBA16, buf.as_raw()),
        Img::ImageRgb32F(buf) => write_tif!(colortype::RGB32Float, buf.as_raw()),
        Img::ImageRgba32F(buf) => write_tif!(colortype::RGBA32Float, buf.as_raw()),
        other => {
            let other = strip_opaque_alpha(other);
            if other.color().has_alpha() {
                let buf = other.into_rgba8();
                write_tif!(colortype::RGBA8, buf.as_raw());
            } else {
                let buf = other.into_rgb8();
                write_tif!(colortype::RGB8, buf.as_raw());
            }
        }
    }
    Ok(bytes)
}

fn try_indexed_png(
    img: &Img,
    compression: png::Compression,
    dims: png::PixelDimensions,
) -> Option<Vec<u8>> {
    use std::collections::HashMap;
    let (w, h) = (img.width(), img.height());
    let mut palette: Vec<u8> = Vec::new();
    let mut trns: Vec<u8> = Vec::new();
    let mut has_alpha = false;
    let mut indices = Vec::with_capacity((w as usize).saturating_mul(h as usize));
    match img {
        Img::ImageRgb8(buf) => {
            let mut map: HashMap<[u8; 3], u8> = HashMap::new();
            for p in buf.pixels() {
                let idx = if let Some(&existing) = map.get(&p.0) {
                    existing
                } else {
                    if map.len() >= 256 {
                        return None;
                    }
                    let id = map.len() as u8;
                    map.insert(p.0, id);
                    palette.extend_from_slice(&p.0);
                    id
                };
                indices.push(idx);
            }
        }
        Img::ImageRgba8(buf) => {
            let mut map: HashMap<[u8; 4], u8> = HashMap::new();
            for p in buf.pixels() {
                let idx = if let Some(&existing) = map.get(&p.0) {
                    existing
                } else {
                    if map.len() >= 256 {
                        return None;
                    }
                    let id = map.len() as u8;
                    map.insert(p.0, id);
                    palette.extend_from_slice(&p.0[..3]);
                    trns.push(p.0[3]);
                    if p.0[3] < 255 {
                        has_alpha = true;
                    }
                    id
                };
                indices.push(idx);
            }
        }
        _ => return None,
    }
    let mut out = Vec::new();
    {
        let mut enc = png::Encoder::new(&mut out, w, h);
        enc.set_color(png::ColorType::Indexed);
        enc.set_depth(png::BitDepth::Eight);
        enc.set_compression(compression);
        enc.set_filter(png::Filter::NoFilter);
        enc.set_pixel_dims(Some(dims));
        enc.set_palette(palette);
        if has_alpha {
            enc.set_trns(trns);
        }
        let mut writer = enc.write_header().ok()?;
        writer.write_image_data(&indices).ok()?;
    }
    Some(out)
}

fn encode_png(img: Img, opts: Options) -> Result<Vec<u8>> {
    use png::{BitDepth, ColorType, Compression, Encoder, Filter, PixelDimensions, Unit};
    let img = strip_opaque_alpha(img);
    let (w, h) = (img.width(), img.height());
    let ppm = dpi_to_ppm(opts.dpi);
    let dims = PixelDimensions {
        xppu: ppm,
        yppu: ppm,
        unit: Unit::Meter,
    };
    let comp = if !opts.compress {
        Compression::NoCompression
    } else {
        match opts.png_level() {
            0..=3 => Compression::Fast,
            4..=7 => Compression::Balanced,
            _ => Compression::High,
        }
    };
    let mut best: Option<Vec<u8>> = if opts.compress {
        try_indexed_png(&img, comp, dims)
    } else {
        None
    };
    let (color, depth, raw): (ColorType, BitDepth, Vec<u8>) = match img {
        Img::ImageLuma8(b) => (ColorType::Grayscale, BitDepth::Eight, b.into_raw()),
        Img::ImageLumaA8(b) => (ColorType::GrayscaleAlpha, BitDepth::Eight, b.into_raw()),
        Img::ImageRgb8(b) => (ColorType::Rgb, BitDepth::Eight, b.into_raw()),
        Img::ImageRgba8(b) => (ColorType::Rgba, BitDepth::Eight, b.into_raw()),
        Img::ImageLuma16(b) => (
            ColorType::Grayscale,
            BitDepth::Sixteen,
            b.into_raw()
                .into_iter()
                .flat_map(u16::to_be_bytes)
                .collect(),
        ),
        Img::ImageLumaA16(b) => (
            ColorType::GrayscaleAlpha,
            BitDepth::Sixteen,
            b.into_raw()
                .into_iter()
                .flat_map(u16::to_be_bytes)
                .collect(),
        ),
        Img::ImageRgb16(b) => (
            ColorType::Rgb,
            BitDepth::Sixteen,
            b.into_raw()
                .into_iter()
                .flat_map(u16::to_be_bytes)
                .collect(),
        ),
        Img::ImageRgba16(b) => (
            ColorType::Rgba,
            BitDepth::Sixteen,
            b.into_raw()
                .into_iter()
                .flat_map(u16::to_be_bytes)
                .collect(),
        ),
        other => {
            let other = strip_opaque_alpha(other);
            if other.color().has_alpha() {
                (
                    ColorType::Rgba,
                    BitDepth::Eight,
                    other.into_rgba8().into_raw(),
                )
            } else {
                (
                    ColorType::Rgb,
                    BitDepth::Eight,
                    other.into_rgb8().into_raw(),
                )
            }
        }
    };
    let filters: &[Filter] = if !opts.compress {
        &[Filter::NoFilter]
    } else if u64::from(w) * u64::from(h) <= 4_000_000 {
        &[Filter::NoFilter, Filter::Sub, Filter::Adaptive]
    } else {
        &[Filter::Adaptive]
    };
    for &filter in filters {
        let mut candidate = Vec::new();
        {
            let mut enc = Encoder::new(&mut candidate, w, h);
            enc.set_color(color);
            enc.set_depth(depth);
            enc.set_compression(comp);
            enc.set_filter(filter);
            enc.set_pixel_dims(Some(dims));
            let mut writer = enc.write_header().map_err(error)?;
            writer.write_image_data(&raw).map_err(error)?;
        }
        if best.as_ref().is_none_or(|b| candidate.len() < b.len()) {
            best = Some(candidate);
        }
    }
    Ok(best.unwrap())
}

pub fn encode_bytes(img: Img, ext: &str, opts: Options) -> Result<Vec<u8>> {
    if !OUTPUTS.iter().any(|&(e, _)| ext == e) {
        return Err("Unsupported output format".into());
    }
    let (tw, th) = opts.target_size(img.width(), img.height());
    let img = if tw != img.width() || th != img.height() {
        img.resize_exact(tw, th, image::imageops::FilterType::Lanczos3)
    } else {
        img
    };
    let mut bytes = Vec::new();
    match ext {
        "jpg" => return encode_jpeg(img, opts),
        "webp" => return encode_webp(img, opts),
        "png" => return encode_png(img, opts),
        "tiff" => return encode_tiff(img, opts),
        "avif" => {
            let q = if opts.compress {
                opts.quality.clamp(10, 100)
            } else {
                100
            };
            let img = strip_opaque_alpha(img);
            let enc = image::codecs::avif::AvifEncoder::new_with_speed_quality(&mut bytes, 7, q);
            if img.color().has_alpha() {
                let rgba = img.into_rgba8();
                enc.write_image(
                    rgba.as_raw(),
                    rgba.width(),
                    rgba.height(),
                    image::ExtendedColorType::Rgba8,
                )
                .map_err(error)?;
            } else {
                let rgb = img.into_rgb8();
                enc.write_image(
                    rgb.as_raw(),
                    rgb.width(),
                    rgb.height(),
                    image::ExtendedColorType::Rgb8,
                )
                .map_err(error)?;
            }
        }
        "gif" => {
            let speed = if opts.compress {
                (1 + i32::from(100 - opts.quality.clamp(10, 100)) * 29 / 90).clamp(1, 30)
            } else {
                1
            };
            let rgba = img.into_rgba8();
            let mut enc = image::codecs::gif::GifEncoder::new_with_speed(&mut bytes, speed);
            enc.encode_frame(image::Frame::new(rgba)).map_err(error)?;
        }
        "ico" => {
            let icon = if img.width() > 256 || img.height() > 256 {
                img.resize(256, 256, image::imageops::FilterType::Lanczos3)
            } else {
                img
            };
            Img::ImageRgba8(icon.into_rgba8())
                .write_to(&mut Cursor::new(&mut bytes), F::Ico)
                .map_err(error)?;
        }
        "bmp" => {
            white(img)
                .write_to(&mut Cursor::new(&mut bytes), F::Bmp)
                .map_err(error)?;
            patch_bmp_dpi(&mut bytes, opts.dpi);
        }
        "hdr" => {
            Img::ImageRgb32F(
                if img.color().has_alpha() {
                    white(img)
                } else {
                    img
                }
                .into_rgb32f(),
            )
            .write_to(&mut Cursor::new(&mut bytes), F::Hdr)
            .map_err(error)?;
        }
        "exr" => {
            Img::ImageRgba32F(img.into_rgba32f())
                .write_to(&mut Cursor::new(&mut bytes), F::OpenExr)
                .map_err(error)?;
        }
        "ff" => {
            Img::ImageRgba16(img.into_rgba16())
                .write_to(&mut Cursor::new(&mut bytes), F::Farbfeld)
                .map_err(error)?;
        }
        "ppm" => {
            let rgb = white(img).into_rgb8();
            write!(&mut bytes, "P6\n{} {}\n255\n", rgb.width(), rgb.height()).map_err(error)?;
            bytes.extend_from_slice(rgb.as_raw());
        }
        "pam" => {
            Img::ImageRgba8(img.into_rgba8())
                .write_to(&mut Cursor::new(&mut bytes), F::Pnm)
                .map_err(error)?;
        }
        "tga" | "qoi" => {
            let img = strip_opaque_alpha(img);
            let out_img = if img.color().has_alpha() {
                Img::ImageRgba8(img.into_rgba8())
            } else {
                Img::ImageRgb8(img.into_rgb8())
            };
            out_img
                .write_to(
                    &mut Cursor::new(&mut bytes),
                    F::from_extension(ext).unwrap(),
                )
                .map_err(error)?;
        }
        _ => {
            Img::ImageRgba8(img.into_rgba8())
                .write_to(
                    &mut Cursor::new(&mut bytes),
                    F::from_extension(ext).unwrap(),
                )
                .map_err(error)?;
        }
    }
    Ok(bytes)
}

pub fn export(img: Img, path: &Path, ext: &str, opts: Options) -> Result<u64> {
    if !OUTPUTS.iter().any(|&(e, _)| ext == e) {
        return Err("Unsupported output format".into());
    }
    if path.exists() {
        return Err("File already exists. Choose a new file name.".into());
    }
    let bytes = encode_bytes(img, ext, opts)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut tmp = tempfile::NamedTempFile::new_in(parent).map_err(error)?;
    {
        let mut out = BufWriter::new(tmp.as_file_mut());
        out.write_all(&bytes).map_err(error)?;
        out.flush().map_err(error)?;
    }
    let len = bytes.len() as u64;
    tmp.persist_noclobber(path).map_err(|e| error(e.error))?;
    Ok(len)
}

pub struct Preview {
    pub source: Option<PathBuf>,
    pub w: u32,
    pub h: u32,
    pub bytes: u64,
    pub pixels: RgbaImage,
    pub cached: Option<Arc<Img>>,
}
pub fn preview(path: Option<PathBuf>) -> Result<Preview> {
    let image = read(path.as_deref())?;
    let (w, h) = (image.width(), image.height());
    let bytes = if let Some(p) = &path {
        fs::metadata(p).map_err(error)?.len()
    } else {
        SAMPLE.len() as u64
    };
    let thumb_src = if w > 950 || h > 650 {
        image.thumbnail(950, 650)
    } else {
        image.clone()
    };
    let mut pixels = thumb_src.into_rgba8();
    for p in pixels.pixels_mut() {
        p.0.swap(0, 2);
        let a = p[3] as u16;
        for ch in &mut p.0[..3] {
            *ch = ((*ch as u16 * a + 127) / 255) as u8;
        }
    }
    let cached = if u64::from(w) * u64::from(h) <= MAX_CACHE_PIXELS {
        Some(Arc::new(image))
    } else {
        None
    };
    Ok(Preview {
        source: path,
        w,
        h,
        bytes,
        pixels,
        cached,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn every_output_reopens() {
        let dir = tempfile::tempdir().unwrap();
        let sample = read(None).unwrap().thumbnail(96, 64);
        let opts = Options::default();
        for (ext, _) in OUTPUTS {
            let path = dir.path().join(format!("test.{ext}"));
            export(sample.clone(), &path, ext, opts)
                .unwrap_or_else(|e| panic!("encode {ext}: {e}"));
            let again = read(Some(&path)).unwrap_or_else(|e| panic!("decode {ext}: {e}"));
            assert_eq!((again.width(), again.height()), (96, 64), "{ext}");
            let webp = dir.path().join(format!("{ext}-to.webp"));
            export(again, &webp, "webp", opts).unwrap();
            assert_eq!(read(Some(&webp)).unwrap().width(), 96);
        }
    }
    #[test]
    fn webp_alpha_and_safe_writes() {
        let dir = tempfile::tempdir().unwrap();
        let p = dir.path().join("alpha.webp");
        let lossless = Options {
            compress: false,
            ..Options::default()
        };
        let original = RgbaImage::from_pixel(8, 8, image::Rgba([234, 200, 50, 121]));
        export(Img::ImageRgba8(original.clone()), &p, "webp", lossless).unwrap();
        assert!(export(Img::new_rgb8(2, 2), &p, "webp", lossless).is_err());
        assert_eq!(read(Some(&p)).unwrap().into_rgba8(), original);
        let png = dir.path().join("again.png");
        export(read(Some(&p)).unwrap(), &png, "png", Options::default()).unwrap();
        assert_eq!(read(Some(&png)).unwrap().into_rgba8(), original);
    }
    #[test]
    fn bad_input_and_icons() {
        let dir = tempfile::tempdir().unwrap();
        let opts = Options::default();
        let p = dir.path().join("broken.jpg");
        fs::write(&p, b"not a jpeg").unwrap();
        assert!(read(Some(&p)).is_err());
        let icon = dir.path().join("test.ico");
        export(Img::new_rgb8(800, 400), &icon, "ico", opts).unwrap();
        assert_eq!(read(Some(&icon)).unwrap().width(), 256);
    }
    #[test]
    fn compression_dpi_and_scale() {
        let dir = tempfile::tempdir().unwrap();
        let sample = read(None).unwrap().thumbnail(240, 160);

        let jpg_low = dir.path().join("low.jpg");
        let jpg_high = dir.path().join("high.jpg");
        let low_opts = Options {
            compress: true,
            quality: 25,
            dpi: 300,
            scale: 100,
        };
        let high_opts = Options {
            compress: false,
            quality: 25,
            dpi: 300,
            scale: 50,
        };
        let low_bytes = export(sample.clone(), &jpg_low, "jpg", low_opts).unwrap();
        let high_bytes = export(sample.clone(), &jpg_high, "jpg", high_opts).unwrap();
        assert!(
            low_bytes < high_bytes,
            "q25 jpg should be smaller than uncompressed/q100 jpg"
        );
        // Verify JFIF DPI header (density unit = 1 inch, x/y = 300).
        let jpg_data = fs::read(&jpg_low).unwrap();
        let jfif = jpg_data
            .windows(5)
            .position(|w| w == b"JFIF\0")
            .expect("JFIF header");
        assert_eq!(jpg_data[jfif + 7], 1);
        assert_eq!(
            u16::from_be_bytes([jpg_data[jfif + 8], jpg_data[jfif + 9]]),
            300
        );
        assert_eq!(
            u16::from_be_bytes([jpg_data[jfif + 10], jpg_data[jfif + 11]]),
            300
        );
        // When compress is false, scale 50% is ignored and original dimensions are preserved.
        let uncomp = read(Some(&jpg_high)).unwrap();
        assert_eq!((uncomp.width(), uncomp.height()), (240, 160));

        // PNG compression toggle and valid pHYs chunk with 300 DPI.
        let png_comp = dir.path().join("comp.png");
        let png_raw = dir.path().join("raw.png");
        let cb = export(sample.clone(), &png_comp, "png", low_opts).unwrap();
        let rb = export(sample.clone(), &png_raw, "png", high_opts).unwrap();
        assert!(
            cb < rb,
            "compressed png ({cb}) should be smaller than uncompressed ({rb})"
        );
        let png_data = fs::read(&png_comp).unwrap();
        let phys = png_data
            .windows(4)
            .position(|w| w == b"pHYs")
            .expect("pHYs chunk");
        let expected_ppm = dpi_to_ppm(300);
        assert_eq!(
            u32::from_be_bytes(png_data[phys + 4..phys + 8].try_into().unwrap()),
            expected_ppm
        );
        assert_eq!(png_data[phys + 12], 1);
        // Compressed PNG should still decode cleanly.
        assert_eq!(read(Some(&png_comp)).unwrap().width(), 240);

        // Lossy WebP compresses much smaller than lossless WebP.
        let webp_lossy = encode_bytes(sample.clone(), "webp", low_opts)
            .unwrap()
            .len();
        let webp_lossless = encode_bytes(sample.clone(), "webp", high_opts)
            .unwrap()
            .len();
        assert!(
            webp_lossy < webp_lossless,
            "lossy webp ({webp_lossy}) < lossless ({webp_lossless})"
        );

        // Deflate TIFF compresses much smaller than uncompressed TIFF.
        let tif_comp = encode_bytes(sample.clone(), "tiff", low_opts)
            .unwrap()
            .len();
        let tif_raw = encode_bytes(sample.clone(), "tiff", high_opts)
            .unwrap()
            .len();
        assert!(
            tif_comp < tif_raw,
            "deflate tiff ({tif_comp}) < uncompressed ({tif_raw})"
        );

        // Scale 50% applies when compress is true.
        let scaled = dir.path().join("scaled.webp");
        export(
            sample.clone(),
            &scaled,
            "webp",
            Options {
                compress: true,
                quality: 80,
                dpi: 96,
                scale: 50,
            },
        )
        .unwrap();
        let s_img = read(Some(&scaled)).unwrap();
        assert_eq!((s_img.width(), s_img.height()), (120, 80));

        // BMP DPI metadata patched into BITMAPINFOHEADER.
        let bmp = dir.path().join("print.bmp");
        export(sample, &bmp, "bmp", low_opts).unwrap();
        let bmp_data = fs::read(&bmp).unwrap();
        assert_eq!(
            u32::from_le_bytes(bmp_data[38..42].try_into().unwrap()),
            expected_ppm
        );
        assert_eq!(
            u32::from_le_bytes(bmp_data[42..46].try_into().unwrap()),
            expected_ppm
        );
    }
    #[test]
    #[ignore]
    fn report_dusk_sizes() {
        let img = read(None).unwrap();
        let opts = Options::default();
        println!(
            "Source Dusk.svg: {} B ({}x{}, {:?})",
            SAMPLE.len(),
            img.width(),
            img.height(),
            img.color()
        );
        let stripped = strip_opaque_alpha(img.clone());
        println!("After strip_opaque_alpha: {:?}", stripped.color());
        for (ext, _) in OUTPUTS {
            let t = std::time::Instant::now();
            let b = encode_bytes(img.clone(), ext, opts).unwrap();
            let ms = t.elapsed().as_millis();
            println!(
                "{ext:5}: {:>10} B ({:6.1} KB)  in {ms:>4} ms",
                b.len(),
                b.len() as f64 / 1024.
            );
        }
        for q in [100, 90, 80, 70, 50, 30] {
            let o = Options { quality: q, ..opts };
            let webp = encode_bytes(img.clone(), "webp", o).unwrap().len();
            let jpg = encode_bytes(img.clone(), "jpg", o).unwrap().len();
            let png = encode_bytes(img.clone(), "png", o).unwrap().len();
            let avif = encode_bytes(img.clone(), "avif", o).unwrap().len();
            println!(
                "q={q:3}: webp={:.1} KB  jpg={:.1} KB  png(lv{})={:.1} KB  avif={:.1} KB",
                webp as f64 / 1024.,
                jpg as f64 / 1024.,
                o.png_level(),
                png as f64 / 1024.,
                avif as f64 / 1024.
            );
        }
    }
}
