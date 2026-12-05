//! Decoded pixels: resizing with `fast_image_resize`, encoding with the `image` crate.

use crate::budget;
use crate::{Cancel, Error, Format, Kind, Layout, Limits, Result};
use fast_image_resize as fr;
use image::{DynamicImage, ExtendedColorType, ImageEncoder};

/// The resampling filter of a resize.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Filter {
    /// The nearest source pixel: fastest, blocky.
    Nearest,
    /// Box (area average): good and fast for large reductions.
    Box,
    /// Bilinear (triangle).
    Bilinear,
    /// Catmull-Rom cubic: sharp.
    CatmullRom,
    /// Mitchell-Netravali cubic: softer, fewer halos.
    Mitchell,
    /// Lanczos with three lobes: sharpest, the default.
    Lanczos3,
}

impl Filter {
    pub fn from_code(code: i64) -> Result<Self> {
        Ok(match code {
            0 => Filter::Nearest,
            1 => Filter::Box,
            2 => Filter::Bilinear,
            3 => Filter::CatmullRom,
            4 => Filter::Mitchell,
            5 => Filter::Lanczos3,
            _ => return Err(Error::invalid("unknown filter")),
        })
    }

    fn algorithm(self) -> fr::ResizeAlg {
        use fr::FilterType as F;
        match self {
            Filter::Nearest => fr::ResizeAlg::Nearest,
            Filter::Box => fr::ResizeAlg::Convolution(F::Box),
            Filter::Bilinear => fr::ResizeAlg::Convolution(F::Bilinear),
            Filter::CatmullRom => fr::ResizeAlg::Convolution(F::CatmullRom),
            Filter::Mitchell => fr::ResizeAlg::Convolution(F::Mitchell),
            Filter::Lanczos3 => fr::ResizeAlg::Convolution(F::Lanczos3),
        }
    }
}

/// PNG compression effort.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Compression {
    Fast,
    Balanced,
    Best,
}

impl Compression {
    pub fn from_code(code: i64) -> Result<Self> {
        Ok(match code {
            0 => Compression::Fast,
            1 => Compression::Balanced,
            2 => Compression::Best,
            _ => return Err(Error::invalid("unknown PNG compression")),
        })
    }
}

/// An 8-bit image in memory and the limits it was made under; every image made from it (resized
/// copies) obeys the same limits.
#[derive(Clone, PartialEq, Eq)]
pub struct Picture {
    width: u32,
    height: u32,
    layout: Layout,
    pixels: Vec<u8>,
    limits: Limits,
    source: Option<Format>,
}

impl std::fmt::Debug for Picture {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Picture")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("layout", &self.layout)
            .field("source", &self.source)
            .finish_non_exhaustive()
    }
}

fn pixel_type(layout: Layout) -> fr::PixelType {
    match layout {
        Layout::Gray => fr::PixelType::U8,
        Layout::GrayAlpha => fr::PixelType::U8x2,
        Layout::Rgb => fr::PixelType::U8x3,
        Layout::Rgba => fr::PixelType::U8x4,
    }
}

fn resize_failed(error: impl std::fmt::Display) -> Error {
    Error::new(Kind::Failed, format!("resize: {error}"))
}

/// Where in the source the result rows `top .. top + rows` come from, as (first row, rows):
/// `top × scale` and `rows × scale`, where `scale` is source height / result height. Rounding can carry the end of the last band past
/// the source (60 → 1600 rows: 40.00000000000001), which the resizer refuses, so the band is cut
/// at the source's bottom edge exactly. Bands that already fit keep their values bit for bit.
fn source_band(source_height: f64, scale: f64, top: u32, rows: u32) -> (f64, f64) {
    let band_top = f64::from(top) * scale;
    let mut band_height = f64::from(rows) * scale;
    while band_top + band_height > source_height {
        band_height = (source_height - band_top).min(band_height.next_down());
    }
    (band_top, band_height)
}

