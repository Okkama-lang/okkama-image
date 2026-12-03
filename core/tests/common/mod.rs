//! Fixtures, all generated: deterministic pixel patterns, PNG and JPEG files with chosen headers,
//! chunks and segments, and hand-made headers that claim more than they hold. No image file is read.
#![allow(dead_code)]

use okkama_image_core::{Layout, Limits};
use std::io::Write;

/// A deterministic image: smooth gradients with a little noise, an alpha ramp when there is alpha.
pub fn pattern(width: u32, height: u32, layout: Layout, seed: u32) -> Vec<u8> {
    let channels = layout.channels();
    let mut state = seed.wrapping_mul(2654435761).wrapping_add(1);
    let mut out = Vec::with_capacity(width as usize * height as usize * channels);
    for y in 0..height {
        for x in 0..width {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            let noise = (state % 9) as i32 - 4;
            let r = (x * 255 / width.max(2).saturating_sub(1).max(1)) as i32;
            let g = (y * 255 / height.max(2).saturating_sub(1).max(1)) as i32;
            let b = ((x + y) * 127 / (width + height).max(1)) as i32 + 64;
            let clamp = |v: i32| (v + noise).clamp(0, 255) as u8;
            match layout {
                Layout::Gray => out.push(clamp((r + g) / 2)),
                Layout::GrayAlpha => out.extend([clamp((r + g) / 2), (255 - (x * 255 / width.max(1))) as u8]),
                Layout::Rgb => out.extend([clamp(r), clamp(g), clamp(b)]),
                Layout::Rgba => out.extend([clamp(r), clamp(g), clamp(b), (255 - (y * 255 / height.max(1))) as u8]),
            }
        }
    }
    out
}

/// A minimal little-endian TIFF block with one IFD entry: Orientation = value.
pub fn exif_orientation(value: u16) -> Vec<u8> {
    let mut tiff = b"II*\0".to_vec();
    tiff.extend(8u32.to_le_bytes());
    tiff.extend(1u16.to_le_bytes()); // one entry
    tiff.extend(0x0112u16.to_le_bytes()); // Orientation
    tiff.extend(3u16.to_le_bytes()); // SHORT
    tiff.extend(1u32.to_le_bytes()); // one value
    tiff.extend(value.to_le_bytes());
    tiff.extend([0, 0]);
    tiff.extend(0u32.to_le_bytes()); // no next IFD
    tiff
}

pub fn png_color(layout: Layout) -> png::ColorType {
    match layout {
        Layout::Gray => png::ColorType::Grayscale,
        Layout::GrayAlpha => png::ColorType::GrayscaleAlpha,
        Layout::Rgb => png::ColorType::Rgb,
        Layout::Rgba => png::ColorType::Rgba,
    }
}

/// A PNG written by the png crate, optionally with an eXIf chunk before the image data.
pub fn png(
    width: u32,
    height: u32,
    layout: Layout,
    depth: png::BitDepth,
    data: &[u8],
    exif: Option<Vec<u8>>,
) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png_color(layout));
    encoder.set_depth(depth);
    let mut writer = encoder.write_header().unwrap();
    if let Some(exif) = exif {
        writer.write_chunk(png::chunk::eXIf, &exif).unwrap();
    }
    writer.write_image_data(data).unwrap();
    writer.finish().unwrap();
    out
}

/// An 8-bit PNG of `pattern`.
pub fn png8(width: u32, height: u32, layout: Layout, seed: u32) -> Vec<u8> {
    png(width, height, layout, png::BitDepth::Eight, &pattern(width, height, layout, seed), None)
}

