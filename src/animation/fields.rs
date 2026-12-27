// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Scenes drawn from geometry and a seed, with no words. They loop without a seam, as
//! [`scenes`](super::scenes) do.

use super::scenes::{TONES, centred, fill, shade};
use super::{SceneOptions, random};
use crate::{Canvas, Result};
use std::f64::consts::TAU;

/// A column as far from the canvas's middle as [`centred`] rows are: cells are twice as tall as
/// they are wide.
fn across(x: usize, o: &SceneOptions) -> f64 {
    centred(x, o.width) * o.width as f64 / (2 * o.height) as f64
}

/// Signals running along dotted lines, one to a row.
pub(super) fn pulse(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    fill(c, |x, y| {
        let width = o.width as f64;
        let passes = (1 + y % 2) as f64;
        let head = (random(o.seed, y as u32) + turn * passes) * width;
        let behind = (head - x as f64).rem_euclid(width) / width;
        match shade(TONES, 1.0 - 3.0 * behind, x) {
            b' ' => b". "[(x + y) % 2],
            lit => lit,
        }
    })
}

/// A band of light across the middle with brighter patches drifting along it.
pub(super) fn horizon(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    fill(c, |x, y| {
        let (u, v) = (centred(x, o.width), centred(y, o.height));
        let drift = (5.0 * u + TAU * turn).sin() * (9.0 * u - TAU * turn).sin();
        shade(TONES, (1.0 - u * u) * (0.8 + 0.5 * drift) - v.abs(), x)
    })
}

/// Still stars that brighten and fade, each at its own time.
pub(super) fn twinkle(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    fill(c, |x, y| {
        let cell = (y * o.width + x) as u32;
        if (random(o.seed, cell) * 24.0) as usize != 0 {
            return b' ';
        }
        let passes = (1 + x % 3) as f64;
        let light = (TAU * (random(!o.seed, cell) + turn * passes)).sin();
        shade(b" .+x*", 0.5 + 0.5 * light, 0)
    })
}

/// Rings spreading over water from drops that land at their own times.
pub(super) fn ripples(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let drops: Vec<[f64; 3]> = (0..8)
        .map(|drop| {
            [
                random(o.seed, 3 * drop) * o.width as f64,
                random(o.seed, 3 * drop + 1) * o.height as f64,
                (random(o.seed, 3 * drop + 2) + turn).fract(),
            ]
        })
        .collect();
    fill(c, |x, y| {
        let light = drops.iter().map(|[column, row, time]| {
            let distance = ((x as f64 - column) / 2.0).hypot(y as f64 - row);
            let ring = 1.0 - (distance - time * o.height as f64).abs() / 1.5;
            ring * (1.0 - time)
        });
        shade(TONES, light.fold(0.0, f64::max), x)
    })
}

/// Shells that climb, burst and fall, each at its own time.
pub(super) fn fireworks(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let (width, height) = (o.width as f64, o.height as f64);
    for shell in 0..6 {
        let x = width * (0.15 + 0.7 * random(o.seed, 3 * shell));
        let apex = height * (0.15 + 0.35 * random(o.seed, 3 * shell + 1));
        // 24 steps: 8 climbing, then 16 for the burst.
        let step = (random(o.seed, 3 * shell + 2) + turn).fract() * 24.0;
        if step as usize / 8 == 0 {
            let y = height - (height - apex) * step / 8.0;
            c.set(x as i32, y as i32, b'|')?;
            continue;
        }
        let age = (step - 8.0) / 16.0;
        let glyph = b"@*+:."[(5.0 * age) as usize];
        // Sparks leave fast, slow down and sink.
        let spread = 0.4 * height * age * (2.0 - age);
        for spark in 0..36 {
            let angle = TAU * f64::from(spark) / 36.0;
            let reach = spread * (0.4 + 0.6 * random(shell, spark));
            let sink = 0.2 * height * age * age;
            let (column, row) = (
                x + 2.0 * reach * angle.cos(),
                apex + reach * angle.sin() + sink,
            );
            c.set(column.round() as i32, row.round() as i32, glyph)?;
        }
    }
    Ok(())
}

/// A pattern mirrored in 6 wedges about the middle.
pub(super) fn kaleidoscope(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    fill(c, |x, y| {
        let (u, v) = (across(x, o), centred(y, o.height));
        let radius = u.hypot(v);
        // 0 along a mirror and 0.5 midway between 2.
        let wedge = 6.0 * v.atan2(u) / TAU;
        let wedge = (wedge - wedge.round()).abs();
        let rings = (6.0 * radius + 5.0 * wedge - TAU * turn).sin();
        let petals = (9.0 * wedge - 3.0 * radius + TAU * turn).cos();
        shade(TONES, 0.4 + 0.6 * rings * petals, x)
    })
}

/// 4 waves crossing.
pub(super) fn plasma(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let t = TAU * turn;
    fill(c, |x, y| {
        let (u, v) = (across(x, o), centred(y, o.height));
        let waves = (3.0 * u + t).sin()
            + (4.0 * v - t).sin()
            + (3.0 * (u + v) + 2.0 * t).sin()
            + (6.0 * u.hypot(v) - t).sin();
        shade(TONES, 0.5 + waves / 5.0, x)
    })
}

/// Blobs that drift, meet and merge.
pub(super) fn lava(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let wide = across(o.width, o);
    let blobs: Vec<[f64; 3]> = (0..7)
        .map(|blob| {
            let sway = TAU * (random(o.seed, 3 * blob) + turn);
            let rise = TAU * (random(o.seed, 3 * blob + 1) + turn * f64::from(1 + blob % 2));
            let size = 0.03 + 0.05 * random(o.seed, 3 * blob + 2);
            [0.8 * wide * sway.sin(), 0.9 * rise.cos(), size]
        })
        .collect();
    fill(c, |x, y| {
        let (u, v) = (across(x, o), centred(y, o.height));
        let heat: f64 = blobs
            .iter()
            .map(|[column, row, size]| size / ((u - column).powi(2) + (v - row).powi(2) + 0.01))
            .sum();
        shade(TONES, 1.4 * (heat - 0.6), x)
    })
}