impl Picture {
    /// A picture over raw pixels, rows top to bottom, no padding: exactly width × height ×
    /// channels bytes.
    pub fn from_pixels(width: u32, height: u32, layout: Layout, pixels: Vec<u8>, limits: Limits) -> Result<Self> {
        limits.check_dimensions(width, height, "the image")?;
        let expected = budget::pixels(width, height, layout);
        if pixels.len() as u64 != expected {
            return Err(Error::invalid(format!(
                "{width} × {height} {layout:?} pixels are {expected} bytes, not {}",
                pixels.len()
            )));
        }
        limits.check_memory(expected, "the image")?;
        Ok(Self { width, height, layout, pixels, limits, source: None })
    }

    pub(crate) fn from_dynamic(image: DynamicImage, format: Format, limits: Limits) -> Result<Self> {
        let (width, height) = (image.width(), image.height());
        let (layout, pixels) = match image {
            DynamicImage::ImageLuma8(i) => (Layout::Gray, i.into_raw()),
            DynamicImage::ImageLumaA8(i) => (Layout::GrayAlpha, i.into_raw()),
            DynamicImage::ImageRgb8(i) => (Layout::Rgb, i.into_raw()),
            DynamicImage::ImageRgba8(i) => (Layout::Rgba, i.into_raw()),
            _ => return Err(Error::new(Kind::Failed, "a decoded image was not normalized to 8 bits")),
        };
        Ok(Self { width, height, layout, pixels, limits, source: Some(format) })
    }

    pub fn width(&self) -> u32 {
        self.width
    }

    pub fn height(&self) -> u32 {
        self.height
    }

    pub fn layout(&self) -> Layout {
        self.layout
    }

    /// The pixels: rows top to bottom, channels interleaved, no padding.
    pub fn pixels(&self) -> &[u8] {
        &self.pixels
    }

    pub fn limits(&self) -> &Limits {
        &self.limits
    }

    /// The format it was decoded from; None for a picture made from pixels or resized.
    pub fn source(&self) -> Option<Format> {
        self.source
    }

    /// Bytes of pixel memory held: the allocation's capacity, not only the pixels in use. This is
    /// what the native state declares to the host (`#[state(bytes = ...)]`, Okkama #1301).
    pub fn memory(&self) -> u64 {
        self.pixels.capacity() as u64
    }

    /// The dimensions of a thumbnail that fits in `max_width` × `max_height`: the aspect ratio is
    /// kept (each side rounded to the nearest pixel, at least 1), and a picture that already fits
    /// keeps its size; thumbnails never enlarge.
    pub fn fit(&self, max_width: u32, max_height: u32) -> Result<(u32, u32)> {
        if max_width == 0 || max_height == 0 {
            return Err(Error::invalid("a thumbnail box needs a positive width and height"));
        }
        if self.width <= max_width && self.height <= max_height {
            return Ok((self.width, self.height));
        }
        // Compare the ratios exactly in integers: is the width the side that binds?
        let width_binds =
            u64::from(max_width) * u64::from(self.height) <= u64::from(max_height) * u64::from(self.width);
        let scaled = |side: u32, num: u32, den: u32| -> u32 {
            let value = (u64::from(side) * u64::from(num) * 2 + u64::from(den)) / (2 * u64::from(den));
            value.clamp(1, u64::from(u32::MAX)) as u32
        };
        Ok(if width_binds {
            (max_width, scaled(self.height, max_width, self.width).min(max_height))
        } else {
            (scaled(self.width, max_height, self.height).min(max_width), max_height)
        })
    }

    /// A copy that fits in `max_width` × `max_height`, aspect ratio kept, never enlarged (see
    /// [`Picture::fit`]).
    pub fn thumbnail(&self, max_width: u32, max_height: u32, filter: Filter, cancel: Cancel) -> Result<Picture> {
        let (width, height) = self.fit(max_width, max_height)?;
        self.resize(width, height, filter, cancel)
    }

