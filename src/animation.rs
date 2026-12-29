// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::{Canvas, Frame, MAX_FRAMES, MAX_PROJECT_CELLS, Result, dimensions};
use serde_json::json;
use std::f64::consts::{PI, TAU};
use std::ops::Range;

mod fields;
mod scenes;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TimedFrame {
    pub frame: Frame,
    pub duration_ms: u32,
}

/// Frames share dimensions. The project owns timing, not a renderer or clock.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Animation {
    frames: Vec<TimedFrame>,
    looping: bool,
}

const MIN_FRAME_DURATION_MS: u32 = 10;
const MAX_FRAME_DURATION_MS: u32 = 60_000;
const MAX_PROJECT_DURATION_MS: u64 = 3_600_000;

fn check_frame_count(len: usize) -> Result<()> {
    if len == 0 || len > MAX_FRAMES {
        return Err(format!("A project needs 1..={MAX_FRAMES} frames"));
    }
    Ok(())
}

fn check_project_cells(cells_per_frame: usize, len: usize) -> Result<()> {
    if cells_per_frame
        .checked_mul(len)
        .is_none_or(|n| n > MAX_PROJECT_CELLS)
    {
        return Err("Project exceeds 8,000,000 cells".into());
    }
    Ok(())
}

fn check_frame_duration(duration_ms: u32) -> Result<()> {
    if !(MIN_FRAME_DURATION_MS..=MAX_FRAME_DURATION_MS).contains(&duration_ms) {
        return Err("Frame duration must be 10..=60000 milliseconds".into());
    }
    Ok(())
}

fn check_total_duration(total_ms: u64) -> Result<()> {
    if total_ms > MAX_PROJECT_DURATION_MS {
        return Err("Project duration exceeds one hour".into());
    }
    Ok(())
}

