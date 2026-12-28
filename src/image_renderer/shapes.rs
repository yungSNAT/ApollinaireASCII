// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Shape-matched characters: each cell takes the printable character whose shape best fits its
//! pixels, rather than the ramp character for its average brightness.
use super::{RAMPS, RenderOptions, adjust, check_pixels, gray};
use crate::{Frame, Result, dimensions};
use image::{DynamicImage, GrayImage, Rgba};

/// Pixels across and down one cell: 8 by 8 bitmaps with each row drawn twice, as text cells are
/// about twice as tall as they are wide.
const CELL: (usize, usize) = (8, 16);

/// The printable characters, space to `~`, as 8 by 8 bitmaps from Daniel Hepper's
/// font8x8_basic (public domain, after the public domain IBM VGA font): one byte a row, top
/// first, the lowest bit the leftmost pixel.
const BITMAPS: [[u8; 8]; 95] = [
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], // space
    [0x18, 0x3c, 0x3c, 0x18, 0x18, 0x00, 0x18, 0x00], // !
    [0x36, 0x36, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], // "
    [0x36, 0x36, 0x7f, 0x36, 0x7f, 0x36, 0x36, 0x00], // #
    [0x0c, 0x3e, 0x03, 0x1e, 0x30, 0x1f, 0x0c, 0x00], // $
    [0x00, 0x63, 0x33, 0x18, 0x0c, 0x66, 0x63, 0x00], // %
    [0x1c, 0x36, 0x1c, 0x6e, 0x3b, 0x33, 0x6e, 0x00], // &
    [0x06, 0x06, 0x03, 0x00, 0x00, 0x00, 0x00, 0x00], // '
    [0x18, 0x0c, 0x06, 0x06, 0x06, 0x0c, 0x18, 0x00], // (
    [0x06, 0x0c, 0x18, 0x18, 0x18, 0x0c, 0x06, 0x00], // )
    [0x00, 0x66, 0x3c, 0xff, 0x3c, 0x66, 0x00, 0x00], // *
    [0x00, 0x0c, 0x0c, 0x3f, 0x0c, 0x0c, 0x00, 0x00], // +
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c, 0x06], // ,
    [0x00, 0x00, 0x00, 0x3f, 0x00, 0x00, 0x00, 0x00], // -
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x0c, 0x0c, 0x00], // .
    [0x60, 0x30, 0x18, 0x0c, 0x06, 0x03, 0x01, 0x00], // /
    [0x3e, 0x63, 0x73, 0x7b, 0x6f, 0x67, 0x3e, 0x00], // 0
    [0x0c, 0x0e, 0x0c, 0x0c, 0x0c, 0x0c, 0x3f, 0x00], // 1
    [0x1e, 0x33, 0x30, 0x1c, 0x06, 0x33, 0x3f, 0x00], // 2
    [0x1e, 0x33, 0x30, 0x1c, 0x30, 0x33, 0x1e, 0x00], // 3
    [0x38, 0x3c, 0x36, 0x33, 0x7f, 0x30, 0x78, 0x00], // 4
    [0x3f, 0x03, 0x1f, 0x30, 0x30, 0x33, 0x1e, 0x00], // 5
    [0x1c, 0x06, 0x03, 0x1f, 0x33, 0x33, 0x1e, 0x00], // 6
    [0x3f, 0x33, 0x30, 0x18, 0x0c, 0x0c, 0x0c, 0x00], // 7
    [0x1e, 0x33, 0x33, 0x1e, 0x33, 0x33, 0x1e, 0x00], // 8
    [0x1e, 0x33, 0x33, 0x3e, 0x30, 0x18, 0x0e, 0x00], // 9
    [0x00, 0x0c, 0x0c, 0x00, 0x00, 0x0c, 0x0c, 0x00], // :
    [0x00, 0x0c, 0x0c, 0x00, 0x00, 0x0c, 0x0c, 0x06], // ;
    [0x18, 0x0c, 0x06, 0x03, 0x06, 0x0c, 0x18, 0x00], // <
    [0x00, 0x00, 0x3f, 0x00, 0x00, 0x3f, 0x00, 0x00], // =
    [0x06, 0x0c, 0x18, 0x30, 0x18, 0x0c, 0x06, 0x00], // >
    [0x1e, 0x33, 0x30, 0x18, 0x0c, 0x00, 0x0c, 0x00], // ?
    [0x3e, 0x63, 0x7b, 0x7b, 0x7b, 0x03, 0x1e, 0x00], // @
    [0x0c, 0x1e, 0x33, 0x33, 0x3f, 0x33, 0x33, 0x00], // A
    [0x3f, 0x66, 0x66, 0x3e, 0x66, 0x66, 0x3f, 0x00], // B
    [0x3c, 0x66, 0x03, 0x03, 0x03, 0x66, 0x3c, 0x00], // C
    [0x1f, 0x36, 0x66, 0x66, 0x66, 0x36, 0x1f, 0x00], // D
    [0x7f, 0x46, 0x16, 0x1e, 0x16, 0x46, 0x7f, 0x00], // E
    [0x7f, 0x46, 0x16, 0x1e, 0x16, 0x06, 0x0f, 0x00], // F
    [0x3c, 0x66, 0x03, 0x03, 0x73, 0x66, 0x7c, 0x00], // G
    [0x33, 0x33, 0x33, 0x3f, 0x33, 0x33, 0x33, 0x00], // H
    [0x1e, 0x0c, 0x0c, 0x0c, 0x0c, 0x0c, 0x1e, 0x00], // I
    [0x78, 0x30, 0x30, 0x30, 0x33, 0x33, 0x1e, 0x00], // J
    [0x67, 0x66, 0x36, 0x1e, 0x36, 0x66, 0x67, 0x00], // K
    [0x0f, 0x06, 0x06, 0x06, 0x46, 0x66, 0x7f, 0x00], // L
    [0x63, 0x77, 0x7f, 0x7f, 0x6b, 0x63, 0x63, 0x00], // M
    [0x63, 0x67, 0x6f, 0x7b, 0x73, 0x63, 0x63, 0x00], // N
    [0x1c, 0x36, 0x63, 0x63, 0x63, 0x36, 0x1c, 0x00], // O
    [0x3f, 0x66, 0x66, 0x3e, 0x06, 0x06, 0x0f, 0x00], // P
    [0x1e, 0x33, 0x33, 0x33, 0x3b, 0x1e, 0x38, 0x00], // Q
    [0x3f, 0x66, 0x66, 0x3e, 0x36, 0x66, 0x67, 0x00], // R
    [0x1e, 0x33, 0x07, 0x0e, 0x38, 0x33, 0x1e, 0x00], // S
    [0x3f, 0x2d, 0x0c, 0x0c, 0x0c, 0x0c, 0x1e, 0x00], // T
    [0x33, 0x33, 0x33, 0x33, 0x33, 0x33, 0x3f, 0x00], // U
    [0x33, 0x33, 0x33, 0x33, 0x33, 0x1e, 0x0c, 0x00], // V
    [0x63, 0x63, 0x63, 0x6b, 0x7f, 0x77, 0x63, 0x00], // W
    [0x63, 0x63, 0x36, 0x1c, 0x1c, 0x36, 0x63, 0x00], // X
    [0x33, 0x33, 0x33, 0x1e, 0x0c, 0x0c, 0x1e, 0x00], // Y
    [0x7f, 0x63, 0x31, 0x18, 0x4c, 0x66, 0x7f, 0x00], // Z
    [0x1e, 0x06, 0x06, 0x06, 0x06, 0x06, 0x1e, 0x00], // [
    [0x03, 0x06, 0x0c, 0x18, 0x30, 0x60, 0x40, 0x00], // \
    [0x1e, 0x18, 0x18, 0x18, 0x18, 0x18, 0x1e, 0x00], // ]
    [0x08, 0x1c, 0x36, 0x63, 0x00, 0x00, 0x00, 0x00], // ^
    [0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xff], // _
    [0x0c, 0x0c, 0x18, 0x00, 0x00, 0x00, 0x00, 0x00], // `
    [0x00, 0x00, 0x1e, 0x30, 0x3e, 0x33, 0x6e, 0x00], // a
    [0x07, 0x06, 0x06, 0x3e, 0x66, 0x66, 0x3b, 0x00], // b
    [0x00, 0x00, 0x1e, 0x33, 0x03, 0x33, 0x1e, 0x00], // c
    [0x38, 0x30, 0x30, 0x3e, 0x33, 0x33, 0x6e, 0x00], // d
    [0x00, 0x00, 0x1e, 0x33, 0x3f, 0x03, 0x1e, 0x00], // e
    [0x1c, 0x36, 0x06, 0x0f, 0x06, 0x06, 0x0f, 0x00], // f
    [0x00, 0x00, 0x6e, 0x33, 0x33, 0x3e, 0x30, 0x1f], // g
    [0x07, 0x06, 0x36, 0x6e, 0x66, 0x66, 0x67, 0x00], // h
    [0x0c, 0x00, 0x0e, 0x0c, 0x0c, 0x0c, 0x1e, 0x00], // i
    [0x30, 0x00, 0x30, 0x30, 0x30, 0x33, 0x33, 0x1e], // j
    [0x07, 0x06, 0x66, 0x36, 0x1e, 0x36, 0x67, 0x00], // k
    [0x0e, 0x0c, 0x0c, 0x0c, 0x0c, 0x0c, 0x1e, 0x00], // l
    [0x00, 0x00, 0x33, 0x7f, 0x7f, 0x6b, 0x63, 0x00], // m
    [0x00, 0x00, 0x1f, 0x33, 0x33, 0x33, 0x33, 0x00], // n
    [0x00, 0x00, 0x1e, 0x33, 0x33, 0x33, 0x1e, 0x00], // o
    [0x00, 0x00, 0x3b, 0x66, 0x66, 0x3e, 0x06, 0x0f], // p
    [0x00, 0x00, 0x6e, 0x33, 0x33, 0x3e, 0x30, 0x78], // q
    [0x00, 0x00, 0x3b, 0x6e, 0x66, 0x06, 0x0f, 0x00], // r
    [0x00, 0x00, 0x3e, 0x03, 0x1e, 0x30, 0x1f, 0x00], // s
    [0x08, 0x0c, 0x3e, 0x0c, 0x0c, 0x2c, 0x18, 0x00], // t
    [0x00, 0x00, 0x33, 0x33, 0x33, 0x33, 0x6e, 0x00], // u
    [0x00, 0x00, 0x33, 0x33, 0x33, 0x1e, 0x0c, 0x00], // v
    [0x00, 0x00, 0x63, 0x6b, 0x7f, 0x7f, 0x36, 0x00], // w
    [0x00, 0x00, 0x63, 0x36, 0x1c, 0x36, 0x63, 0x00], // x
    [0x00, 0x00, 0x33, 0x33, 0x33, 0x3e, 0x30, 0x1f], // y
    [0x00, 0x00, 0x3f, 0x19, 0x0c, 0x26, 0x3f, 0x00], // z
    [0x38, 0x0c, 0x0c, 0x07, 0x0c, 0x0c, 0x38, 0x00], // {
    [0x18, 0x18, 0x18, 0x00, 0x18, 0x18, 0x18, 0x00], // |
    [0x07, 0x0c, 0x0c, 0x38, 0x0c, 0x0c, 0x07, 0x00], // }
    [0x6e, 0x3b, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00], // ~
];

