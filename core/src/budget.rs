//! How many bytes of buffers each stage holds at its peak, computed from dimensions alone so that it
//! can be checked against [`crate::Limits::max_memory`] before the stage allocates anything.
//!
//! The estimates are deliberately on the high side; `tests/memory.rs` measures the real peak with a
//! counting allocator and fails if any stage ever exceeds its estimate. Each counts the picture the
//! stage reads (already allocated, but held for the whole call) and everything it allocates.

use crate::source::Info;
use crate::{Compression, Filter, Format, Layout, Orientation};

/// Fixed allowance for codec state that does not grow with the image: deflate windows and tables,
/// Huffman tables, row buffers of narrow images, coefficient tables.
pub const OVERHEAD: u64 = 1 << 20;

/// Rows of the result resized per band; between bands the resize checks for cancellation.
pub const BAND_ROWS: u32 = 64;

/// Bytes of an 8-bit image.
pub fn pixels(width: u32, height: u32, layout: Layout) -> u64 {
    u64::from(width) * u64::from(height) * layout.channels() as u64
}

fn round_up(value: u32, to: u32) -> u64 {
    u64::from(value).div_ceil(u64::from(to)) * u64::from(to)
}

/// Decoding `info`, then converting to 8 bits and orienting if asked.
pub fn decode(info: &Info, apply_orientation: bool) -> u64 {
    let pixels8 = pixels(info.width, info.height, info.layout);
    let rotated = if apply_orientation && info.orientation.swaps_dimensions() { pixels8 } else { 0 };
    let codec = match info.format {
        // The decoder's buffer in the file's sample size, then the 8-bit copy if it differs; one
        // row in both filtered and unfiltered form while inflating.
        Format::Png => {
            let converted = if info.native_bytes != pixels8 { pixels8 } else { 0 };
            let row = info.native_bytes / u64::from(info.height.max(1));
            info.native_bytes + converted + 4 * row
        }
        // zune-jpeg writes into our buffer; a progressive file keeps every DCT coefficient (an i16
        // per sample, padded to whole 16 × 16 MCUs) until the last scan, a sequential one a few MCU
        // rows of every component.
        Format::Jpeg => {
            let components = u64::from(info.components.max(1));
            let (padded_w, padded_h) = (round_up(info.width, 16), round_up(info.height, 16));
            let coefficients = if info.progressive {
                components * padded_w * padded_h * 2
            } else {
                components * padded_w * 16 * 2 * 4
            };
            // Upsampled chroma and colour-converted rows of one MCU row.
            let rows = components * padded_w * 16 * 4;
            pixels8 + coefficients + rows
        }
    };
    codec + rotated + OVERHEAD
}

/// Resizing a `width` × `height` picture to `to_width` × `to_height`.
pub fn resize(width: u32, height: u32, layout: Layout, to_width: u32, to_height: u32, filter: Filter) -> u64 {
    let source = pixels(width, height, layout);
    let result = pixels(to_width, to_height, layout);
    if filter == Filter::Nearest {
        return source + result + OVERHEAD;
    }
    // The alpha-premultiplied copy of the source, the vertical pass of one band (full source width,
    // BAND_ROWS rows) and the coefficients (an f64 and an i16 per tap; a tap window is at most
    // about 6 × the scale factor + 1 wide for Lanczos3, the widest filter).
    let premultiplied = if layout.has_alpha() { source } else { 0 };
    let band = u64::from(width) * u64::from(BAND_ROWS.min(to_height)) * layout.channels() as u64;
    let taps = |from: u32, to: u32| -> u64 {
        let window = 6 * u64::from(from).div_ceil(u64::from(to.max(1))) + 8;
        u64::from(to) * window * 10 + u64::from(to) * 16
    };
    source + premultiplied + band + result + taps(width, to_width) + taps(height, to_height) + OVERHEAD
}

/// The most bytes an encoder may write for a picture; the output buffer is reserved at this size
/// once and never grows (an encoder that would write more fails with `too_large`).
///
/// Measured on uniform noise, the worst case for both formats (`tests/memory.rs`):
///
/// * PNG streams through deflate. `Fast` (fdeflate) expands noise to 1.41 × the pixels and the
///   row filter bytes; `Balanced` and `Best` stay within 1/64 of them. The bounds are 3/2 and 1/32.
/// * JPEG at quality 100 writes 1.58 × the colour bytes of a gray image and 1.37 × of an RGB one;
///   the bound is 7/4.
pub fn encoded(width: u32, height: u32, layout: Layout, format: Format, compression: Compression) -> u64 {
    match format {
        Format::Png => {
            let filtered = pixels(width, height, layout) + u64::from(height);
            let expanded = match compression {
                Compression::Fast => filtered * 3 / 2,
                Compression::Balanced | Compression::Best => filtered + filtered / 32,
            };
            expanded + 65536
        }
        Format::Jpeg => pixels(width, height, colour(layout)) * 7 / 4 + 65536,
    }
}

/// The layout without its alpha channel.
pub fn colour(layout: Layout) -> Layout {
    match layout {
        Layout::GrayAlpha => Layout::Gray,
        Layout::Rgba => Layout::Rgb,
        other => other,
    }
}

/// Encoding a picture: the picture, the alpha-less copy JPEG needs, and the reserved output.
pub fn encode(width: u32, height: u32, layout: Layout, format: Format, compression: Compression) -> u64 {
    let source = pixels(width, height, layout);
    let stripped = match format {
        Format::Jpeg if layout.has_alpha() => pixels(width, height, colour(layout)),
        _ => 0,
    };
    source + stripped + encoded(width, height, layout, format, compression) + OVERHEAD
}

/// Orientation never needs more than one more picture.
pub fn orient(width: u32, height: u32, layout: Layout, orientation: Orientation) -> u64 {
    let source = pixels(width, height, layout);
    source + if orientation.swaps_dimensions() { source } else { 0 } + OVERHEAD
}