impl Animation {
    pub fn new(frames: Vec<TimedFrame>, looping: bool) -> Result<Self> {
        check_frame_count(frames.len())?;
        let first = &frames[0].frame;
        if frames
            .iter()
            .any(|f| f.frame.width() != first.width() || f.frame.height() != first.height())
        {
            return Err("Every frame must have the same dimensions".into());
        }
        check_project_cells(first.cells().len(), frames.len())?;
        let mut total = 0u64;
        for frame in &frames {
            check_frame_duration(frame.duration_ms)?;
            total += u64::from(frame.duration_ms);
        }
        check_total_duration(total)?;
        Ok(Self { frames, looping })
    }
    fn check_same_size(&self, frame: &Frame) -> Result<()> {
        if frame.width() != self.width() || frame.height() != self.height() {
            return Err("Every frame must have the same dimensions".into());
        }
        Ok(())
    }
    pub fn still(frame: Frame) -> Self {
        Self {
            frames: vec![TimedFrame {
                frame,
                duration_ms: 100,
            }],
            looping: false,
        }
    }
    pub fn frames(&self) -> &[TimedFrame] {
        &self.frames
    }
    pub fn width(&self) -> usize {
        self.frames[0].frame.width()
    }
    pub fn height(&self) -> usize {
        self.frames[0].frame.height()
    }
    pub fn looping(&self) -> bool {
        self.looping
    }
    pub fn duration_ms(&self) -> u64 {
        self.frames.iter().map(|f| u64::from(f.duration_ms)).sum()
    }
    pub fn frame_at(&self, elapsed_ms: u64) -> usize {
        let total = self.duration_ms();
        let mut remaining = if self.looping {
            elapsed_ms % total
        } else {
            elapsed_ms.min(total - 1)
        };
        let last = self.frames.len() - 1;
        for (i, frame) in self.frames[..last].iter().enumerate() {
            if remaining < u64::from(frame.duration_ms) {
                return i;
            }
            remaining -= u64::from(frame.duration_ms);
        }
        last
    }
    pub fn replace_frame(&mut self, index: usize, frame: TimedFrame) -> Result<()> {
        if index >= self.frames.len() {
            return Err("Frame index is outside the project".into());
        }
        if self.frames.len() > 1 {
            self.check_same_size(&frame.frame)?;
        }
        check_frame_duration(frame.duration_ms)?;
        let total = self.duration_ms() - u64::from(self.frames[index].duration_ms)
            + u64::from(frame.duration_ms);
        check_total_duration(total)?;
        self.frames[index] = frame;
        Ok(())
    }
    /// Swap one frame in place without cloning the timeline; the caller preserves dimensions.
    pub(crate) fn swap_frame(&mut self, index: usize, frame: Frame) -> Frame {
        std::mem::replace(&mut self.frames[index].frame, frame)
    }
    pub fn insert_frame(&mut self, index: usize, frame: TimedFrame) -> Result<()> {
        if index > self.frames.len() {
            return Err("Frame index is outside the project".into());
        }
        let new_len = self.frames.len() + 1;
        check_frame_count(new_len)?;
        self.check_same_size(&frame.frame)?;
        check_project_cells(self.frames[0].frame.cells().len(), new_len)?;
        check_frame_duration(frame.duration_ms)?;
        check_total_duration(self.duration_ms() + u64::from(frame.duration_ms))?;
        self.frames.insert(index, frame);
        Ok(())
    }
    pub fn remove_frame(&mut self, index: usize) -> Result<()> {
        if self.frames.len() == 1 {
            return Err("Keep at least one frame".into());
        }
        if index >= self.frames.len() {
            return Err("Frame index is outside the project".into());
        }
        self.frames.remove(index);
        Ok(())
    }
    pub fn swap_frames(&mut self, a: usize, b: usize) -> Result<()> {
        if a >= self.frames.len() || b >= self.frames.len() {
            return Err("Frame index is outside the project".into());
        }
        self.frames.swap(a, b);
        Ok(())
    }
    fn check_range(&self, range: &Range<usize>) -> Result<()> {
        if range.start >= range.end || range.end > self.frames.len() {
            return Err("Choose a non-empty frame range inside the project".into());
        }
        Ok(())
    }
    /// Insert ordered copies immediately after a non-empty, end-exclusive range.
    /// Validation failures leave the project unchanged.
    pub fn duplicate_frames(&mut self, range: Range<usize>) -> Result<()> {
        self.check_range(&range)?;
        let new_len = self.frames.len() + range.len();
        check_frame_count(new_len)?;
        check_project_cells(self.frames[0].frame.cells().len(), new_len)?;
        let added: u64 = self.frames[range.clone()]
            .iter()
            .map(|f| u64::from(f.duration_ms))
            .sum();
        check_total_duration(self.duration_ms() + added)?;
        let copies = self.frames[range.clone()].to_vec();
        self.frames.splice(range.end..range.end, copies);
        Ok(())
    }
    /// Remove a non-empty, end-exclusive range, keeping at least one frame.
    pub fn remove_frames(&mut self, range: Range<usize>) -> Result<()> {
        self.check_range(&range)?;
        if range.len() == self.frames.len() {
            return Err("Keep at least one frame".into());
        }
        self.frames.drain(range);
        Ok(())
    }
    /// Move a non-empty, end-exclusive range to `destination` in the resulting
    /// project. Both the moved range and the other frames retain their order.
    pub fn move_frames(&mut self, range: Range<usize>, destination: usize) -> Result<()> {
        self.check_range(&range)?;
        let count = range.len();
        if destination > self.frames.len() - count {
            return Err("Frame destination is outside the project".into());
        }
        if destination < range.start {
            self.frames[destination..range.end].rotate_right(count);
        } else if destination > range.start {
            self.frames[range.start..destination + count].rotate_left(count);
        }
        Ok(())
    }
    /// Set the duration of every frame in a non-empty, end-exclusive range.
    /// Per-frame and total-duration limits are checked before any change.
    pub fn set_frame_durations(&mut self, range: Range<usize>, duration_ms: u32) -> Result<()> {
        self.check_range(&range)?;
        check_frame_duration(duration_ms)?;
        let replaced: u64 = self.frames[range.clone()]
            .iter()
            .map(|f| u64::from(f.duration_ms))
            .sum();
        let total = self.duration_ms() - replaced + u64::from(duration_ms) * range.len() as u64;
        check_total_duration(total)?;
        for entry in &mut self.frames[range] {
            entry.duration_ms = duration_ms;
        }
        Ok(())
    }
    pub fn set_looping(&mut self, looping: bool) {
        self.looping = looping;
    }
    pub fn to_json(&self) -> String {
        json!({"format":"asciiforge","version":1,"width":self.width(),"height":self.height(),
            "loop":self.looping,"frames":self.frames.iter().map(|f|
                json!({"text":f.frame.text(),"duration_ms":f.duration_ms})).collect::<Vec<_>>()
        })
        .to_string()
    }
    /// Read a version 1 project, or a version 2 project flattened to its visible layers.
    pub fn from_json(input: &str) -> Result<Self> {
        crate::Layered::from_json(input).map(crate::Layered::into_flat)
    }
}

