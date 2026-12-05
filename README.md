# okkama-image

[![CI](https://github.com/Okkama-lang/okkama-image/actions/workflows/ci.yml/badge.svg?branch=work/image-package)](https://github.com/Okkama-lang/okkama-image/actions/workflows/ci.yml)

Image decoding and thumbnails for [Okkama](https://github.com/Okkama-lang/okkama): a Blade package
(`image`) with a native extension (C ABI 1, Rust SDK `okkama-ext`) over maintained pure-Rust codecs.
PNG and JPEG in, PNG and JPEG out, from byte buffers; thumbnails and resizing with quality filters;
EXIF orientation; strict limits for untrusted input, checked before anything is allocated; CPU work
on the blocking pool, cancellable.

Status: 0.1.0, work in progress on branch `work/image-package`. Not released, not tagged, not
published to any registry.

License: MIT OR Apache-2.0, at your option; see [License](#license).

## Requirements and compatibility

| Component | Version | Notes |
|---|---|---|
| Okkama / Blade | 0.7.3 (released archives, sha256 checked and pinned) | `blade build/run` with `[native]`, `okkama run --ext`; the state-memory accounting was also checked on a host built from the 0.7.4 candidate (see [Limits and memory](#limits-and-memory)) |
| Okkama Rust SDK | `okkama-ext` 0.1.0, ABI 1, MIT OR Apache-2.0 (each crate with LICENSE-MIT and LICENSE-APACHE), pinned at Okkama `c3d053465` on `release/074`, not public yet; earlier runs on `183536218c49` (crates with the GPL LICENSE; accepted on `9b0bcf240c62`) | **not published yet**; packed locally with Okkama's own `tools/sdk/check.py`, see [Install](#install) |
| Rust | 1.97 or later (edition 2024) | builds the extension through Blade; no C toolchain, no system libraries |
| `image` | 0.25.10 (pinned; MIT or Apache-2.0) | PNG decoding (`png` underneath), the JPEG encoder |
| `zune-jpeg` | 0.5.15 (pinned; MIT, Apache-2.0 or Zlib) | JPEG decoding, strict mode, SIMD |
| `png` | 0.18.1 (pinned; MIT or Apache-2.0) | the streaming PNG encoder |
| `fast_image_resize` | 6.2.0 (pinned; MIT or Apache-2.0) | resizing, SIMD (NEON, SSE4.1, AVX2) |

| Platform | Okkama side (check, module tests, Blade sync) | Rust core (codec, hostile-input, memory tests) | Extension, `blade build/run`, Okkama suites |
|---|---|---|---|
| macOS arm64 | verified locally, CI | verified locally, CI | verified locally (clean consumer, `env -i`), CI |
| Linux x86_64 | CI | CI | CI, natively on an x86_64 runner with the packed SDK candidate (see [CI](#ci)) |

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
crates.io, with no `path`, `git` or `[patch]`, and `native/Cargo.lock` records the three SDK crates as
crates.io packages without a checksum, so any packed SDK 0.1.0 fits. This repository ships no SDK
code. Cargo finds the SDK through source replacement:

1. In a git checkout of `Okkama-lang/okkama` with the SDK revision at `HEAD` (shallow and sparse is
   enough: `okkama-rs/` and `tools/sdk/`), run `scripts/sdk-candidate.sh /PATH/TO/okkama /PATH/TO/sdk`.
   It packs `okkama-ext-abi`, `okkama-ext-macros` and `okkama-ext` with the packaging stage of
   Okkama's own `tools/sdk/check.py` (`git archive` of the commit, `publish = false` lifted in that
   throwaway copy, `cargo package` with verification), so the `.crate` files are byte for byte the
   ones a release would publish, and prints their sha256 (extra `NAME-VERSION.crate=SHA256`
   arguments must match). It writes `/PATH/TO/sdk/crates`, a Cargo directory source with the packed
   SDK and every crates.io package of `native/Cargo.lock` (downloaded and checked against the lock's
   checksums), and `/PATH/TO/sdk/config.toml`.
2. Put that `config.toml` where Cargo reads it for the project's build: the project's
   `.cargo/config.toml` (keep it out of version control) or `$CARGO_HOME/config.toml`. It reads:

   ```toml
   [source.crates-io]
   replace-with = "okkama-sdk-candidate"

   [source.okkama-sdk-candidate]
   directory = "/PATH/TO/sdk/crates"
   ```

For the pinned SDK candidate (`c3d053465a2b4a99349fcabccc0756607134c168`, the SDK under MIT OR
Apache-2.0, Okkama #1238) the packed crates are as below; each carries LICENSE-MIT and
LICENSE-APACHE. CI requires these bytes, together with that commit. The commit is not public yet,
so CI cannot fetch it until it is.

| Crate | sha256 |
|---|---|
| `okkama-ext-0.1.0.crate` | `033bca715b17d61834896c485557afe2df77c81c0700fd43a541d7c9f2c2c4ff` |
| `okkama-ext-abi-0.1.0.crate` | `c533945a0625fbe190828c546fcd93926c19a720cbaece9ae8633aafdd38da04` |
| `okkama-ext-macros-0.1.0.crate` | `b1371e19eeb31fb8c5aaf4041851a30177547e755dd6796b9afdad059e141f2b` |

**Candidate run** (not a release check) on the previous candidate
`183536218c4974dbe638a881cd6d367ef29e029f` (crates with the project's GPL LICENSE: `okkama-ext`
`be7ae499…9211`, `okkama-ext-abi` `514da5d2…3554`, `okkama-ext-macros` `50951a79…4699`): on that commit, released Okkama 0.7.3 and Rust 1.97.1,
the clean consumer, the suites and `declared.ok` (each plain and with `OKKAMA_EXT_CHECK=1`) passed
locally on macOS arm64 and in CI on Linux x86_64 and macOS arm64
([run 47501128905](https://github.com/Okkama-lang/okkama-image/actions/runs/47501128905)). Inputs,
sha256 and results: [docs/verification.md](docs/verification.md).

Once the SDK is on crates.io the replacement goes away and the lock gets the published checksums
(`cargo update -p okkama-ext -p okkama-ext-abi -p okkama-ext-macros` in `native/`).

`scripts/okkama-tests.sh` does all of this for an independent project in an empty environment
(`env -i`, its own empty `HOME` and `CARGO_HOME`), from a copy of this repository.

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

### Native memory the host sees

A `Picture` is a native state that owns its pixels. It declares their allocation to the host
(`#[state(shared, bytes = held)]`, Okkama #1301, SDK 0.7.4): the state's `bytes` in ABI 1's
`state_new` are the box plus the pixel buffer's capacity (`Picture.memory()`; the core tests check
that every way of making a picture allocates exactly its pixels). The host reads it once, when the
state is made; a picture never grows, so that figure stays true. What this changes:

- `okkama run --max-memory` checks a state's declared bytes when it is made, although the pixels
  live in the extension's own allocations, which the process budget does not otherwise see.
  `tests/memory/declared.ok` makes a 6000 × 6000 RGB picture (108 MB): under `--max-memory 64M` the
  run stops with `Execution budget exhausted: memory`; without the declaration it ran to its end.
- The collector counts the pixels. Pictures are released deterministically by `Picture`'s
  `destroy`, so this matters for states that reach the collector some other way. Measured on macOS
  arm64 with 60 native 2000 × 2000 RGB pictures (12 MB each) dropped without release, through the
  raw `image/native` exports:

| Host | Declared bytes | Collections | Max RSS |
|---|---|---|---|
| 0.7.3 (release) | none (SDK before #1301) | — | 702 MiB |
| 0.7.3 (release) | pixels | — | 37 MiB |
| 0.7.4 candidate `54f9821b4` (Packages archive) | none | — | 702 MiB |
| 0.7.4 candidate `54f9821b4` (Packages archive) | pixels | — | 37 MiB |
| 0.7.4, built from `54f9821b4` (and earlier from `9b0bcf240c62`) | none | 1 | 702 MiB |
| 0.7.4, built from `54f9821b4` (and earlier from `9b0bcf240c62`) | pixels | 61 | 37 MiB |

  With one live 6000 × 6000 picture (108 MB) beside them, the 0.7.4 host keeps counting the live
  picture's bytes after each collection (#1324), so the next collection waits for about as much
  again: 8 collections, max RSS 243 MiB. Released 0.7.3 counts declared bytes only until the next
  collection, so it collects after every picture: max RSS 140 MiB. Without declared bytes both
  reach 805 MiB. Collections come from `OKKAMA_DEV=gc`, which the packaged binaries (0.7.3 and the
  0.7.4 candidate alike) do not report; hence the counts from a release build of the same commit.
  The 0.7.4 changes after `9b0bcf240c62` (#1324's counters moved out of the runtime's hot part,
  #1326's `@byte` without zero fill and in raw blocks, #1328's heap work) left every figure here
  unchanged: the state accounting means the same, and these programs pass no large `@byte`.
- A runtime-scoped memory budget (`MemoryScope::Runtime`, embedders) counts live pictures on the
  0.7.4 host; the `okkama` and `blade` CLIs have only the process budget above. Not tested here.

The host stops counting a picture when it is released, even while a running job still holds it
(the job's `Arc`); the memory is freed when that job ends.

### Copies

No zero-copy path is claimed. In ABI 1 `@byte` crosses the boundary by copy, on the VM thread
(Okkama `docs/extensions.md`, "`@byte` crosses the boundary by copy", #1300): it has no byte view
that outlives a callback and no constructor that adopts an extension's buffer, so an async export
copies each `@byte` argument into its job in `prepare` and each `@byte` result into an Okkama array
in `complete`, while no other task runs. Where that happens here:

| Data | Copies | Thread |
|---|---|---|
| `@byte` input to `info`, `picture`, `thumbnail` (encoded bytes) and `Pixels.picture` (raw pixels) | 1 by the SDK into the job, in `prepare`; 1 more by the host when the array is not a flat byte array (built element by element) or with `OKKAMA_EXT_CHECK=1` | VM thread |
| the five `@int` limits, sizes and codes | copied the same way; a few bytes | VM thread |
| raw pixels of `Pixels.picture` inside the job | none: the job's buffer becomes the picture's pixels (moved, not copied) | blocking pool |
| JPEG input inside the job | none: zune-jpeg reads the job's buffer (the `image` crate's JPEG wrapper would copy it once more) | blocking pool |
| PNG input inside the job | none (read through a cursor) | blocking pool |
| decoded pixels | stay in the native `Picture` state; thumbnails, resizing and encoding read them there | — |
| 16-bit PNG, a rotating orientation | one more pixel buffer while converting or rotating | blocking pool |
| resized pixels | written by the resizer, band by band, straight into the new picture's buffer; with alpha (except `nearest`), one premultiplied copy of the source first | blocking pool |
| encoded output (`png`, `jpeg`, `EncodedImage.thumbnail`) | written once into a buffer reserved at the worst-case bound, then 1 copy by the host into an Okkama array, in `complete` | pool, then VM thread |
| `pixels()` | 1 copy out of the state into the job's result, then 1 by the host into an Okkama array | pool, then VM thread |

So the copies on the VM thread are exactly the `@byte` arguments and results. The SDK documents
about 0.025 ms per MiB on an Apple M2 Max when the memory is warm and up to 0.09 ms per MiB when it is
fresh. Measured here from Okkama (`tests/tasks.ok`, a ticker task waking every millisecond; macOS
arm64, released 0.7.3, SDK 0.7.4 candidate): passing 48 MiB to `info()` holds the VM thread about
2–3 ms (with `OKKAMA_EXT_CHECK=1`, which copies once more and checks, about 22 ms), receiving the
68 MiB of `pixels()` of a 6000 × 4000 RGB picture about 5–6 ms; during a 156 ms thumbnail of a
2 MiB PNG the ticker's longest gap stays at 3 ms. On a GitHub-hosted Ubuntu 24.04 x86_64 runner
(CI, same tests) the copies cost far more than the SDK's orientation figures: 48 MiB to `info()`
held the VM thread 30–40 ms (about 0.6–0.8 ms per MiB; glibc maps a block of that size fresh, so
every page faults in) and 68 MiB of `pixels()` 13 ms, while the ticker's longest gap during a
160 ms thumbnail stayed at 5 ms. Above a few MiB per call, expect the VM thread to stall for
milliseconds to tens of milliseconds on such machines. Following the SDK's advice for large data, the
pixels stay native (`Picture`), and `EncodedImage.thumbnail()` decodes, resizes and encodes in one
job, so a thumbnail service moves only the input and the small result across the boundary. A byte
view kept for a job is an open design question in Okkama (#1321); this package would drop its input
copy if one came.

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

`Within` and `Before` (tested in `tests/tasks.ok`, on Okkama 0.7.3 and on the 0.7.4 candidate,
whose wrappers let an origin that finished after the deadline's decision win, #1335): with a limit
the work meets they give its value; `Before` with a 5 ms deadline stops a resize after about 11 ms
with `TimedOut`; `Within` 5 ms around a 6000 × 4000 PNG decode (about 120 ms, not cancellable
inside) settles when the decode stage ends, also with `TimedOut`: the native job saw the request
too late to stop, the host discards its result, and the origin ends cancelled rather than with a
late value. A picture used by a stopped call stays usable.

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

# Pack the SDK (once per SDK revision; see Install)
scripts/sdk-candidate.sh /path/to/okkama /path/to/sdk

# End to end in an empty environment (env -i, empty HOME and CARGO_HOME): blade new,
# a copy of this repository as a path dependency, blade sync, blade build (cargo
# build --release --locked), blade run of the quickstart (output compared),
# blade run --no-native (must refuse), the library's exports against
# src/native.ok, the suites tests/codec.ok, errors.ok and tasks.ok through the
# extension (plainly and with OKKAMA_EXT_CHECK=1), and tests/memory/declared.ok
# with and without --max-memory 64M.
OKKAMA_SDK_CANDIDATE=/path/to/sdk scripts/okkama-tests.sh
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

- **okkama** (Ubuntu 24.04, x86_64): installs released Okkama 0.7.3 (sha256 checked against the
  release and pinned) and runs `scripts/check.sh`.
- **core** (Ubuntu 24.04 x86_64 and macOS 15 arm64): `rustfmt --check` (core and native glue),
  clippy `-D warnings`, `--locked` build, codec, hostile-input and memory tests.
- **sdk**: picks where the SDK comes from: the commit in `OKKAMA_SDK_COMMIT` with the sha256 of its
  three crates in `OKKAMA_SDK_CRATE_SHA256` (or both inputs `sdk_candidate` and `sdk_crate_sha256`
  of a manual run), else crates.io once `okkama-ext` 0.1.0 is published there. A commit without the
  sha256 of all three crates, or sha256 without a commit, fails.
- **extension** (natively on Ubuntu 24.04 x86_64 and macOS 15 arm64, no emulation): checks out the
  Okkama at that commit (sparse: `okkama-rs/`, `tools/sdk/`), packs the SDK with
  `scripts/sdk-candidate.sh` and requires each `.crate` to have the sha256 pinned in
  `OKKAMA_SDK_CRATE_SHA256` (the values above), then runs `scripts/okkama-tests.sh`: the clean
  consumer in an empty environment, the quickstart through `blade build`/`blade run`,
  `--no-native`, `ext declare`, the suites plain and with `OKKAMA_EXT_CHECK=1`, and the declared
  pixel memory. Without a candidate and without a published SDK the job fails with BLOCKED, never
  green.

## Findings

Found while building this package (released Okkama 0.7.2 and 0.7.3; SDK `fix/1257-blocking-cancel`,
then the SDK 0.7.4 candidate):

- [#1300](https://github.com/Okkama-lang/okkama/issues/1300) (SDK/ABI): `@byte` arguments and
  results of blocking natives are copied on the VM thread. Now documented by the SDK (see
  [Copies](#copies)); ABI 1 stays as it is, a byte view kept for a job is open (#1321).
- [#1301](https://github.com/Okkama-lang/okkama/issues/1301) (SDK): a `#[state]` reported only the
  size of its box. SDK 0.7.4 has `#[state(bytes = method)]`; `Picture` uses it (see
  [Native memory the host sees](#native-memory-the-host-sees)), and the 0.7.4 host keeps live
  states' bytes counted across collections (#1324).
- [#1257](https://github.com/Okkama-lang/okkama/issues/1257) (SDK): used; cancellation works as
  documented. [#1289](https://github.com/Okkama-lang/okkama/issues/1289) (poll-only cancellation;
  SDK 0.7.4 adds a watcher) does not help decoding and JPEG encoding, which cannot stop mid-stage
  because the codecs offer nothing to poll from or interrupt.
- [#1290](https://github.com/Okkama-lang/okkama/issues/1290) (SDK): results discarded after a
  cancellation; harmless here, every call is pure, so `Taken` is not needed.
- [#1238](https://github.com/Okkama-lang/okkama/issues/1238) (SDK): not on crates.io yet; CI packs
  the candidate from the public Okkama repository instead.

## Layout

```
blade.toml            the Blade package (image, native crate "native")
src/image.ok          the module: EncodedImage, Picture, Pixels, Limits, ImageInfo, enums, ImageError
src/native.ok         the extension's declarations (image/native)
native/               the cdylib: SDK glue over core
core/                 decoding, orientation, resizing, encoding, limits and budgets; no SDK code
core/tests/           codec.rs, hostile.rs, memory.rs (counting allocator), timing.rs (ignored)
tests/*.ok            Okkama suites through the extension: codec, errors, tasks
tests/memory/         declared.ok: a program run with and without --max-memory (declared pixel memory)
examples/quickstart.* the README quickstart and its output
docs/verification.md  what was run on which inputs, with results (acceptance and candidate runs)
scripts/              check.sh, okkama-tests.sh (clean consumer), install-okkama.sh,
                      sdk-candidate.sh and sdk-directory.py (the packed SDK as a Cargo source)
```

## Platforms

- **macOS arm64**: verified locally end to end with the released 0.7.3 archive (sha256 checked)
  and the SDK 0.7.4 candidate packed by `scripts/sdk-candidate.sh`: core codec, hostile-input and
  memory tests; `scripts/check.sh`; `scripts/okkama-tests.sh` (clean consumer under `env -i`,
  quickstart output identical, `--no-native` refused, exports as declared, the three suites plain
  and with `OKKAMA_EXT_CHECK=1`, declared pixel memory). The state-memory measurements above also
  ran on a host built from the 0.7.4 candidate. In CI as well.
- **Linux x86_64**: in CI, natively on a GitHub-hosted x86_64 runner, all jobs including the
  extension with the packed SDK candidate (crate sha256 as pinned); acceptance run on
  `9b0bcf240c62` [47497425233](https://github.com/Okkama-lang/okkama-image/actions/runs/47497425233),
  candidate run on `183536218c49` [47501128905](https://github.com/Okkama-lang/okkama-image/actions/runs/47501128905).
- Extensions load on Unix only (ABI 1); there is no Windows build.

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or <https://opensource.org/licenses/MIT>)

at your option.

Unless you explicitly state otherwise, any contribution intentionally submitted for inclusion in
this package by you, as defined in the Apache-2.0 license, shall be dual licensed as above, without
any additional terms or conditions.

The native library is built from `native/` and `core/` together with the Rust crates pinned in
`native/Cargo.lock` and the Okkama Rust SDK. Those keep their own licenses, and whoever
distributes a built library has to follow them too. The SDK crates (`okkama-ext`,
`okkama-ext-abi`, `okkama-ext-macros`) are MIT OR Apache-2.0 from the SDK revision this package
pins (Okkama `c3d053465`, #1238) on; SDK revisions before it, such as 183536218, were
GPL-3.0-only.