/// Precomputed `2 * popcount` for each character in [`BITMAPS`].
const INKED: [f64; 95] = {
    let mut counts = [0.0; 95];
    let mut i = 0;
    while i < 95 {
        let mut total = 0u32;
        let mut row = 0;
        while row < 8 {
            total += 2 * BITMAPS[i][row].count_ones();
            row += 1;
        }
        counts[i] = total as f64;
        i += 1;
    }
    counts
};

/// Upper bound on IEEE-754 reassociation drift across 64 non-negative sums in `[0.0, 2.0]`,
/// multiplied by 2 for the `2.0 * covered` term (actual worst case is `< 4e-12`).
const TIE_EPS: f64 = 1e-10;

fn fill_grey(resource: &DynamicImage, background: u8, dst: &mut [u8]) {
    match resource {
        DynamicImage::ImageRgba8(img) => {
            for (out, &p) in dst.iter_mut().zip(img.as_raw().as_chunks::<4>().0) {
                *out = (gray(&Rgba(p), background) * 255.0).round() as u8;
            }
        }
        DynamicImage::ImageRgb8(img) => {
            for (out, &[r, g, b]) in dst.iter_mut().zip(img.as_raw().as_chunks::<3>().0) {
                *out = (gray(&Rgba([r, g, b, 255]), background) * 255.0).round() as u8;
            }
        }
        DynamicImage::ImageLuma8(img) => {
            dst.copy_from_slice(&img.as_raw()[..dst.len()]);
        }
        DynamicImage::ImageLumaA8(img) => {
            for (out, &[l, a]) in dst.iter_mut().zip(img.as_raw().as_chunks::<2>().0) {
                *out = (gray(&Rgba([l, l, l, a]), background) * 255.0).round() as u8;
            }
        }
        other => {
            let rgba = other.to_rgba8();
            for (out, p) in dst.iter_mut().zip(rgba.pixels()) {
                *out = (gray(p, background) * 255.0).round() as u8;
            }
        }
    }
}