pub const SCENES: &[&str] = &[
    "ghost",
    "donut",
    "wave",
    "starfield",
    "rain",
    "fire",
    "reveal",
    "scroll",
    "leak",
    "vortex",
    "roots",
    "cascade",
    "pulse",
    "horizon",
    "tunnel",
    "ribbons",
    "twinkle",
    "ripples",
    "fireworks",
    "kaleidoscope",
    "plasma",
    "lava",
];

#[derive(Clone, Debug)]
pub struct SceneOptions {
    pub width: usize,
    pub height: usize,
    pub frames: usize,
    pub fps: u32,
    pub seed: u32,
    pub text: String,
}
impl Default for SceneOptions {
    fn default() -> Self {
        Self {
            width: 72,
            height: 24,
            frames: 80,
            fps: 20,
            seed: 42,
            text: "HELLO, FRIEND".into(),
        }
    }
}

/// Why an animation of `frames` frames is not made.
pub(crate) fn too_long(frames: usize) -> String {
    if (1..=MAX_FRAMES).contains(&frames) {
        "An animation this large has too many characters in all; use fewer frames or a smaller size"
            .into()
    } else {
        format!("An animation has 1 to {MAX_FRAMES} frames")
    }
}

/// How long frame `index` lasts, in milliseconds, so that `fps` frames last 1 second exactly.
pub(crate) fn share(index: usize, fps: u32) -> u32 {
    let start = |index: usize| index as u64 * 1000 / u64::from(fps);
    (start(index + 1) - start(index)) as u32
}

pub fn generate(scene: &str, options: &SceneOptions) -> Result<Animation> {
    let cells = dimensions(options.width, options.height)?;
    if !(1..=60).contains(&options.fps) {
        return Err("FPS must be 1..=60".into());
    }
    if options.frames == 0
        || options.frames > MAX_FRAMES
        || cells
            .checked_mul(options.frames)
            .is_none_or(|n| n > MAX_PROJECT_CELLS)
    {
        return Err(too_long(options.frames));
    }
    let draw: fn(&mut Canvas, &SceneOptions, usize, f64, f64) -> Result<()> = match scene {
        "ghost" => |c, o, _, _, turn| ghost(c, o, turn * TAU),
        "donut" => |c, o, _, t, turn| donut(c, o, t, turn),
        "wave" => |c, o, _, _, turn| field(c, o, turn * TAU, false),
        "starfield" => |c, o, _, t, _| stars(c, o, t),
        "rain" => |c, o, index, _, _| rain(c, o, index),
        "fire" => |c, o, _, _, turn| field(c, o, turn * TAU, true),
        "reveal" => |c, o, index, _, _| moving_text(c, o, index, false),
        "scroll" => |c, o, index, _, _| moving_text(c, o, index, true),
        "leak" => |c, o, _, _, turn| scenes::leak(c, o, turn),
        "vortex" => |c, o, _, _, turn| scenes::vortex(c, o, turn),
        "roots" => |c, o, _, _, turn| scenes::roots(c, o, turn),
        "cascade" => |c, o, _, _, turn| scenes::cascade(c, o, turn),
        "pulse" => |c, o, _, _, turn| fields::pulse(c, o, turn),
        "horizon" => |c, o, _, _, turn| fields::horizon(c, o, turn),
        "tunnel" => |c, o, _, _, turn| scenes::tunnel(c, o, turn),
        "ribbons" => |c, o, _, _, turn| scenes::ribbons(c, o, turn),
        "twinkle" => |c, o, _, _, turn| fields::twinkle(c, o, turn),
        "ripples" => |c, o, _, _, turn| fields::ripples(c, o, turn),
        "fireworks" => |c, o, _, _, turn| fields::fireworks(c, o, turn),
        "kaleidoscope" => |c, o, _, _, turn| fields::kaleidoscope(c, o, turn),
        "plasma" => |c, o, _, _, turn| fields::plasma(c, o, turn),
        "lava" => |c, o, _, _, turn| fields::lava(c, o, turn),
        _ => {
            return Err(format!(
                "Unknown scene {scene}; choose {}",
                SCENES.join(", ")
            ));
        }
    };
    crate::printable(options.text.as_bytes())?;
    if options.text.len() > 512 {
        return Err("Scene text must be at most 512 characters".into());
    }
    if scene == "reveal" && options.text.len() > options.width {
        return Err(format!(
            "The text is {} columns; make the scene that wide, or use the scroll scene",
            options.text.len()
        ));
    }
    let mut frames = Vec::with_capacity(options.frames);
    for index in 0..options.frames {
        let t = index as f64 / options.fps as f64;
        // How far through the loop the frame is, from 0 up to but not including 1.
        let turn = index as f64 / options.frames as f64;
        let mut canvas = Canvas::new(options.width, options.height)?;
        draw(&mut canvas, options, index, t, turn)?;
        frames.push(TimedFrame {
            frame: canvas.finish(),
            duration_ms: share(index, options.fps),
        });
    }
    Animation::new(frames, scene != "reveal")
}

