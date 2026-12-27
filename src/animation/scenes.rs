// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Scenes that shade with the caller's words. Every scene here loops without a seam: `turn` runs
//! from 0 to 1 over the project and each moving part makes a whole number of passes in it.

use super::{SceneOptions, random};
use crate::canvas::ordered;
use crate::lettering;
use crate::{Canvas, Frame, Result};
use std::f64::consts::TAU;

/// Light to dense, for shading without words.
pub(super) const TONES: &[u8] = b" .:-=+*#%@";

/// The ramp character for a tone, held within 0 to 1. Between 2 levels, every second place takes
/// the denser one.
pub(super) fn shade(ramp: &[u8], tone: f64, place: usize) -> u8 {
    let level = tone.clamp(0.0, 1.0) * (ramp.len() - 1) as f64;
    ramp[(level + [0.25, 0.75][place % 2]) as usize]
}

/// The scene's words without their spaces, or `#` when there are none.
fn words(options: &SceneOptions) -> String {
    match options.text.replace(' ', "") {
        blank if blank.is_empty() => "#".into(),
        words => words,
    }
}

/// Shade a cell with words: dots where it is faint, then lower case, then capitals.
fn ink(words: &str, tone: f64, x: usize, y: usize) -> u8 {
    let letter = words.as_bytes()[(x + y * 7) % words.len()];
    match shade(b" .:aaA", tone, x + y) {
        b'a' => letter.to_ascii_lowercase(),
        b'A' => letter.to_ascii_uppercase(),
        faint => faint,
    }
}

/// Fill the canvas from a function of column and row.
pub(super) fn fill(c: &mut Canvas, cell: impl Fn(usize, usize) -> u8) -> Result<()> {
    for y in 0..c.height() {
        for x in 0..c.width() {
            c.set(x as i32, y as i32, cell(x, y))?;
        }
    }
    Ok(())
}

/// How far a cell's middle is from the canvas's, from -1 to 1.
pub(super) fn centred(at: usize, size: usize) -> f64 {
    (2 * at + 1) as f64 / size as f64 - 1.0
}

/// Lit words turning about a clear oval, which leaves room for a title.
pub(super) fn vortex(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let words = words(o);
    fill(c, |x, y| {
        let (u, v) = (centred(x, o.width), centred(y, o.height));
        let radius = u.hypot(v);
        let arms = (2.0 * v.atan2(u) + 7.0 * radius - TAU * turn).sin();
        let rim = ((radius - 0.6) * 9.0).clamp(0.0, 1.0);
        ink(&words, rim * (1.0 + 0.8 * arms - 0.6 * radius), x, y)
    })
}

/// Flying down a tunnel whose walls carry words, lit by rings that come out of the dark.
pub(super) fn tunnel(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let words = words(o);
    fill(c, |x, y| {
        let (u, v) = (centred(x, o.width), centred(y, o.height));
        let radius = u.hypot(v);
        let depth = 1.0 / (radius + 0.05);
        let round = (v.atan2(u) / TAU + 0.5) * 90.0;
        let rings = (6.0 * depth + TAU * turn).sin();
        let place = (depth * 8.0) as usize;
        ink(
            &words,
            radius * (0.75 + 0.45 * rings),
            round as usize,
            place,
        )
    })
}

