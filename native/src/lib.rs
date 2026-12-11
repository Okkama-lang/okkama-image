//! `image/native`: the ABI-1 surface of okkama-image.
//!
//! Everything that grows with the image is `#[native(blocking)]`: it runs on Okkama's blocking pool,
//! never on the VM thread, and takes the host's cancellation flag (`cancel: &Cancel`, Okkama #1257),
//! which `okkama_image_core` polls between stages and between bands of rows. The functions only
//! translate arguments and turn core errors into `Failure { code, message }`; the Okkama wrapper
//! (`src/image.ok`) maps those onto `ImageError`.
//!
//! Conventions: limits travel as five ints (max_input_bytes, max_width, max_height, max_pixels,
//! max_memory); a format is 0 PNG / 1 JPEG; a layout 0 gray / 1 gray+alpha / 2 RGB / 3 RGBA; a filter
//! 0 nearest / 1 box / 2 bilinear / 3 Catmull-Rom / 4 Mitchell / 5 Lanczos3; a PNG compression
//! 0 fast / 1 balanced / 2 best.
//!
//! Copies (see the README, "Copies"): an `@byte` argument is copied into the job by the SDK on the VM
//! thread before the blocking work starts, and an `@byte` result is copied into an Okkama array on
//! the VM thread after it ends. Decoded pixels stay in the `Image` state and never cross the ABI
//! unless `pixels` is called.

use okkama_ext::{Cancel, Failure, Shared, extension, native, state};
use okkama_image_core::{Compression, Error, Filter, Format, Layout, Limits, Picture};

/// Decoded pixels and the limits they were made under. The pixels' allocation is declared to the
/// host (`bytes = held`, Okkama #1301): while the state lives it counts toward the collector's
/// threshold and a memory budget, not only the size of the state's box.
#[state(shared, bytes = held)]
pub struct Image(Picture);

impl Image {
    /// The bytes of pixels this state keeps; read once, on the VM thread, when the state is made.
    fn held(&self) -> usize {
        usize::try_from(self.0.memory()).unwrap_or(usize::MAX)
    }
}

fn fail(error: Error) -> Failure {
    Failure::new(error.code(), error.message())
}

fn invalid(message: &str) -> Failure {
    Failure::new("invalid_argument", message)
}

fn limits(values: &[i64]) -> Result<Limits, Failure> {
    Limits::from_ints(values).map_err(fail)
}

fn side(value: i64, what: &str) -> Result<u32, Failure> {
    u32::try_from(value).ok().filter(|v| *v > 0).ok_or_else(|| invalid(&format!("{what} must be positive")))
}

/// Reads the header: [format, width, height, orientation (EXIF 1-8), layout, bit depth,
/// upright width, upright height]. Decodes nothing.
#[native(blocking)]
fn probe(bytes: Vec<u8>, limits: Vec<i64>) -> Result<Vec<i64>, Failure> {
    let info = okkama_image_core::probe(&bytes, &self::limits(&limits)?).map_err(fail)?;
    let (upright_width, upright_height) = info.upright();
    Ok(vec![
        info.format.code(),
        i64::from(info.width),
        i64::from(info.height),
        i64::from(info.orientation.exif()),
        info.layout.code(),
        i64::from(info.bit_depth),
        i64::from(upright_width),
        i64::from(upright_height),
    ])
}

/// Decodes a PNG or JPEG under the limits, upright if apply_orientation.
#[native(blocking)]
fn decode(bytes: Vec<u8>, limits: Vec<i64>, apply_orientation: bool, cancel: &Cancel) -> Result<Image, Failure> {
    let limits = self::limits(&limits)?;
    okkama_image_core::decode(&bytes, &limits, apply_orientation, &|| cancel.requested()).map(Image).map_err(fail)
}

/// A picture over raw 8-bit pixels (rows top to bottom, no padding).
#[native(blocking)]
fn from_pixels(width: i64, height: i64, layout: i64, pixels: Vec<u8>, limits: Vec<i64>) -> Result<Image, Failure> {
    let layout = Layout::from_code(layout).map_err(fail)?;
    let picture =
        Picture::from_pixels(side(width, "width")?, side(height, "height")?, layout, pixels, self::limits(&limits)?)
            .map_err(fail)?;
    Ok(Image(picture))
}