    /// A copy resized to exactly `width` × `height` (the aspect ratio may change). The result obeys
    /// the same limits as this picture. The work is done in bands of [`budget::BAND_ROWS`] result
    /// rows; `cancel` is polled between bands.
    pub fn resize(&self, width: u32, height: u32, filter: Filter, cancel: Cancel) -> Result<Picture> {
        self.limits.check_dimensions(width, height, "the result")?;
        let needed = budget::resize(self.width, self.height, self.layout, width, height, filter);
        self.limits.check_memory(needed, "resizing")?;
        if cancel() {
            return Err(Error::cancelled());
        }
        let pixels = if (width, height) == (self.width, self.height) {
            self.pixels.clone()
        } else {
            self.resample(width, height, filter, cancel)?
        };
        Ok(Picture { width, height, layout: self.layout, pixels, limits: self.limits, source: None })
    }

    fn resample(&self, width: u32, height: u32, filter: Filter, cancel: Cancel) -> Result<Vec<u8>> {
        let kind = pixel_type(self.layout);
        let source = fr::images::ImageRef::new(self.width, self.height, &self.pixels, kind).map_err(resize_failed)?;
        // Alpha is premultiplied once here rather than by the resizer, which would premultiply the
        // whole source again for every band.
        let premultiply = self.layout.has_alpha() && filter != Filter::Nearest;
        let premultiplied = if premultiply {
            let mut copy = fr::images::Image::new(self.width, self.height, kind);
            fr::MulDiv::new().multiply_alpha(&source, &mut copy).map_err(resize_failed)?;
            Some(copy)
        } else {
            None
        };
        let mut result = fr::images::Image::new(width, height, kind);
        let mut resizer = fr::Resizer::new();
        let source_height = f64::from(self.height);
        let scale = source_height / f64::from(height);
        let mut top = 0;
        while top < height {
            let rows = budget::BAND_ROWS.min(height - top);
            let (band_top, band_height) = source_band(source_height, scale, top, rows);
            let options = fr::ResizeOptions::new().resize_alg(filter.algorithm()).use_alpha(false).crop(
                0.0,
                band_top,
                f64::from(self.width),
                band_height,
            );
            let mut band = fr::images::CroppedImageMut::new(&mut result, 0, top, width, rows).map_err(resize_failed)?;
            match &premultiplied {
                Some(copy) => resizer.resize(copy, &mut band, &options),
                None => resizer.resize(&source, &mut band, &options),
            }
            .map_err(resize_failed)?;
            top += rows;
            if cancel() {
                return Err(Error::cancelled());
            }
        }
        drop(premultiplied);
        if premultiply {
            fr::MulDiv::new().divide_alpha_inplace(&mut result).map_err(resize_failed)?;
        }
        Ok(result.into_vec())
    }

    fn color(&self) -> ExtendedColorType {
        match self.layout {
            Layout::Gray => ExtendedColorType::L8,
            Layout::GrayAlpha => ExtendedColorType::La8,
            Layout::Rgb => ExtendedColorType::Rgb8,
            Layout::Rgba => ExtendedColorType::Rgba8,
        }
    }

    fn check_encode(&self, format: Format, compression: Compression, cancel: Cancel) -> Result<Output> {
        let needed = budget::encode(self.width, self.height, self.layout, format, compression);
        self.limits.check_memory(needed, "encoding")?;
        if cancel() {
            return Err(Error::cancelled());
        }
        Ok(Output::new(budget::encoded(self.width, self.height, self.layout, format, compression) as usize))
    }

    /// PNG bytes: 8 bits per channel in the picture's layout, adaptive row filters, no metadata (no
    /// EXIF, ICC profile or text chunks). Written by the png crate's streaming writer, so the only
    /// image-sized buffer is the output; `cancel` is polled every [`budget::BAND_ROWS`] rows.
    pub fn png(&self, compression: Compression, cancel: Cancel) -> Result<Vec<u8>> {
        let mut out = self.check_encode(Format::Png, compression, cancel)?;
        let written = self.write_png(&mut out, compression, cancel);
        match written {
            Err(e) if e.kind() == Kind::Cancelled => Err(e),
            written => out.finish(written),
        }
    }

