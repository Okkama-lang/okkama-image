//! What went wrong, as a stable code for the Okkama wrapper and a message for people.

use std::fmt;

/// The class of a failure. The codes are what the native extension reports and what
/// `src/image.ok` maps onto `ImageError`; keep them stable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    /// A size, layout, quality, limit or pixel buffer out of range; nothing was decoded.
    InvalidArgument,
    /// Not PNG or JPEG, or a PNG/JPEG variant the codecs do not support.
    UnsupportedFormat,
    /// Damaged or truncated data.
    Malformed,
    /// The input, the dimensions, the pixel count or the memory the work needs exceeds the limits.
    TooLarge,
    /// The caller asked the call to stop (the host discards the result anyway).
    Cancelled,
    /// A codec failure that is none of the above (an encoder I/O error, say).
    Failed,
}

impl Kind {
    pub fn code(self) -> &'static str {
        match self {
            Kind::InvalidArgument => "invalid_argument",
            Kind::UnsupportedFormat => "unsupported_format",
            Kind::Malformed => "malformed",
            Kind::TooLarge => "too_large",
            Kind::Cancelled => "cancelled",
            Kind::Failed => "failed",
        }
    }
}

/// A classified failure. Messages never contain pixel data or input bytes.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Error {
    kind: Kind,
    message: String,
}

impl Error {
    pub fn new(kind: Kind, message: impl Into<String>) -> Self {
        Self { kind, message: message.into() }
    }

    pub fn kind(&self) -> Kind {
        self.kind
    }

    pub fn code(&self) -> &'static str {
        self.kind.code()
    }

    pub fn message(&self) -> &str {
        &self.message
    }

    pub(crate) fn invalid(message: impl Into<String>) -> Self {
        Self::new(Kind::InvalidArgument, message)
    }

    pub(crate) fn too_large(message: impl Into<String>) -> Self {
        Self::new(Kind::TooLarge, message)
    }

    pub(crate) fn malformed(message: impl Into<String>) -> Self {
        Self::new(Kind::Malformed, message)
    }

    pub(crate) fn cancelled() -> Self {
        Self::new(Kind::Cancelled, "cancelled")
    }

    /// Classifies an `image` crate error (PNG decoding and both encoders).
    pub(crate) fn from_image(error: image::ImageError) -> Self {
        use image::ImageError as E;
        match error {
            E::Limits(e) => Self::too_large(e.to_string()),
            E::Unsupported(e) => Self::new(Kind::UnsupportedFormat, e.to_string()),
            E::Decoding(e) => Self::malformed(e.to_string()),
            // A decoder reading from a byte slice only sees an I/O error when the data ends early.
            E::IoError(e) if e.kind() == std::io::ErrorKind::UnexpectedEof => {
                Self::malformed(format!("the data ends early: {e}"))
            }
            E::IoError(e) => Self::new(Kind::Failed, e.to_string()),
            E::Parameter(e) => Self::invalid(e.to_string()),
            E::Encoding(e) => Self::new(Kind::Failed, e.to_string()),
        }
    }

    /// Classifies a zune-jpeg error.
    pub(crate) fn from_jpeg(error: zune_jpeg::errors::DecodeErrors) -> Self {
        use zune_jpeg::errors::DecodeErrors as E;
        match error {
            E::Unsupported(e) => Self::new(Kind::UnsupportedFormat, format!("JPEG: {e:?}")),
            E::LargeDimensions(n) => Self::too_large(format!("JPEG dimension {n} exceeds the limits")),
            e => Self::malformed(format!("JPEG: {e}")),
        }
    }
}

impl From<image::ImageError> for Error {
    fn from(error: image::ImageError) -> Self {
        Self::from_image(error)
    }
}

impl fmt::Display for Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code(), self.message)
    }
}

impl std::error::Error for Error {}

pub type Result<T> = std::result::Result<T, Error>;