/// [width, height, layout, source format (-1 when made from pixels or resized)].
#[native]
fn shape(image: &Image) -> Vec<i64> {
    let p = &image.0;
    vec![i64::from(p.width()), i64::from(p.height()), p.layout().code(), p.source().map_or(-1, Format::code)]
}

/// The limits the picture was made under, as five ints.
#[native]
fn limits_of(image: &Image) -> Vec<i64> {
    let l = image.0.limits();
    let int = |v: u64| i64::try_from(v).unwrap_or(i64::MAX);
    vec![int(l.max_input_bytes), i64::from(l.max_width), i64::from(l.max_height), int(l.max_pixels), int(l.max_memory)]
}

/// A copy of the pixels.
#[native(blocking)]
fn pixels(image: Shared<Image>) -> Vec<u8> {
    image.0.pixels().to_vec()
}

/// A copy that fits in width × height, aspect ratio kept, never enlarged.
#[native(blocking)]
fn thumbnail(image: Shared<Image>, width: i64, height: i64, filter: i64, cancel: &Cancel) -> Result<Image, Failure> {
    let filter = Filter::from_code(filter).map_err(fail)?;
    let (width, height) = (side(width, "width")?, side(height, "height")?);
    image.0.thumbnail(width, height, filter, &|| cancel.requested()).map(Image).map_err(fail)
}

/// A copy resized to exactly width × height.
#[native(blocking)]
fn resize(image: Shared<Image>, width: i64, height: i64, filter: i64, cancel: &Cancel) -> Result<Image, Failure> {
    let filter = Filter::from_code(filter).map_err(fail)?;
    let (width, height) = (side(width, "width")?, side(height, "height")?);
    image.0.resize(width, height, filter, &|| cancel.requested()).map(Image).map_err(fail)
}

fn quality(value: i64) -> Result<u8, Failure> {
    u8::try_from(value)
        .ok()
        .filter(|q| (1..=100).contains(q))
        .ok_or_else(|| invalid("JPEG quality must be between 1 and 100"))
}

/// PNG bytes.
#[native(blocking)]
fn png(image: Shared<Image>, compression: i64, cancel: &Cancel) -> Result<Vec<u8>, Failure> {
    let compression = Compression::from_code(compression).map_err(fail)?;
    image.0.png(compression, &|| cancel.requested()).map_err(fail)
}

/// JPEG bytes at quality 1-100; alpha is dropped.
#[native(blocking)]
fn jpeg(image: Shared<Image>, quality: i64, cancel: &Cancel) -> Result<Vec<u8>, Failure> {
    let quality = self::quality(quality)?;
    image.0.jpeg(quality, &|| cancel.requested()).map_err(fail)
}

/// Decode, orient, fit in width × height and encode, in one job: the decoded and resized pixels
/// never leave it.
#[allow(clippy::too_many_arguments)]
#[native(blocking)]
fn thumbnail_bytes(
    bytes: Vec<u8>,
    limits: Vec<i64>,
    apply_orientation: bool,
    width: i64,
    height: i64,
    filter: i64,
    format: i64,
    quality: i64,
    compression: i64,
    cancel: &Cancel,
) -> Result<Vec<u8>, Failure> {
    let limits = self::limits(&limits)?;
    let filter = Filter::from_code(filter).map_err(fail)?;
    let format = Format::from_code(format).map_err(fail)?;
    let quality = self::quality(quality)?;
    let compression = Compression::from_code(compression).map_err(fail)?;
    let (width, height) = (side(width, "width")?, side(height, "height")?);
    let cancelled = || cancel.requested();
    let picture = okkama_image_core::decode(&bytes, &limits, apply_orientation, &cancelled).map_err(fail)?;
    drop(bytes);
    let thumbnail = picture.thumbnail(width, height, filter, &cancelled).map_err(fail)?;
    drop(picture);
    thumbnail.encode(format, quality, compression, &cancelled).map_err(fail)
}

/// Releases the picture; jobs still running keep their own reference.
#[native(release)]
fn release(image: Shared<Image>) {
    drop(image);
}

extension!(
    "image/native",
    [probe, decode, from_pixels, shape, limits_of, pixels, thumbnail, resize, png, jpeg, thumbnail_bytes, release],
    states: [Image]
);
