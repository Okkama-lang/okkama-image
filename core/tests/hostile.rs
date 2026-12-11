//! Untrusted input: empty, foreign, truncated, bit-flipped and hand-made files whose headers claim
//! more than they hold. Every one must end in a classified error or a picture within the limits;
//! none may panic, and none may allocate what its header claims before the limits have spoken
//! (`tests/memory.rs` checks the allocations).

mod common;

use common::*;
use okkama_image_core::{Format, Kind, Layout, Limits, Picture, decode, never, probe};

fn kind(bytes: &[u8], limits: &Limits) -> Kind {
    decode(bytes, limits, true, &never).unwrap_err().kind()
}

#[test]
fn empty_and_foreign_input_is_unsupported() {
    let gif = b"GIF89a\x01\x00\x01\x00\x00\x00\x00;".to_vec();
    let webp = b"RIFF\x1a\x00\x00\x00WEBPVP8 ".to_vec();
    let bmp = b"BM\x3a\x00\x00\x00".to_vec();
    let text = b"<svg xmlns='http://www.w3.org/2000/svg'/>".to_vec();
    for bytes in [vec![], vec![0x89], b"\x89PNG".to_vec(), vec![0xFF, 0xD8], gif, webp, bmp, text] {
        assert_eq!(kind(&bytes, &Limits::DEFAULT), Kind::UnsupportedFormat, "{bytes:?}");
        assert_eq!(probe(&bytes, &Limits::DEFAULT).unwrap_err().kind(), Kind::UnsupportedFormat);
    }
}

#[test]
fn every_truncation_of_a_png_is_malformed() {
    let full = png8(23, 17, Layout::Rgba, 4);
    for len in 8..full.len() - 12 {
        // Cut anywhere before IEND: the signature is there, the image is not.
        let k = kind(&full[..len], &Limits::DEFAULT);
        assert_eq!(k, Kind::Malformed, "cut at {len} of {}", full.len());
    }
}

#[test]
fn a_truncated_jpeg_is_malformed_or_padded_never_larger() {
    // zune-jpeg checks for the end of the data at the start of every MCU row (strict mode makes
    // that an error); data that ends inside the last MCU row decodes with the rest filled, as
    // libjpeg does with its "premature end of data" warning. The header region is always refused.
    for (progressive, subsampled) in [(false, false), (false, true), (true, true)] {
        let full = jpeg(37, 61, Layout::Rgb, progressive, subsampled, Some(exif_orientation(6)));
        let scan = full.windows(2).position(|w| w == [0xFF, 0xDA]).unwrap();
        let (mut refused, mut padded) = (0, 0);
        for len in 3..full.len() - 2 {
            match decode(&full[..len], &Limits::DEFAULT, true, &never) {
                Err(e) => {
                    assert!(matches!(e.kind(), Kind::Malformed | Kind::UnsupportedFormat), "cut at {len}: {e}");
                    refused += 1;
                }
                Ok(p) => {
                    assert!(len > scan, "a cut at {len}, before the scan at {scan}, decoded");
                    assert_eq!((p.width(), p.height()), (61, 37), "rotated by the EXIF orientation");
                    padded += 1;
                }
            }
        }
        println!("JPEG progressive {progressive} subsampled {subsampled}: {refused} cuts refused, {padded} padded");
        assert!(refused > padded);
    }
}

/// xorshift, so that the corruptions are the same on every run.
struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
}

#[test]
fn bit_flips_never_panic_and_stay_within_the_limits() {
    let limits = Limits { max_pixels: 200_000, max_memory: 8 << 20, ..Limits::DEFAULT };
    let corpus = [
        png8(31, 19, Layout::Rgb, 1),
        png8(8, 40, Layout::GrayAlpha, 2),
        jpeg(40, 24, Layout::Rgb, false, true, None),
        jpeg(24, 40, Layout::Gray, true, false, Some(exif_orientation(8))),
    ];
    let mut rng = Rng(0x9E3779B97F4A7C15);
    let (mut ok, mut failed) = (0, 0);
    for original in &corpus {
        for _ in 0..1500 {
            let mut bytes = original.clone();
            for _ in 0..1 + rng.next() % 4 {
                let at = (rng.next() as usize) % bytes.len();
                bytes[at] ^= 1 << (rng.next() % 8);
            }
            match decode(&bytes, &limits, true, &never) {
                Ok(p) => {
                    assert!(u64::from(p.width()) * u64::from(p.height()) <= limits.max_pixels);
                    ok += 1;
                }
                Err(e) => {
                    assert_ne!(e.kind(), Kind::Cancelled);
                    assert_ne!(e.kind(), Kind::InvalidArgument, "{e}");
                    failed += 1;
                }
            }
        }
    }
    println!("bit flips: {ok} decoded, {failed} refused");
}

#[test]
fn a_png_header_claiming_a_huge_image_is_refused_before_decoding() {
    let tiny_idat = zlib(&[0, 0, 0, 0, 0]);
    // 65535 × 65535 RGBA would be 16 GiB.
    let claim = png_raw(65535, 65535, 6, &[], &tiny_idat);
    let info = probe(&claim, &Limits::DEFAULT).unwrap();
    assert_eq!((info.width, info.height), (65535, 65535));
    assert_eq!(kind(&claim, &Limits::DEFAULT), Kind::TooLarge);
    // Within the dimension limits but over the pixel limit.
    assert_eq!(kind(&png_raw(10000, 6000, 2, &[], &tiny_idat), &Limits::DEFAULT), Kind::TooLarge);
    // Dimensions and pixels allowed, memory not: 40000 × 40000 RGB is 4.8 GB.
    let open = open_limits();
    let limited = Limits { max_memory: 512 << 20, ..open };
    assert_eq!(kind(&png_raw(40000, 40000, 2, &[], &tiny_idat), &limited), Kind::TooLarge);
    // Larger than PNG allows at all.
    assert!(matches!(kind(&png_raw(0x8000_0000, 1, 2, &[], &tiny_idat), &open), Kind::Malformed | Kind::TooLarge));
    assert_eq!(kind(&png_raw(0, 10, 2, &[], &tiny_idat), &open), Kind::Malformed);
}