/// Separable `FilterType::Triangle` tap table matching `image::imageops::resize` exactly.
struct Taps {
    bounds: Vec<(usize, std::ops::Range<usize>)>,
    weights: Vec<f32>,
}

fn triangle_taps(src_len: usize, dst_len: usize) -> Taps {
    let ratio = src_len as f32 / dst_len as f32;
    let sratio = ratio.max(1.0);
    let mut bounds = Vec::with_capacity(dst_len);
    let mut weights = Vec::new();
    for out in 0..dst_len {
        let input = (out as f32 + 0.5) * ratio;
        // Destination centres lie inside the source. The unsigned cast clips the
        // lower edge to zero and the upper bound clips the last source pixel.
        let left = (input - sratio).floor() as usize;
        let right = ((input + sratio).ceil() as usize).min(src_len);
        let center = input - 0.5;
        let start = weights.len();
        let mut sum = 0.0f32;
        for i in left..right {
            let d = ((i as f32 - center) / sratio).abs();
            let w = (1.0 - d).max(0.0);
            weights.push(w);
            sum += w;
        }
        let range = start..weights.len();
        for w in &mut weights[range.clone()] {
            *w /= sum;
        }
        bounds.push((left, range));
    }
    Taps { bounds, weights }
}

struct Resample<'a> {
    grey: &'a [u8],
    src_w: usize,
    x_taps: &'a Taps,
    y_taps: &'a Taps,
    width: usize,
    tone: &'a [f64; 256],
}

