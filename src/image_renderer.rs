//! Image-to-character mapping adapted from RASCII, MIT, KoBruh and contributors.
//! The resize, weighted luminance and ramp-index approach is retained.
//! ASCII validation, alpha compositing, bounds, dithering and GIF import are new.
use crate::{
    Animation, Frame, MAX_FRAMES, MAX_MEDIA_BYTES, MAX_PROJECT_CELLS, Result, TimedFrame,
    dimensions, printable,
};
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageError, ImageFormat, ImageReader, Limits};
use std::f64::consts::{FRAC_PI_4, PI};
use std::io::Cursor;

mod shapes;

pub const RAMPS: &[(&str, &str)] = &[
    ("standard", " .:-=+*#%@"),
    (
        "fine",
        " .'^\",:;Il!i><~+_-?][}{1)(|\\/tfjrxnuvczXYUJCLQ0OZmwqpdbkhao*#MW&8%B@$",
    ),
    ("simple", " .oO#"),
    ("binary", " #"),
];
/// How each cell's character is chosen.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Glyphs {
    /// The ramp character for the cell's brightness, as [`render_image`] draws it.
    #[default]
    Ramp,
    /// The printable character whose shape best fits the cell's pixels. It chooses from all
    /// 95 characters, so it refuses dithering, edge tracing, edge characters and a ramp other
    /// than the standard one.
    Shapes,
}
/// Edge strength, as a share of a full black-to-white step, that earns a direction character.
const STRONG_EDGE: f64 = 0.25;
#[derive(Clone, Debug)]
pub struct RenderOptions {
    pub width: usize,
    pub height: Option<usize>,
    pub ramp: String,
    pub invert: bool,
    pub cell_aspect: f64,
    pub gamma: f64,
    pub contrast: f64,
    pub background: u8,
    pub dither: bool,
    /// Shade each cell by edge strength instead of brightness, tracing the picture's outlines.
    pub edges: bool,
    /// Draw strong edges with `|`, `/`, `-` or `\` along their direction instead of a ramp
    /// character: over the picture's tones, or over the traced outlines with `edges`.
    pub edge_glyphs: bool,
}
impl Default for RenderOptions {
    fn default() -> Self {
        Self {
            width: 80,
            height: None,
            ramp: RAMPS[0].1.into(),
            invert: false,
            cell_aspect: 0.5,
            gamma: 1.0,
            contrast: 1.0,
            background: 0,
            dither: false,
            edges: false,
            edge_glyphs: false,
        }
    }
}
impl RenderOptions {
    pub fn validate(&self) -> Result<()> {
        dimensions(self.width, self.height.unwrap_or(1))?;
        printable(self.ramp.as_bytes())?;
        if !(2..=256).contains(&self.ramp.len()) {
            return Err("Ramp needs 2..=256 printable ASCII characters".into());
        }
        if !self.cell_aspect.is_finite() || !(0.1..=2.0).contains(&self.cell_aspect) {
            return Err("Cell aspect must be a finite number in 0.1..=2.0".into());
        }
        if !self.gamma.is_finite()
            || !(0.1..=5.0).contains(&self.gamma)
            || !self.contrast.is_finite()
            || !(0.1..=5.0).contains(&self.contrast)
        {
            return Err("Gamma and contrast must be finite numbers in 0.1..=5.0".into());
        }
        Ok(())
    }
    /// Output rows for a source of this pixel size, from the fixed height or the aspect ratio.
    pub fn output_height(&self, source_width: u32, source_height: u32) -> usize {
        self.height.unwrap_or_else(|| {
            ((self.width as f64 * f64::from(source_height) / f64::from(source_width)
                * self.cell_aspect)
                .ceil() as usize)
                .max(1)
        })
    }
}
/// [`render_image`], or shape matching with [`Glyphs::Shapes`].
pub fn render_image_as(
    resource: &DynamicImage,
    options: &RenderOptions,
    glyphs: Glyphs,
) -> Result<Frame> {
    match glyphs {
        Glyphs::Ramp => render_image(resource, options),
        Glyphs::Shapes => shapes::render(resource, options),
    }
}
pub fn render_image(resource: &DynamicImage, options: &RenderOptions) -> Result<Frame> {
    options.validate()?;
    let (source_w, source_h) = (resource.width(), resource.height());
    check_pixels(source_w, source_h)?;
    let height = options.output_height(source_w, source_h);
    let count = dimensions(options.width, height)?;
    let resized = resource
        .resize_exact(
            options.width as u32,
            height as u32,
            image::imageops::FilterType::Triangle,
        )
        .to_rgba8();
    let mut values: Vec<f64> = resized
        .pixels()
        .map(|p| gray(p, options.background))
        .collect();
    let mut glyphs = vec![None; count];
    if options.edges || options.edge_glyphs {
        let original = values.clone();
        for y in 0..height {
            for x in 0..options.width {
                let sample = |dx: isize, dy: isize| -> f64 {
                    let px = (x as isize + dx).clamp(0, options.width as isize - 1) as usize;
                    let py = (y as isize + dy).clamp(0, height as isize - 1) as usize;
                    original[py * options.width + px]
                };
                let gx = -sample(-1, -1) + sample(1, -1) - 2.0 * sample(-1, 0) + 2.0 * sample(1, 0)
                    - sample(-1, 1)
                    + sample(1, 1);
                let gy = -sample(-1, -1) - 2.0 * sample(0, -1) - sample(1, -1)
                    + sample(-1, 1)
                    + 2.0 * sample(0, 1)
                    + sample(1, 1);
                let strength = (gx.hypot(gy) / 4.0).min(1.0);
                if options.edges {
                    values[y * options.width + x] = strength;
                }
                if options.edge_glyphs && strength >= STRONG_EDGE {
                    glyphs[y * options.width + x] = Some(edge_glyph(gx, gy));
                }
            }
        }
    }
    for value in &mut values {
        *value = adjust(*value, options);
    }
    let ramp = options.ramp.as_bytes();
    let mut cells = Vec::with_capacity(count);
    for index in 0..count {
        let value = values[index].clamp(0.0, 1.0);
        let selected = (value * (ramp.len() - 1) as f64).round() as usize;
        cells.push(glyphs[index].unwrap_or(ramp[selected]));
        if options.dither {
            let error = value - selected as f64 / (ramp.len() - 1) as f64;
            let x = index % options.width;
            let y = index / options.width;
            if x + 1 < options.width {
                values[index + 1] += error * 7.0 / 16.0;
            }
            if y + 1 < height {
                if x > 0 {
                    values[index + options.width - 1] += error * 3.0 / 16.0;
                }
                values[index + options.width] += error * 5.0 / 16.0;
                if x + 1 < options.width {
                    values[index + options.width + 1] += error / 16.0;
                }
            }
        }
    }
    Frame::new(options.width, height, cells)
}
/// A pixel's brightness from 0 to 1, over the background where it is transparent.
fn gray(p: &image::Rgba<u8>, background: u8) -> f64 {
    let alpha = p[3] as f64 / 255.0;
    let gray = (p[0] as f64 * 0.299 + p[1] as f64 * 0.587 + p[2] as f64 * 0.114) / 255.0;
    gray * alpha + background as f64 / 255.0 * (1.0 - alpha)
}
/// A brightness with the contrast, gamma and inversion applied.
fn adjust(value: f64, options: &RenderOptions) -> f64 {
    let value = ((value - 0.5) * options.contrast + 0.5)
        .clamp(0.0, 1.0)
        .powf(1.0 / options.gamma);
    if options.invert { 1.0 - value } else { value }
}
/// The character running along an edge, which lies across its brightness gradient.
/// Angles stay in cells rather than pixels because `/` and `\` are the diagonals of a cell.
fn edge_glyph(gx: f64, gy: f64) -> u8 {
    // A gradient and its opposite mark the same edge, so half a turn covers every direction.
    let eighths = (gy.atan2(gx).rem_euclid(PI) / FRAC_PI_4).round() as usize;
    b"|/-\\"[eighths % 4]
}
pub(crate) fn check_pixels(width: u32, height: u32) -> Result<()> {
    if width == 0
        || height == 0
        || width > 4096
        || height > 4096
        || u64::from(width) * u64::from(height) > 16_777_216
    {
        return Err("Decoded image must be nonempty and at most 4096 x 4096 pixels".into());
    }
    Ok(())
}
fn limits(max_alloc: u64) -> Limits {
    let mut limits = Limits::default();
    limits.max_image_width = Some(4096);
    limits.max_image_height = Some(4096);
    limits.max_alloc = Some(max_alloc);
    limits
}
/// A still image's decoder. A small PNG can hold a colour profile that unpacks to hundreds of MiB.
/// No profile is used, and the first limit drops one that size. A picture with more than that of
/// other data beside it is opened again under the full limit.
fn open_still(bytes: &[u8], format: ImageFormat) -> image::ImageResult<impl ImageDecoder + '_> {
    let open = |max_alloc| {
        let mut reader = ImageReader::with_format(Cursor::new(bytes), format);
        reader.limits(limits(max_alloc));
        reader.into_decoder()
    };
    match open(16 * 1024 * 1024) {
        Err(ImageError::Limits(_)) => open(128 * 1024 * 1024),
        opened => opened,
    }
}
/// GIFs become timed text frames. Zero GIF delays use 100 ms.
pub fn decode_media(bytes: &[u8], options: &RenderOptions) -> Result<Animation> {
    decode_media_as(bytes, options, Glyphs::Ramp)
}
/// [`decode_media`], choosing characters as `glyphs` says.
pub fn decode_media_as(bytes: &[u8], options: &RenderOptions, glyphs: Glyphs) -> Result<Animation> {
    options.validate()?;
    if bytes.is_empty() || bytes.len() > MAX_MEDIA_BYTES {
        return Err("Media must be 1 byte to 128 MiB".into());
    }
    let format = image::guess_format(bytes).map_err(|e| format!("Unrecognised image: {e}"))?;
    if format == ImageFormat::Gif {
        let (width, height, count) = inspect_gif(bytes)?;
        check_pixels(width, height)?;
        let output_h = options.output_height(width, height);
        let output_cells = dimensions(options.width, output_h)?;
        if count == 0
            || count > MAX_FRAMES
            || output_cells
                .checked_mul(count)
                .is_none_or(|n| n > MAX_PROJECT_CELLS)
            || u64::from(width) * u64::from(height) * count as u64 > 64_000_000
        {
            return Err("GIF exceeds frame, output cell or 64 million decoded pixel budget".into());
        }
        decode_gif_frames(bytes, options, glyphs, count)
    } else {
        let mut decoder = open_still(bytes, format).map_err(|e| format!("Image header: {e}"))?;
        let (w, h) = decoder.dimensions();
        check_pixels(w, h)?;
        // Phones store a photo as the sensor read it, with a tag saying how to turn it. A tag
        // that cannot be read turns nothing.
        let orientation = if format == ImageFormat::WebP && exif_overruns(bytes) {
            Orientation::NoTransforms
        } else {
            decoder.orientation().unwrap_or(Orientation::NoTransforms)
        };
        let mut image =
            DynamicImage::from_decoder(decoder).map_err(|e| format!("Image decode: {e}"))?;
        image.apply_orientation(orientation);
        Ok(Animation::still(render_image_as(&image, options, glyphs)?))
    }
}

