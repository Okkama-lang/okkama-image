# okkama-image

[![CI](https://github.com/Okkama-lang/okkama-image/actions/workflows/ci.yml/badge.svg?branch=work/image-package)](https://github.com/Okkama-lang/okkama-image/actions/workflows/ci.yml)

Image decoding and thumbnails for [Okkama](https://github.com/Okkama-lang/okkama): a Blade package
(`image`) with a native extension (C ABI 1, Rust SDK `okkama-ext`) over maintained pure-Rust codecs.
PNG and JPEG in, PNG and JPEG out, from byte buffers; thumbnails and resizing with quality filters;
EXIF orientation; strict limits for untrusted input, checked before anything is allocated; CPU work
on the blocking pool, cancellable.

Status: 0.1.0, work in progress on branch `work/image-package`. Not released, not tagged, not
published to any registry.

License: not chosen yet. The owner has not picked a license for this repository; until he does, no
license is granted. Do not add one without his decision.

## Requirements and compatibility

| Component | Version | Notes |
|---|---|---|
| Okkama / Blade | 0.7.2 (released archives, sha256 checked) | `blade build/run` with `[native]`, `okkama run --ext` |
| Okkama Rust SDK | `okkama-ext` 0.1.0, ABI 1, with the cancellation flag of Okkama #1257 | **not published yet**, see [Install](#install) |
| Rust | 1.97 or later (edition 2024) | builds the extension through Blade; no C toolchain, no system libraries |
| `image` | 0.25.10 (pinned; MIT or Apache-2.0) | PNG decoding (`png` underneath), the JPEG encoder |
| `zune-jpeg` | 0.5.15 (pinned; MIT, Apache-2.0 or Zlib) | JPEG decoding, strict mode, SIMD |
| `png` | 0.18.1 (pinned; MIT or Apache-2.0) | the streaming PNG encoder |
| `fast_image_resize` | 6.2.0 (pinned; MIT or Apache-2.0) | resizing, SIMD (NEON, SSE4.1, AVX2) |

| Platform | Okkama side (check, module tests, Blade sync) | Rust core (codec, hostile-input, memory tests) | Extension, `blade build/run`, Okkama suites |
|---|---|---|---|
| macOS arm64 | verified locally | verified locally | verified locally |
| Linux x86_64 | CI | CI | **blocked in CI** by the unpublished SDK (see [CI](#ci)) |

## Install

A project depends on the package by path or git like any Blade package and opts into its native
code:

```toml
[dependencies]
image = { path = "../okkama-image", version = "0.1.0" }

[native]
allow = ["image"]
```

`blade sync` installs it into `pkg/image`; `blade build` compiles the extension with
`cargo build --release --locked` (a Rust toolchain is required) and `blade run` loads it.

**Until the SDK is published.** `native/Cargo.toml` asks for `okkama-ext = "0.1.0"` as it will be on
crates.io. Point Cargo at an SDK copy in your project's `.cargo/config.toml` (outside this
repository; nothing here refers to a local path):

```toml
[patch.crates-io]
okkama-ext = { path = "/path/to/okkama/okkama-rs/crates/okkama-ext" }
```

The SDK must have the `cancel: &Cancel` parameter of `#[native(blocking)]` (Okkama #1257). A copy
of the three SDK crates taken out of the Okkama workspace needs their `*.workspace = true` fields
(edition, rust-version, license) written out, as `cargo package` would do. Once the SDK resolves
from crates.io, `native/Cargo.lock` must be refreshed once.

## Quickstart

This is `examples/quickstart.ok`, run by `scripts/okkama-tests.sh` through `blade run` in a clean
project and compared with `examples/quickstart.expected`; `scripts/check.sh` keeps this README
identical to both.

<!-- quickstart:begin -->
```okkama
module quickstart;

import "pkg/image/src/image" take EncodedImage, Pixels, Layout, Format, Limits, ImageError;
import "io/stdout" take Stdout;

// Makes a small RGB gradient from raw pixels, writes it as PNG and JPEG,
// reads the headers back, makes a thumbnail in one call, and shows what
// untrusted input that is not an image, or is too large, turns into.

// The format's name.
object Named {
    has format is Format;

    // For format.
    Named(:format);

    // "PNG" or "JPEG".
    string() is string {
        match format {
            case Format.png: "PNG";
            case Format.jpeg: "JPEG";
        }
    }
}

async main() is int {
    let out = Stdout();
    let width = 96;
    let height = 64;
    let pixels = (0..width * height * 3).map() -> i {
        let pixel = (i / 3).int();
        let x = pixel % width;
        let y = (pixel / width).int();
        match i % 3 {
            case 0: byte((x * 255 / (width - 1)).int());
            case 1: byte((y * 255 / (height - 1)).int());
            case _: byte(128);
        }
    };
    let picture = await Pixels(width: width, height: height, layout: Layout.rgb, bytes: pixels)
        .picture();

    // PNG is lossless: decoding it gives the same pixels back.
    let png = await picture.png();
    let info = await png.info();
    out.writeln(
        Named(format: info.format()).string(),
        " ",
        info.width().string(),
        "x",
        info.height().string(),
        ", ",
        info.bit_depth().string(),
        "-bit"
    );
    let decoded = await png.picture();
    out.writeln("same pixels: ", (await decoded.pixels()) == pixels);

    // A JPEG thumbnail that fits in 32 x 32, made in one native call.
    let thumbnail = await png.thumbnail(width: 32, height: 32, format: Format.jpeg, quality: 80);
    let small = await thumbnail.info();
    out.writeln(
        "thumbnail: ",
        Named(format: small.format()).string(),
        " ",
        small.width().string(),
        "x",
        small.height().string()
    );

    // Untrusted input: typed errors, nothing decoded.
    let text = try {
        await EncodedImage(bytes: [byte(60), byte(104), byte(116), byte(109), byte(108)])
            .picture();
        "decoded";
    }
    catch ImageError.unsupported_format(_message) {
        "ImageError.unsupported_format";
    };
    out.writeln("not an image: ", text);
    let strict = EncodedImage(bytes: png.bytes(), limits: Limits(max_pixels: 1000));
    let refused = try {
        await strict.picture();
        "decoded";
    }
    catch ImageError.too_large(_message) {
        "ImageError.too_large";
    };
    out.writeln("over max_pixels: ", refused);
    0;
}
```
<!-- quickstart:end -->

Output:

<!-- output:begin -->
```text
PNG 96x64, 8-bit
same pixels: true
thumbnail: JPEG 32x21
not an image: ImageError.unsupported_format
over max_pixels: ImageError.too_large
```
<!-- output:end -->

Reading a file and writing its thumbnail is `EncodedImage(bytes: File(Path(p)).binary().bytes())`,
then `File(Path(q)).binary().replace((await image.thumbnail(width: 320, height: 320)).bytes())`.

## API

Module `image` (`import "pkg/image/src/image" take ...`). `okkama man` reads the doc comments of
[`src/image.ok`](src/image.ok).

| Type | What it is |
|---|---|
| `EncodedImage(bytes, limits = Limits())` | PNG or JPEG bytes: `info()`, `picture(apply_orientation = true)`, `thumbnail(width, height, format = jpeg, quality = 85, compression = balanced, filter = lanczos3, apply_orientation = true)` (one native job; gives an `EncodedImage`), `bytes()`, `limits()` |
| `ImageInfo` | the header: `format()`, `width()`, `height()` (as stored), `orientation()`, `upright_width()`, `upright_height()`, `layout()`, `bit_depth()` |
| `Pixels(width, height, layout, bytes, limits = Limits())` | raw 8-bit pixels; `picture()` |
| `Picture` | decoded pixels held natively, released at scope end: `width()`, `height()`, `layout()`, `source()`, `pixels()`, `thumbnail(width, height, filter)`, `resized(width, height, filter)`, `png(compression)`, `jpeg(quality)`, `limits()` |
| `Limits(max_input_bytes, max_width, max_height, max_pixels, max_memory)` | see [Limits and memory](#limits-and-memory) |
| `Format` | `png`, `jpeg` |
| `Layout` | `gray`, `gray_alpha`, `rgb`, `rgba`: 8 bits per channel, interleaved, no row padding |
| `Orientation` | the eight EXIF orientations, `normal` … `rotate_270` |
| `Filter` | `nearest`, `box`, `bilinear`, `catmull_rom`, `mitchell`, `lanczos3` (default) |
| `Compression` | PNG effort: `fast`, `balanced` (default), `best` |
| `ImageError` | below |

`thumbnail` fits the image in the box: the aspect ratio is kept (each side rounded to the nearest
pixel, at least 1) and an image that already fits keeps its size; thumbnails never enlarge.
`resized` gives exactly the size asked for. Resizing premultiplies alpha, so transparent pixels do
not darken their neighbours (tested).

| `ImageError` case | When |
|---|---|
| `invalid_argument(message)` | a size ≤ 0 or beyond 64 bits, a JPEG quality outside 1–100, pixels that do not match their dimensions, a limit out of range; nothing ran |
| `unsupported_format(message)` | empty input, anything that is not PNG or JPEG (GIF, WebP, SVG, …), or a JPEG variant zune-jpeg does not decode (arithmetic coding, lossless) |
| `malformed(message)` | damaged or truncated data |
| `too_large(message)` | the input, the dimensions, the pixel count or the memory a stage needs exceeds the limits |
| `released` | the picture was released |
| `failed(code, message)` | a native failure this version does not know |

Every argument is either positional or named in one call (Okkama does not mix them).

## Semantics

### Formats

Decoding: PNG (bit depths 1 to 16, palettes with transparency; 16-bit is reduced to 8; an animated
PNG gives its first frame; interlaced PNGs go through the same decoder but are not tested here) and
JPEG (baseline and progressive, 4:4:4 and 4:2:0, gray; CMYK and YCCK are converted to RGB by
zune-jpeg, not tested here). Every picture is 8 bits per channel, gray or RGB, with or without
alpha. Encoding: PNG in the picture's layout with adaptive row filters, and baseline JPEG (quality
1–100) in gray or RGB. WebP, GIF, AVIF, HEIC and ImageMagick are optional follow-ups, not provided.

### Orientation policy

- `info()` reports the EXIF orientation of a JPEG (APP1) or a PNG (`eXIf`), and the dimensions both
  as stored and upright. A missing, unreadable or out-of-range orientation is `normal`.
- `picture()` and `EncodedImage.thumbnail()` apply it by default, so the pixels come out upright;
  `apply_orientation: false` keeps them as stored. Tested for all eight values pixel by pixel, from
  PNG in Okkama and from PNG and JPEG in the core.
- Encoded output has **no metadata**: no EXIF, no ICC profile, no text. An orientation that was not
  applied is lost on re-encoding, and colours pass through as stored, without colour management.

### Limits and memory

`Limits` bounds what one untrusted image may cost. Every bound is checked before the work it bounds,
and the header's claims are checked before a single pixel buffer is allocated:

| Limit | Default | Checked |
|---|---|---|
| `max_input_bytes` | 64 MiB | when the `EncodedImage` is made, and again natively |
| `max_width`, `max_height` | 16384 (at most 65535) | from the header before decoding; for every resize result and for `Pixels` |
| `max_pixels` | 50 000 000 | the same |
| `max_memory` | 512 MiB | each stage's buffers, estimated from the dimensions before the stage starts |

A picture keeps the limits it was decoded or made under; thumbnails and resized copies obey them,
and encoded output carries them on. `info()` reads the header without applying the dimension
limits, so it can report what an oversized image claims.

**Decompression bombs.** A PNG or JPEG header that claims 65535 × 65535 (16 GiB of RGBA), or just
more than the limits, is `too_large` after allocating at most 0.14 MiB; PNG image data that
inflates past its header's size is cut at the header's size; a `zTXt` or `iCCP` chunk inflating to
256 MiB costs 0.5 MiB (the PNG decoder's own `max_alloc` is `max_memory`). All measured in
`core/tests/memory.rs`. What a hostile file can make the package allocate is what the limits allow,
never what the file claims.

**Measured, not just estimated.** `core/src/budget.rs` estimates each stage's peak from the
dimensions (decoded buffer; 16→8-bit or rotation copy; a progressive JPEG's coefficients; the
premultiplied copy and one band while resizing; the reserved output while encoding);
`core/tests/memory.rs` measures the real peak with a counting global allocator and fails if any
stage exceeds its estimate. A selection (macOS arm64; allocator bytes, not RSS; the picture a stage
reads is included):

| Stage | Image | Peak MiB | Estimate MiB |
|---|---|---|---|
| decode | PNG RGB 2400 × 1600 | 11.4 | 12.0 |
| decode | PNG RGB 2400 × 1600, EXIF 6 (rotated) | 22.0 | 23.0 |
| decode | JPEG baseline 4:2:0 2400 × 1600 | 11.4 | 13.3 |
| decode | JPEG progressive 4:4:4 2400 × 1600 | 33.1 | 34.4 |
| resize | RGB 2400 × 1600 → 240 × 160, Lanczos3 | 11.7 | 12.8 |
| resize | RGBA 2400 × 1600 → 240 × 160, Lanczos3 | 30.2 | 31.3 |
| resize | RGBA 800 × 600 → 3200 × 2400, Lanczos3 | 33.5 | 35.0 |
| PNG | RGBA 2400 × 1600, fast | 36.8 | 37.7 |
| JPEG | RGBA 2400 × 1600, quality 100 | 44.9 | 45.9 |
| PNG | RGBA noise 1600 × 1200, fast | 18.5 | 19.4 |

The encoders write into a buffer reserved once at a measured worst-case bound (PNG `fast` on noise
writes 1.41 × the pixels, `balanced` and `best` stay within 1/32; JPEG at quality 100 on noise
writes 1.58 × the colour bytes), which never grows: an encoder that would write more fails
`too_large` rather than exceed the budget. At the defaults a 50-megapixel RGB photo decodes within
512 MiB (a progressive one needs about 430 MiB); a 50-megapixel RGBA picture cannot be encoded to
JPEG within 512 MiB (it needs about 585) and is refused with `too_large` up front.

### Copies

No zero-copy path is claimed. What crosses the ABI and where it is copied:

| Data | Copies | Thread |
|---|---|---|
| `@byte` input to `info`, `picture`, `thumbnail`, `Pixels.picture` | 1 by the SDK into the job (`to_vec` in prepare), plus 1 by the host when the array is not a flat byte array or with `OKKAMA_EXT_CHECK=1` | VM thread |
| JPEG input inside the job | none: zune-jpeg reads the job's buffer (the `image` crate's JPEG wrapper would copy it once more) | blocking pool |
| PNG input inside the job | none (read through a cursor) | blocking pool |
| decoded pixels | stay in the native `Picture` state; they cross the ABI only through `pixels()` | — |
| 16-bit PNG, a rotating orientation | one more pixel buffer while converting or rotating | blocking pool |
| encoded output | written once into the reserved buffer, then 1 copy by the host into an Okkama array (`bytes_new` in complete) | VM thread |
| `pixels()` | 1 copy out of the state, 1 by the host | pool, then VM thread |

Measured from Okkama (`tests/tasks.ok`, a ticker task waking every millisecond): passing 48 MiB to
`info()` holds the VM thread about 3 ms, receiving the 68 MiB of `pixels()` of a 6000 × 4000 RGB
picture about 5–6 ms; during a 160 ms thumbnail of a 2 MiB PNG the ticker's longest gap stays at
2–3 ms. Filed as Okkama #1300 (ABI 1 has no retained byte view and no adopting result
constructor). `EncodedImage.thumbnail()` exists so that a thumbnail service moves only the input
and the small result across the boundary.

### Concurrency and cancellation

Every call that grows with the image (`info`, `picture`, `thumbnail`, `resized`, `png`, `jpeg`,
`pixels`, `Pixels.picture`) is an `async` export: it runs on Okkama's blocking pool while other
tasks run. Tested: an unrelated task keeps waking every millisecond during a 160 ms thumbnail, and
four thumbnails run at once. A picture may be used by several calls at once; it is shared, not
copied, and freed when the last of them ends.

Cancellation (a task's `cancel()`, `Within`, `Before`) is seen through the SDK's `&Cancel` (Okkama
#1257): between stages (decode, orient, resize, encode), between bands of 64 result rows while
resizing, and every 64 rows while writing a PNG. Decoding and JPEG encoding run to their end once
started; they are bounded by the limits. On macOS arm64 (M2 Max), release build, at the default
50-megapixel limit (`core/tests/timing.rs`, 8192 × 6100 RGB):

| Stage | ms | Cancellable inside? |
|---|---|---|
| decode PNG | 244 | no |
| decode JPEG baseline / progressive | 134 / 151 | no |
| thumbnail → 320 × 238, Lanczos3 | 66 | yes, every 64 rows |
| resize → 4096 × 3050, Lanczos3 | 153 | yes, every 64 rows |
| encode JPEG, quality 85 | 449 | no |
| encode PNG fast / best | 299 / 26 726 | yes, every 64 rows |

So a cancelled call returns after at most one uninterruptible stage, about half a second at the
default limits. Tested from Okkama (`tests/tasks.ok`) on a Lanczos3 resize of 8000 × 6000 to
7000 × 5000, about 390 ms when run to the end: under a 5 ms timeout it returned after 10 ms, and
cancelled 20 ms in it settled after 1 to 3 ms. Both tests time the uncancelled resize first and
require the stop to take under a third of it and under 750 ms, so a native loop that ignored the
request fails them (it settled after 384 ms and 354 ms with the band check disabled). The host
discards the result of a cancelled call (#1257, #1290); every call here is a pure function of its
inputs, so nothing is lost and nothing is left half-done.

### Resizing library

`fast_image_resize` against `image::imageops` (both pure Rust), 4000 × 3000 → 320 × 240, best of 3,
release build, macOS arm64 (`core/tests/timing.rs`):

| Layout | Filter | fast_image_resize ms | image::imageops ms |
|---|---|---|---|
| RGB | bilinear | 6.2 | 34.2 |
| RGB | Catmull-Rom | 11.7 | 169.1 |
| RGB | Lanczos3 | 19.6 | 188.3 |
| RGBA | bilinear | 10.2 | 78.4 |
| RGBA | Lanczos3 | 36.5 | 152.8 |

`fast_image_resize` is 5–14 times faster and premultiplies alpha. Resizing in bands (for
cancellation, and a working buffer of 64 rows instead of a whole intermediate image) gives the
same pixels as one pass when reducing, and pixels within 2 levels when enlarging (tested).

## Testing

```sh
# Okkama, without native code: fmt, check, lint, module tests, README identity,
# blade sync and compile in a clean project
scripts/check.sh

# Rust core: round trips, orientation, resize, limits (codec); empty, foreign,
# every truncation, 6000 bit-flipped files, header claims and bombs (hostile);
# measured memory peaks (memory, one test at a time)
cargo test --locked --manifest-path core/Cargo.toml --test codec --test hostile
cargo test --locked --manifest-path core/Cargo.toml --test memory -- --test-threads=1

# Timings and the resizer comparison (release build, not part of CI)
cargo test --release --manifest-path core/Cargo.toml --test timing -- --ignored --nocapture --test-threads=1

# End to end: a clean Blade project with this repository copied as pkg/image;
# blade sync, blade build, blade run (quickstart, output compared), then the
# suites tests/codec.ok, errors.ok and tasks.ok through the extension.
OKKAMA_EXT_SDK=/path/to/okkama-ext scripts/okkama-tests.sh
```

Every test image is generated by the tests (gradients, noise, hand-made headers and chunks); the
repository holds no image file.

Hostile-input results (core): every truncation of a PNG is `malformed`. Of 4032 truncations of
three JPEGs, all but 20 are `malformed`: zune-jpeg checks for the end of the data at the start of
each MCU row, so a file cut inside its last MCU row, or a header claiming more rows than its data
holds before the end marker, decodes with the rest filled (as libjpeg does with its "premature end
of data" warning), at the cost the limits allow. Of 6000 files with 1 to 4 flipped bits, 1911 still
decode and 4089 are refused, all with classified errors and none beyond the limits.

## CI

[`.github/workflows/ci.yml`](.github/workflows/ci.yml), on pushes and pull requests, read-only
token, no secrets ([runs](https://github.com/Okkama-lang/okkama-image/actions/workflows/ci.yml)):

- **okkama** (Ubuntu 24.04, x86_64): installs released Okkama 0.7.2 (checksum verified) and runs
  `scripts/check.sh`.
- **core** (Ubuntu 24.04, x86_64, and macOS arm64): `rustfmt --check` (core and native glue),
  clippy `-D warnings`, `--locked` build, codec, hostile-input and memory tests.
- **extension**: builds the native extension, then `blade build`/`blade run` and the Okkama suites
  in a clean project. **Blocked** by Okkama #1238: it needs `okkama-ext`, which is neither published
  nor vendored here, so the job fails with that reason (never green) until the SDK is reachable
  (repository variable `OKKAMA_EXT_SDK` = `git=URL,rev=REV`).

## Findings

Found while building this package (released Okkama 0.7.2, SDK `fix/1257-blocking-cancel`):

- [#1300](https://github.com/Okkama-lang/okkama/issues/1300) (SDK/ABI): `@byte` arguments and
  results of blocking natives are copied on the VM thread, about 0.07 ms per MiB each way.
- [#1301](https://github.com/Okkama-lang/okkama/issues/1301) (SDK): a `#[state]` reports only the
  size of its box as collector pressure, so a decoded picture's pixels are invisible to the
  collector. The wrapper releases pictures deterministically (`destroy`), which keeps it from
  mattering here.
- [#1257](https://github.com/Okkama-lang/okkama/issues/1257) (SDK, known): used; cancellation works as
  documented. [#1289](https://github.com/Okkama-lang/okkama/issues/1289) (poll-only cancellation)
  is why decoding and JPEG encoding cannot stop mid-stage: the codecs offer nothing to poll from.
- [#1290](https://github.com/Okkama-lang/okkama/issues/1290) (SDK, known): results discarded after a
  cancellation; harmless here, every call is pure.
- [#1238](https://github.com/Okkama-lang/okkama/issues/1238) (SDK, known): unpublished, so the
  extension job of CI is blocked.

## Layout

```
blade.toml            the Blade package (image, native crate "native")
src/image.ok          the module: EncodedImage, Picture, Pixels, Limits, ImageInfo, enums, ImageError
src/native.ok         the extension's declarations (image/native)
native/               the cdylib: SDK glue over core
core/                 decoding, orientation, resizing, encoding, limits and budgets; no SDK code
core/tests/           codec.rs, hostile.rs, memory.rs (counting allocator), timing.rs (ignored)
tests/*.ok            Okkama suites through the extension: codec, errors, tasks
examples/quickstart.* the README quickstart and its output
scripts/              check.sh, okkama-tests.sh, install-okkama.sh
```

## Platforms

- **macOS arm64**: verified locally end to end with the released 0.7.2 archive (sha256 checked):
  core codec, hostile-input and memory tests; `scripts/check.sh`; `scripts/okkama-tests.sh` (clean
  project, `blade sync`, `blade build`, `blade run` of the quickstart with identical output, the
  three Okkama suites), and the codec and error suites again with `OKKAMA_EXT_CHECK=1`.
- **Linux x86_64**: the Okkama checks and the Rust core run in CI on Ubuntu 24.04. The extension
  has not run on Linux: the CI job is blocked as described above.