/// Fused 1-channel vertical + horizontal triangle resample and shape match for one cell row.
/// Keeps only one `f32` source-width row buffer instead of `image`'s full `Rgba32FImage` pass.
fn render_cell_row_resampled(
    ctx: &Resample<'_>,
    cy: usize,
    row_cells: &mut [u8],
    v_row: &mut [f32],
    cells_ink: &mut [[[f64; 8]; 8]],
) {
    let top = cy * CELL.1;
    for cell_ink in cells_ink.iter_mut().take(ctx.width) {
        *cell_ink = [[0.0; 8]; 8];
    }
    for row in 0..8 {
        for dy in 0..2 {
            let outy = top + 2 * row + dy;
            let (y_left, ref y_range) = ctx.y_taps.bounds[outy];
            v_row.fill(0.0);
            for (i, &yw) in ctx.y_taps.weights[y_range.clone()].iter().enumerate() {
                let src_row = &ctx.grey[(y_left + i) * ctx.src_w..(y_left + i + 1) * ctx.src_w];
                for (acc, &px) in v_row.iter_mut().zip(src_row) {
                    *acc += f32::from(px) * yw;
                }
            }
            for (cx, cell_ink) in cells_ink.iter_mut().enumerate().take(ctx.width) {
                let left = cx * CELL.0;
                for (col, sum) in cell_ink[row].iter_mut().enumerate() {
                    let (x_left, ref x_range) = ctx.x_taps.bounds[left + col];
                    let mut t = 0.0f32;
                    for (&val, &xw) in v_row[x_left..]
                        .iter()
                        .zip(&ctx.x_taps.weights[x_range.clone()])
                    {
                        t += val * xw;
                    }
                    let level = t.clamp(0.0, 255.0).round() as usize;
                    *sum += ctx.tone[level];
                }
            }
        }
    }
    for (cell, ink) in row_cells.iter_mut().zip(cells_ink.iter()).take(ctx.width) {
        *cell = best(ink);
    }
}

