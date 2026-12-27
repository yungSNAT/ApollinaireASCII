// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::{
    Animation, BorderStyle, Canvas, EffectOptions, Frame, Glyphs, Layer, Layered, MAX_INPUT_BYTES,
    RenderOptions, Result, SceneOptions, TimedFrame, animation, ansi, art, boxes, decode_media_as,
    effects, export, generator, image_renderer::RAMPS, lettering, model, rexpaint, thedraw,
};
use js_sys::{Array, Uint8Array};
use std::cell::RefCell;
use std::ops::Range;
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::{JsFuture, spawn_local};
use web_sys::{
    Document, Element, Event, HtmlAnchorElement, HtmlInputElement, HtmlSelectElement,
    HtmlTextAreaElement,
};

mod draw;
mod keyframe_panel;
mod layer_panel;
mod live;
mod media;
mod picker;
mod recovery;
#[cfg(test)]
mod tests;
use layer_panel::MERGE_FIRST;

thread_local! {static APP:RefCell<Option<App>>=const {RefCell::new(None)};}
struct App {
    /// Every layer; drawing, the frame text and effects change the active one.
    layers: Layered,
    active: usize,
    selected: usize,
    frame_range: Range<usize>,
    playing: bool,
    elapsed: f64,
    last: f64,
    dirty: bool,
    modified: bool,
    loading: bool,
    ticket: u32,
    font: Option<String>,
    tdf_fonts: Vec<thedraw::Font>,
    undo: Vec<Snapshot>,
    redo: Vec<Snapshot>,
    /// Per-session project generation, randomly seeded and never restored across undo/redo.
    project_generation: u64,
    /// Which project is open: a new one for each file, picture or recovery opened, so element
    /// ids carry over undo and redo of one project and never into another.
    lineage: u64,
    drawing: draw::Drawing,
    camera: Option<media::Camera>,
    recovery: recovery::Recovery,
    solo: layer_panel::Solo,
}
struct Snapshot {
    layers: Layered,
    lineage: u64,
    active: usize,
    selected: usize,
    frame_range: Range<usize>,
}
fn document() -> Document {
    web_sys::window()
        .expect("Browser window")
        .document()
        .expect("Browser document")
}
fn node<T: JsCast>(id: &str) -> Result<T> {
    document()
        .get_element_by_id(id)
        .ok_or_else(|| format!("Missing interface element {id}"))?
        .dyn_into()
        .map_err(|_| format!("Wrong interface element type for {id}"))
}
fn input(id: &str) -> Result<HtmlInputElement> {
    node(id)
}
fn select(id: &str) -> Result<String> {
    Ok(node::<HtmlSelectElement>(id)?.value())
}
fn text(id: &str) -> Result<String> {
    Ok(node::<HtmlTextAreaElement>(id)?.value())
}
/// The text of a control's `<label>`, so messages name the field the user sees.
fn label(id: &str) -> String {
    document()
        .query_selector(&format!("label[for=\"{id}\"]"))
        .ok()
        .flatten()
        .and_then(|label| label.text_content())
        .map_or_else(|| id.to_string(), |text| text.trim().to_string())
}
fn number(id: &str) -> Result<usize> {
    input(id)?
        .value()
        .parse()
        .map_err(|_| format!("{} must be a whole number, 0 or more", label(id)))
}
fn decimal(id: &str) -> Result<f64> {
    input(id)?
        .value()
        .parse()
        .map_err(|_| format!("{} must be a number", label(id)))
}
fn checked(id: &str) -> Result<bool> {
    Ok(input(id)?.checked())
}
fn now() -> f64 {
    web_sys::window()
        .and_then(|w| w.performance())
        .map_or(0.0, |p| p.now())
}
fn state<T>(f: impl FnOnce(&mut App) -> Result<T>) -> Result<T> {
    APP.with(|cell| f(cell.borrow_mut().as_mut().ok_or("Editor is not ready")?))
}
fn status(message: &str, error: bool) {
    if let Ok(element) = node::<Element>("status") {
        let message = if error {
            format!("Error: {message}")
        } else {
            message.to_string()
        };
        element.set_text_content(Some(&message));
        let _ = element.set_attribute("data-kind", if error { "error" } else { "info" });
    }
}
fn report(result: Result<()>) {
    if let Err(error) = result {
        status(&error, true);
    }
}
impl App {
    fn clean(&self) -> Result<()> {
        if self.recovery.locked {
            return Err("Wait for the recovery operation to finish.".into());
        }
        if self.loading {
            return Err("A file is loading. Wait or choose another file.".into());
        }
        if self.camera.is_some() {
            return Err("Turn the camera off before continuing.".into());
        }
        if self.dirty {
            return Err("Apply or discard the frame edits before continuing.".into());
        }
        Ok(())
    }
    fn pause(&mut self) {
        self.playing = false;
        self.last = 0.0;
    }
    fn seek(&mut self, index: usize) {
        self.pause();
        self.selected = index;
        self.frame_range = index..index + 1;
        self.reset_drawing();
        self.elapsed = self.project().frames()[..index]
            .iter()
            .map(|frame| f64::from(frame.duration_ms))
            .sum();
    }
    /// The active layer.
    fn project(&self) -> &Animation {
        &self.layers.layers()[self.active].art
    }
    /// Refuse a change to the active layer while it is locked.
    fn unlocked(&self) -> Result<()> {
        let layer = &self.layers.layers()[self.active];
        match layer.locked {
            true => Err(format!(
                "{} is locked. Untick Lock this layer to change it.",
                layer.name
            )),
            false => Ok(()),
        }
    }
    /// Replace the active layer. Every layer takes its frame durations and looping, so it must
    /// keep the size and frame count unless it is the only layer.
    fn commit(&mut self, project: Animation) -> Result<()> {
        let current = self.project();
        // Timing alone may change on a locked layer, as it changes every layer.
        if project.frames().len() != current.frames().len()
            || project
                .frames()
                .iter()
                .zip(current.frames())
                .any(|(new, old)| new.frame != old.frame)
        {
            self.unlocked()?;
        }
        if self.layers.layers().len() > 1
            && (project.width() != current.width()
                || project.height() != current.height()
                || project.frames().len() != current.frames().len())
        {
            return Err(MERGE_FIRST.into());
        }
        let timing: Vec<u32> = project.frames().iter().map(|f| f.duration_ms).collect();
        let looping = project.looping();
        let count = timing.len();
        let mut project = Some(project);
        let layers = self
            .layers
            .layers()
            .iter()
            .enumerate()
            .map(|(index, layer)| {
                let art = match project.take_if(|_| index == self.active) {
                    Some(project) => project,
                    None => Animation::new(
                        layer
                            .art
                            .frames()
                            .iter()
                            .zip(&timing)
                            .map(|(own, &duration_ms)| TimedFrame {
                                frame: own.frame.clone(),
                                duration_ms,
                            })
                            .collect(),
                        looping,
                    )?,
                };
                // A lone layer may change its frame count; keys past the end go.
                let mut motion = layer.motion.clone();
                motion.remap(|frame| (frame < count).then_some(frame));
                // So may its size: an element no longer inside it leaves its cells as drawn.
                let elements = layer
                    .elements
                    .iter()
                    .filter(|element| element.fits(art.width(), art.height(), count))
                    .cloned()
                    .collect();
                Ok(Layer {
                    name: layer.name.clone(),
                    visible: layer.visible,
                    locked: layer.locked,
                    art,
                    motion,
                    group: layer.group.clone(),
                    elements,
                })
            })
            .collect::<Result<Vec<_>>>()?;
        self.replace_layers(self.rebuilt(layers)?, self.active);
        Ok(())
    }
    /// Change every layer's frames alike, as adding, duplicating, deleting or moving frames do.
    fn restructure(&mut self, edit: impl FnOnce(&mut Layered) -> Result<()>) -> Result<()> {
        let mut layers = self.layers.clone();
        edit(&mut layers)?;
        self.replace_layers(layers, self.active);
        Ok(())
    }
    /// Make `layers`, an edit of the open project, the project with layer `active` chosen,
    /// keeping the old one for undo.
    fn replace_layers(&mut self, layers: Layered, active: usize) {
        self.pause();
        self.project_generation = self.project_generation.wrapping_add(1);
        let active = active.min(layers.layers().len() - 1);
        self.undo.push(Snapshot {
            layers: std::mem::replace(&mut self.layers, layers),
            lineage: self.lineage,
            active: std::mem::replace(&mut self.active, active),
            selected: self.selected,
            frame_range: self.frame_range.clone(),
        });
        self.redo.clear();
        self.limit_history();
        let end = self.frame_range.end.min(self.project().frames().len());
        let range = self.frame_range.start.min(end - 1)..end;
        self.seek(self.selected.min(self.project().frames().len() - 1));
        self.frame_range = range;
        self.dirty = false;
        self.modified = true;
        self.recovery.changed();
    }
    /// Open `layers` as another project: undo returns to the one open before.
    fn open_layers(&mut self, layers: Layered, active: usize) {
        self.replace_layers(layers, active);
        self.lineage = self.lineage.wrapping_add(1);
    }
    /// Open `layers` at frame 0 and sync the width and height inputs.
    fn open_project(&mut self, layers: Layered) -> Result<()> {
        self.open_layers(layers, 0);
        self.seek(0);
        input("width")?.set_value(&self.project().width().to_string());
        input("height")?.set_value(&self.project().height().to_string());
        Ok(())
    }
    /// The open project rebuilt from `layers`, keeping the id its next element gets.
    fn rebuilt(&self, layers: Vec<Layer>) -> Result<Layered> {
        let mut project = Layered::new(layers)?;
        project.raise_next_element(self.layers.next_element());
        Ok(project)
    }
    fn limit_history(&mut self) {
        while self.undo.len() + self.redo.len() > 100
            || self
                .undo
                .iter()
                .chain(self.redo.iter())
                .map(|s| {
                    let art = &s.layers.layers()[0].art;
                    s.layers.layers().len() * art.width() * art.height() * art.frames().len()
                        + s.layers.element_cells()
                })
                .sum::<usize>()
                > 16_000_000
        {
            if !self.undo.is_empty() {
                self.undo.remove(0);
            } else {
                self.redo.remove(0);
            }
        }
    }
    fn display(&self, editor: bool) -> Result<()> {
        let entry = &self.project().frames()[self.selected];
        self.render()?;
        node::<Element>("dimensions")?.set_text_content(Some(&format!(
            "{} columns x {} rows",
            self.project().width(),
            self.project().height()
        )));
        let frame_label = format!(
            "Frame {} / {}",
            self.selected + 1,
            self.project().frames().len()
        );
        node::<Element>("frame-count")?.set_text_content(Some(&frame_label));
        let timeline = input("timeline")?;
        timeline.set_max(&(self.project().frames().len() - 1).to_string());
        timeline.set_value(&self.selected.to_string());
        timeline
            .set_attribute("aria-valuetext", &frame_label)
            .map_err(|_| "Cannot update timeline")?;
        input("loop")?.set_checked(self.project().looping());
        if editor {
            node::<HtmlTextAreaElement>("editor")?.set_value(&entry.frame.text());
            input("duration")?.set_value(&entry.duration_ms.to_string());
            input("range-first")?.set_value(&(self.frame_range.start + 1).to_string());
            input("range-last")?.set_value(&self.frame_range.end.to_string());
        }
        for id in ["range-first", "range-last"] {
            input(id)?.set_max(&self.project().frames().len().to_string());
        }
        let range_label = format!(
            "Selected frames {} to {} ({} frame{})",
            self.frame_range.start + 1,
            self.frame_range.end,
            self.frame_range.len(),
            if self.frame_range.len() == 1 { "" } else { "s" },
        );
        let range_count = node::<Element>("range-count")?;
        if range_count.text_content().as_deref() != Some(range_label.as_str()) {
            range_count.set_text_content(Some(&range_label));
        }
        let busy = self.loading || self.camera.is_some() || self.recovery.locked;
        node::<Element>("play")?.set_text_content(Some(if self.playing {
            "Pause"
        } else {
            "Play"
        }));
        for id in [
            "generate",
            "convert",
            "copy",
            "download-text",
            "download-json",
            "download-html",
            "download-code",
            "apply",
            "discard",
            "editor",
            "duration",
            "add-frame",
            "duplicate",
            "range-first",
            "range-last",
            "select-range",
            "range-duration",
            "apply-range-duration",
            "flip-horizontal",
            "flip-vertical",
            "calligram",
            "apply-effect",
        ] {
            media::set_disabled(id, busy)?;
        }
        for (id, disabled) in [
            ("play", busy || self.project().frames().len() == 1),
            ("previous", busy),
            ("next", busy),
            (
                "delete-frame",
                self.frame_range.len() == self.project().frames().len() || busy,
            ),
            ("move-left", self.frame_range.start == 0 || busy),
            (
                "move-right",
                self.frame_range.end == self.project().frames().len() || busy,
            ),
            ("undo", self.undo.is_empty() || busy),
            ("redo", self.redo.is_empty() || busy),
        ] {
            media::set_disabled(id, disabled)?;
        }
        self.recovery.controls(busy || self.dirty)?;
        layer_panel::controls(self, busy, editor)?;
        keyframe_panel::controls(self, busy)?;
        media::controls(self)
    }
    fn update_frame(&mut self, frame: Frame, duration_ms: u32) -> Result<()> {
        let mut project = self.project().clone();
        project.replace_frame(self.selected, TimedFrame { frame, duration_ms })?;
        self.commit(project)?;
        self.display(true)
    }
}