/// Whether a WebP's EXIF chunk claims more bytes than the file holds. The decoder sets aside the
/// claimed size, up to 4 GiB, before it reads the chunk.
fn exif_overruns(bytes: &[u8]) -> bool {
    bytes.windows(8).any(|w| {
        w.starts_with(b"EXIF")
            && u32::from_le_bytes([w[4], w[5], w[6], w[7]]) as usize > bytes.len()
    })
}

fn gif_delay_ms(delay_cs: u16) -> Result<u32> {
    let delay = if delay_cs == 0 {
        100
    } else {
        u32::from(delay_cs) * 10
    };
    if !(10..=60_000).contains(&delay) {
        return Err("GIF frame delay is outside 10..=60000 ms".into());
    }
    Ok(delay)
}

#[cfg(not(target_arch = "wasm32"))]
fn render_gif_batch(
    batch: &mut Vec<(image::RgbaImage, u32)>,
    pool: &mut Vec<image::RgbaImage>,
    frames: &mut Vec<TimedFrame>,
    options: &RenderOptions,
    glyphs: Glyphs,
) -> Result<()> {
    use rayon::prelude::*;
    let rendered: Vec<(image::RgbaImage, TimedFrame)> = batch
        .par_drain(..)
        .map(|(screen, duration_ms)| {
            let image = DynamicImage::ImageRgba8(screen);
            let frame = render_image_as(&image, options, glyphs)?;
            Ok((image.into_rgba8(), TimedFrame { frame, duration_ms }))
        })
        .collect::<Result<_>>()?;
    for (buf, tf) in rendered {
        pool.push(buf);
        frames.push(tf);
    }
    Ok(())
}