fn render_cell_row_direct(
    raw: &[u8],
    stride: usize,
    width: usize,
    cy: usize,
    tone: &[f64; 256],
    row_cells: &mut [u8],
) {
    let top = cy * CELL.1;
    for (cx, cell) in row_cells.iter_mut().enumerate().take(width) {
        let left = cx * CELL.0;
        // Each bitmap pixel covers 2 picture pixels, one above the other.
        let mut ink = [[0.0; 8]; 8];
        for (row, sums) in ink.iter_mut().enumerate() {
            let y0 = (top + 2 * row) * stride + left;
            let y1 = y0 + stride;
            let r0 = &raw[y0..y0 + 8];
            let r1 = &raw[y1..y1 + 8];
            for col in 0..8 {
                sums[col] = tone[usize::from(r0[col])] + tone[usize::from(r1[col])];
            }
        }
        *cell = best(&ink);
    }
}

pub(super) fn render(resource: &DynamicImage, options: &RenderOptions) -> Result<Frame> {
    options.validate()?;
    if options.dither || options.edges || options.edge_glyphs || options.ramp != RAMPS[0].1 {
        return Err("Shape matching chooses from all 95 characters, so it takes no dithering, edge tracing, edge characters or ramp".into());
    }
    let (src_w, src_h) = (resource.width(), resource.height());
    check_pixels(src_w, src_h)?;
    let height = options.output_height(src_w, src_h);
    let count = dimensions(options.width, height)?;
    // Grey before resizing, so the resample works on 1 channel rather than 4.
    let mut grey = GrayImage::new(src_w, src_h);
    fill_grey(resource, options.background, grey.as_mut());
    let grey_raw = grey.as_raw();
    let (src_w_u, src_h_u) = (src_w as usize, src_h as usize);
    let (dst_w_u, dst_h_u) = (options.width * CELL.0, height * CELL.1);
    // Contrast, gamma and inversion for each of the 256 greys, rather than for each pixel.
    let tone: [f64; 256] = std::array::from_fn(|level| adjust(level as f64 / 255.0, options));
    let mut cells = vec![0u8; count];
    if (src_w_u, src_h_u) == (dst_w_u, dst_h_u) {
        #[cfg(not(target_arch = "wasm32"))]
        {
            use rayon::prelude::*;
            cells
                .par_chunks_mut(options.width)
                .enumerate()
                .for_each(|(cy, row_cells)| {
                    render_cell_row_direct(grey_raw, dst_w_u, options.width, cy, &tone, row_cells);
                });
        }
        #[cfg(target_arch = "wasm32")]
        {
            for (cy, row_cells) in cells.chunks_mut(options.width).enumerate() {
                render_cell_row_direct(grey_raw, dst_w_u, options.width, cy, &tone, row_cells);
            }
        }
    } else {
        let x_taps = triangle_taps(src_w_u, dst_w_u);
        let y_taps = triangle_taps(src_h_u, dst_h_u);
        let ctx = Resample {
            grey: grey_raw,
            src_w: src_w_u,
            x_taps: &x_taps,
            y_taps: &y_taps,
            width: options.width,
            tone: &tone,
        };
        #[cfg(not(target_arch = "wasm32"))]
        {
            use rayon::prelude::*;
            cells
                .par_chunks_mut(options.width)
                .enumerate()
                .for_each_init(
                    || (vec![0.0f32; src_w_u], vec![[[0.0f64; 8]; 8]; options.width]),
                    |(v_row, cells_ink), (cy, row_cells)| {
                        render_cell_row_resampled(&ctx, cy, row_cells, v_row, cells_ink);
                    },
                );
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut v_row = vec![0.0f32; src_w_u];
            let mut cells_ink = vec![[[0.0f64; 8]; 8]; options.width];
            for (cy, row_cells) in cells.chunks_mut(options.width).enumerate() {
                render_cell_row_resampled(&ctx, cy, row_cells, &mut v_row, &mut cells_ink);
            }
        }
    }
    Frame::new(options.width, height, cells)
}

