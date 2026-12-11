//! Image logic for the okkama-image package, free of any Okkama SDK code so that it can be tested
//! with plain `cargo test`.
//!
//! * [`probe`] reads a PNG or JPEG header: format, dimensions, EXIF orientation.
//! * [`decode`] decodes to 8-bit pixels under [`Limits`], optionally applying the orientation.
//! * [`Picture`] resizes ([`Picture::thumbnail`], [`Picture::resize`]) with `fast_image_resize` and
//!   encodes to PNG or JPEG with the `image` crate's encoders.
//!
//! Every allocation that grows with the image is checked against [`Limits::max_memory`] *before* it
//! is made, from the dimensions in the header (see [`budget`]); a header that claims more than the
//! limits is `too_large` without decoding a pixel. Long-running functions take a `cancel` callback
//! and check it between stages; a stage itself runs to its end (it is bounded by the limits).

mod error;
mod limits;
mod picture;
mod source;

pub mod budget;

pub use error::{Error, Kind, Result};
pub use limits::Limits;
pub use picture::{Compression, Filter, Picture};
pub use source::{Info, decode, probe};

/// The cancellation check a long call polls between stages: true once the caller asked it to stop.
pub type Cancel<'a> = &'a (dyn Fn() -> bool + Sync);

/// A cancellation check that never fires.
pub fn never() -> bool {
    false
}

/// An encoded image format.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    Png,
    Jpeg,
}

impl Format {
    /// 0 PNG, 1 JPEG: the code the extension passes to Okkama.
    pub fn code(self) -> i64 {
        match self {
            Format::Png => 0,
            Format::Jpeg => 1,
        }
    }

    pub fn from_code(code: i64) -> Result<Self> {
        match code {
            0 => Ok(Format::Png),
            1 => Ok(Format::Jpeg),
            _ => Err(Error::invalid("unknown format")),
        }
    }

    /// The format of `bytes` by its signature, or None for anything else.
    pub fn sniff(bytes: &[u8]) -> Option<Self> {
        if bytes.starts_with(b"\x89PNG\r\n\x1a\n") {
            Some(Format::Png)
        } else if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
            Some(Format::Jpeg)
        } else {
            None
        }
    }
}

/// How pixels are laid out: 8 bits per channel, channels interleaved, rows top to bottom with no
/// padding.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Layout {
    Gray,
    GrayAlpha,
    Rgb,
    Rgba,
}

impl Layout {
    pub fn channels(self) -> usize {
        match self {
            Layout::Gray => 1,
            Layout::GrayAlpha => 2,
            Layout::Rgb => 3,
            Layout::Rgba => 4,
        }
    }

    pub fn has_alpha(self) -> bool {
        matches!(self, Layout::GrayAlpha | Layout::Rgba)
    }

    /// 0 gray, 1 gray with alpha, 2 RGB, 3 RGBA.
    pub fn code(self) -> i64 {
        match self {
            Layout::Gray => 0,
            Layout::GrayAlpha => 1,
            Layout::Rgb => 2,
            Layout::Rgba => 3,
        }
    }

    pub fn from_code(code: i64) -> Result<Self> {
        match code {
            0 => Ok(Layout::Gray),
            1 => Ok(Layout::GrayAlpha),
            2 => Ok(Layout::Rgb),
            3 => Ok(Layout::Rgba),
            _ => Err(Error::invalid("unknown pixel layout")),
        }
    }

    /// The 8-bit layout an `image` colour type decodes to.
    pub(crate) fn of(color: image::ColorType) -> Self {
        use image::ColorType as C;
        match color {
            C::L8 | C::L16 => Layout::Gray,
            C::La8 | C::La16 => Layout::GrayAlpha,
            C::Rgb8 | C::Rgb16 | C::Rgb32F => Layout::Rgb,
            _ => Layout::Rgba,
        }
    }
}

/// The EXIF orientation: the transformation that turns the stored pixels upright. The numbers are
/// the EXIF `Orientation` tag's values.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation {
    /// 1: stored upright.
    Normal,
    /// 2: mirror left to right.
    FlipHorizontal,
    /// 3: rotate 180°.
    Rotate180,
    /// 4: mirror top to bottom.
    FlipVertical,
    /// 5: rotate 90° clockwise, then mirror left to right.
    Rotate90FlipHorizontal,
    /// 6: rotate 90° clockwise.
    Rotate90,
    /// 7: rotate 270° clockwise, then mirror left to right.
    Rotate270FlipHorizontal,
    /// 8: rotate 270° clockwise.
    Rotate270,
}

impl Orientation {
    pub fn exif(self) -> u8 {
        match self {
            Orientation::Normal => 1,
            Orientation::FlipHorizontal => 2,
            Orientation::Rotate180 => 3,
            Orientation::FlipVertical => 4,
            Orientation::Rotate90FlipHorizontal => 5,
            Orientation::Rotate90 => 6,
            Orientation::Rotate270FlipHorizontal => 7,
            Orientation::Rotate270 => 8,
        }
    }

    /// The orientation of an EXIF value; anything outside 1..=8 counts as upright.
    pub fn from_exif(value: u8) -> Self {
        match value {
            2 => Orientation::FlipHorizontal,
            3 => Orientation::Rotate180,
            4 => Orientation::FlipVertical,
            5 => Orientation::Rotate90FlipHorizontal,
            6 => Orientation::Rotate90,
            7 => Orientation::Rotate270FlipHorizontal,
            8 => Orientation::Rotate270,
            _ => Orientation::Normal,
        }
    }

    /// Whether applying it swaps width and height.
    pub fn swaps_dimensions(self) -> bool {
        self.exif() >= 5
    }

    pub(crate) fn to_image(self) -> image::metadata::Orientation {
        image::metadata::Orientation::from_exif(self.exif()).unwrap_or(image::metadata::Orientation::NoTransforms)
    }
}
