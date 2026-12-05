//! Decoding, orientation, resizing and encoding of generated images: round trips in every layout,
//! the header facts `probe` reports, the thumbnail geometry, and resizing in bands.

mod common;

use common::*;
use okkama_image_core::{
    Compression, Filter, Format, Kind, Layout, Limits, Orientation, Picture, budget, decode, never, probe,
};

const LAYOUTS: [Layout; 4] = [Layout::Gray, Layout::GrayAlpha, Layout::Rgb, Layout::Rgba];

fn picture(width: u32, height: u32, layout: Layout) -> Picture {
    Picture::from_pixels(width, height, layout, pattern(width, height, layout, 1), Limits::DEFAULT).unwrap()
}

#[test]
fn png_round_trip_is_lossless_in_every_layout_and_compression() {
    for layout in LAYOUTS {
        for (w, h) in [(1, 1), (3, 2), (17, 9), (64, 33)] {
            let original = picture(w, h, layout);
            for compression in [Compression::Fast, Compression::Balanced, Compression::Best] {
                let bytes = original.png(compression, &never).unwrap();
                let info = probe(&bytes, &Limits::DEFAULT).unwrap();
                assert_eq!((info.format, info.width, info.height, info.layout), (Format::Png, w, h, layout));
                assert_eq!(info.bit_depth, 8);
                let back = decode(&bytes, &Limits::DEFAULT, true, &never).unwrap();
                assert_eq!((back.width(), back.height(), back.layout()), (w, h, layout));
                assert_eq!(back.pixels(), original.pixels(), "{layout:?} {w}x{h} {compression:?}");
                assert_eq!(back.source(), Some(Format::Png));
            }
        }
    }
}

#[test]
fn jpeg_round_trip_keeps_dimensions_and_is_close() {
    for layout in [Layout::Gray, Layout::Rgb] {
        for (w, h) in [(1, 1), (8, 8), (31, 17), (128, 96)] {
            let original = picture(w, h, layout);
            let bytes = original.jpeg(95, &never).unwrap();
            let info = probe(&bytes, &Limits::DEFAULT).unwrap();
            assert_eq!((info.format, info.width, info.height, info.layout), (Format::Jpeg, w, h, layout));
            let back = decode(&bytes, &Limits::DEFAULT, true, &never).unwrap();
            assert_eq!((back.width(), back.height(), back.layout()), (w, h, layout));
            let error = mean_error(back.pixels(), original.pixels());
            assert!(error < 4.0, "{layout:?} {w}x{h}: mean error {error}");
        }
    }
}

#[test]
fn jpeg_quality_orders_size_and_error() {
    let original = picture(160, 120, Layout::Rgb);
    let low = original.jpeg(10, &never).unwrap();
    let high = original.jpeg(95, &never).unwrap();
    assert!(low.len() < high.len());
    let decode_error =
        |bytes: &[u8]| mean_error(decode(bytes, &Limits::DEFAULT, true, &never).unwrap().pixels(), original.pixels());
    assert!(decode_error(&low) > decode_error(&high));
    for bad in [0, 101] {
        assert_eq!(original.jpeg(bad, &never).unwrap_err().kind(), Kind::InvalidArgument);
    }
}

#[test]
fn jpeg_drops_alpha_and_keeps_colour() {
    for (layout, kept) in [(Layout::Rgba, Layout::Rgb), (Layout::GrayAlpha, Layout::Gray)] {
        let original = picture(40, 30, layout);
        let back = decode(&original.jpeg(100, &never).unwrap(), &Limits::DEFAULT, true, &never).unwrap();
        assert_eq!(back.layout(), kept);
        let channels = layout.channels();
        let colour: Vec<u8> =
            original.pixels().chunks_exact(channels).flat_map(|p| p[..channels - 1].to_vec()).collect();
        assert!(mean_error(back.pixels(), &colour) < 3.0);
    }
}