/// The character whose bitmap, ink at 1 and paper at 0, is nearest the cell by least squares.
/// Each cell's own sum of squares is the same for every character, so the cost is the inked
/// pixel count less twice the cell's ink under the bitmap. Ties go to the lower code.
fn best(ink: &[[f64; 8]; 8]) -> u8 {
    let mut lo = [[0.0f64; 16]; 8];
    let mut hi = [[0.0f64; 16]; 8];
    for (row, vals) in ink.iter().enumerate() {
        for mask in 1u32..16 {
            let top = 31 - mask.leading_zeros() as usize;
            let prev = (mask ^ (1 << top)) as usize;
            let slot = mask as usize;
            lo[row][slot] = lo[row][prev] + vals[top];
            hi[row][slot] = hi[row][prev] + vals[top + 4];
        }
    }
    let mut costs = [0.0f64; 95];
    let mut min_cost = f64::INFINITY;
    for (i, bitmap) in BITMAPS.iter().enumerate() {
        let covered = (lo[0][usize::from(bitmap[0] & 0x0f)] + hi[0][usize::from(bitmap[0] >> 4)])
            + (lo[1][usize::from(bitmap[1] & 0x0f)] + hi[1][usize::from(bitmap[1] >> 4)])
            + (lo[2][usize::from(bitmap[2] & 0x0f)] + hi[2][usize::from(bitmap[2] >> 4)])
            + (lo[3][usize::from(bitmap[3] & 0x0f)] + hi[3][usize::from(bitmap[3] >> 4)])
            + (lo[4][usize::from(bitmap[4] & 0x0f)] + hi[4][usize::from(bitmap[4] >> 4)])
            + (lo[5][usize::from(bitmap[5] & 0x0f)] + hi[5][usize::from(bitmap[5] >> 4)])
            + (lo[6][usize::from(bitmap[6] & 0x0f)] + hi[6][usize::from(bitmap[6] >> 4)])
            + (lo[7][usize::from(bitmap[7] & 0x0f)] + hi[7][usize::from(bitmap[7] >> 4)]);
        let cost = INKED[i] - 2.0 * covered;
        costs[i] = cost;
        min_cost = min_cost.min(cost);
    }
    // A unique candidate needs no exact sum. min_by keeps the first exact tie.
    let contenders = min_cost..=min_cost + TIE_EPS;
    let index = costs
        .iter()
        .enumerate()
        .filter_map(|(i, cost)| contenders.contains(cost).then_some(i))
        .min_by(|&a, &b| exact_cost(ink, a).total_cmp(&exact_cost(ink, b)))
        .unwrap_or_default();
    b' ' + index as u8
}

