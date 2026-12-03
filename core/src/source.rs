//! Reading encoded PNG and JPEG: headers, limits, decoding to 8-bit pixels, orientation.
//!
//! PNG goes through the `image` crate's decoder (the `png` crate underneath); JPEG through
//! `zune-jpeg` directly, in strict mode, reading the caller's slice without the extra copy that the
//! `image` crate's JPEG wrapper makes of its input.

use crate::budget;
use crate::{Cancel, Error, Format, Layout, Limits, Orientation, Picture, Result};
use image::{DynamicImage, ImageDecoder};
use std::io::Cursor;
use zune_jpeg::JpegDecoder;
use zune_jpeg::zune_core::bytestream::ZCursor;
use zune_jpeg::zune_core::colorspace::ColorSpace;
use zune_jpeg::zune_core::options::DecoderOptions;

/// What a header says, before any pixel is decoded.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Info {
    pub format: Format,
    /// Stored width, before orientation.
    pub width: u32,
    /// Stored height, before orientation.
    pub height: u32,
    pub orientation: Orientation,
    /// The 8-bit layout decoding produces.
    pub layout: Layout,
    /// Bits per channel in the file (1, 2, 4, 8 or 16 for PNG; 8 for JPEG).
    pub bit_depth: u8,
    /// Bytes the decoder writes for the whole image in its native layout.
    pub(crate) native_bytes: u64,
    /// For JPEG: progressive (keeps every coefficient until the end) and the component count.
    pub(crate) progressive: bool,
    pub(crate) components: u8,
}

impl Info {
    /// Width and height once the orientation is applied.
    pub fn upright(&self) -> (u32, u32) {
        if self.orientation.swaps_dimensions() { (self.height, self.width) } else { (self.width, self.height) }
    }
}

fn sniff(bytes: &[u8]) -> Result<Format> {
    if bytes.is_empty() {
        return Err(Error::new(crate::Kind::UnsupportedFormat, "the input is empty"));
    }
    Format::sniff(bytes).ok_or_else(|| Error::new(crate::Kind::UnsupportedFormat, "the input is neither PNG nor JPEG"))
}

fn png_decoder<'a>(bytes: &'a [u8], limits: &Limits) -> Result<image::codecs::png::PngDecoder<Cursor<&'a [u8]>>> {
    image::codecs::png::PngDecoder::with_limits(Cursor::new(bytes), limits.for_image()).map_err(Error::from_image)
}

fn png_info(bytes: &[u8], decoder: &mut image::codecs::png::PngDecoder<Cursor<&[u8]>>) -> Result<Info> {
    let (width, height) = decoder.dimensions();
    let color = decoder.color_type();
    // The decoder reports the expanded colour type; the file's own depth is IHDR's ninth byte, and
    // IHDR is the first chunk of any PNG the decoder accepted.
    let bit_depth = bytes.get(24).copied().unwrap_or(8);
    // A broken eXIf chunk is not worth refusing the image for: it counts as upright.
    let orientation = decoder.orientation().map(|o| Orientation::from_exif(o.to_exif())).unwrap_or(Orientation::Normal);
    Ok(Info {
        format: Format::Png,
        width,
        height,
        orientation,
        layout: Layout::of(color),
        bit_depth,
        native_bytes: decoder.total_bytes(),
        progressive: false,
        components: color.channel_count(),
    })
}

fn jpeg_options() -> DecoderOptions {
    DecoderOptions::default()
        .set_strict_mode(true)
        // The limits are checked by `admit` with a classified error; zune's own bound stays at
        // the format's maximum.
        .set_max_width(Limits::MAX_DIMENSION as usize)
        .set_max_height(Limits::MAX_DIMENSION as usize)
}

fn jpeg_info(decoder: &mut JpegDecoder<ZCursor<&[u8]>>) -> Result<Info> {
    decoder.decode_headers().map_err(Error::from_jpeg)?;
    let info = decoder.info().ok_or_else(|| Error::malformed("JPEG: no frame header"))?;
    let input = decoder.input_colorspace().ok_or_else(|| Error::malformed("JPEG: no frame header"))?;
    let layout = match input {
        ColorSpace::Luma => Layout::Gray,
        _ => Layout::Rgb,
    };
    let orientation = decoder
        .exif()
        .and_then(|exif| image::metadata::Orientation::from_exif_chunk(exif))
        .map(|o| Orientation::from_exif(o.to_exif()))
        .unwrap_or(Orientation::Normal);
    let (width, height) = (u32::from(info.width), u32::from(info.height));
    Ok(Info {
        format: Format::Jpeg,
        width,
        height,
        orientation,
        layout,
        bit_depth: 8,
        native_bytes: u64::from(width) * u64::from(height) * layout.channels() as u64,
        progressive: info.sof.is_progressive(),
        components: info.components,
    })
}