fn ghost(c: &mut Canvas, o: &SceneOptions, p: f64) -> Result<()> {
    let scale = (o.height as f64 / 14.0)
        .min(o.width as f64 / 30.0)
        .max(0.25);
    let cx = o.width as f64 / 2.0 + p.sin() * 2.0 * scale;
    let cy = o.height as f64 / 2.0 + p.cos() * 0.8 * scale;
    for y in 0..o.height {
        for x in 0..o.width {
            let u = (x as f64 - cx) / (9.0 * scale);
            let v = (y as f64 - cy) / (5.0 * scale);
            let head = u * u + (v + 0.25).powi(2) < 1.0 && v < 0.0;
            let skirt = u.abs() < 1.0 && v >= 0.0 && v < 0.8 + 0.16 * (u * 8.0 + p).sin();
            if head || skirt {
                let eye = (u.abs() - 0.38).abs() < 0.14 && (v + 0.23).abs() < 0.19;
                let mouth = u.abs() < 0.16 && (v - 0.32).abs() < 0.08;
                let ch = if eye || mouth {
                    b' '
                } else if u.abs() > 0.8 {
                    b':'
                } else {
                    b'#'
                };
                c.set(x as i32, y as i32, ch)?;
            }
        }
    }
    Ok(())
}

fn donut(c: &mut Canvas, o: &SceneOptions, t: f64, turn: f64) -> Result<()> {
    let mut depth = vec![f64::NEG_INFINITY; o.width * o.height];
    let ramp = b".,-~:;=!*#$@";
    // A donut looks the same turned half way over, so whole half turns join the last frame to the
    // first, whichever way it then leans: about 0.8 radians a second.
    let half_turns = (o.frames as f64 / f64::from(o.fps) * 0.8 / PI)
        .round()
        .max(1.0);
    let a = turn * half_turns * PI;
    let b = t * 0.45;
    let scale = (o.width as f64 / 5.2).min(o.height as f64 / 2.6);
    // Points close enough together to leave no hole in a large drawing.
    let rings = ((scale * 12.0) as usize).max(96);
    let tubes = ((scale * 4.0) as usize).max(36);
    for ring in 0..rings {
        for tube in 0..tubes {
            let u = ring as f64 / rings as f64 * TAU;
            let v = tube as f64 / tubes as f64 * TAU;
            let radius = 1.0 + 0.4 * v.cos();
            let x = radius * u.cos();
            let y = radius * u.sin();
            let z = 0.4 * v.sin();
            let ry = y * a.cos() - z * a.sin();
            let rz = y * a.sin() + z * a.cos();
            let rx = x * b.cos() - ry * b.sin();
            let ry = x * b.sin() + ry * b.cos();
            let distance = 4.0 + rz;
            let px = (o.width as f64 / 2.0 + scale * rx * 3.0 / distance).round() as i32;
            let py = (o.height as f64 / 2.0 - scale * ry * 1.5 / distance).round() as i32;
            if px < 0 || py < 0 || px as usize >= o.width || py as usize >= o.height {
                continue;
            }
            let cell = py as usize * o.width + px as usize;
            if -distance <= depth[cell] {
                continue;
            }
            depth[cell] = -distance;
            let nx = u.cos() * v.cos();
            let ny = u.sin() * v.cos() * a.cos() - v.sin() * a.sin();
            let nz = u.sin() * v.cos() * a.sin() + v.sin() * a.cos();
            let (nx, ny) = (nx * b.cos() - ny * b.sin(), nx * b.sin() + ny * b.cos());
            let light = (0.35 + 0.65 * (nx * 0.3 + ny * 0.5 - nz * 0.8)).clamp(0.0, 1.0);
            c.set(px, py, ramp[(light * (ramp.len() - 1) as f64) as usize])?;
        }
    }
    Ok(())
}