/// Maximum cloned RGBA bytes buffered across one parallel GIF rendering batch.
#[cfg(not(target_arch = "wasm32"))]
const MAX_GIF_BATCH_BYTES: usize = 32 * 1024 * 1024;
#[cfg(not(target_arch = "wasm32"))]
const MAX_GIF_BATCH_FRAMES: usize = 16;

#[cfg(not(target_arch = "wasm32"))]
fn gif_batch_full(frames: usize, frame_bytes: usize) -> bool {
    frames >= (MAX_GIF_BATCH_BYTES / frame_bytes.max(1)).clamp(1, MAX_GIF_BATCH_FRAMES)
}

/// Render the inspected frame count without exceeding the preflight budget.
#[cfg(not(target_arch = "wasm32"))]
fn decode_gif_frames(
    bytes: &[u8],
    options: &RenderOptions,
    glyphs: Glyphs,
    count: usize,
) -> Result<Animation> {
    let mut frames = Vec::with_capacity(count);
    let mut batch: Vec<(image::RgbaImage, u32)> = Vec::new();
    let mut pool: Vec<image::RgbaImage> = Vec::new();
    crate::gif::for_each_frame(bytes, |screen, delay_cs| {
        if frames.len() + batch.len() >= count {
            return Err("GIF frame count changed during decoding".into());
        }
        let delay = gif_delay_ms(delay_cs)?;
        let copy = match pool.pop() {
            Some(mut buf) => {
                buf.as_mut().copy_from_slice(screen.as_raw());
                buf
            }
            None => screen.clone(),
        };
        batch.push((copy, delay));
        if gif_batch_full(batch.len(), screen.as_raw().len()) {
            render_gif_batch(&mut batch, &mut pool, &mut frames, options, glyphs)?;
        }
        Ok(screen)
    })?;
    render_gif_batch(&mut batch, &mut pool, &mut frames, options, glyphs)?;
    if frames.len() != count {
        return Err("GIF frame count does not match its container".into());
    }
    Animation::new(frames, true)
}

