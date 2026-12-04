//! Timings, not run by default (they want a release build and a quiet machine):
//!
//!     cargo test --release --test timing -- --ignored --nocapture --test-threads=1
//!
//! `stages_at_the_default_limits` times every stage on a picture at the default pixel limit (50
//! megapixels): the longest stretch between two cancellation checks is what a cancelled call can
//! take to return. `fast_image_resize_against_image_imageops` is the comparison behind the choice of
//! resizer.

mod common;

use common::*;
use okkama_image_core::{Compression, Filter, Layout, Limits, Picture, decode, never};
use std::time::Instant;

fn ms<T>(work: impl FnOnce() -> T) -> (T, f64) {
    let start = Instant::now();
    let value = work();
    (value, start.elapsed().as_secs_f64() * 1000.0)
}

#[test]
#[ignore]
fn stages_at_the_default_limits() {
    let (w, h) = (8192u32, 6100u32); // 49.97 megapixels
    // The pattern's noise makes the PNG larger than the default 64 MiB input limit.
    let limits = Limits { max_input_bytes: 256 << 20, ..Limits::DEFAULT };
    let source = Picture::from_pixels(w, h, Layout::Rgb, pattern(w, h, Layout::Rgb, 1), limits).unwrap();
    println!("| stage | {w} × {h} RGB | ms |");
    println!("|---|---|---|");
    let (png, t) = ms(|| source.png(Compression::Fast, &never).unwrap());
    println!("| encode | PNG, Fast ({} MiB) | {t:.0} |", png.len() >> 20);
    let (_, t) = ms(|| source.png(Compression::Best, &never).unwrap());
    println!("| encode | PNG, Best | {t:.0} |");
    let (jpeg, t) = ms(|| source.jpeg(85, &never).unwrap());
    println!("| encode | JPEG, quality 85 ({} MiB) | {t:.0} |", jpeg.len() >> 20);
    let (_, t) = ms(|| decode(&png, &limits, true, &never).unwrap());
    println!("| decode | PNG | {t:.0} |");
    let (_, t) = ms(|| decode(&jpeg, &limits, true, &never).unwrap());
    println!("| decode | JPEG baseline | {t:.0} |");
    // jpeg-encoder writes the progressive file (and takes u16 dimensions).
    let mut progressive = Vec::new();
    let mut encoder = jpeg_encoder::Encoder::new(&mut progressive, 85);
    encoder.set_progressive(true);
    encoder.encode(source.pixels(), w as u16, h as u16, jpeg_encoder::ColorType::Rgb).unwrap();
    let (_, t) = ms(|| decode(&progressive, &limits, true, &never).unwrap());
    println!("| decode | JPEG progressive | {t:.0} |");
    let (_, t) = ms(|| source.thumbnail(320, 320, Filter::Lanczos3, &never).unwrap());
    println!("| thumbnail | → 320 × 238, Lanczos3 (whole call; bands of 64 rows) | {t:.0} |");
    let (_, t) = ms(|| source.resize(4096, 3050, Filter::Lanczos3, &never).unwrap());
    println!("| resize | → 4096 × 3050, Lanczos3 (whole call; 48 bands) | {t:.0} |");
}

#[test]
#[ignore]
fn fast_image_resize_against_image_imageops() {
    use fast_image_resize as fr;
    use image::imageops::FilterType as IF;
    let (w, h) = (4000u32, 3000u32);
    println!("| layout | {w} × {h} → 320 × 240 | fast_image_resize ms | image::imageops ms |");
    println!("|---|---|---|---|");
    for (layout, kind) in [(Layout::Rgb, fr::PixelType::U8x3), (Layout::Rgba, fr::PixelType::U8x4)] {
        let pixels = pattern(w, h, layout, 2);
        let picture = Picture::from_pixels(w, h, layout, pixels.clone(), Limits::DEFAULT).unwrap();
        let dynamic = match layout {
            Layout::Rgb => image::DynamicImage::ImageRgb8(image::RgbImage::from_raw(w, h, pixels).unwrap()),
            _ => image::DynamicImage::ImageRgba8(image::RgbaImage::from_raw(w, h, pixels).unwrap()),
        };
        for (filter, theirs) in
            [(Filter::Bilinear, IF::Triangle), (Filter::CatmullRom, IF::CatmullRom), (Filter::Lanczos3, IF::Lanczos3)]
        {
            let ours =
                (0..3).map(|_| ms(|| picture.resize(320, 240, filter, &never).unwrap()).1).fold(f64::MAX, f64::min);
            let image = (0..3).map(|_| ms(|| dynamic.resize_exact(320, 240, theirs)).1).fold(f64::MAX, f64::min);
            println!("| {layout:?} | {filter:?} | {ours:.1} | {image:.1} |");
        }
        // The resizer alone, without our bands and premultiplication, for reference.
        let src = fr::images::ImageRef::new(w, h, picture.pixels(), kind).unwrap();
        let mut dst = fr::images::Image::new(320, 240, kind);
        let plain = (0..3)
            .map(|_| ms(|| fr::Resizer::new().resize(&src, &mut dst, &fr::ResizeOptions::new()).unwrap()).1)
            .fold(f64::MAX, f64::min);
        println!("| {layout:?} | Lanczos3, one pass | {plain:.1} | |");
    }
}