/// Bands of words lit by light falling down each at its own time.
pub(super) fn cascade(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let words = words(o);
    fill(c, |x, y| {
        let (band, across) = (x / 6, x % 6);
        let span = 1.5 * o.height as f64;
        let passes = (1 + band % 2) as f64;
        let head = (random(o.seed, band as u32) + turn * passes) * span;
        let behind = (head - y as f64).rem_euclid(span) / o.height as f64;
        ink(&words, 1.1 - behind - 0.18 * across as f64, x, y)
    })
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

/// Branches that grow down behind the words, fork, and then let go from the top.
pub(super) fn roots(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let words = words(o);
    let front = (turn * (2 * o.height) as f64) as usize;
    let mut taken = vec![false; o.width * o.height];
    // Column, row and lean (0 left, 1 straight down, 2 right) of each branch still to draw.
    let count = o.width.div_ceil(16);
    let mut tips: Vec<(usize, usize, usize)> = (0..count)
        .map(|root| {
            let place = root as f64 + random(o.seed, root as u32);
            (
                (place / count as f64 * o.width as f64) as usize,
                0,
                root % 3,
            )
        })
        .collect();
    // Each cell belongs to one branch, so the work is bounded by the canvas.
    while let Some((mut x, start, mut lean)) = tips.pop() {
        for y in start..o.height {
            // A branch that leans off either side ends there: column -1 wraps to a huge one.
            if x >= o.width {
                break;
            }
            let cell = y * o.width + x;
            if std::mem::replace(&mut taken[cell], true) {
                break;
            }
            let roll = (random(o.seed ^ 0x524f, cell as u32) * 16.0) as usize;
            if roll < 3 {
                lean = roll;
            } else if roll == 3 {
                tips.push(((x + 1).saturating_sub(lean), y + 1, 2 - lean));
            }
            // Rows since the growing end passed: the words come first, then bare branch.
            if let Some(age) = front.checked_sub(y).filter(|age| *age < o.height) {
                let branch = b"/|\\"[lean];
                let glyph = words.bytes().rev().nth(age).unwrap_or(branch);
                c.set(x as i32, y as i32, glyph)?;
            }
            x = (x + lean).wrapping_sub(1);
        }
    }
    Ok(())
}

/// The scene's text as lettering that leaves half the height clear: large and drawn in its own
/// words, or small, or failing both as one plain line.
fn title(o: &SceneOptions, words: &str) -> Result<Frame> {
    let options = lettering::Options {
        alignment: lettering::Alignment::Center,
        wrap: Some(o.width),
        ..lettering::Options::default()
    };
    let lettered = |font| {
        lettering::render_with(&o.text, font, None, &options)
            .ok()
            .filter(|title| 2 * title.height() <= o.height)
    };
    if let Some(large) = lettered("banner") {
        return large.calligram(words);
    }
    lettered("small").map_or_else(|| Frame::from_text(&format!("{} ", o.text)), Ok)
}

/// Ribbons of ordered dither that curl past both sides of the words and part around them. Each side
/// is the other turned half round.
pub(super) fn ribbons(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let title = title(o, &words(o))?;
    let clear = |at: usize, size: usize, taken: usize| {
        ((centred(at, size).abs() * size as f64 - taken as f64) / 2.0).max(0.0)
    };
    fill(c, |x, y| {
        let across = centred(x, o.width);
        let down = centred(y, o.height) * across.signum();
        let sway = 3.0 * down + TAU * turn;
        let curl = (across.abs() - 0.7 - 0.2 * sway.sin()) / (0.16 + 0.06 * sway.cos());
        let mist = 0.15 + 0.15 * (9.0 * down + 6.0 * across.abs() - TAU * turn).sin();
        let away = clear(x, o.width, title.width()).hypot(2.0 * clear(y, o.height, title.height()));
        let tone = ((-curl * curl).exp() + mist) * (away / 8.0).min(1.0);
        if ordered(x, y) < (tone * 64.0) as usize {
            shade(TONES, tone, 0)
        } else {
            b' '
        }
    })?;
    let left = (o.width as i32 - title.width() as i32) / 2;
    let top = (o.height as i32 - title.height() as i32) / 2;
    c.overlay(&title, left, top, true)
}

/// Lettering whose lower edge runs and drips into a pool.
pub(super) fn leak(c: &mut Canvas, o: &SceneOptions, turn: f64) -> Result<()> {
    let words = words(o);
    let title = title(o, &words)?;
    let left = (o.width as i32 - title.width() as i32) / 2;
    let top = o.height / 12;
    let surface = o.height - o.height.div_ceil(6);
    let mut light = vec![0.0; o.width];
    for column in 0..title.width() {
        let inked = |row: &usize| title.cells()[row * title.width() + column] != b' ';
        let Some(row) = (0..title.height()).rev().find(inked) else {
            continue;
        };
        let x = left + column as i32;
        let start = top + row + 1;
        let fall = surface.saturating_sub(start) as f64;
        // Most runs stay short; a few reach well down, drop heavily and light the pool.
        let weight = random(o.seed, column as u32).powi(4);
        let reach = (weight * fall).floor();
        let time = (random(o.seed ^ 0x4c45, column as u32) + turn).fract();
        let run = reach * (1.0 - (2.0 * time - 1.0).abs());
        for step in 0..run as usize {
            let glyph = ink(&words, 1.0 - step as f64 / reach, column, step);
            c.set(x, (start + step) as i32, glyph)?;
        }
        if reach > 0.0 {
            // A bead hangs from the run while it grows, then falls as the run draws back.
            let falling = (2.0 * time - 1.0).max(0.0);
            let bead = reach * (2.0 * time).min(1.0) + (fall - reach) * falling * falling;
            c.set(x, start as i32 + bead as i32, b'o')?;
        }
        for (at, light) in light.iter_mut().enumerate() {
            let away = (at as f64 - f64::from(x)) / 2.0;
            *light += weight * (1.0 - time) * (-away * away).exp();
        }
    }
    c.overlay(&title, left, top as i32, true)?;
    for y in surface..o.height {
        let depth = (y - surface) as f64 / (o.height - surface) as f64;
        for (x, light) in light.iter().enumerate() {
            let ripple = 0.12 * (0.9 * x as f64 + 2.0 * y as f64 + TAU * turn).sin();
            let tone = 0.2 + ripple + light * (1.0 - depth);
            c.set(x as i32, y as i32, shade(TONES, tone, x))?;
        }
    }
    Ok(())
}