#[test]
fn jpeg_variants_decode_progressive_subsampled_gray() {
    for progressive in [false, true] {
        for subsampled in [false, true] {
            let bytes = jpeg(301, 199, Layout::Rgb, progressive, subsampled, None);
            let back = decode(&bytes, &Limits::DEFAULT, true, &never).unwrap();
            assert_eq!((back.width(), back.height(), back.layout()), (301, 199, Layout::Rgb));
            let expected = pattern(301, 199, Layout::Rgb, 7);
            let error = mean_error(back.pixels(), &expected);
            assert!(error < 4.0, "progressive {progressive} subsampled {subsampled}: {error}");
        }
    }
    let gray = decode(&jpeg(50, 40, Layout::Gray, true, false, None), &Limits::DEFAULT, true, &never).unwrap();
    assert_eq!(gray.layout(), Layout::Gray);
}

#[test]
fn png_bit_depths_and_palettes_decode_to_8_bits() {
    // 16-bit RGB: each sample is v * 257 (big-endian), so the 8-bit result is exactly v.
    let eight = pattern(20, 10, Layout::Rgb, 3);
    let sixteen: Vec<u8> = eight.iter().flat_map(|v| (u16::from(*v) * 257).to_be_bytes()).collect();
    let bytes = png(20, 10, Layout::Rgb, png::BitDepth::Sixteen, &sixteen, None);
    let info = probe(&bytes, &Limits::DEFAULT).unwrap();
    assert_eq!((info.bit_depth, info.layout), (16, Layout::Rgb));
    let back = decode(&bytes, &Limits::DEFAULT, true, &never).unwrap();
    assert_eq!(back.pixels(), &eight[..]);

    // 1-bit gray: a checkerboard of 0 and 255.
    let (w, h) = (13u32, 5u32);
    let mut packed = Vec::new();
    for y in 0..h {
        let mut row = vec![0u8; w.div_ceil(8) as usize];
        for x in 0..w {
            if (x + y) % 2 == 0 {
                row[(x / 8) as usize] |= 0x80 >> (x % 8);
            }
        }
        packed.extend(row);
    }
    let bytes = png(w, h, Layout::Gray, png::BitDepth::One, &packed, None);
    assert_eq!(probe(&bytes, &Limits::DEFAULT).unwrap().bit_depth, 1);
    let back = decode(&bytes, &Limits::DEFAULT, true, &never).unwrap();
    for y in 0..h {
        for x in 0..w {
            let expected = if (x + y) % 2 == 0 { 255 } else { 0 };
            assert_eq!(back.pixels()[(y * w + x) as usize], expected);
        }
    }

    // A palette with transparency expands to RGBA.
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, 4, 1);
    encoder.set_color(png::ColorType::Indexed);
    encoder.set_palette(vec![255, 0, 0, 0, 255, 0, 0, 0, 255, 9, 9, 9]);
    encoder.set_trns(vec![255, 128, 0]);
    let mut writer = encoder.write_header().unwrap();
    writer.write_image_data(&[0, 1, 2, 3]).unwrap();
    writer.finish().unwrap();
    let back = decode(&out, &Limits::DEFAULT, true, &never).unwrap();
    assert_eq!(back.layout(), Layout::Rgba);
    assert_eq!(back.pixels(), &[255, 0, 0, 255, 0, 255, 0, 128, 0, 0, 255, 0, 9, 9, 9, 255]);
}

/// The 3 × 2 image [[a b c] [d e f]] as one gray byte per letter.
const ABC: [u8; 6] = [1, 2, 3, 4, 5, 6];