#[test]
fn a_png_inflating_to_more_than_its_header_is_cut_at_the_header() {
    // A 64 × 64 gray header with image data inflating to 4000 rows: the decoder stops at 64 rows.
    let data = zero_rows(4000, 64);
    let bytes = png_raw(64, 64, 0, &[], &data);
    match decode(&bytes, &Limits::DEFAULT, true, &never) {
        Ok(p) => assert_eq!((p.width(), p.height()), (64, 64)),
        Err(e) => assert_eq!(e.kind(), Kind::Malformed),
    }
}

#[test]
fn a_png_with_too_little_image_data_is_malformed() {
    let bytes = png_raw(64, 64, 0, &[], &zero_rows(10, 64));
    assert_eq!(kind(&bytes, &Limits::DEFAULT), Kind::Malformed);
}

#[test]
fn a_compressed_text_bomb_is_not_inflated() {
    // zTXt and iCCP chunks that inflate to 256 MiB of zeros, before a valid 4 × 4 image.
    let bomb = zero_rows(256, (1 << 20) - 1);
    let mut ztxt = b"Comment\0\0".to_vec();
    ztxt.extend(&bomb);
    let mut iccp = b"icc\0\0".to_vec();
    iccp.extend(&bomb);
    for extra in [chunk(b"zTXt", &ztxt), chunk(b"iCCP", &iccp)] {
        let bytes = png_raw(4, 4, 0, &[extra], &zlib(&[0u8; 20]));
        match decode(&bytes, &Limits::DEFAULT, true, &never) {
            Ok(p) => assert_eq!((p.width(), p.height()), (4, 4)),
            Err(e) => assert!(matches!(e.kind(), Kind::TooLarge | Kind::Malformed), "{e}"),
        }
    }
}

#[test]
fn a_jpeg_header_claiming_a_huge_image_is_refused_before_decoding() {
    let small = jpeg(16, 16, Layout::Rgb, false, false, None);
    let claim = jpeg_claiming(small.clone(), 65000, 65000);
    let info = probe(&claim, &Limits::DEFAULT).unwrap();
    assert_eq!((info.format, info.width, info.height), (Format::Jpeg, 65000, 65000));
    assert_eq!(kind(&claim, &Limits::DEFAULT), Kind::TooLarge);
    let open = Limits { max_memory: 256 << 20, ..open_limits() };
    assert_eq!(kind(&claim, &open), Kind::TooLarge, "the memory limit holds when the others are open");
    // Allowed by every limit, with entropy data for 16 × 16 pixels followed by the end marker:
    // zune-jpeg pads the rest (see the truncation test). What it costs is what the limits allow.
    for bytes in [small.clone(), jpeg(16, 16, Layout::Rgb, true, true, None)] {
        let padded = decode(&jpeg_claiming(bytes, 2000, 2000), &Limits::DEFAULT, true, &never).unwrap();
        assert_eq!((padded.width(), padded.height()), (2000, 2000));
    }
    assert_eq!(kind(&jpeg_claiming(small, 0, 16), &Limits::DEFAULT), Kind::Malformed);
}

#[test]
fn input_size_is_checked_before_anything_else() {
    let bytes = png8(10, 10, Layout::Rgb, 1);
    let limits = Limits { max_input_bytes: bytes.len() as u64 - 1, ..Limits::DEFAULT };
    assert_eq!(kind(&bytes, &limits), Kind::TooLarge);
    assert_eq!(probe(&bytes, &limits).unwrap_err().kind(), Kind::TooLarge);
    assert_eq!(kind(b"definitely not an image", &Limits { max_input_bytes: 4, ..Limits::DEFAULT }), Kind::TooLarge);
}

#[test]
fn dimension_and_pixel_limits_apply_to_valid_images() {
    let bytes = png8(300, 200, Layout::Rgb, 1);
    for (limits, refused) in [
        (Limits { max_width: 299, ..Limits::DEFAULT }, true),
        (Limits { max_height: 199, ..Limits::DEFAULT }, true),
        (Limits { max_pixels: 59_999, ..Limits::DEFAULT }, true),
        (Limits { max_pixels: 60_000, max_width: 300, max_height: 200, ..Limits::DEFAULT }, false),
        (Limits { max_memory: 100_000, ..Limits::DEFAULT }, true),
    ] {
        let result = decode(&bytes, &limits, true, &never);
        assert_eq!(result.is_err(), refused, "{limits:?}");
        if let Err(e) = result {
            assert_eq!(e.kind(), Kind::TooLarge);
        }
    }
    let jpeg = jpeg(300, 200, Layout::Rgb, false, false, None);
    assert_eq!(kind(&jpeg, &Limits { max_width: 299, ..Limits::DEFAULT }), Kind::TooLarge);
}

#[test]
fn pictures_from_pixels_are_untrusted_too() {
    assert_eq!(
        Picture::from_pixels(70000, 1, Layout::Gray, vec![0; 70000], open_limits()).unwrap_err().kind(),
        Kind::TooLarge
    );
}
