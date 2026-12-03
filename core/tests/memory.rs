//! Memory bounds, measured: a counting global allocator records the peak bytes each stage holds,
//! and every stage must stay within its `budget` estimate, which is what `Limits::max_memory` is
//! checked against before the stage starts. `cargo test --test memory -- --nocapture` prints the
//! table the README quotes.

mod common;

use common::*;
use okkama_image_core::{Compression, Filter, Format, Layout, Limits, Picture, budget, decode, never, probe};
use std::alloc::{GlobalAlloc, Layout as AllocLayout, System};
use std::sync::Mutex;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Counting;

static CURRENT: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: AllocLayout) -> *mut u8 {
        let p = unsafe { System.alloc(layout) };
        if !p.is_null() {
            let now = CURRENT.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
            PEAK.fetch_max(now, Ordering::SeqCst);
        }
        p
    }
    unsafe fn dealloc(&self, ptr: *mut u8, layout: AllocLayout) {
        unsafe { System.dealloc(ptr, layout) };
        CURRENT.fetch_sub(layout.size(), Ordering::SeqCst);
    }
    unsafe fn alloc_zeroed(&self, layout: AllocLayout) -> *mut u8 {
        let p = unsafe { System.alloc_zeroed(layout) };
        if !p.is_null() {
            let now = CURRENT.fetch_add(layout.size(), Ordering::SeqCst) + layout.size();
            PEAK.fetch_max(now, Ordering::SeqCst);
        }
        p
    }
    unsafe fn realloc(&self, ptr: *mut u8, layout: AllocLayout, new_size: usize) -> *mut u8 {
        let p = unsafe { System.realloc(ptr, layout, new_size) };
        if !p.is_null() {
            if new_size >= layout.size() {
                let now = CURRENT.fetch_add(new_size - layout.size(), Ordering::SeqCst) + new_size - layout.size();
                // A moving realloc holds both blocks for a moment; count the old one too.
                PEAK.fetch_max(now + layout.size(), Ordering::SeqCst);
            } else {
                CURRENT.fetch_sub(layout.size() - new_size, Ordering::SeqCst);
            }
        }
        p
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// One measurement at a time: the counters are process-wide.
static SERIAL: Mutex<()> = Mutex::new(());

/// Bytes allocated at the peak of `work`, above what was allocated when it started.
fn peak_of<T>(work: impl FnOnce() -> T) -> (T, u64) {
    let start = CURRENT.load(Ordering::SeqCst);
    PEAK.store(start, Ordering::SeqCst);
    let value = work();
    let peak = PEAK.load(Ordering::SeqCst) - start;
    (value, peak as u64)
}

fn mib(bytes: u64) -> f64 {
    bytes as f64 / (1 << 20) as f64
}

/// Checks and prints one row: the stage's own allocations plus `held` (the picture it reads, which
/// its budget counts) must stay within `estimate`.
fn row(stage: &str, image: &str, estimate: u64, held: u64, peak: u64) {
    let used = held + peak;
    println!("| {stage} | {image} | {:.1} | {:.1} | {:.2} |", mib(used), mib(estimate), used as f64 / estimate as f64);
    assert!(used <= estimate, "{stage} {image}: {used} bytes used, {estimate} estimated");
}

#[test]
fn every_stage_stays_within_its_budget() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    println!("| stage | image | peak MiB | budget MiB | peak / budget |");
    println!("|---|---|---|---|---|");
    let limits = Limits::DEFAULT;

    // Decoding.
    let sixteen: Vec<u8> =
        pattern(1200, 900, Layout::Rgba, 5).iter().flat_map(|v| (u16::from(*v) * 257).to_be_bytes()).collect();
    let mut inputs: Vec<(String, Vec<u8>)> = vec![
        ("PNG RGB 2400 × 1600".into(), png8(2400, 1600, Layout::Rgb, 1)),
        ("PNG RGBA 2400 × 1600".into(), png8(2400, 1600, Layout::Rgba, 1)),
        ("PNG gray 2400 × 1600".into(), png8(2400, 1600, Layout::Gray, 1)),
        ("PNG RGBA 16-bit 1200 × 900".into(), png(1200, 900, Layout::Rgba, png::BitDepth::Sixteen, &sixteen, None)),
        (
            "PNG RGB 2400 × 1600, EXIF 6".into(),
            png(
                2400,
                1600,
                Layout::Rgb,
                png::BitDepth::Eight,
                &pattern(2400, 1600, Layout::Rgb, 1),
                Some(exif_orientation(6)),
            ),
        ),
    ];
    for (progressive, subsampled) in [(false, false), (false, true), (true, false), (true, true)] {
        inputs.push((
            format!(
                "JPEG {} {} 2400 × 1600",
                if progressive { "progressive" } else { "baseline" },
                if subsampled { "4:2:0" } else { "4:4:4" }
            ),
            jpeg(2400, 1600, Layout::Rgb, progressive, subsampled, None),
        ));
    }
    inputs.push(("JPEG gray progressive 2400 × 1600".into(), jpeg(2400, 1600, Layout::Gray, true, false, None)));
    inputs.push((
        "JPEG baseline 4:2:0 2400 × 1600, EXIF 6".into(),
        jpeg(2400, 1600, Layout::Rgb, false, true, Some(exif_orientation(6))),
    ));
    for (name, bytes) in &inputs {
        let info = probe(bytes, &limits).unwrap();
        let estimate = budget::decode(&info, true);
        let (picture, peak) = peak_of(|| decode(bytes, &limits, true, &never).unwrap());
        assert_eq!(picture.memory(), budget::pixels(picture.width(), picture.height(), picture.layout()));
        row("decode", name, estimate, 0, peak);
    }

    // Resizing: thumbnails and an enlargement, with and without alpha.
    for layout in [Layout::Rgb, Layout::Rgba, Layout::Gray] {
        let source = Picture::from_pixels(2400, 1600, layout, pattern(2400, 1600, layout, 3), limits).unwrap();
        for (w, h, filter) in [
            (240, 160, Filter::Lanczos3),
            (240, 160, Filter::Box),
            (240, 160, Filter::Nearest),
            (1800, 1200, Filter::CatmullRom),
        ] {
            let estimate = budget::resize(2400, 1600, layout, w, h, filter);
            let (_, peak) = peak_of(|| source.resize(w, h, filter, &never).unwrap());
            row("resize", &format!("{layout:?} 2400 × 1600 → {w} × {h}, {filter:?}"), estimate, source.memory(), peak);
        }
    }
    let small = Picture::from_pixels(800, 600, Layout::Rgba, pattern(800, 600, Layout::Rgba, 3), limits).unwrap();
    let estimate = budget::resize(800, 600, Layout::Rgba, 3200, 2400, Filter::Lanczos3);
    let (_, peak) = peak_of(|| small.resize(3200, 2400, Filter::Lanczos3, &never).unwrap());
    row("resize", "Rgba 800 × 600 → 3200 × 2400, Lanczos3", estimate, small.memory(), peak);

    // Encoding: smooth images, and noise, which does not compress.
    let mut noise = vec![0u8; 1600 * 1200 * 4];
    let mut state = 0x2545F4914F6CDD1Du64;
    for b in noise.iter_mut() {
        state ^= state << 13;
        state ^= state >> 7;
        state ^= state << 17;
        *b = state as u8;
    }
    let noisy = Picture::from_pixels(1600, 1200, Layout::Rgba, noise, limits).unwrap();
    let rgb = Picture::from_pixels(2400, 1600, Layout::Rgb, pattern(2400, 1600, Layout::Rgb, 9), limits).unwrap();
    let rgba = Picture::from_pixels(2400, 1600, Layout::Rgba, pattern(2400, 1600, Layout::Rgba, 9), limits).unwrap();
    for (name, picture) in [("Rgb 2400 × 1600", &rgb), ("Rgba 2400 × 1600", &rgba), ("Rgba noise 1600 × 1200", &noisy)]
    {
        let (w, h, l) = (picture.width(), picture.height(), picture.layout());
        for compression in [Compression::Fast, Compression::Best] {
            let (_, peak) = peak_of(|| picture.png(compression, &never).unwrap());
            let estimate = budget::encode(w, h, l, Format::Png, compression);
            row("PNG", &format!("{name}, {compression:?}"), estimate, picture.memory(), peak);
        }
        let (_, peak) = peak_of(|| picture.jpeg(100, &never).unwrap());
        let estimate = budget::encode(w, h, l, Format::Jpeg, Compression::Balanced);
        row("JPEG", &format!("{name}, quality 100"), estimate, picture.memory(), peak);
    }
}