#[wasm_bindgen(start)]
pub fn start() -> std::result::Result<(), JsValue> {
    let project = animation::generate("ghost", &SceneOptions::default())
        .map_err(|e| JsValue::from_str(&e))?;
    let reduced = web_sys::window()
        .expect("Browser window")
        .match_media("(prefers-reduced-motion: reduce)")?
        .is_some_and(|q| q.matches());
    let mut gen_bytes = [0u8; 8];
    if let Some(crypto) = web_sys::window().and_then(|w| w.crypto().ok()) {
        let _ = crypto.get_random_values_with_u8_array(&mut gen_bytes);
    }
    let project_generation = u64::from_le_bytes(gen_bytes);
    APP.with(|cell| {
        *cell.borrow_mut() = Some(App {
            layers: Layered::single(project),
            active: 0,
            selected: 0,
            frame_range: 0..1,
            playing: !reduced,
            elapsed: 0.0,
            last: now(),
            dirty: false,
            modified: false,
            loading: false,
            ticket: 0,
            font: None,
            tdf_fonts: Vec::new(),
            undo: vec![],
            redo: vec![],
            project_generation,
            lineage: 0,
            drawing: draw::Drawing::default(),
            camera: None,
            recovery: recovery::Recovery::default(),
            solo: layer_panel::Solo::Off,
        })
    });
    for id in [
        "generate",
        "convert",
        "play",
        "previous",
        "next",
        "apply",
        "discard",
        "add-frame",
        "duplicate",
        "delete-frame",
        "move-left",
        "move-right",
        "select-range",
        "apply-range-duration",
        "flip-horizontal",
        "flip-vertical",
        "calligram",
        "undo",
        "redo",
        "copy",
        "download-text",
        "download-json",
        "download-html",
        "download-code",
        "apply-effect",
    ] {
        listen(id, "click", move |_| report(action(id)))?;
    }
    for id in ["mode", "border", "border-style", "generator"] {
        listen(id, "change", move |_| report(fields()))?;
    }
    for id in [
        "range-first",
        "range-last",
        "range-duration",
        "editor",
        "duration",
    ] {
        listen(id, "focus", |_| {
            report(state(|app| {
                app.pause();
                app.display(false)
            }))
        })?;
    }
    draw::listen_all()?;
    fill_catalogues().map_err(|e| JsValue::from_str(&e))?;
    listen("art-search", "input", move |_| {
        report(input("art-search").and_then(|search| fill_art(&search.value())))
    })?;
    listen("timeline", "input", move |_| {
        report(state(|app| {
            app.clean()?;
            app.seek(number("timeline")?.min(app.project().frames().len() - 1));
            app.display(true)
        }))
    })?;
    listen("loop", "change", move |_| {
        report(state(|app| {
            app.clean()?;
            let mut project = app.project().clone();
            project.set_looping(checked("loop")?);
            app.commit(project)?;
            app.display(false)
        }))
    })?;
    for id in ["editor", "duration"] {
        listen(id, "input", move |_| {
            report(state(|app| {
                app.pause();
                if app.recovery.locked {
                    return Err("Wait for the recovery operation to finish.".into());
                }
                if !app.dirty {
                    status("Frame edits are not applied yet.", false);
                }
                app.dirty = true;
                app.display(false)
            }))
        })?;
    }
    for id in ["open-file", "font-file"] {
        listen(id, "change", move |_| begin_file(id))?;
    }
    listen("tdf-font", "change", move |_| report(select_tdf_font()))?;
    listen("preset", "change", move |_| report(apply_preset()))?;
    // Changing a setting by hand leaves the preset behind.
    for id in [
        "ramp",
        "dither",
        "edges",
        "edge-glyphs",
        "shapes",
        "gamma",
        "contrast",
    ] {
        listen(id, "input", move |_| {
            report(node::<HtmlSelectElement>("preset").map(|preset| preset.set_value("custom")))
        })?;
    }
    media::start()?;
    layer_panel::start()?;
    picker::start()?;
    keyframe_panel::start()?;
    live::start()?;
    let fonts = node::<Element>("font").map_err(|e| JsValue::from_str(&e))?;
    let uploaded = node::<Element>("custom-option").map_err(|e| JsValue::from_str(&e))?;
    for name in lettering::FONTS {
        let option = document().create_element("option")?;
        option.set_text_content(Some(name));
        fonts.insert_before(&option, Some(&uploaded))?;
    }
    let visibility = Closure::<dyn FnMut(Event)>::new(move |_| {
        if document().hidden() {
            report(state(|app| {
                app.pause();
                recovery::tick(app, true);
                app.display(false)
            }));
        }
    });
    document().add_event_listener_with_callback(
        "visibilitychange",
        visibility.as_ref().unchecked_ref(),
    )?;
    visibility.forget();
    if let Some(media) = web_sys::window()
        .expect("Browser window")
        .match_media("(prefers-reduced-motion: reduce)")?
    {
        let query = media.clone();
        let closure = Closure::<dyn FnMut(Event)>::new(move |_| {
            if query.matches() {
                report(state(|app| {
                    app.pause();
                    app.display(false)
                }));
            }
        });
        media.add_event_listener_with_callback("change", closure.as_ref().unchecked_ref())?;
        closure.forget();
    }
    let unload = Closure::<dyn FnMut(web_sys::BeforeUnloadEvent)>::new(
        move |event: web_sys::BeforeUnloadEvent| {
            let unsaved = APP.with(|cell| {
                cell.borrow()
                    .as_ref()
                    .is_some_and(|a| a.modified || a.dirty)
            });
            if unsaved {
                event.prevent_default();
                event.set_return_value("");
            }
        },
    );
    web_sys::window()
        .expect("Browser window")
        .add_event_listener_with_callback("beforeunload", unload.as_ref().unchecked_ref())?;
    unload.forget();
    let timer = Closure::<dyn FnMut()>::new(move || report(tick()));
    web_sys::window()
        .expect("Browser window")
        .set_interval_with_callback_and_timeout_and_arguments_0(
            timer.as_ref().unchecked_ref(),
            16,
        )?;
    timer.forget();
    report(fields());
    report(state(|app| app.display(true)));
    status(
        if reduced {
            "Ready. Reduced motion is enabled, so playback starts paused."
        } else {
            "Ready. Select and copy the artwork, or make something of your own."
        },
        false,
    );
    recovery::start()?;
    Ok(())
}
fn listen(
    id: &str,
    event: &str,
    callback: impl FnMut(Event) + 'static + std::panic::UnwindSafe,
) -> std::result::Result<(), JsValue> {
    let closure = Closure::<dyn FnMut(Event)>::new(callback);
    node::<Element>(id)
        .map_err(|e| JsValue::from_str(&e))?
        .add_event_listener_with_callback(event, closure.as_ref().unchecked_ref())?;
    // A fixed number of handlers live for the lifetime of this single-page app.
    closure.forget();
    Ok(())
}
fn fields() -> Result<()> {
    let mode = select("mode")?;
    let generator = select("generator")?;
    let pattern = mode == "generator" && generator == "pattern";
    for (id, visible) in [
        ("scene-fields", mode == "scene"),
        ("generator-fields", mode == "generator"),
        ("maze-fields", generator == "maze"),
        ("sky-fields", generator == "sky"),
        ("pattern-fields", generator == "pattern"),
        (
            "seed-fields",
            mode == "scene" || (mode == "generator" && !pattern),
        ),
        ("art-fields", mode == "art"),
        ("letter-fields", mode == "letters"),
        (
            "text-fields",
            mode == "letters" || mode == "scene" || pattern,
        ),
    ] {
        let element = node::<Element>(id)?;
        if visible {
            element
                .remove_attribute("hidden")
                .map_err(|_| "Cannot show settings")?;
        } else {
            element
                .set_attribute("hidden", "")
                .map_err(|_| "Cannot hide settings")?;
        }
    }
    // The style applies only to a border, and the title only to one that is not a box design;
    // disabling them keeps their values and leaves the Tab order.
    node::<HtmlSelectElement>("border-style")?.set_disabled(!checked("border")?);
    let design = boxes::design(&select("border-style")?).is_ok();
    node::<HtmlInputElement>("border-title")?.set_disabled(!checked("border")? || design);
    Ok(())
}
fn generate(app: &mut App) -> Result<()> {
    app.clean()?;
    let width = number("width")?;
    let height = number("height")?;
    let seed = || u32::try_from(number("seed")?).map_err(|_| "Seed is too large".to_string());
    let mut project = match select("mode")?.as_str() {
        "scene" => animation::generate(
            &select("scene")?,
            &SceneOptions {
                width,
                height,
                frames: number("frames")?,
                fps: u32::try_from(number("fps")?).map_err(|_| "FPS is too large")?,
                seed: seed()?,
                text: text("message")?,
            },
        )?,
        "art" => {
            let name = select("art-name")?;
            if name.is_empty() {
                return Err("No artwork matches the search. Clear it to see every piece.".into());
            }
            Animation::still(art::template(&name)?)
        }
        "letters" => {
            let font = select("font")?;
            let custom = if font == "custom" {
                Some(app.font.as_deref().ok_or("Choose a font file first")?)
            } else {
                None
            };
            let layout = |id| -> Result<lettering::Layout> {
                Ok(match select(id)?.as_str() {
                    "full" => lettering::Layout::Full,
                    "fitted" => lettering::Layout::Fitted,
                    "smush" => lettering::Layout::Smush,
                    _ => lettering::Layout::Default,
                })
            };
            let wrap = input("wrap")?.value();
            let options = lettering::Options {
                alignment: match select("align")?.as_str() {
                    "left" => lettering::Alignment::Left,
                    "right" => lettering::Alignment::Right,
                    _ => lettering::Alignment::Center,
                },
                width: Some(width),
                wrap: if wrap.is_empty() {
                    None
                } else {
                    Some(
                        wrap.parse()
                            .map_err(|_| "Wrap width must be a whole number")?,
                    )
                },
                horizontal: layout("horizontal")?,
                vertical: layout("vertical")?,
            };
            Animation::still(lettering::render_with(
                &text("message")?,
                &font,
                custom,
                &options,
            )?)
        }
        "generator" => Animation::still(match select("generator")?.as_str() {
            "maze" => generator::maze(
                width,
                height,
                seed()?,
                &generator::MazeOptions {
                    algorithm: match select("maze-algorithm")?.as_str() {
                        "prim" => generator::Algorithm::Prim,
                        "wilson" => generator::Algorithm::Wilson,
                        "sidewinder" => generator::Algorithm::Sidewinder,
                        _ => generator::Algorithm::DepthFirst,
                    },
                    style: match select("maze-style")?.as_str() {
                        "lines" => generator::MazeStyle::Lines,
                        _ => generator::MazeStyle::Hash,
                    },
                    solution: checked("maze-solution")?,
                },
            )?,
            "sky" => generator::sky(
                width,
                height,
                seed()?,
                &generator::SkyOptions {
                    stars: number("sky-stars")?,
                    big_stars: number("sky-big-stars")?,
                    moons: number("sky-moons")?,
                    phase: match select("sky-phase")?.as_str() {
                        "waxing" => generator::Phase::Waxing,
                        "waning" => generator::Phase::Waning,
                        "random" => generator::Phase::Random,
                        _ => generator::Phase::Full,
                    },
                    asteroids: number("sky-asteroids")?,
                },
            )?,
            _ => generator::pattern(width, height, &select("pattern")?, &text("message")?)?,
        }),
        "blank" => Animation::still(Frame::blank(width, height)?),
        _ => return Err("Choose a valid artwork source".into()),
    };
    if checked("border")? {
        // The 4 styles, then the box designs.
        let chosen = select("border-style")?;
        let style = match chosen.as_str() {
            "plain" => Some(BorderStyle::Plain),
            "rounded" => Some(BorderStyle::Rounded),
            "dotted" => Some(BorderStyle::Dotted),
            "heavy" => Some(BorderStyle::Heavy),
            _ => None,
        };
        let design = match style {
            Some(_) => None,
            None => Some(boxes::design(&chosen)?),
        };
        let title = node::<HtmlInputElement>("border-title")?.value();
        project = Animation::new(
            project
                .frames()
                .iter()
                .map(|f| {
                    Ok(TimedFrame {
                        frame: match &design {
                            Some(design) => design.draw(&f.frame)?,
                            None if title.is_empty() => {
                                f.frame.border_with(style.unwrap_or(BorderStyle::Plain))?
                            }
                            None => f.frame.panel(style.unwrap_or(BorderStyle::Plain), &title)?,
                        },
                        duration_ms: f.duration_ms,
                    })
                })
                .collect::<Result<Vec<_>>>()?,
            project.looping(),
        )?;
    }
    app.commit(project)?;
    app.seek(0);
    app.display(true)?;
    status(
        "Artwork generated. Save the project to keep every frame.",
        false,
    );
    Ok(())
}
fn action(id: &str) -> Result<()> {
    if id == "convert" {
        begin_file("media-file");
        return Ok(());
    }
    if id == "copy" {
        let content = state(|app| {
            app.clean()?;
            Ok(app.layers.frame(app.selected).text())
        })?;
        copy_text(content, "Frame copied as ASCII text.");
        return Ok(());
    }
    state(|app| {
        if id == "discard" {
            if app.recovery.locked {
                return Err("Wait for the recovery operation to finish.".into());
            }
            app.dirty = false;
            app.display(true)?;
            status("Frame edits discarded.", false);
            return Ok(());
        }
        if id == "apply" {
            if app.recovery.locked {
                return Err("Wait for the recovery operation to finish.".into());
            }
            if app.loading {
                return Err("Wait for the file to finish loading.".into());
            }
            let mut canvas = Canvas::new(app.project().width(), app.project().height())?;
            let draft = text("editor")?;
            if !draft.is_empty() {
                let edited = Frame::from_text_padded(&draft)?;
                if edited.width() > app.project().width()
                    || edited.height() > app.project().height()
                {
                    return Err("Edited text extends beyond the project dimensions.".into());
                }
                canvas.overlay(&edited, 0, 0, false)?;
            }
            let duration =
                u32::try_from(number("duration")?).map_err(|_| "Duration is too large")?;
            app.update_frame(canvas.finish(), duration)?;
            status("Frame edits applied.", false);
            return Ok(());
        }
        app.clean()?;
        app.drawing_cancel();
        match id {
            "generate" => return generate(app),
            "play" => {
                if app.playing {
                    app.pause();
                } else {
                    if !app.project().looping() && app.elapsed >= app.project().duration_ms() as f64
                    {
                        let range = app.frame_range.clone();
                        app.seek(0);
                        app.frame_range = range;
                    }
                    app.last = now();
                    app.playing = true;
                }
            }
            "previous" | "next" => {
                let count = app.project().frames().len();
                let index = if id == "next" {
                    (app.selected + 1) % count
                } else {
                    (app.selected + count - 1) % count
                };
                app.seek(index);
            }
            "undo" | "redo" => {
                app.pause();
                let previous = if id == "undo" {
                    app.undo.pop()
                } else {
                    app.redo.pop()
                }
                .ok_or("No history is available")?;
                let mut layers = previous.layers;
                // Within one project, an id given out and undone is not given out again.
                if previous.lineage == app.lineage {
                    layers.raise_next_element(app.layers.next_element());
                }
                let current = Snapshot {
                    layers: std::mem::replace(&mut app.layers, layers),
                    lineage: std::mem::replace(&mut app.lineage, previous.lineage),
                    active: std::mem::replace(&mut app.active, previous.active),
                    selected: app.selected,
                    frame_range: app.frame_range.clone(),
                };
                if id == "undo" {
                    app.redo.push(current);
                } else {
                    app.undo.push(current);
                }
                app.limit_history();
                app.project_generation = app.project_generation.wrapping_add(1);
                app.seek(previous.selected);
                app.frame_range = previous.frame_range;
                app.modified = true;
                app.recovery.changed();
            }
            "select-range" => {
                let first = number("range-first")?;
                let last = number("range-last")?;
                if first == 0 || first > last || last > app.project().frames().len() {
                    return Err(
                        "Choose a frame range with 1 <= first <= last <= frame count".into(),
                    );
                }
                let range = first - 1..last;
                app.seek(app.selected.clamp(range.start, range.end - 1));
                app.frame_range = range;
            }
            "apply-range-duration" => {
                let duration = u32::try_from(number("range-duration")?)
                    .map_err(|_| "Frame duration is too large")?;
                let mut project = app.project().clone();
                project.set_frame_durations(app.frame_range.clone(), duration)?;
                if project != *app.project() {
                    app.commit(project)?;
                }
                status("Selected frame durations applied.", false);
            }
            "add-frame" | "duplicate" | "delete-frame" | "move-left" | "move-right" => {
                let range = app.frame_range.clone();
                let at = app.selected;
                let offset = at.saturating_sub(range.start).min(range.len() - 1);
                let (selected, new_range) = match id {
                    "add-frame" => {
                        let duration_ms = app.project().frames()[at].duration_ms;
                        app.restructure(|layers| layers.insert_blank_frame(at + 1, duration_ms))?;
                        (at + 1, at + 1..at + 2)
                    }
                    "duplicate" => {
                        app.restructure(|layers| layers.duplicate_frames(range.clone()))?;
                        (range.end + offset, range.end..range.end + range.len())
                    }
                    "delete-frame" => {
                        app.restructure(|layers| layers.remove_frames(range.clone()))?;
                        let selected = range.start.min(app.project().frames().len() - 1);
                        (selected, selected..selected + 1)
                    }
                    _ => {
                        let destination = if id == "move-left" {
                            range
                                .start
                                .checked_sub(1)
                                .ok_or("Already the first frame range")?
                        } else {
                            range.start + 1
                        };
                        app.restructure(|layers| layers.move_frames(range.clone(), destination))?;
                        (destination + offset, destination..destination + range.len())
                    }
                };
                app.seek(selected);
                app.frame_range = new_range;
            }
            "flip-horizontal" | "flip-vertical" => {
                let entry = &app.project().frames()[app.selected];
                let frame = match (id, checked("mirror-glyphs")?) {
                    ("flip-horizontal", true) => entry.frame.mirror_horizontal(),
                    ("flip-horizontal", false) => entry.frame.flip_horizontal(),
                    (_, true) => entry.frame.mirror_vertical(),
                    (_, false) => entry.frame.flip_vertical(),
                };
                app.update_frame(frame, entry.duration_ms)?;
            }
            "calligram" => {
                let entry = &app.project().frames()[app.selected];
                let frame = entry
                    .frame
                    .calligram(&text("calligram-text")?.replace('\n', " "))?;
                app.update_frame(frame, entry.duration_ms)?;
            }
            "download-text" => download(
                &(app.layers.frame(app.selected).text() + "\n"),
                "frame.txt",
                "text/plain;charset=utf-8",
            )?,
            "download-json" => {
                download(
                    &app.layers.to_json(),
                    "artwork.ascii.json",
                    "application/json",
                )?;
                status(
                    "Project download requested. Check the saved file before closing this page.",
                    false,
                );
            }
            "download-html" => download(
                &export::html(&app.layers.flatten()),
                "artwork.html",
                "text/html;charset=utf-8",
            )?,
            "download-code" => {
                let project = app.layers.flatten();
                let (code, name) = match select("code-format")?.as_str() {
                    "react" => (export::react(&project), "artwork-react.js"),
                    "ink" => (export::ink(&project), "artwork-ink.js"),
                    "opentui" => (export::opentui(&project), "artwork-opentui.js"),
                    "bubbletea" => (export::bubbletea(&project), "artwork.go"),
                    "python" => (export::python(&project), "artwork.py"),
                    "ruby" => (export::ruby(&project), "artwork.rb"),
                    "csharp" => (export::csharp(&project), "artwork.cs"),
                    _ => return Err("Unknown code format".into()),
                };
                let mime = match name.rsplit_once('.').map(|(_, extension)| extension) {
                    Some("go") => "text/x-go;charset=utf-8",
                    Some("py") => "text/x-python;charset=utf-8",
                    Some("rb") => "text/x-ruby;charset=utf-8",
                    Some("cs") => "text/x-csharp;charset=utf-8",
                    _ => "text/javascript;charset=utf-8",
                };
                download(&code, name, mime)?;
            }
            "apply-effect" => apply_effect(app)?,
            _ => return Err("Unknown editor action".into()),
        }
        app.display(true)
    })
}
fn copy_text(content: String, done: &'static str) {
    spawn_local(async move {
        let promise = web_sys::window()
            .expect("Browser window")
            .navigator()
            .clipboard()
            .write_text(&content);
        if JsFuture::from(promise).await.is_ok() {
            status(done, false);
        } else {
            status(
                "Copy was blocked. Select the artwork and copy it with your keyboard.",
                true,
            );
        }
    });
}
fn apply_effect(app: &mut App) -> Result<()> {
    let source = app.project().frames()[app.selected].frame.clone();
    let options = EffectOptions {
        duration_ms: u32::try_from(number("effect-duration")?)
            .map_err(|_| "Duration is too large")?,
        fps: u32::try_from(number("effect-fps")?).map_err(|_| "FPS is too large")?,
        seed: u32::try_from(number("effect-seed")?).map_err(|_| "Seed is too large")?,
        reverse: checked("effect-reverse")?,
    };
    let project = effects::apply(&select("effect")?, &source, &options)?;
    let count = project.frames().len();
    app.commit(project)?;
    app.seek(0);
    status(
        &format!("Effect applied: {count} frames from the selected frame. Press Play to watch."),
        false,
    );
    Ok(())
}
fn element(tag: &str, text: &str) -> Result<Element> {
    let element = document()
        .create_element(tag)
        .map_err(|_| "Cannot create a list entry")?;
    element.set_text_content(Some(text));
    Ok(element)
}
fn fill_catalogues() -> Result<()> {
    for (id, names) in [("scene", animation::SCENES), ("effect", effects::EFFECTS)] {
        let list = node::<Element>(id)?;
        for name in names {
            let option = element("option", name)?;
            list.append_child(&option)
                .map_err(|_| "Cannot list scenes and effects")?;
        }
    }
    let headers = node::<Element>("mermaid-headers")?;
    let names = crate::diagram::mermaid_families().flat_map(|(_, names)| names);
    for name in names {
        let separator = if headers.has_child_nodes() { ", " } else { "" };
        let code = element("code", name)?;
        headers
            .append_with_str_1(separator)
            .and_then(|()| headers.append_with_node_1(&code))
            .map_err(|_| "Cannot list Mermaid headers")?;
    }
    fill_art("")
}
/// Rebuild the artwork list, grouped by category, from the pieces matching `query`.
fn fill_art(query: &str) -> Result<()> {
    let list = node::<HtmlSelectElement>("art-name")?;
    let previous = list.value();
    list.set_text_content(None);
    for category in art::CATEGORIES {
        let group = element("optgroup", "")?;
        let label = category[..1].to_ascii_uppercase() + &category[1..];
        group
            .set_attribute("label", &label)
            .map_err(|_| "Cannot group artwork")?;
        for piece in art::search(query).filter(|p| p.category == *category) {
            let option = element("option", piece.name)?;
            group
                .append_child(&option)
                .map_err(|_| "Cannot list artwork")?;
        }
        if group.has_child_nodes() {
            list.append_child(&group)
                .map_err(|_| "Cannot list artwork")?;
        }
    }
    if art::piece(&previous).is_some_and(|p| p.matches(query)) {
        list.set_value(&previous);
    }
    let count = art::search(query).count();
    node::<Element>("art-matches")?.set_text_content(Some(&if count == 0 {
        "No artwork matches. Try a tag such as bird, sea or frame.".to_string()
    } else {
        format!("{count} of {} pieces", art::CATALOGUE.len())
    }));
    Ok(())
}
fn tick() -> Result<()> {
    state(|app| {
        recovery::tick(app, false);
        if !app.playing || document().hidden() {
            return Ok(());
        }
        let time = now();
        app.elapsed += (time - app.last).max(0.0);
        app.last = time;
        let index = app.project().frame_at(app.elapsed as u64);
        let stopped = !app.project().looping() && app.elapsed >= app.project().duration_ms() as f64;
        if stopped {
            app.pause();
        }
        if index != app.selected || stopped {
            if index != app.selected {
                app.reset_drawing();
            }
            app.selected = index;
            app.display(true)?;
        }
        Ok(())
    })
}
fn begin_file(id: &'static str) {
    let prepare = state(|app| {
        if app.recovery.locked {
            return Err("Wait for the recovery operation to finish before opening a file.".into());
        }
        // A newly selected file supersedes any earlier asynchronous read.
        if app.dirty {
            return Err("Apply or discard frame edits before opening a file.".into());
        }
        if app.camera.is_some() {
            return Err("Turn the camera off before opening a file.".into());
        }
        let file = input(id)?
            .files()
            .and_then(|files| files.get(0))
            .ok_or("Choose a file first")?;
        let limit = if id == "font-file" {
            1024 * 1024
        } else {
            MAX_INPUT_BYTES
        };
        if file.size() > limit as f64 {
            return Err(format!(
                "File exceeds the {} MiB input limit",
                limit / (1024 * 1024)
            ));
        }
        let options = if id == "media-file" {
            Some(conversion()?)
        } else {
            None
        };
        let ticket = media::begin(app, "Reading the file locally...")?;
        Ok((file, ticket, options))
    });
    let (file, ticket, options) = match prepare {
        Ok(value) => value,
        Err(error) => {
            status(&error, true);
            return;
        }
    };
    spawn_local(async move {
        let read = JsFuture::from(file.array_buffer())
            .await
            .map_err(|_| "The selected file could not be read".to_string());
        let result = state(|app| {
            if ticket != app.ticket {
                return Ok(());
            }
            app.loading = false;
            let bytes = Uint8Array::new(&read?).to_vec();
            if bytes.len() > MAX_INPUT_BYTES {
                return Err("File exceeds 16 MiB".into());
            }
            if id == "font-file" {
                let message = load_font_bytes(app, bytes)?;
                status(&message, false);
            } else {
                if let Some(options) = options {
                    let name = file.name();
                    let lower = name.to_ascii_lowercase();
                    let art = if lower.ends_with(".stl") || lower.ends_with(".obj") {
                        if options.glyphs == Glyphs::Shapes {
                            return Err("Shape matching applies to pictures; a 3D model is \
                                        shaded with a ramp"
                                .into());
                        }
                        // A model turns once over 36 frames at 12 per second; without a
                        // fixed height, the rows follow the cell aspect, as a round shape's do.
                        let render = &options.render;
                        let height = render.height.unwrap_or_else(|| {
                            ((render.width as f64 * render.cell_aspect).ceil() as usize).max(1)
                        });
                        let settings = model::ModelOptions {
                            width: render.width,
                            height,
                            ramp: render.ramp.clone(),
                            ..Default::default()
                        };
                        model::render(&model::read(&name, &bytes)?, &settings)?
                    } else {
                        decode_media_as(&bytes, &options.render, options.glyphs)?
                    };
                    // Opening a file or picture replaces every layer.
                    app.open_project(Layered::single(art))?;
                } else {
                    let name = file.name();
                    let project = if checked("open-bin")? {
                        Layered::single(Animation::still(ansi::read_bin(&bytes)?))
                    } else if name.to_ascii_lowercase().ends_with(".bin") {
                        return Err("To open a .bin file, tick Read the file as BIN art".into());
                    } else if name.to_ascii_lowercase().ends_with(".xp") {
                        rexpaint::read(&bytes)?
                    } else if ansi::is_ansi_name(&name) {
                        Layered::single(Animation::still(ansi::read(&name, &bytes)?))
                    } else {
                        let text = String::from_utf8(bytes)
                            .map_err(|_| "Text must contain printable ASCII")?;
                        if name.to_ascii_lowercase().ends_with(".json") {
                            Layered::from_json(&text)?
                        } else {
                            Layered::single(Animation::still(Frame::from_text_padded(
                                &text.replace("\r\n", "\n"),
                            )?))
                        }
                    };
                    app.open_project(project)?;
                }
                status(
                    "File opened as ASCII text. Save JSON to retain every frame.",
                    false,
                );
            }
            app.display(true)
        });
        if let Err(error) = result {
            status(&error, true);
            report(state(|app| app.display(false)));
        }
    });
}
/// Fill the conversion settings from the chosen preset. Inversion stays as it is: that suits
/// the page the text will sit on, not the picture.
fn apply_preset() -> Result<()> {
    let (ramp, dither, lines, contrast) = match select("preset")?.as_str() {
        "standard" => (RAMPS[0].1, false, false, "1"),
        "photo" => (RAMPS[1].1, true, false, "1"),
        "line-art" => (RAMPS[0].1, false, true, "1"),
        "poster" => (RAMPS[2].1, false, false, "1.5"),
        "custom" => return Ok(()),
        _ => return Err("Unknown conversion preset".into()),
    };
    input("ramp")?.set_value(ramp);
    input("dither")?.set_checked(dither);
    input("edges")?.set_checked(lines);
    input("edge-glyphs")?.set_checked(lines);
    input("shapes")?.set_checked(false);
    input("gamma")?.set_value("1");
    input("contrast")?.set_value(contrast);
    status(
        "Preset applied. Convert a file, video or camera to use it.",
        false,
    );
    Ok(())
}
/// Conversion settings: the render options and how each cell's character is chosen.
struct Conversion {
    render: RenderOptions,
    glyphs: Glyphs,
}
/// Validated conversion settings shared by image, video and camera input.
fn conversion() -> Result<Conversion> {
    let options = RenderOptions {
        width: number("width")?,
        height: if checked("auto-height")? {
            None
        } else {
            Some(number("height")?)
        },
        ramp: input("ramp")?.value(),
        invert: checked("invert")?,
        dither: checked("dither")?,
        edges: checked("edges")?,
        edge_glyphs: checked("edge-glyphs")?,
        gamma: decimal("gamma")?,
        contrast: decimal("contrast")?,
        ..RenderOptions::default()
    };
    options.validate()?;
    Ok(Conversion {
        render: options,
        glyphs: if checked("shapes")? {
            Glyphs::Shapes
        } else {
            Glyphs::Ramp
        },
    })
}
fn download(content: &str, name: &str, mime: &str) -> Result<()> {
    let parts = Array::new();
    parts.push(&JsValue::from_str(content));
    let options = web_sys::BlobPropertyBag::new();
    options.set_type(mime);
    let blob = web_sys::Blob::new_with_str_sequence_and_options(&parts, &options)
        .map_err(|_| "Cannot create download")?;
    let url = web_sys::Url::create_object_url_with_blob(&blob)
        .map_err(|_| "Cannot create download URL")?;
    let anchor: HtmlAnchorElement = document()
        .create_element("a")
        .map_err(|_| "Cannot create download link")?
        .dyn_into()
        .map_err(|_| "Cannot create download link")?;
    anchor.set_href(&url);
    anchor.set_download(name);
    document()
        .body()
        .ok_or("Document body is missing")?
        .append_child(&anchor)
        .map_err(|_| "Cannot attach download")?;
    anchor.click();
    anchor.remove();
    let revoke = Closure::once_into_js(move || {
        let _ = web_sys::Url::revoke_object_url(&url);
    });
    web_sys::window()
        .expect("Browser window")
        .set_timeout_with_callback_and_timeout_and_arguments_0(revoke.unchecked_ref(), 1000)
        .map_err(|_| "Cannot schedule download cleanup")?;
    Ok(())
}