/// Render the inspected frame count without exceeding the preflight budget.
#[cfg(target_arch = "wasm32")]
fn decode_gif_frames(
    bytes: &[u8],
    options: &RenderOptions,
    glyphs: Glyphs,
    count: usize,
) -> Result<Animation> {
    let mut frames = Vec::with_capacity(count);
    crate::gif::for_each_frame(bytes, |screen, delay_cs| {
        if frames.len() >= count {
            return Err("GIF frame count changed during decoding".into());
        }
        let delay = gif_delay_ms(delay_cs)?;
        let screen = DynamicImage::ImageRgba8(screen);
        let frame = render_image_as(&screen, options, glyphs)?;
        frames.push(TimedFrame {
            frame,
            duration_ms: delay,
        });
        Ok(screen.into_rgba8())
    })?;
    if frames.len() != count {
        return Err("GIF frame count does not match its container".into());
    }
    Animation::new(frames, true)
}
/// Count GIF image descriptors before allocating decoded frames.
/// Compressed data is skipped by bounded sub-block lengths.
fn inspect_gif(bytes: &[u8]) -> Result<(u32, u32, usize)> {
    if bytes.len() < 13 || (&bytes[..6] != b"GIF89a" && &bytes[..6] != b"GIF87a") {
        return Err("Invalid GIF header".into());
    }
    let width = u16::from_le_bytes([bytes[6], bytes[7]]) as u32;
    let height = u16::from_le_bytes([bytes[8], bytes[9]]) as u32;
    check_pixels(width, height)?;
    let mut cursor = 13;
    if bytes[10] & 0x80 != 0 {
        advance(
            bytes,
            &mut cursor,
            3usize << (usize::from(bytes[10] & 7) + 1),
        )?;
    }
    let mut frames = 0;
    loop {
        let marker = *bytes.get(cursor).ok_or("GIF trailer is missing")?;
        cursor += 1;
        match marker {
            0x3b => return Ok((width, height, frames)),
            0x21 => {
                advance(bytes, &mut cursor, 1)?;
                sub_blocks(bytes, &mut cursor)?;
            }
            0x2c => {
                let descriptor = bytes
                    .get(cursor..cursor + 9)
                    .ok_or("Truncated GIF image descriptor")?;
                let left = u32::from(u16::from_le_bytes([descriptor[0], descriptor[1]]));
                let top = u32::from(u16::from_le_bytes([descriptor[2], descriptor[3]]));
                let frame_width = u32::from(u16::from_le_bytes([descriptor[4], descriptor[5]]));
                let frame_height = u32::from(u16::from_le_bytes([descriptor[6], descriptor[7]]));
                if frame_width == 0
                    || frame_height == 0
                    || left + frame_width > width
                    || top + frame_height > height
                {
                    return Err("GIF frame rectangle must fit the logical screen".into());
                }
                let flags = descriptor[8];
                advance(bytes, &mut cursor, 9)?;
                if flags & 0x80 != 0 {
                    advance(bytes, &mut cursor, 3usize << (usize::from(flags & 7) + 1))?;
                }
                advance(bytes, &mut cursor, 1)?;
                sub_blocks(bytes, &mut cursor)?;
                frames += 1;
                if frames > MAX_FRAMES {
                    return Err("Too many GIF frames".into());
                }
            }
            _ => return Err("Invalid GIF block marker".into()),
        }
    }
}
fn advance(bytes: &[u8], cursor: &mut usize, count: usize) -> Result<()> {
    *cursor = cursor
        .checked_add(count)
        .filter(|n| *n <= bytes.len())
        .ok_or("Truncated GIF block")?;
    Ok(())
}
fn sub_blocks(bytes: &[u8], cursor: &mut usize) -> Result<()> {
    loop {
        let size = *bytes.get(*cursor).ok_or("Truncated GIF sub-block")? as usize;
        *cursor += 1;
        if size == 0 {
            return Ok(());
        }
        advance(bytes, cursor, size)?;
    }
}