#[test]
fn noise_fits_the_output_bound_in_every_shape() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    for (w, h) in [(1, 1), (5, 4000), (4000, 5), (333, 333)] {
        for layout in [Layout::Gray, Layout::GrayAlpha, Layout::Rgb, Layout::Rgba] {
            let mut state = u64::from(w * 31 + h);
            let noise: Vec<u8> = (0..budget::pixels(w, h, layout))
                .map(|_| {
                    state ^= state << 13;
                    state ^= state >> 7;
                    state ^= state << 17;
                    state as u8
                })
                .collect();
            let p = Picture::from_pixels(w, h, layout, noise, Limits::DEFAULT).unwrap();
            for compression in [Compression::Fast, Compression::Balanced, Compression::Best] {
                p.png(compression, &never).unwrap();
            }
            p.jpeg(100, &never).unwrap();
        }
    }
}

#[test]
fn refused_and_hostile_inputs_allocate_little() {
    let _serial = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    let limits = Limits::DEFAULT;
    let tiny_idat = zlib(&[0, 0, 0, 0, 0]);
    let cases: Vec<(&str, Vec<u8>)> = vec![
        ("PNG claiming 65535 × 65535", png_raw(65535, 65535, 6, &[], &tiny_idat)),
        ("PNG claiming 16384 × 16384 (over max_pixels)", png_raw(16384, 16384, 6, &[], &tiny_idat)),
        ("JPEG claiming 65000 × 65000", jpeg_claiming(jpeg(16, 16, Layout::Rgb, false, false, None), 65000, 65000)),
        (
            "PNG with a zTXt inflating to 256 MiB",
            png_raw(
                4,
                4,
                0,
                &[chunk(b"zTXt", &[b"Comment\0\0".to_vec(), zero_rows(256, (1 << 20) - 1)].concat())],
                &zlib(&[0u8; 20]),
            ),
        ),
        ("PNG of 64 × 64 inflating to 4000 rows", png_raw(64, 64, 0, &[], &zero_rows(4000, 64))),
    ];
    for (name, bytes) in cases {
        let (result, peak) = peak_of(|| decode(&bytes, &limits, true, &never));
        let outcome = match &result {
            Ok(p) => format!("{} × {}", p.width(), p.height()),
            Err(e) => e.code().to_string(),
        };
        println!("{name}: {outcome}, peak {:.2} MiB", mib(peak));
        assert!(peak < 2 << 20, "{name}: {peak} bytes");
    }
}