fn select_tdf_font() -> Result<()> {
    state(|app| {
        let index: usize = select("tdf-font")?
            .parse()
            .map_err(|_| "Invalid TheDraw font index")?;
        let flf = app
            .tdf_fonts
            .get(index)
            .ok_or("Selected TheDraw font is not loaded")?
            .to_flf();
        lettering::validate_font(&flf)?;
        app.font = Some(flf);
        node::<HtmlSelectElement>("font")?.set_value("custom");
        status(
            "TheDraw font selected. Generate lettering to use it.",
            false,
        );
        Ok(())
    })
}

fn populate_tdf_selector(fonts: &[thedraw::Font]) -> Result<()> {
    let tdf_fields = node::<Element>("tdf-fields")?;
    let tdf_select = node::<Element>("tdf-font")?;
    tdf_select.set_text_content(None);
    if fonts.len() > 1 {
        for (index, font) in fonts.iter().enumerate() {
            let label = if font.name.is_empty() {
                format!("Font {}", index + 1)
            } else {
                format!("{}: {}", index + 1, font.name)
            };
            let option = element("option", &label)?;
            option
                .set_attribute("value", &index.to_string())
                .map_err(|_| "Cannot set TheDraw font index")?;
            tdf_select
                .append_child(&option)
                .map_err(|_| "Cannot add TheDraw font option")?;
        }
        tdf_fields
            .remove_attribute("hidden")
            .map_err(|_| "Cannot show TheDraw font list")?;
    } else {
        tdf_fields
            .set_attribute("hidden", "")
            .map_err(|_| "Cannot hide TheDraw font list")?;
    }
    Ok(())
}

