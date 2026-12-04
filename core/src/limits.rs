//! What one call may cost. The defaults admit an ordinary 50-megapixel photo and refuse anything
//! that would need more than 512 MiB of pixel buffers.

use crate::{Error, Result};

/// Upper bounds for untrusted input. Every bound is checked before the work it bounds starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Bytes of encoded input accepted at all.
    pub max_input_bytes: u64,
    /// Widest image, in pixels, decoded or produced (at most 65535).
    pub max_width: u32,
    /// Tallest image, in pixels, decoded or produced (at most 65535).
    pub max_height: u32,
    /// Most pixels (width × height) of an image decoded or produced.
    pub max_pixels: u64,
    /// Most bytes of pixel and output buffers one call may hold at once, by [`crate::budget`].
    pub max_memory: u64,
}

impl Default for Limits {
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl Limits {
    /// 64 MiB of input, 16384 × 16384, 50 megapixels, 512 MiB.
    pub const DEFAULT: Limits = Limits {
        max_input_bytes: 64 << 20,
        max_width: 16384,
        max_height: 16384,
        max_pixels: 50_000_000,
        max_memory: 512 << 20,
    };

    /// The largest dimension PNG and JPEG can both hold in this package.
    pub const MAX_DIMENSION: u32 = 65535;

    /// Limits from the five integers the extension receives, in field order.
    pub fn from_ints(values: &[i64]) -> Result<Self> {
        let [input, width, height, pixels, memory] = values else {
            return Err(Error::invalid("limits are five integers"));
        };
        let positive = |v: i64, what: &str| -> Result<u64> {
            u64::try_from(v).ok().filter(|v| *v > 0).ok_or_else(|| Error::invalid(format!("{what} must be positive")))
        };
        let dimension = |v: i64, what: &str| -> Result<u32> {
            u32::try_from(v)
                .ok()
                .filter(|v| (1..=Self::MAX_DIMENSION).contains(v))
                .ok_or_else(|| Error::invalid(format!("{what} must be between 1 and {}", Self::MAX_DIMENSION)))
        };
        Ok(Limits {
            max_input_bytes: positive(*input, "max_input_bytes")?,
            max_width: dimension(*width, "max_width")?,
            max_height: dimension(*height, "max_height")?,
            max_pixels: positive(*pixels, "max_pixels")?,
            max_memory: positive(*memory, "max_memory")?,
        })
    }

    pub(crate) fn check_input(&self, len: usize) -> Result<()> {
        if len as u64 > self.max_input_bytes {
            return Err(Error::too_large(format!(
                "the input has {len} bytes, more than max_input_bytes ({})",
                self.max_input_bytes
            )));
        }
        Ok(())
    }

    /// Refuses dimensions outside the limits; `what` names the image ("the image", "the result").
    pub(crate) fn check_dimensions(&self, width: u32, height: u32, what: &str) -> Result<()> {
        if width == 0 || height == 0 {
            return Err(Error::invalid(format!("{what} has no pixels ({width} × {height})")));
        }
        if width > self.max_width || height > self.max_height {
            return Err(Error::too_large(format!(
                "{what} is {width} × {height}, more than max_width × max_height ({} × {})",
                self.max_width, self.max_height
            )));
        }
        let pixels = u64::from(width) * u64::from(height);
        if pixels > self.max_pixels {
            return Err(Error::too_large(format!(
                "{what} has {pixels} pixels, more than max_pixels ({})",
                self.max_pixels
            )));
        }
        Ok(())
    }

    /// Refuses work whose buffers would exceed max_memory.
    pub(crate) fn check_memory(&self, bytes: u64, what: &str) -> Result<()> {
        if bytes > self.max_memory {
            return Err(Error::too_large(format!(
                "{what} needs about {bytes} bytes of buffers, more than max_memory ({})",
                self.max_memory
            )));
        }
        Ok(())
    }

    /// The memory bound for the `image` crate's PNG decoder, a second fence (it also bounds the
    /// inflated size of text and ICC chunks). Dimensions are left to `check_dimensions`, which
    /// classifies them with a precise message; the header has been read by then, nothing more.
    pub(crate) fn for_image(&self) -> image::Limits {
        let mut limits = image::Limits::no_limits();
        limits.max_alloc = Some(self.max_memory);
        limits
    }
}