    fn write_png(&self, out: &mut Output, compression: Compression, cancel: Cancel) -> Result<()> {
        let failed = |e: png::EncodingError| Error::new(Kind::Failed, format!("PNG: {e}"));
        let mut encoder = png::Encoder::new(out, self.width, self.height);
        encoder.set_color(match self.layout {
            Layout::Gray => png::ColorType::Grayscale,
            Layout::GrayAlpha => png::ColorType::GrayscaleAlpha,
            Layout::Rgb => png::ColorType::Rgb,
            Layout::Rgba => png::ColorType::Rgba,
        });
        encoder.set_depth(png::BitDepth::Eight);
        encoder.set_compression(match compression {
            Compression::Fast => png::Compression::Fast,
            Compression::Balanced => png::Compression::Balanced,
            Compression::Best => png::Compression::High,
        });
        encoder.set_filter(png::Filter::Adaptive);
        let mut writer = encoder.write_header().map_err(failed)?;
        let mut stream = writer.stream_writer_with_size(1 << 16).map_err(failed)?;
        let band = self.width as usize * self.layout.channels() * budget::BAND_ROWS as usize;
        for rows in self.pixels.chunks(band) {
            std::io::Write::write_all(&mut stream, rows).map_err(|e| Error::new(Kind::Failed, format!("PNG: {e}")))?;
            if cancel() {
                return Err(Error::cancelled());
            }
        }
        stream.finish().map_err(failed)?;
        writer.finish().map_err(failed)
    }

    /// Baseline JPEG bytes at `quality` (1 to 100), no metadata. JPEG has no alpha: an alpha channel
    /// is dropped (the colour channels are kept as they are, not composited over a background).
    pub fn jpeg(&self, quality: u8, cancel: Cancel) -> Result<Vec<u8>> {
        if !(1..=100).contains(&quality) {
            return Err(Error::invalid("JPEG quality must be between 1 and 100"));
        }
        if self.width > u32::from(u16::MAX) || self.height > u32::from(u16::MAX) {
            return Err(Error::too_large("JPEG holds at most 65535 × 65535 pixels"));
        }
        let mut out = self.check_encode(Format::Jpeg, Compression::Balanced, cancel)?;
        let written = self.write_jpeg(&mut out, quality);
        out.finish(written)
    }

    fn write_jpeg(&self, out: &mut Output, quality: u8) -> Result<()> {
        let encoder = image::codecs::jpeg::JpegEncoder::new_with_quality(out, quality);
        let channels = self.layout.channels();
        match self.layout {
            Layout::Gray | Layout::Rgb => encoder.write_image(&self.pixels, self.width, self.height, self.color()),
            Layout::GrayAlpha | Layout::Rgba => {
                let kept = channels - 1;
                let mut stripped = Vec::with_capacity(self.pixels.len() / channels * kept);
                for pixel in self.pixels.chunks_exact(channels) {
                    stripped.extend_from_slice(&pixel[..kept]);
                }
                let color = if kept == 1 { ExtendedColorType::L8 } else { ExtendedColorType::Rgb8 };
                encoder.write_image(&stripped, self.width, self.height, color)
            }
        }
        .map_err(Error::from_image)?;
        Ok(())
    }

    /// Encodes in `format`: PNG with `compression`, JPEG at `quality`.
    pub fn encode(&self, format: Format, quality: u8, compression: Compression, cancel: Cancel) -> Result<Vec<u8>> {
        match format {
            Format::Png => self.png(compression, cancel),
            Format::Jpeg => self.jpeg(quality, cancel),
        }
    }
}

/// The encoders' output: reserved once at the budget's bound, refusing to grow past it.
struct Output {
    bytes: Vec<u8>,
    overflowed: bool,
}

impl Output {
    fn new(bound: usize) -> Self {
        Self { bytes: Vec::with_capacity(bound), overflowed: false }
    }

    fn finish<E: Into<Error>>(self, written: std::result::Result<(), E>) -> Result<Vec<u8>> {
        if self.overflowed {
            return Err(Error::too_large("the encoded image is larger than the output bound of budget::encoded"));
        }
        written.map_err(Into::into)?;
        Ok(self.bytes)
    }
}

impl std::io::Write for Output {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.bytes.len() + data.len() > self.bytes.capacity() {
            self.overflowed = true;
            return Err(std::io::Error::other("output bound reached"));
        }
        self.bytes.extend_from_slice(data);
        Ok(data.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}