fn load_font_bytes(app: &mut App, bytes: Vec<u8>) -> Result<String> {
    let (flf, bundle, message) = if thedraw::is_tdf(&bytes) {
        let fonts = thedraw::parse(&bytes)?;
        let first = fonts[0].to_flf();
        lettering::validate_font(&first)?;
        populate_tdf_selector(&fonts)?;
        if fonts.len() > 1 {
            let msg = format!(
                "TheDraw bundle loaded ({} fonts). Pick one and generate lettering.",
                fonts.len()
            );
            (first, fonts, msg)
        } else {
            (
                first,
                Vec::new(),
                "TheDraw font loaded. Generate lettering to use it.".to_string(),
            )
        }
    } else {
        let contents = String::from_utf8(bytes)
            .map_err(|_| "Font must be plain UTF-8 .flf/.tlf text or a TheDraw .tdf file")?;
        lettering::validate_font(&contents)?;
        populate_tdf_selector(&[])?;
        (
            contents,
            Vec::new(),
            "Font loaded. Generate lettering to use it.".to_string(),
        )
    };
    app.font = Some(flf);
    app.tdf_fonts = bundle;
    node::<Element>("custom-option")?
        .remove_attribute("disabled")
        .map_err(|_| "Cannot enable font")?;
    node::<HtmlSelectElement>("font")?.set_value("custom");
    Ok(message)
}