/// What each EXIF orientation must produce from ABC, as (width, height, pixels).
fn upright(exif: u16) -> (u32, u32, Vec<u8>) {
    match exif {
        1 => (3, 2, vec![1, 2, 3, 4, 5, 6]),
        2 => (3, 2, vec![3, 2, 1, 6, 5, 4]),
        3 => (3, 2, vec![6, 5, 4, 3, 2, 1]),
        4 => (3, 2, vec![4, 5, 6, 1, 2, 3]),
        5 => (2, 3, vec![1, 4, 2, 5, 3, 6]),
        6 => (2, 3, vec![4, 1, 5, 2, 6, 3]),
        7 => (2, 3, vec![6, 3, 5, 2, 4, 1]),
        8 => (2, 3, vec![3, 6, 2, 5, 1, 4]),
        _ => unreachable!(),
    }
}

#[test]
fn exif_orientation_from_png_is_reported_and_applied() {
    for exif in 1..=8u16 {
        let bytes = png(3, 2, Layout::Gray, png::BitDepth::Eight, &ABC, Some(exif_orientation(exif)));
        let info = probe(&bytes, &Limits::DEFAULT).unwrap();
        assert_eq!(info.orientation.exif(), exif as u8);
        assert_eq!((info.width, info.height), (3, 2));
        let (w, h, pixels) = upright(exif);
        assert_eq!(info.upright(), (w, h));
        let applied = decode(&bytes, &Limits::DEFAULT, true, &never).unwrap();
        assert_eq!((applied.width(), applied.height(), applied.pixels()), (w, h, &pixels[..]), "EXIF {exif}");
        let stored = decode(&bytes, &Limits::DEFAULT, false, &never).unwrap();
        assert_eq!((stored.width(), stored.height(), stored.pixels()), (3, 2, &ABC[..]));
    }
}

#[test]
fn exif_orientation_from_jpeg_is_reported_and_applied() {
    for exif in 1..=8u16 {
        let bytes = jpeg(64, 32, Layout::Gray, false, false, Some(exif_orientation(exif)));
        let info = probe(&bytes, &Limits::DEFAULT).unwrap();
        assert_eq!(info.orientation, Orientation::from_exif(exif as u8));
        let applied = decode(&bytes, &Limits::DEFAULT, true, &never).unwrap();
        let expected = if exif >= 5 { (32, 64) } else { (64, 32) };
        assert_eq!((applied.width(), applied.height()), expected);
        // The stored (0, 0) corner ends where the orientation puts it.
        let stored = decode(&bytes, &Limits::DEFAULT, false, &never).unwrap();
        let corner = stored.pixels()[0];
        let (w, h) = expected;
        let at = |x: u32, y: u32| applied.pixels()[(y * w + x) as usize];
        let position = match exif {
            1 | 5 => (0, 0),
            2 | 6 => (w - 1, 0),
            3 | 7 => (w - 1, h - 1),
            _ => (0, h - 1),
        };
        assert!(at(position.0, position.1).abs_diff(corner) <= 2, "EXIF {exif}");
    }
}

#[test]
fn broken_or_absent_exif_counts_as_upright() {
    let garbage = png(3, 2, Layout::Gray, png::BitDepth::Eight, &ABC, Some(b"not a tiff block".to_vec()));
    assert_eq!(probe(&garbage, &Limits::DEFAULT).unwrap().orientation, Orientation::Normal);
    assert_eq!(decode(&garbage, &Limits::DEFAULT, true, &never).unwrap().pixels(), &ABC);
    let nine = png(3, 2, Layout::Gray, png::BitDepth::Eight, &ABC, Some(exif_orientation(9)));
    assert_eq!(probe(&nine, &Limits::DEFAULT).unwrap().orientation, Orientation::Normal);
}

#[test]
fn thumbnail_fits_the_box_keeps_aspect_and_never_enlarges() {
    let cases = [
        ((4000, 3000), (160, 160), (160, 120)),
        ((3000, 4000), (160, 160), (120, 160)),
        ((1000, 10), (100, 100), (100, 1)),
        ((10, 1000), (100, 100), (1, 100)),
        ((10000, 1), (100, 100), (100, 1)),
        ((333, 333), (100, 50), (50, 50)),
        ((100, 50), (200, 200), (100, 50)),
        ((101, 67), (50, 50), (50, 33)),
        ((100, 50), (100, 50), (100, 50)),
    ];
    for ((w, h), (bw, bh), expected) in cases {
        let p = Picture::from_pixels(w, h, Layout::Gray, vec![0; (w * h) as usize], Limits::DEFAULT).unwrap();
        assert_eq!(p.fit(bw, bh).unwrap(), expected, "{w}x{h} into {bw}x{bh}");
    }
    let p = picture(10, 10, Layout::Gray);
    assert_eq!(p.fit(0, 10).unwrap_err().kind(), Kind::InvalidArgument);
}