/// Reads the header of a PNG or JPEG: format, dimensions, orientation, layout. Nothing is decoded,
/// and the dimensions are not checked against the limits (only the input size is), so that a caller
/// can see what an oversized image claims to be.
pub fn probe(bytes: &[u8], limits: &Limits) -> Result<Info> {
    limits.check_input(bytes.len())?;
    let header_limits = Limits { max_width: Limits::MAX_DIMENSION, max_height: Limits::MAX_DIMENSION, ..*limits };
    match sniff(bytes)? {
        Format::Png => {
            let mut no_dimension_limits = header_limits.for_image();
            no_dimension_limits.max_image_width = None;
            no_dimension_limits.max_image_height = None;
            let mut decoder = image::codecs::png::PngDecoder::with_limits(Cursor::new(bytes), no_dimension_limits)
                .map_err(Error::from_image)?;
            png_info(bytes, &mut decoder)
        }
        Format::Jpeg => jpeg_info(&mut JpegDecoder::new_with_options(ZCursor::new(bytes), jpeg_options())),
    }
}

/// Decodes a PNG (its first frame, if animated) or a JPEG to 8-bit pixels. With `apply_orientation`
/// the EXIF orientation is applied, so the picture is upright; otherwise the pixels stay as stored.
///
/// Checks, in order and before allocating any pixel buffer: the input size, the header's dimensions
/// and pixel count, and the memory the decode needs ([`budget::decode`]). Then decodes; `cancel` is
/// polled before decoding, after decoding and after orienting.
pub fn decode(bytes: &[u8], limits: &Limits, apply_orientation: bool, cancel: Cancel) -> Result<Picture> {
    limits.check_input(bytes.len())?;
    let format = sniff(bytes)?;
    if cancel() {
        return Err(Error::cancelled());
    }
    let (info, pixels) = match format {
        Format::Png => {
            let mut decoder = png_decoder(bytes, limits)?;
            let info = png_info(bytes, &mut decoder)?;
            admit(&info, limits, apply_orientation)?;
            let image = DynamicImage::from_decoder(decoder).map_err(Error::from_image)?;
            (info, normalize(image))
        }
        Format::Jpeg => {
            let mut decoder = JpegDecoder::new_with_options(ZCursor::new(bytes), jpeg_options());
            let info = jpeg_info(&mut decoder)?;
            admit(&info, limits, apply_orientation)?;
            let out = match info.layout {
                Layout::Gray => ColorSpace::Luma,
                _ => ColorSpace::RGB,
            };
            decoder.set_options(jpeg_options().jpeg_set_out_colorspace(out));
            let size = decoder.output_buffer_size().ok_or_else(|| Error::malformed("JPEG: no frame header"))?;
            let expected = info.native_bytes as usize;
            if size != expected {
                return Err(Error::new(
                    crate::Kind::Failed,
                    format!("JPEG: the decoder wants {size} bytes for {expected} bytes of pixels"),
                ));
            }
            let mut buffer = vec![0u8; size];
            decoder.decode_into(&mut buffer).map_err(Error::from_jpeg)?;
            let image = match info.layout {
                Layout::Gray => {
                    image::GrayImage::from_raw(info.width, info.height, buffer).map(DynamicImage::ImageLuma8)
                }
                _ => image::RgbImage::from_raw(info.width, info.height, buffer).map(DynamicImage::ImageRgb8),
            }
            .ok_or_else(|| Error::new(crate::Kind::Failed, "JPEG: the pixel buffer has the wrong size"))?;
            (info, image)
        }
    };
    if cancel() {
        return Err(Error::cancelled());
    }
    let mut image = pixels;
    if apply_orientation && info.orientation != Orientation::Normal {
        image.apply_orientation(info.orientation.to_image());
        if cancel() {
            return Err(Error::cancelled());
        }
    }
    Picture::from_dynamic(image, info.format, *limits)
}

/// The limits' verdict on a header, before decoding.
fn admit(info: &Info, limits: &Limits, apply_orientation: bool) -> Result<()> {
    limits.check_dimensions(info.width, info.height, "the image")?;
    limits.check_memory(budget::decode(info, apply_orientation), "decoding the image")
}

/// The same image with 8 bits per channel, in one of the four layouts.
fn normalize(image: DynamicImage) -> DynamicImage {
    match image {
        DynamicImage::ImageLuma8(_)
        | DynamicImage::ImageLumaA8(_)
        | DynamicImage::ImageRgb8(_)
        | DynamicImage::ImageRgba8(_) => image,
        DynamicImage::ImageLuma16(_) => DynamicImage::ImageLuma8(image.to_luma8()),
        DynamicImage::ImageLumaA16(_) => DynamicImage::ImageLumaA8(image.to_luma_alpha8()),
        DynamicImage::ImageRgb16(_) | DynamicImage::ImageRgb32F(_) => DynamicImage::ImageRgb8(image.to_rgb8()),
        _ => DynamicImage::ImageRgba8(image.to_rgba8()),
    }
}