fn field(c: &mut Canvas, o: &SceneOptions, p: f64, fire: bool) -> Result<()> {
    let ramp = if fire {
        b" .,:;*#%@".as_slice()
    } else {
        b" .-~+=*#".as_slice()
    };
    for y in 0..o.height {
        for x in 0..o.width {
            let nx = x as f64 / o.width as f64;
            let ny = y as f64 / o.height as f64;
            let value = if fire {
                (ny * 1.5 - 0.45
                    + 0.25 * (nx * 19.0 + p * 2.0).sin()
                    + 0.15 * (nx * 37.0 - ny * 11.0 - p * 3.0).sin())
                .clamp(0.0, 1.0)
            } else {
                let line = 0.5 + 0.22 * (nx * 12.0 + p).sin() + 0.12 * (nx * 23.0 - p * 2.0).sin();
                (1.0 - (ny - line).abs() * o.height as f64 / 3.0).clamp(0.0, 1.0)
            };
            let glyph = ramp[(value * (ramp.len() - 1) as f64) as usize];
            c.set(x as i32, y as i32, glyph)?;
        }
    }
    Ok(())
}
pub(crate) fn random(seed: u32, index: u32) -> f64 {
    let mut v = seed.wrapping_add(index.wrapping_mul(0x9e3779b9));
    v = (v ^ (v >> 16)).wrapping_mul(0x85ebca6b);
    v = (v ^ (v >> 13)).wrapping_mul(0xc2b2ae35);
    (v ^ (v >> 16)) as f64 / u32::MAX as f64
}
fn stars(c: &mut Canvas, o: &SceneOptions, t: f64) -> Result<()> {
    for i in 0..100 {
        let angle = random(o.seed, i * 3) * std::f64::consts::TAU;
        let distance =
            (random(o.seed, i * 3 + 1) + t * (0.08 + random(o.seed, i * 3 + 2) * 0.15)).fract();
        let x = o.width as f64 / 2.0 + angle.cos() * distance * o.width as f64 * 0.65;
        let y = o.height as f64 / 2.0 + angle.sin() * distance * o.height as f64 * 0.65;
        let glyph = if distance > 0.75 {
            b'+'
        } else if distance > 0.4 {
            b'*'
        } else {
            b'.'
        };
        c.set(x as i32, y as i32, glyph)?;
    }
    Ok(())
}
fn rain(c: &mut Canvas, o: &SceneOptions, index: usize) -> Result<()> {
    let chars = b"0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ";
    for x in (0..o.width).step_by(2) {
        let offset = (random(o.seed, x as u32) * o.height as f64) as usize;
        let head = (offset + index * (1 + x % 3)) % (o.height + 8);
        for tail in 0..8 {
            let y = head as i32 - tail;
            let ch = if tail == 7 {
                b'.'
            } else {
                chars[(x * 7 + index / 3 + tail as usize) % chars.len()]
            };
            c.set(x as i32, y, ch)?;
        }
    }
    Ok(())
}
fn moving_text(c: &mut Canvas, o: &SceneOptions, index: usize, scroll: bool) -> Result<()> {
    let text = if o.text.is_empty() {
        " "
    } else {
        o.text.as_str()
    };
    let x = if scroll {
        o.width as i32 - (index * (o.width + text.len()) / o.frames.max(1)) as i32
    } else {
        (o.width as i32 - text.len() as i32) / 2
    };
    let count = if scroll {
        text.len()
    } else {
        ((index + 1) * text.len())
            .div_ceil(o.frames)
            .min(text.len())
    };
    c.text(x, o.height as i32 / 2, &text[..count])
}