#[test]
fn thumbnails_have_the_fitted_size_with_every_filter_and_layout() {
    let filters =
        [Filter::Nearest, Filter::Box, Filter::Bilinear, Filter::CatmullRom, Filter::Mitchell, Filter::Lanczos3];
    for layout in LAYOUTS {
        let source = picture(640, 480, layout);
        for filter in filters {
            let thumb = source.thumbnail(100, 100, filter, &never).unwrap();
            assert_eq!((thumb.width(), thumb.height(), thumb.layout()), (100, 75, layout));
            assert_eq!(thumb.pixels().len(), 100 * 75 * layout.channels());
            assert_eq!(thumb.source(), None);
        }
    }
}

#[test]
fn a_flat_image_stays_flat_and_alpha_does_not_bleed() {
    // Uniform colour must come out uniform under every filter (normalised kernels).
    let flat = Picture::from_pixels(97, 61, Layout::Rgb, [10u8, 200, 30].repeat(97 * 61), Limits::DEFAULT).unwrap();
    for filter in [Filter::Box, Filter::Lanczos3, Filter::CatmullRom] {
        let small = flat.resize(13, 7, filter, &never).unwrap();
        assert!(small.pixels().chunks_exact(3).all(|p| p == [10, 200, 30]), "{filter:?}");
    }
    // Red opaque pixels next to fully transparent *black* ones: premultiplied resizing keeps the
    // visible colour red instead of darkening it towards black.
    let mut pixels = Vec::new();
    for _y in 0..32 {
        for x in 0..32 {
            pixels.extend(if x % 2 == 0 { [255, 0, 0, 255] } else { [0, 0, 0, 0] });
        }
    }
    let mixed = Picture::from_pixels(32, 32, Layout::Rgba, pixels, Limits::DEFAULT).unwrap();
    let small = mixed.resize(8, 8, Filter::Lanczos3, &never).unwrap();
    for p in small.pixels().chunks_exact(4) {
        assert!(p[3] > 100 && p[3] < 160, "alpha about half: {p:?}");
        assert!(p[0] >= 250 && p[1] <= 3 && p[2] <= 3, "still red: {p:?}");
    }
}

#[test]
fn resizing_in_bands_matches_one_pass_resize() {
    use fast_image_resize as fr;
    for (layout, kind) in [(Layout::Rgb, fr::PixelType::U8x3), (Layout::Gray, fr::PixelType::U8)] {
        for ((w, h), (dw, dh)) in [((1000, 700), (130, 333)), ((300, 1000), (299, 257)), ((64, 64), (200, 300))] {
            let source = picture(w, h, layout);
            let banded = source.resize(dw, dh, Filter::Lanczos3, &never).unwrap();
            let src = fr::images::ImageRef::new(w, h, source.pixels(), kind).unwrap();
            let mut whole = fr::images::Image::new(dw, dh, kind);
            fr::Resizer::new().resize(&src, &mut whole, &fr::ResizeOptions::new()).unwrap();
            let diff = banded.pixels().iter().zip(whole.buffer()).map(|(a, b)| a.abs_diff(*b)).max().unwrap();
            // Bands crop the source at fractional rows, which rounds the fixed-point coefficients a
            // little differently: downscales come out identical, upscales within 2 levels.
            let tolerance = if dh < h { 0 } else { 2 };
            assert!(diff <= tolerance, "{layout:?} {w}x{h} -> {dw}x{dh}: max difference {diff}");
            assert!(dh > budget::BAND_ROWS, "more than one band");
        }
    }
}