/// Match the original left-to-right accumulation order for close candidates.
fn exact_cost(ink: &[[f64; 8]; 8], index: usize) -> f64 {
    let mut covered = 0.0;
    for (row, &bits) in BITMAPS[index].iter().enumerate() {
        for (column, &value) in ink[row].iter().enumerate() {
            if bits & (1 << column) != 0 {
                covered += value;
            }
        }
    }
    INKED[index] - 2.0 * covered
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::{ImageBuffer, Luma, LumaA, Rgb};

    /// A cell whose ink is exactly `code`'s bitmap.
    fn drawn(code: u8) -> [[f64; 8]; 8] {
        let bitmap = BITMAPS[usize::from(code - b' ')];
        std::array::from_fn(|row| {
            std::array::from_fn(|column| f64::from((bitmap[row] >> column) & 1) * 2.0)
        })
    }

    fn best_scalar(ink: &[[f64; 8]; 8]) -> u8 {
        let mut chosen = (f64::INFINITY, b' ');
        for (code, bitmap) in (b' '..=b'~').zip(&BITMAPS) {
            let (mut inked, mut covered) = (0, 0.0);
            for (row, &bits) in bitmap.iter().enumerate() {
                inked += 2 * bits.count_ones();
                let mut rest = bits;
                while rest != 0 {
                    covered += ink[row][rest.trailing_zeros() as usize];
                    rest &= rest - 1;
                }
            }
            let cost = f64::from(inked) - 2.0 * covered;
            if cost < chosen.0 {
                chosen = (cost, code);
            }
        }
        chosen.1
    }

    #[test]
    fn each_character_matches_its_own_bitmap() {
        // A cell drawn as a bitmap fits it with no error, so only a character with the same
        // bitmap could tie; the space, first, is chosen for an empty cell.
        assert_eq!(best(&[[0.0; 8]; 8]), b' ');
        for code in b'!'..=b'~' {
            // The character rides along so a failure names it.
            let chosen = best(&drawn(code));
            assert_eq!(
                (code as char, BITMAPS[usize::from(chosen - b' ')]),
                (code as char, BITMAPS[usize::from(code - b' ')])
            );
        }
    }

    #[test]
    fn nearly_equal_costs_use_the_original_accumulation_order() {
        // The grouped sums alone prefer E over s. The scalar sums reverse them.
        let ink = std::array::from_fn(|r| [if r % 2 == 0 { 1.8 } else { 0.2 }; 8]);
        assert_eq!(best_scalar(&ink), b's');
        assert_eq!(best(&ink), b's');
        // The grouped cost for ! is just above zero, the cost of a space.
        // The original sum falls just below it, so the tie band must include !.
        let mut bang = drawn(b'!');
        for (i, pixel) in bang.iter_mut().flatten().filter(|p| **p > 0.0).enumerate() {
            *pixel = if i < 8 { 0.7 } else { 1.3 };
        }
        assert_eq!(best_scalar(&bang), b'!');
        assert_eq!(best(&bang), b'!');
        // Each set bit contributes 2 on paper and -2 on a fully inked cell.
        for (index, &count) in INKED.iter().enumerate() {
            assert_eq!(exact_cost(&[[0.0; 8]; 8], index), count);
            assert_eq!(exact_cost(&[[2.0; 8]; 8], index), -count);
            assert_eq!(exact_cost(&drawn(b' ' + index as u8), index), -count);
        }
    }

    #[test]
    fn fast_best_matches_scalar_reference_including_ties() {
        // Uniform grey cells create exact cost ties across characters with equal popcount.
        for level in [0.0, 0.1, 0.3, 0.5, 0.7, 1.0, 1.3, 1.7, 2.0] {
            let ink = [[level; 8]; 8];
            assert_eq!(best(&ink), best_scalar(&ink), "uniform {level}");
        }
        // Deterministic pseudo-random cells covering varied gradients and patterns.
        let mut seed = 0x1234_5678_9abc_def0u64;
        for _ in 0..200 {
            let ink = std::array::from_fn(|_| {
                std::array::from_fn(|_| {
                    seed = seed.wrapping_mul(6364136223846793005).wrapping_add(1);
                    ((seed >> 40) as f64 / ((1u64 << 24) - 1) as f64) * 2.0
                })
            });
            assert_eq!(best(&ink), best_scalar(&ink));
        }
    }

    #[test]
    fn fill_grey_matches_rgba_conversion_for_all_image_variants() {
        // Verify Luma8 shortcut matches gray() across every possible byte value.
        for v in 0..=255u8 {
            assert_eq!((gray(&Rgba([v, v, v, 255]), 128) * 255.0).round() as u8, v);
        }
        let images = [
            DynamicImage::ImageRgba8(ImageBuffer::from_fn(4, 2, |x, y| {
                Rgba([x as u8 * 60, y as u8 * 120, 40, 128 + x as u8 * 30])
            })),
            DynamicImage::ImageRgb8(ImageBuffer::from_fn(4, 2, |x, y| {
                Rgb([x as u8 * 60, y as u8 * 120, 90])
            })),
            DynamicImage::ImageLuma8(ImageBuffer::from_fn(4, 2, |x, y| {
                Luma([x as u8 * 50 + y as u8 * 30])
            })),
            // The backing buffer can hold more bytes than the image uses.
            DynamicImage::ImageLuma8(GrayImage::from_raw(1, 1, vec![42, 99]).unwrap()),
            DynamicImage::ImageLumaA8(ImageBuffer::from_fn(4, 2, |x, y| {
                LumaA([x as u8 * 70, 50 + y as u8 * 150])
            })),
            DynamicImage::ImageRgb16(ImageBuffer::from_fn(4, 2, |x, y| {
                Rgb([u16::from(x as u8) * 16000, u16::from(y as u8) * 32000, 8000])
            })),
        ];
        for img in &images {
            let mut got = vec![0u8; (img.width() * img.height()) as usize];
            fill_grey(img, 73, &mut got);
            let expected: Vec<u8> = img
                .to_rgba8()
                .pixels()
                .map(|p| (gray(p, 73) * 255.0).round() as u8)
                .collect();
            assert_eq!(got, expected);
        }
    }

    #[test]
    fn triangle_weights_preserve_brightness_at_both_edges() {
        let taps = triangle_taps(4, 2);
        assert_eq!(taps.bounds, [(0, 0..3), (1, 3..6)]);
        assert_eq!(taps.weights, [3., 3., 1., 1., 3., 3.].map(|x| x / 7.));
        let up = triangle_taps(2, 4);
        assert_eq!(up.weights, [1., 0., 0.75, 0.25, 0.25, 0.75, 0., 1.]);
        let single = triangle_taps(1, 3);
        assert_eq!(single.bounds, [(0, 0..1), (0, 1..2), (0, 2..3)]);
        assert_eq!(single.weights, [1., 1., 1.]);
    }

    #[test]
    fn fused_triangle_resample_matches_imageops_resize_exactly() {
        use image::imageops::{FilterType, resize};

        for (sw, sh, cw, ch) in [
            (13, 19, 4, 3), // upscale both axes
            (64, 48, 3, 2), // downscale both axes
            (64, 10, 3, 2), // downscale x, upscale y
            (10, 64, 3, 2), // upscale x, downscale y
            (24, 32, 3, 2), // exact 1:1
            (1, 4096, 1, 1),
            (4096, 1, 1, 1),
        ] {
            let grey = GrayImage::from_fn(sw, sh, |x, y| {
                Luma([((x * 37 + y * 59 + x * y * 3) % 256) as u8])
            });
            let img = DynamicImage::ImageLuma8(grey.clone());
            let options = RenderOptions {
                width: cw,
                height: Some(ch),
                ..RenderOptions::default()
            };
            let got = render(&img, &options).unwrap();
            let resized = resize(
                &grey,
                (cw * CELL.0) as u32,
                (ch * CELL.1) as u32,
                FilterType::Triangle,
            );
            let tone: [f64; 256] = std::array::from_fn(|l| adjust(l as f64 / 255.0, &options));
            let mut expected = vec![0u8; cw * ch];
            for (cy, row_cells) in expected.chunks_mut(cw).enumerate() {
                render_cell_row_direct(resized.as_raw(), cw * CELL.0, cw, cy, &tone, row_cells);
            }
            assert_eq!(got.cells(), expected.as_slice(), "{sw}x{sh}->{cw}x{ch}");
        }
    }
}