#[cfg(test)]
#[test]
fn only_an_exif_chunk_longer_than_its_file_overruns() {
    assert!(!exif_overruns(b"EXIF\x08\0\0\0"));
    assert!(exif_overruns(b"EXIF\x09\0\0\0"));
    assert!(!exif_overruns(b"XMP \x09\0\0\0"));
}
#[test]
fn gif_decoder_rejects_a_frame_count_that_disagrees_with_preflight() {
    use crate::gif::common::{GifFrame, gif};

    let frames = [
        GifFrame::full(1, 1, vec![0], 2),
        GifFrame::full(1, 1, vec![1], 7),
    ];
    let bytes = gif(1, 1, Some(&[[255, 255, 255], [0, 0, 0]]), &frames);
    let options = RenderOptions {
        width: 1,
        height: Some(1),
        ..RenderOptions::default()
    };
    assert_eq!(
        decode_gif_frames(&bytes, &options, Glyphs::Ramp, 1).unwrap_err(),
        "GIF frame count changed during decoding"
    );
    assert_eq!(
        decode_gif_frames(&bytes, &options, Glyphs::Ramp, 3).unwrap_err(),
        "GIF frame count does not match its container"
    );
}

#[cfg(all(test, not(target_arch = "wasm32")))]
#[test]
fn gif_batch_flushes_at_the_frame_or_byte_budget() {
    for (bytes, limit) in [
        (320 * 180 * 4, 16),
        (8 * 1024 * 1024, 4),
        (4000 * 4000 * 4, 1),
    ] {
        assert!(!gif_batch_full(limit - 1, bytes));
        assert!(gif_batch_full(limit, bytes));
        assert!(gif_batch_full(limit + 1, bytes));
    }
}