#[test]
fn band_arithmetic_never_crops_past_the_source() {
    // 60 x 40 -> 2400 x 1600: 1536 x (40 / 1600) + 64 x (40 / 1600) = 40.00000000000001 rows, so the
    // last band used to end past the source and the resizer refused it.
    let wide = picture(60, 40, Layout::Rgb).resize(2400, 1600, Filter::Lanczos3, &never).unwrap();
    assert_eq!((wide.width(), wide.height()), (2400, 1600));
    // Awkward ratios: primes, one-row edges, up- and downscales, exact and inexact band splits.
    let heights = [1, 2, 3, 7, 13, 40, 61, 64, 97, 127, 641, 1009];
    let mut checked = 0;
    for &h in &heights {
        for dh in heights.iter().chain(&[65, 129, 1600, 1601, 2399]).copied() {
            for layout in [Layout::Gray, Layout::Rgba] {
                for filter in [Filter::Nearest, Filter::Lanczos3] {
                    let resized = picture(3, h, layout)
                        .resize(2, dh, filter, &never)
                        .unwrap_or_else(|e| panic!("3x{h} -> 2x{dh} {layout:?} {filter:?}: {e}"));
                    assert_eq!((resized.width(), resized.height(), resized.layout()), (2, dh, layout));
                    assert_eq!(resized.pixels().len(), 2 * dh as usize * layout.channels());
                    checked += 1;
                }
            }
        }
    }
    assert_eq!(checked, 12 * 17 * 4);
}

#[test]
fn resize_obeys_the_limits_of_its_picture() {
    let limits = Limits { max_width: 500, max_height: 400, max_pixels: 150_000, ..Limits::DEFAULT };
    let p = Picture::from_pixels(100, 100, Layout::Rgb, pattern(100, 100, Layout::Rgb, 2), limits).unwrap();
    assert_eq!(p.resize(501, 10, Filter::Box, &never).unwrap_err().kind(), Kind::TooLarge);
    assert_eq!(p.resize(10, 401, Filter::Box, &never).unwrap_err().kind(), Kind::TooLarge);
    assert_eq!(p.resize(400, 400, Filter::Box, &never).unwrap_err().kind(), Kind::TooLarge);
    assert_eq!(p.resize(0, 10, Filter::Box, &never).unwrap_err().kind(), Kind::InvalidArgument);
    let ok = p.resize(500, 300, Filter::Box, &never).unwrap();
    assert_eq!(ok.limits(), &limits);
    let tight = Limits { max_memory: 100_000, ..Limits::DEFAULT };
    let p = Picture::from_pixels(100, 100, Layout::Rgb, pattern(100, 100, Layout::Rgb, 2), tight).unwrap();
    assert_eq!(p.resize(150, 150, Filter::Lanczos3, &never).unwrap_err().kind(), Kind::TooLarge);
    assert_eq!(p.png(Compression::Fast, &never).unwrap_err().kind(), Kind::TooLarge);
}

#[test]
fn pixels_must_match_their_dimensions() {
    let refused = Picture::from_pixels(4, 4, Layout::Rgb, vec![0; 47], Limits::DEFAULT).unwrap_err();
    assert_eq!(refused.kind(), Kind::InvalidArgument);
    assert_eq!(
        Picture::from_pixels(0, 4, Layout::Rgb, vec![], Limits::DEFAULT).unwrap_err().kind(),
        Kind::InvalidArgument
    );
    let big = Limits { max_pixels: 10, ..Limits::DEFAULT };
    assert_eq!(Picture::from_pixels(4, 4, Layout::Gray, vec![0; 16], big).unwrap_err().kind(), Kind::TooLarge);
}