/// A JPEG written by jpeg-encoder.
pub fn jpeg(
    width: u16,
    height: u16,
    layout: Layout,
    progressive: bool,
    subsampled: bool,
    exif: Option<Vec<u8>>,
) -> Vec<u8> {
    let data = pattern(width.into(), height.into(), layout, 7);
    let mut out = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut out, 90);
    encoder.set_progressive(progressive);
    encoder.set_sampling_factor(if subsampled {
        jpeg_encoder::SamplingFactor::R_4_2_0
    } else {
        jpeg_encoder::SamplingFactor::R_4_4_4
    });
    if let Some(exif) = exif {
        encoder.add_exif_metadata(&exif).unwrap();
    }
    let color = match layout {
        Layout::Gray => jpeg_encoder::ColorType::Luma,
        Layout::Rgb => jpeg_encoder::ColorType::Rgb,
        _ => panic!("no alpha in JPEG fixtures"),
    };
    encoder.encode(&data, width, height, color).unwrap();
    out
}

/// One PNG chunk with its length and CRC.
pub fn chunk(kind: &[u8; 4], data: &[u8]) -> Vec<u8> {
    let mut out = (data.len() as u32).to_be_bytes().to_vec();
    out.extend(kind);
    out.extend(data);
    let mut crc = crc32fast::Hasher::new();
    crc.update(kind);
    crc.update(data);
    out.extend(crc.finalize().to_be_bytes());
    out
}

pub fn zlib(data: &[u8]) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(data).unwrap();
    encoder.finish().unwrap()
}

/// A hand-made PNG: IHDR claiming width × height (8-bit, colour type `color`), then `extra` chunks,
/// then an IDAT holding `idat` (already compressed), then IEND.
pub fn png_raw(width: u32, height: u32, color: u8, extra: &[Vec<u8>], idat: &[u8]) -> Vec<u8> {
    let mut out = b"\x89PNG\r\n\x1a\n".to_vec();
    let mut ihdr = width.to_be_bytes().to_vec();
    ihdr.extend(height.to_be_bytes());
    ihdr.extend([8, color, 0, 0, 0]);
    out.extend(chunk(b"IHDR", &ihdr));
    for c in extra {
        out.extend(c);
    }
    out.extend(chunk(b"IDAT", idat));
    out.extend(chunk(b"IEND", &[]));
    out
}

/// A zlib stream of `rows` filtered rows of `row_bytes` zero bytes each: a few hundred bytes that
/// inflate to rows × (row_bytes + 1). Streamed, so the generator never holds the inflated data.
pub fn zero_rows(rows: u64, row_bytes: u64) -> Vec<u8> {
    let mut encoder = flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::best());
    let row = vec![0u8; row_bytes as usize + 1];
    for _ in 0..rows {
        encoder.write_all(&row).unwrap();
    }
    encoder.finish().unwrap()
}

/// The JPEG with the frame header's height and width replaced.
pub fn jpeg_claiming(mut jpeg: Vec<u8>, width: u16, height: u16) -> Vec<u8> {
    let mut i = 2;
    while i + 9 < jpeg.len() {
        assert_eq!(jpeg[i], 0xFF, "a marker");
        let marker = jpeg[i + 1];
        let len = u16::from_be_bytes([jpeg[i + 2], jpeg[i + 3]]) as usize;
        if matches!(marker, 0xC0 | 0xC1 | 0xC2) {
            jpeg[i + 5..i + 7].copy_from_slice(&height.to_be_bytes());
            jpeg[i + 7..i + 9].copy_from_slice(&width.to_be_bytes());
            return jpeg;
        }
        i += 2 + len;
    }
    panic!("no frame header");
}

/// Limits with every bound at its maximum except the ones a test sets.
pub fn open_limits() -> Limits {
    Limits {
        max_input_bytes: u64::MAX,
        max_width: Limits::MAX_DIMENSION,
        max_height: Limits::MAX_DIMENSION,
        max_pixels: u64::MAX,
        max_memory: u64::MAX,
    }
}

/// Mean absolute difference of two equal-length buffers.
pub fn mean_error(a: &[u8], b: &[u8]) -> f64 {
    assert_eq!(a.len(), b.len());
    let sum: u64 = a.iter().zip(b).map(|(x, y)| u64::from(x.abs_diff(*y))).sum();
    sum as f64 / a.len().max(1) as f64
}