#[cfg(test)]
#[test]
fn multi_batch_gif_preserves_frame_order_and_delays() {
    use crate::gif::common::{GifFrame, gif};

    let frames: Vec<GifFrame> = (0..17u8)
        .map(|i| GifFrame::full(2, 1, vec![i % 2, (i + 1) % 2], u16::from(i) + 1))
        .collect();
    let bytes = gif(2, 1, Some(&[[0, 0, 0], [255, 255, 255]]), &frames);
    let options = RenderOptions {
        width: 2,
        height: Some(1),
        ..RenderOptions::default()
    };
    let anim = decode_media(&bytes, &options).unwrap();
    assert_eq!(anim.frames().len(), 17);
    for (i, tf) in anim.frames().iter().enumerate() {
        assert_eq!(tf.duration_ms, (i as u32 + 1) * 10);
        let expected = if i % 2 == 0 { " @" } else { "@ " };
        assert_eq!(tf.frame.text(), expected);
    }
}

#[cfg(test)]
#[test]
fn a_png_drops_a_vast_colour_profile_and_keeps_its_picture() {
    use std::io::Write;
    const MIB: usize = 1024 * 1024;
    let mut plain = Cursor::new(Vec::new());
    image::GrayImage::from_fn(2, 1, |x, _| image::Luma([255 * x as u8]))
        .write_to(&mut plain, ImageFormat::Png)
        .unwrap();
    let plain = plain.into_inner();
    let with = |chunk: Vec<u8>| {
        let mut sum = flate2::Crc::new();
        sum.update(&chunk);
        let length = (chunk.len() as u32 - 4).to_be_bytes();
        // The header's chunk ends at byte 33.
        let parts = [
            &plain[..33],
            &length,
            &chunk,
            &sum.sum().to_be_bytes(),
            &plain[33..],
        ];
        parts.concat()
    };
    let profile = |size| {
        let mut unpacked =
            flate2::write::ZlibEncoder::new(b"iCCPp\0\0".to_vec(), flate2::Compression::fast());
        unpacked.write_all(&vec![0; size]).unwrap();
        with(unpacked.finish().unwrap())
    };
    let options = RenderOptions {
        width: 2,
        height: Some(1),
        ..RenderOptions::default()
    };
    let drawn = |png: &[u8]| decode_media(png, &options).unwrap();
    for (png, kept) in [(profile(5 * MIB), true), (profile(20 * MIB), false)] {
        assert!(png.len() < MIB);
        let mut decoder = open_still(&png, ImageFormat::Png).unwrap();
        assert_eq!(decoder.icc_profile().unwrap().is_some(), kept);
        assert_eq!(drawn(&png), drawn(&plain));
    }
    // Text over the first limit.
    let mut text = b"tEXtk\0".to_vec();
    text.resize(20 * MIB, b'x');
    assert_eq!(drawn(&with(text)), drawn(&plain));
}