#[test]
fn limits_from_ints_validate_every_field() {
    let ok = Limits::from_ints(&[1, 2, 3, 4, 5]).unwrap();
    assert_eq!(ok, Limits { max_input_bytes: 1, max_width: 2, max_height: 3, max_pixels: 4, max_memory: 5 });
    for bad in [[0, 1, 1, 1, 1], [1, 0, 1, 1, 1], [1, 1, 65536, 1, 1], [1, 1, 1, -1, 1], [1, 1, 1, 1, 0]] {
        assert_eq!(Limits::from_ints(&bad).unwrap_err().kind(), Kind::InvalidArgument, "{bad:?}");
    }
    assert_eq!(Limits::from_ints(&[1, 2]).unwrap_err().kind(), Kind::InvalidArgument);
}

#[test]
fn cancellation_is_seen_between_bands_and_stages() {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let source = picture(2000, 1500, Layout::Rgb);
    // A resize to 1000 rows has 16 bands; cancel at the third poll.
    let polls = AtomicUsize::new(0);
    let cancel = || polls.fetch_add(1, Ordering::SeqCst) >= 2;
    let err = source.resize(1500, 1000, Filter::Lanczos3, &cancel).unwrap_err();
    assert_eq!(err.kind(), Kind::Cancelled);
    assert_eq!(polls.load(Ordering::SeqCst), 3, "stopped at the band where it was asked");
    let always = || true;
    let bytes = source.png(Compression::Fast, &never).unwrap();
    assert_eq!(decode(&bytes, &Limits::DEFAULT, true, &always).unwrap_err().kind(), Kind::Cancelled);
    assert_eq!(source.png(Compression::Fast, &always).unwrap_err().kind(), Kind::Cancelled);
    assert_eq!(source.jpeg(80, &always).unwrap_err().kind(), Kind::Cancelled);
    // A decode cancelled after the pixels were decoded stops before orienting.
    let polls = AtomicUsize::new(0);
    let second = || polls.fetch_add(1, Ordering::SeqCst) >= 1;
    assert_eq!(decode(&bytes, &Limits::DEFAULT, true, &second).unwrap_err().kind(), Kind::Cancelled);
}

#[test]
fn encode_dispatches_on_format() {
    let p = picture(20, 20, Layout::Rgb);
    let png = p.encode(Format::Png, 80, Compression::Best, &never).unwrap();
    let jpeg = p.encode(Format::Jpeg, 80, Compression::Best, &never).unwrap();
    assert_eq!(Format::sniff(&png), Some(Format::Png));
    assert_eq!(Format::sniff(&jpeg), Some(Format::Jpeg));
}

#[test]
fn memory_is_the_pixel_allocation_of_every_picture() {
    // `memory()` is what the native state declares to the host (Okkama #1301): the pixels'
    // allocation. Every way a picture is made holds exactly its pixels, nothing more.
    let exact = |p: &Picture, what: &str| {
        assert_eq!(p.memory(), budget::pixels(p.width(), p.height(), p.layout()), "{what}");
        assert_eq!(p.memory(), p.pixels().len() as u64, "{what}");
    };
    let made = picture(300, 200, Layout::Rgba);
    exact(&made, "from pixels");
    exact(&decode(&png8(300, 200, Layout::Rgb, 2), &Limits::DEFAULT, true, &never).unwrap(), "PNG");
    let wide = png(300, 200, Layout::Rgb, png::BitDepth::Sixteen, &pattern(600, 200, Layout::Rgb, 3), None);
    exact(&decode(&wide, &Limits::DEFAULT, true, &never).unwrap(), "16-bit PNG");
    let rotated = jpeg(300, 200, Layout::Rgb, true, true, Some(exif_orientation(6)));
    exact(&decode(&rotated, &Limits::DEFAULT, true, &never).unwrap(), "progressive JPEG, EXIF 6");
    exact(&made.thumbnail(64, 64, Filter::Lanczos3, &never).unwrap(), "thumbnail");
    exact(&made.resize(500, 50, Filter::Bilinear, &never).unwrap(), "resize");
}
