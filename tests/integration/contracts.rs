// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use apollinaire_ascii::{
    Animation, BorderStyle, Canvas, EffectOptions, Frame, MAX_FRAMES, RenderOptions, SceneOptions,
    TimedFrame, animation, art, decode_media, effects, export, lettering, render_image,
};
use image::{DynamicImage, Rgba, RgbaImage};
use lettering::Alignment;

use crate::common;

fn ascii(frame: &Frame) {
    assert_eq!(frame.cells().len(), frame.width() * frame.height());
    assert!(frame.cells().iter().all(|b| (32..=126).contains(b)));
    assert!(
        frame
            .text()
            .bytes()
            .all(|b| b == b'\n' || (32..=126).contains(&b))
    );
}
fn timed(text: &str, ms: u32) -> TimedFrame {
    TimedFrame {
        frame: Frame::from_text(text).unwrap(),
        duration_ms: ms,
    }
}

#[test]
fn frame_refuses_every_control_and_non_ascii_byte() {
    for byte in 0..=255u8 {
        assert_eq!(
            Frame::new(1, 1, vec![byte]).is_ok(),
            (32..=126).contains(&byte),
            "byte {byte}"
        );
    }
    for input in [
        "",
        "a\tb",
        "a\rb",
        "a\r\nb",
        "a\u{1b}[31m",
        "café",
        "██",
        "👻",
        "aa\nb",
    ] {
        assert!(Frame::from_text(input).is_err(), "{input:?}");
    }
    assert!(Frame::new(usize::MAX, 2, vec![]).is_err());
    assert!(Frame::blank(0, 1).is_err());
    assert!(Frame::new(2, 2, vec![b' '; 3]).is_err());
}
#[test]
fn round_trips_preserve_whitespace_and_rectangular_shape() {
    for width in 1..20 {
        for height in 1..12 {
            let cells = (0..width * height)
                .map(|i| 32 + ((i * 37 + height) % 95) as u8)
                .collect();
            let frame = Frame::new(width, height, cells).unwrap();
            assert_eq!(Frame::from_text(&frame.text()).unwrap(), frame);
            assert_eq!(Frame::from_text(&(frame.text() + "\n")).unwrap(), frame);
            ascii(&frame);
        }
    }
    let padded = Frame::from_text_padded("a\nbbb\n").unwrap();
    assert_eq!(padded.text(), "a  \nbbb");
    assert_eq!(Frame::from_text("  \n  ").unwrap().text(), "  \n  ");
}
#[test]
fn frame_transforms_and_clipped_composition() {
    let frame = Frame::from_text("abc\ndef").unwrap();
    assert_eq!(frame.flip_horizontal().text(), "cba\nfed");
    assert_eq!(frame.flip_vertical().text(), "def\nabc");
    assert_eq!(frame.crop(1, 0, 2, 2).unwrap().text(), "bc\nef");
    assert!(frame.crop(usize::MAX, 0, 1, 1).is_err());
    assert_eq!(frame.border().unwrap().text(), "+---+\n|abc|\n|def|\n+---+");
    for (style, expected) in [
        (BorderStyle::Plain, "+---+\n|abc|\n|def|\n+---+"),
        (BorderStyle::Rounded, ".---.\n|abc|\n|def|\n'---'"),
        (BorderStyle::Dotted, ".....\n:abc:\n:def:\n:...:"),
        (BorderStyle::Heavy, "#===#\n#abc#\n#def#\n#===#"),
    ] {
        assert_eq!(
            frame.border_with(style).unwrap().text(),
            expected,
            "{style:?}"
        );
    }
    let mut canvas = Canvas::from_frame(&frame);
    canvas
        .overlay(&Frame::from_text(" X").unwrap(), 0, 0, true)
        .unwrap();
    assert_eq!(canvas.finish().text(), "aXc\ndef");
    let mut canvas = Canvas::new(3, 3).unwrap();
    canvas.line((-1, -1), (3, 3), b'#').unwrap();
    assert_eq!(canvas.finish().text(), "#  \n # \n  #");
    let mut canvas = Canvas::new(3, 3).unwrap();
    assert!(canvas.set(-1, -1, 0).is_err());
    assert!(canvas.line((i32::MIN, 0), (i32::MAX, 0), b'#').is_err());
    assert!(canvas.rectangle(i32::MAX, 0, 2, 2, b'#').is_err());
}
#[test]
fn directional_mirrors_reflect_pairs_and_preserve_literal_flips() {
    let frame = Frame::from_text("/([{< v\\").unwrap();
    assert_eq!(frame.flip_horizontal().text(), "\\v <{[(".to_string() + "/");
    assert_eq!(frame.mirror_horizontal().text(), "/v >}])\\");
    let frame = Frame::from_text("/^\nv\\").unwrap();
    assert_eq!(frame.flip_vertical().text(), "v\\\n/^");
    assert_eq!(frame.mirror_vertical().text(), "^/\n\\v");
    // Looking-glass fixtures keep every printable glyph, including significant spaces.
    for width in [1, 5, 19, 95] {
        let frame = Frame::new(
            width,
            2,
            (0..width * 2).map(|i| 32 + (i % 95) as u8).collect(),
        )
        .unwrap();
        for reflected in [frame.mirror_horizontal(), frame.mirror_vertical()] {
            assert_eq!(
                (reflected.width(), reflected.height()),
                (frame.width(), frame.height())
            );
            ascii(&reflected);
        }
        assert_eq!(frame.mirror_horizontal().mirror_horizontal(), frame);
        assert_eq!(frame.mirror_vertical().mirror_vertical(), frame);
    }
}

#[test]
fn rotation_turns_cells_lines_and_optionally_arrowheads() {
    // 3 by 2: a quarter turn makes it 2 by 3, and 4 quarter turns give it back.
    let frame = Frame::from_text("-/<\n|\\^").unwrap();
    let once = frame.rotate(1, false).unwrap();
    assert_eq!(once.text(), "-|\n/\\\n^<");
    assert_eq!(frame.rotate(1, true).unwrap().text(), "-|\n/\\\n>^");
    assert_eq!(frame.rotate(2, false).unwrap().text(), "^\\|\n</-");
    assert_eq!(frame.rotate(2, true).unwrap().text(), "v\\|\n>/-");
    assert_eq!(
        frame.rotate(3, true).unwrap(),
        frame.rotate(1, true).unwrap().rotate(2, true).unwrap()
    );
    assert_eq!(frame.rotate(0, true).unwrap(), frame);
    assert_eq!(frame.rotate(4, true).unwrap(), frame);
    let mut turned = frame.clone();
    for _ in 0..4 {
        turned = turned.rotate(1, true).unwrap();
    }
    assert_eq!(turned, frame);
    // Letters and other glyphs stay as they are; every byte stays printable.
    let all = Frame::new(19, 5, (32..=126).collect()).unwrap();
    for turns in 0..4 {
        let turned = all.rotate(turns, true).unwrap();
        ascii(&turned);
        let letters = |f: &Frame| {
            f.cells()
                .iter()
                .filter(|c| c.is_ascii_alphanumeric())
                .count()
        };
        assert_eq!(letters(&turned), 62);
    }
    // A turn that would pass the 256-row limit is refused.
    let wide = Frame::blank(300, 2).unwrap();
    assert!(wide.rotate(1, false).is_err());
    assert_eq!(wide.rotate(2, false).unwrap().width(), 300);
}

#[test]
fn animation_clock_uses_per_frame_durations_and_loop_policy() {
    let mut project = Animation::new(vec![timed("a", 10), timed("b", 30)], true).unwrap();
    for (time, index) in [
        (0, 0),
        (9, 0),
        (10, 1),
        (39, 1),
        (40, 0),
        (50, 1),
        (u64::MAX, 1),
    ] {
        assert_eq!(project.frame_at(time), index);
    }
    project.set_looping(false);
    assert_eq!(project.frame_at(40), 1);
    assert_eq!(project.frame_at(u64::MAX), 1);
    let original = project.clone();
    assert!(project.replace_frame(0, timed("x", 0)).is_err());
    assert_eq!(project, original);
    project.insert_frame(1, timed("c", 20)).unwrap();
    project.swap_frames(0, 2).unwrap();
    assert_eq!(project.frames()[0].frame.text(), "b");
    project.remove_frame(1).unwrap();
    assert!(project.remove_frame(9).is_err());
}

#[test]
fn single_frame_edits_preserve_the_project_when_rejected() {
    let mut project = Animation::still(Frame::from_text("A").unwrap());
    let original = project.clone();
    assert!(project.remove_frame(0).is_err());
    assert!(project.replace_frame(1, timed("B", 10)).is_err());
    assert!(project.insert_frame(2, timed("B", 10)).is_err());
    assert!(project.swap_frames(0, 1).is_err());
    assert_eq!(project, original);

    project.replace_frame(0, timed("B", 25)).unwrap();
    assert_eq!(project.frames(), &[timed("B", 25)]);
    assert_eq!(project.duration_ms(), 25);
    assert_eq!(project.frame_at(u64::MAX), 0);
}

#[test]
fn project_validation_enforces_all_budgets() {
    assert!(Animation::new(vec![], true).is_err());
    assert!(Animation::new(vec![timed("x", 9)], true).is_err());
    assert!(Animation::new(vec![timed("x", 60_001)], true).is_err());
    assert!(Animation::new(vec![timed("x", 10), timed("xx", 10)], true).is_err());
    assert!(Animation::new(vec![timed("x", 10); MAX_FRAMES + 1], true).is_err());
    assert!(Animation::new(vec![timed("x", 60_000); 61], true).is_err());
    let big = TimedFrame {
        frame: Frame::blank(512, 256).unwrap(),
        duration_ms: 10,
    };
    assert!(Animation::new(vec![big; 62], true).is_err());
    let project = Animation::new(vec![timed("a ", 10), timed(" b", 20)], true).unwrap();
    assert_eq!(Animation::from_json(&project.to_json()).unwrap(), project);
    let mut value: serde_json::Value = serde_json::from_str(&project.to_json()).unwrap();
    for key in ["width", "height", "version", "frames", "loop", "format"] {
        let mut bad = value.clone();
        bad.as_object_mut().unwrap().remove(key);
        assert!(Animation::from_json(&bad.to_string()).is_err(), "{key}");
    }
    value["frames"][0]["text"] = serde_json::json!("é");
    assert!(Animation::from_json(&value.to_string()).is_err());
    value["frames"][0]["text"] = serde_json::json!("a ");
    value["unexpected"] = serde_json::json!(true);
    assert!(Animation::from_json(&value.to_string()).is_err());
}

#[test]
fn project_json_rejects_invalid_shapes_and_frame_metadata() {
    for (input, expected) in [
        ("[]", "an asciiforge version 1, 2, 3 or 4 project"),
        (r#"{"frames":{}}"#, "1 to 600 bounded frames"),
        (
            r#"{"frames":[0]}"#,
            "a frame with duration_ms and text or layers",
        ),
        (
            r#"{"frames":[{"text":"A","duration_ms":10,"extra":0}]}"#,
            "unknown field",
        ),
        (
            r#"{"frames":[{"text":"A","duration_ms":9}]}"#,
            "Frame duration",
        ),
        (
            r#"{"format":"asciiforge","version":5}"#,
            "Expected asciiforge project version 1, 2, 3 or 4",
        ),
        (
            r#"{"format":"asciiforge","version":1,"width":2,"height":1,"loop":false,"frames":[{"text":"A","duration_ms":10}]}"#,
            "Frame dimensions do not match",
        ),
    ] {
        let error = Animation::from_json(input).unwrap_err();
        assert!(error.contains(expected), "{input}: {error}");
    }
}

#[test]
fn project_json_accepts_the_frame_limit_and_rejects_excess_cells() {
    let limit = Animation::new(vec![timed("A", 10); MAX_FRAMES], true).unwrap();
    let input = limit.to_json();
    assert_eq!(Animation::from_json(&input).unwrap(), limit);
    let mut too_many: serde_json::Value = serde_json::from_str(&input).unwrap();
    let frames = too_many["frames"].as_array_mut().unwrap();
    frames.push(frames[0].clone());
    assert!(
        Animation::from_json(&too_many.to_string())
            .unwrap_err()
            .contains("Too many frames")
    );

    let big = Frame::blank(512, 256).unwrap().text();
    let over = serde_json::json!({
        "format": "asciiforge", "version": 1, "width": 512, "height": 256, "loop": false,
        "frames": vec![serde_json::json!({"text": big, "duration_ms": 10}); 62],
    });
    assert!(
        Animation::from_json(&over.to_string())
            .unwrap_err()
            .contains("8,000,000 cells")
    );
}

#[test]
fn text_and_project_import_enforce_the_raw_input_budget() {
    let oversized = " ".repeat(apollinaire_ascii::MAX_INPUT_BYTES + 1);
    assert!(
        Animation::from_json(&oversized)
            .unwrap_err()
            .contains("16 MiB")
    );
    assert!(Frame::from_text(&oversized).unwrap_err().contains("16 MiB"));
}

#[test]
fn all_original_art_and_effects_are_real_ascii_and_deterministic() {
    for piece in art::CATALOGUE {
        ascii(&art::template(piece.name).unwrap());
    }
    assert!(art::template("unknown").is_err());
    let options = SceneOptions {
        width: 36,
        height: 14,
        frames: 12,
        fps: 20,
        ..SceneOptions::default()
    };
    for scene in animation::SCENES {
        let a = animation::generate(scene, &options).unwrap();
        let b = animation::generate(scene, &options).unwrap();
        assert_eq!(a, b, "{scene}");
        for frame in a.frames() {
            ascii(&frame.frame);
        }
        assert!(
            a.frames().windows(2).any(|p| p[0].frame != p[1].frame),
            "{scene} must animate"
        );
        assert_eq!(Animation::from_json(&a.to_json()).unwrap(), a);
    }
    let mut other = options.clone();
    other.seed += 1;
    assert_ne!(
        animation::generate("starfield", &options).unwrap(),
        animation::generate("starfield", &other).unwrap()
    );
    other.fps = 0;
    assert!(animation::generate("ghost", &other).is_err());
    other.fps = 61;
    assert!(animation::generate("ghost", &other).is_err());
}

#[test]
fn scenes_reject_invalid_requests_and_accept_empty_text_and_tiny_canvases() {
    let options = SceneOptions {
        width: 1,
        height: 1,
        frames: 2,
        text: String::new(),
        ..SceneOptions::default()
    };
    let reveal = animation::generate("reveal", &options).unwrap();
    assert_eq!(reveal.frames(), &[timed(" ", 50), timed(" ", 50)]);
    let donut = animation::generate("donut", &options).unwrap();
    assert_eq!(
        (donut.width(), donut.height(), donut.frames().len()),
        (1, 1, 2)
    );
    assert!(
        animation::generate("missing", &options)
            .unwrap_err()
            .contains("Unknown scene missing")
    );

    let mut invalid = options;
    invalid.text = "A".repeat(513);
    assert!(
        animation::generate("reveal", &invalid)
            .unwrap_err()
            .contains("512 characters")
    );
    invalid.text.clear();
    invalid.frames = MAX_FRAMES + 1;
    assert!(
        animation::generate("donut", &invalid)
            .unwrap_err()
            .contains("frame or cell limits")
    );
}
#[test]
fn catalogue_is_large_unique_tagged_and_searchable() {
    assert!(art::CATALOGUE.len() >= 60);
    let mut names = std::collections::HashSet::new();
    for piece in art::CATALOGUE {
        let name = piece.name;
        assert!(names.insert(name), "duplicate {name}");
        let lower =
            |s: &str| !s.is_empty() && s.bytes().all(|b| b.is_ascii_lowercase() || b == b'-');
        assert!(
            lower(name),
            "{name} must be lowercase words joined by hyphens"
        );
        assert!(art::CATEGORIES.contains(&piece.category), "{name}");
        assert!(
            !piece.tags.is_empty() && piece.tags.iter().all(|t| lower(t)),
            "{name}"
        );
        let frame = piece.frame().unwrap();
        ascii(&frame);
        assert!(
            frame.width() <= 80 && frame.height() <= 24,
            "{name} is too large"
        );
        for row in [0, frame.height() - 1] {
            assert!(
                frame.row(row).unwrap().iter().any(|b| *b != b' '),
                "{name} has a blank edge row"
            );
        }
        assert_eq!(art::piece(name), Some(piece));
    }
    for category in art::CATEGORIES {
        assert!(art::search(category).count() >= 4, "{category}");
    }
    assert_eq!(art::search("").count(), art::CATALOGUE.len());
    assert_eq!(
        art::search("ANIMALS").count(),
        art::CATALOGUE
            .iter()
            .filter(|p| p.category == "animals")
            .count()
    );
    let birds: Vec<_> = art::search(" bird ").map(|p| p.name).collect();
    for name in ["bird", "duck", "owl", "penguin"] {
        assert!(birds.contains(&name), "{name}");
    }
    assert_eq!(art::search("no-such-tag").count(), 0);
}
fn check_effect(name: &str, source: &Frame, options: &EffectOptions) -> Animation {
    let result = effects::apply(name, source, options).unwrap();
    assert_eq!(
        result,
        effects::apply(name, source, options).unwrap(),
        "{name}"
    );
    let expected = (u64::from(options.duration_ms) * u64::from(options.fps)).div_ceil(1000);
    assert_eq!(result.frames().len() as u64, expected.max(2), "{name}");
    assert!(!result.looping());
    for entry in result.frames() {
        assert_eq!(
            (entry.frame.width(), entry.frame.height()),
            (source.width(), source.height())
        );
        let share = options.duration_ms / result.frames().len() as u32;
        assert!((share..=share + 1).contains(&entry.duration_ms), "{name}");
        ascii(&entry.frame);
    }
    assert_eq!(
        result.duration_ms(),
        u64::from(options.duration_ms),
        "{name}"
    );
    let last = &result.frames().last().unwrap().frame;
    if name == "burn" {
        assert_eq!(
            last,
            &Frame::blank(source.width(), source.height()).unwrap()
        );
    } else {
        assert_eq!(last, source, "{name} must finish on the source");
    }
    assert_eq!(Animation::from_json(&result.to_json()).unwrap(), result);
    result
}
#[test]
fn every_effect_animates_any_art_into_equal_ascii_frames() {
    let lettering = lettering::render("HI, FRIEND!", "block", None, Alignment::Left, None).unwrap();
    let sources = [
        art::template("cat").unwrap(),
        art::template("frame-ornate").unwrap(),
        lettering,
        Frame::from_text("x").unwrap(),
        Frame::from_text("~").unwrap(),
        Frame::blank(5, 3).unwrap(),
    ];
    for name in effects::EFFECTS {
        for (index, source) in sources.iter().enumerate() {
            for (duration_ms, fps) in [(1000, 20), (100, 1), (100, 60), (2500, 60), (777, 13)] {
                let options = EffectOptions {
                    duration_ms,
                    fps,
                    seed: 7,
                    reverse: false,
                };
                let result = check_effect(name, source, &options);
                let backwards = EffectOptions {
                    reverse: true,
                    ..options
                };
                let reversed = effects::apply(name, source, &backwards).unwrap();
                assert!(!reversed.looping());
                assert_eq!(reversed.duration_ms(), result.duration_ms());
                assert!(
                    reversed.frames().iter().map(|f| &f.frame).eq(result
                        .frames()
                        .iter()
                        .rev()
                        .map(|f| &f.frame)),
                    "{name} reversed"
                );
                if index < 3 && fps >= 13 {
                    assert!(
                        result.frames().windows(2).any(|p| p[0].frame != p[1].frame),
                        "{name} must animate"
                    );
                    if *name != "wave" && *name != "burn" {
                        assert_ne!(&result.frames()[0].frame, source, "{name} must start apart");
                    }
                }
            }
        }
    }
    let cat = &sources[0];
    for name in ["reveal", "decrypt", "scatter", "rain", "burn"] {
        let options = EffectOptions::default();
        let other = EffectOptions {
            seed: 8,
            ..options.clone()
        };
        assert_ne!(
            effects::apply(name, cat, &options).unwrap(),
            effects::apply(name, cat, &other).unwrap(),
            "{name} must use its seed"
        );
    }
    let decrypting = effects::apply("decrypt", cat, &EffectOptions::default()).unwrap();
    assert!(
        decrypting.frames()[0]
            .frame
            .cells()
            .iter()
            .all(|b| (32..=126).contains(b))
    );
    let typing = effects::apply("typewriter", cat, &EffectOptions::default()).unwrap();
    assert!(typing.frames()[0].frame.cells().contains(&b'_'));
}
#[test]
fn effect_options_and_budgets_are_enforced() {
    let cat = art::template("cat").unwrap();
    let ok = EffectOptions::default();
    assert!(effects::apply("sparkle", &cat, &ok).is_err());
    for options in [
        EffectOptions {
            fps: 0,
            ..ok.clone()
        },
        EffectOptions {
            fps: 61,
            ..ok.clone()
        },
        EffectOptions {
            duration_ms: 99,
            ..ok.clone()
        },
        EffectOptions {
            duration_ms: 60_001,
            ..ok.clone()
        },
        EffectOptions {
            duration_ms: 60_000,
            fps: 11,
            ..ok.clone()
        },
    ] {
        assert!(
            effects::apply("reveal", &cat, &options).is_err(),
            "{options:?}"
        );
    }
    assert_eq!(
        effects::apply(
            "reveal",
            &cat,
            &EffectOptions {
                duration_ms: 60_000,
                fps: 10,
                ..ok.clone()
            }
        )
        .unwrap()
        .frames()
        .len(),
        MAX_FRAMES
    );
    let huge = Frame::blank(512, 256).unwrap();
    let long = EffectOptions {
        duration_ms: 4000,
        ..ok
    };
    assert!(effects::apply("wave", &huge, &long).is_err());
}
#[test]
fn lettering_covers_every_printable_ascii_character_in_every_font() {
    let chars: Vec<u8> = (32..=126).collect();
    for font in lettering::FONTS {
        for chunk in chars.chunks(8) {
            let text = std::str::from_utf8(chunk).unwrap();
            ascii(&lettering::render(text, font, None, Alignment::Left, None).unwrap());
        }
    }
    for text in ["👻", "é", "\t", "\r", ""] {
        assert!(lettering::render(text, "standard", None, Alignment::Left, None).is_err());
    }
    let narrow = lettering::render("A", "small", None, Alignment::Left, None).unwrap();
    let aligned = lettering::render(
        "A",
        "small",
        None,
        Alignment::Right,
        Some(narrow.width() + 4),
    )
    .unwrap();
    assert!(aligned.text().split('\n').all(|r| r.starts_with("    ")));
    assert!(lettering::render("A", "small", None, Alignment::Left, Some(1)).is_err());
}
fn simple_font() -> String {
    let mut font = String::from("flf2a$ 2 2 4 -1 0\n");
    for byte in 32..=126u8 {
        let c = byte as char;
        let marker = if c == '@' { '#' } else { '@' };
        font.push_str(&format!("{c}{marker}\n{c}{marker}{marker}\n"));
    }
    font
}
#[test]
fn custom_fonts_have_bounded_complete_ascii_glyphs() {
    ascii(&lettering::render("AB", "custom", Some(&simple_font()), Alignment::Left, None).unwrap());
    for header in [
        "",
        "flf2a$ 0 0 4 -1 0",
        "flf2a$ -1 0 4 -1 0",
        "flf2a$ 2 2 4 -1 -1",
        "flf2a👻 2 2 4 -1 0",
    ] {
        assert!(lettering::render("A", "custom", Some(header), Alignment::Left, None).is_err());
    }
    let font = simple_font().replace("A@\n", "é@\n");
    assert!(lettering::render("A", "custom", Some(&font), Alignment::Left, None).is_err());
}

#[test]
fn malformed_font_row_terminators_are_refused() {
    let malformed = simple_font().replace("A@\n", "A\n");
    assert!(lettering::render("A", "custom", Some(&malformed), Alignment::Left, None).is_err());
}

#[test]
fn gif_rectangles_must_fit_the_logical_screen_before_decode() {
    let mut bytes = gif_bytes(2);
    bytes[6..8].copy_from_slice(&1u16.to_le_bytes());
    bytes[8..10].copy_from_slice(&1u16.to_le_bytes());
    assert!(
        decode_media(
            &bytes,
            &RenderOptions {
                width: 1,
                height: Some(1),
                ..RenderOptions::default()
            }
        )
        .is_err()
    );
}

#[test]
fn duplicate_project_fields_are_rejected() {
    let json = Animation::still(Frame::from_text("a").unwrap()).to_json();
    let duplicate = format!("{{\"version\":999,{}", &json[1..]);
    assert!(Animation::from_json(&duplicate).is_err());
}

#[test]
fn imports_reject_large_or_malformed_structures_without_building_a_json_tree() {
    let project = Animation::still(Frame::from_text("a").unwrap()).to_json();
    let duplicate = project.replace(
        "\"duration_ms\":100",
        "\"duration_ms\":100,\"duration_ms\":200",
    );
    assert!(Animation::from_json(&duplicate).is_err());
    assert!(Animation::from_json(&project.replace("\"text\":\"a\"", "\"text\":[0,0,0]")).is_err());
    let too_many = format!(
        "{{\"format\":\"asciiforge\",\"version\":1,\"width\":1,\"height\":1,\"loop\":false,\"frames\":[{}]}}",
        vec!["{\"text\":\"a\",\"duration_ms\":100}"; 601].join(",")
    );
    assert!(Animation::from_json(&too_many).is_err());
    assert!(Frame::from_text(&"\n".repeat(apollinaire_ascii::MAX_INPUT_BYTES)).is_err());
    assert!(Frame::from_text_padded(&"\n".repeat(apollinaire_ascii::MAX_INPUT_BYTES)).is_err());
}

#[test]
fn custom_font_endmarks_can_vary_per_glyph_and_have_one_or_two_copies() {
    let mut font = String::from("flf2a$ 1 1 4 -1 0\n");
    for byte in 32..=126u8 {
        let c = char::from(byte);
        let marker = if c == '@' { '#' } else { '@' };
        font.push_str(&format!("{c}{marker}{marker}\n"));
    }
    let frame = lettering::render("A@B", "custom", Some(&font), Alignment::Left, None).unwrap();
    assert_eq!(frame.text(), "A@B");
    let uneven = simple_font().replace("A@@\n", "AA@@\n");
    assert!(lettering::render("A", "custom", Some(&uneven), Alignment::Left, None).is_err());
}
#[test]
fn image_mapping_handles_black_white_and_transparency_without_non_finite_normalisation() {
    let image = DynamicImage::ImageRgba8(RgbaImage::from_fn(4, 1, |x, _| match x {
        0 => Rgba([0, 0, 0, 255]),
        1 => Rgba([255, 255, 255, 255]),
        2 => Rgba([255, 255, 255, 0]),
        _ => Rgba([255, 255, 255, 128]),
    }));
    let options = RenderOptions {
        width: 4,
        height: Some(1),
        ..RenderOptions::default()
    };
    assert_eq!(render_image(&image, &options).unwrap().text(), " @ +");
    let inverted = RenderOptions {
        invert: true,
        ..options.clone()
    };
    assert_eq!(render_image(&image, &inverted).unwrap().text(), "@ @=");
    let white_bg = RenderOptions {
        background: 255,
        ..options.clone()
    };
    assert_eq!(render_image(&image, &white_bg).unwrap().cells()[2], b'@');
    let black = DynamicImage::ImageRgba8(RgbaImage::from_pixel(3, 2, Rgba([0, 0, 0, 255])));
    assert!(
        render_image(&black, &options)
            .unwrap()
            .cells()
            .iter()
            .all(|b| *b == b' ')
    );
    assert!(render_image(&DynamicImage::new_rgba8(0, 0), &options).is_err());
}
#[test]
fn the_hidden_colour_of_transparent_pixels_never_reaches_a_cell() {
    // Artwork 3 pixels wide drawn 2 pixels to a cell, so the second cell mixes both sides.
    let blend = |(ink, ink_alpha): (u8, u8), (hidden, alpha): (u8, u8)| {
        DynamicImage::ImageRgba8(RgbaImage::from_fn(8, 2, |x, _| match x {
            0..3 => Rgba([ink, ink, ink, ink_alpha]),
            _ => Rgba([hidden, hidden, hidden, alpha]),
        }))
    };
    let picture = |ink, hidden, alpha| blend((ink, 255), (hidden, alpha));
    for background in [0, 90, 255] {
        let options = RenderOptions {
            width: 4,
            height: Some(1),
            background,
            ..RenderOptions::default()
        };
        for ink in [0, 255] {
            // The same picture with the background painted in, so nothing is transparent.
            let painted = render_image(&picture(ink, background, 255), &options).unwrap();
            for hidden in [0, 255] {
                let picture = picture(ink, hidden, 0);
                assert_eq!(render_image(&picture, &options).unwrap(), painted);
                // 16-bit colour keeps its alpha channel and is drawn the same way.
                let deep = DynamicImage::ImageRgba16(picture.to_rgba16());
                assert_eq!(render_image(&deep, &options).unwrap(), painted);
            }
            // Nor when the artwork itself is translucent, so that no pixel is opaque.
            let [dark, light] = [0, 255].map(|hidden| blend((ink, 128), (hidden, 0)));
            assert_eq!(
                render_image(&dark, &options).unwrap(),
                render_image(&light, &options).unwrap()
            );
        }
    }
}
#[test]
fn photos_are_drawn_the_way_up_their_exif_orientation_says() {
    use image::{
        ExtendedColorType, ImageEncoder,
        codecs::{jpeg::JpegEncoder, png::PngEncoder, webp::WebPEncoder},
    };
    // Bright top left, grey bottom left and dark right, in the 8-pixel blocks JPEG keeps exact.
    let upright = |x: u32, y: u32| match (x < 8, y < 16) {
        (true, true) => 255,
        (true, false) => 142,
        _ => 0,
    };
    let encode = |jpeg: bool, width, height, exif: &[u8], level: &dyn Fn(u32, u32) -> u8| {
        let pixels: Vec<u8> = (0..height)
            .flat_map(|y| (0..width).map(move |x| level(x, y)))
            .collect();
        let mut out = Vec::new();
        let color = ExtendedColorType::L8;
        if jpeg {
            let mut encoder = JpegEncoder::new_with_quality(&mut out, 100);
            encoder.set_exif_metadata(exif.to_vec()).unwrap();
            encoder.write_image(&pixels, width, height, color).unwrap();
        } else {
            let mut encoder = PngEncoder::new(&mut out);
            encoder.set_exif_metadata(exif.to_vec()).unwrap();
            encoder.write_image(&pixels, width, height, color).unwrap();
        }
        out
    };
    // A little-endian TIFF header and one directory entry: tag 0x0112, one 16-bit value.
    let exif = |orientation: u8| {
        let mut out = b"II*\0\x08\0\0\0\x01\0\x12\x01\x03\0\x01\0\0\0".to_vec();
        out.extend([orientation, 0, 0, 0, 0, 0, 0, 0]);
        out
    };
    let options = RenderOptions {
        width: 16,
        cell_aspect: 1.0,
        ..RenderOptions::default()
    };
    let (bright, grey) = ("@@@@@@@@        ", "++++++++        ");
    let expected = [[bright; 16], [grey; 16]].concat().join("\n");
    for jpeg in [true, false] {
        for (width, height, exif, level) in [
            (16, 32, exif(1), &upright as &dyn Fn(u32, u32) -> u8),
            (16, 32, exif(3), &|x, y| upright(15 - x, 31 - y)),
            (32, 16, exif(6), &|x, y| upright(15 - y, x)),
            (32, 16, exif(8), &|x, y| upright(y, 31 - x)),
            // Metadata that names no orientation, or is cut short, leaves the picture as stored.
            (16, 32, exif(0), &upright),
            (16, 32, b"II*\0\x08".to_vec(), &upright),
        ] {
            let photo = encode(jpeg, width, height, &exif, level);
            let art = decode_media(&photo, &options).unwrap();
            assert_eq!(
                art.frames()[0].frame.text(),
                expected,
                "{jpeg} {width}x{height} {exif:?}"
            );
        }
    }
    // A WebP is drawn as stored, so its decoder never allocates the size its metadata claims.
    let pixels: Vec<u8> = (0..32 * 16).map(|at| upright(at % 16, at / 16)).collect();
    let mut webp = Vec::new();
    let mut encoder = WebPEncoder::new_lossless(&mut webp);
    encoder.set_exif_metadata(exif(3)).unwrap();
    encoder
        .write_image(&pixels, 16, 32, ExtendedColorType::L8)
        .unwrap();
    let drawn = decode_media(&webp, &options).unwrap();
    assert_eq!(drawn.frames()[0].frame.text(), expected);
}
#[test]
fn every_image_mode_obeys_ascii_and_rejects_invalid_options() {
    let image = DynamicImage::ImageRgba8(RgbaImage::from_fn(16, 8, |x, y| {
        Rgba([(x * 16) as u8, (y * 32) as u8, 80, 255])
    }));
    for dither in [false, true] {
        for edges in [false, true] {
            for invert in [false, true] {
                ascii(
                    &render_image(
                        &image,
                        &RenderOptions {
                            width: 20,
                            dither,
                            edges,
                            invert,
                            ..RenderOptions::default()
                        },
                    )
                    .unwrap(),
                );
            }
        }
    }
    for ramp in ["", "a", " ░█", "a\nb", "\x1b#"] {
        assert!(
            render_image(
                &image,
                &RenderOptions {
                    ramp: ramp.into(),
                    ..RenderOptions::default()
                }
            )
            .is_err()
        );
    }
    for gamma in [f64::NAN, f64::INFINITY, 0.0, 6.0] {
        assert!(
            render_image(
                &image,
                &RenderOptions {
                    gamma,
                    ..RenderOptions::default()
                }
            )
            .is_err()
        );
    }
    assert!(decode_media(b"not an image", &RenderOptions::default()).is_err());
    assert!(decode_media(b"P6\n5000 1\n255\n", &RenderOptions::default()).is_err());
}
#[test]
fn media_may_exceed_the_text_limit_up_to_128_mib() {
    let mut ppm = b"P6\n2400 2400\n255\n".to_vec();
    ppm.resize(ppm.len() + 2400 * 2400 * 3, 200);
    assert!(ppm.len() > apollinaire_ascii::MAX_INPUT_BYTES);
    assert!(decode_media(&ppm, &RenderOptions::default()).is_ok());
    let oversized = vec![0; apollinaire_ascii::MAX_MEDIA_BYTES + 1];
    assert_eq!(
        decode_media(&oversized, &RenderOptions::default()).unwrap_err(),
        "Media must be 1 byte to 128 MiB"
    );
}
#[test]
fn edge_glyphs_follow_direction_on_strong_edges_only() {
    // Which side of a line through the middle each pixel lies on, the line running along `glyph`.
    type Side = fn(i32, i32) -> i32;
    let sides: [(u8, Side); 4] = [
        (b'|', |x, _| x),
        (b'-', |_, y| y),
        (b'/', |x, y| x + y),
        (b'\\', |x, y| x - y),
    ];
    let picture = |side: Side, sign: i32, bright: u8| {
        DynamicImage::ImageRgba8(RgbaImage::from_fn(9, 9, |x, y| {
            let lit = side(x as i32 - 4, y as i32 - 4) * sign > 0;
            let tone = if lit { bright } else { 0 };
            Rgba([tone, tone, tone, 255])
        }))
    };
    let glyphs = RenderOptions {
        width: 9,
        height: Some(9),
        edge_glyphs: true,
        ..RenderOptions::default()
    };
    for (glyph, side) in sides {
        // Light on either side of a line draws the same character.
        for sign in [1, -1] {
            let frame = render_image(&picture(side, sign, 255), &glyphs).unwrap();
            ascii(&frame);
            assert_eq!(frame.cells()[4 * 9 + 4], glyph, "{}", frame.text());
        }
    }
    let edges = RenderOptions {
        edges: true,
        edge_glyphs: false,
        ..glyphs.clone()
    };
    let step = picture(sides[0].1, 1, 255);
    let row = |options: &RenderOptions, image: &DynamicImage| {
        let frame = render_image(image, options).unwrap();
        String::from_utf8(frame.cells()[..9].to_vec()).unwrap()
    };
    // Alone, the direction characters overlay the picture's own tones.
    assert_eq!(row(&glyphs, &step), "    ||@@@");
    assert_eq!(
        row(&edges, &step),
        "    @@   ",
        "edge mode alone keeps its ramp"
    );
    let both = RenderOptions {
        edges: true,
        ..glyphs.clone()
    };
    assert_eq!(row(&both, &step), "    ||   ");
    // A faint edge stays a ramp character, the same with the option as without.
    let faint = picture(sides[0].1, 1, 50);
    assert_eq!(row(&both, &faint), row(&edges, &faint));
    assert_eq!(row(&both, &faint), "    ::   ");
    let plain = RenderOptions {
        edge_glyphs: false,
        ..glyphs.clone()
    };
    assert_eq!(row(&glyphs, &faint), row(&plain, &faint));
    assert_eq!(row(&glyphs, &faint), "     ::::");
}
fn gif_bytes(count: usize) -> Vec<u8> {
    let frames: Vec<_> = (0..count)
        .map(|i| {
            common::GifFrame::full(2, 2, vec![(i % 2) as u8; 4], if i % 2 == 0 { 2 } else { 7 })
        })
        .collect();
    common::gif(2, 2, Some(&[[255, 255, 255], [0, 0, 0]]), &frames)
}
#[test]
fn animated_gif_import_preserves_frames_delays_and_predecode_limits() {
    let options = RenderOptions {
        width: 2,
        height: Some(2),
        ..RenderOptions::default()
    };
    let project = decode_media(&gif_bytes(2), &options).unwrap();
    assert_eq!(project.frames().len(), 2);
    assert_eq!(project.frames()[0].duration_ms, 20);
    assert_eq!(project.frames()[1].duration_ms, 70);
    assert_eq!(project.frames()[0].frame.text(), "@@\n@@");
    assert_eq!(project.frames()[1].frame.text(), "  \n  ");
    assert!(decode_media(&gif_bytes(MAX_FRAMES + 1), &options).is_err());
    let mut huge = gif_bytes(2);
    huge[6..8].copy_from_slice(&4097u16.to_le_bytes());
    assert!(decode_media(&huge, &options).is_err());
    let bytes = gif_bytes(2);
    for length in 0..bytes.len() {
        assert!(
            decode_media(&bytes[..length], &options).is_err(),
            "truncation {length}"
        );
    }
}

#[test]
fn gif_import_checks_the_output_budget_and_accepts_a_local_palette() {
    let palette = vec![[255, 255, 255], [0, 0, 0]];
    let mut frame = common::GifFrame::full(2, 1, vec![0, 1], 0);
    frame.local = Some(palette.clone());
    let options = RenderOptions {
        width: 2,
        height: Some(1),
        ..RenderOptions::default()
    };
    let project = decode_media(&common::gif(2, 1, None, &[frame]), &options).unwrap();
    assert_eq!(project.frames(), &[timed("@ ", 100)]);

    let slow = common::GifFrame::full(2, 1, vec![0, 1], 6001);
    let slow_gif = common::gif(2, 1, Some(&palette), &[slow]);
    assert!(
        decode_media(&slow_gif, &options)
            .unwrap_err()
            .contains("GIF frame delay")
    );

    let no_frames = common::gif(2, 1, Some(&palette), &[]);
    assert!(
        decode_media(&no_frames, &options)
            .unwrap_err()
            .contains("GIF exceeds")
    );
    let huge_output = RenderOptions {
        width: 512,
        height: Some(256),
        ..options
    };
    assert!(
        decode_media(&gif_bytes(62), &huge_output)
            .unwrap_err()
            .contains("GIF exceeds")
    );
}

#[test]
fn image_conversion_rejects_invalid_cell_aspect() {
    for cell_aspect in [f64::NAN, f64::INFINITY, 0.0, 2.1] {
        let options = RenderOptions {
            cell_aspect,
            ..RenderOptions::default()
        };
        assert!(options.validate().unwrap_err().contains("Cell aspect"));
    }
}

#[test]
fn invalid_gif_blocks_and_truncated_pixel_data_are_rejected() {
    let options = RenderOptions::default();
    let mut unknown_block = common::gif(1, 1, None, &[]);
    let trailer = unknown_block.last_mut().unwrap();
    *trailer = 0;
    assert!(
        decode_media(&unknown_block, &options)
            .unwrap_err()
            .contains("Invalid GIF block marker")
    );
    assert!(
        decode_media(b"P6\n2 2\n255\n\x00", &options)
            .unwrap_err()
            .contains("Image decode")
    );
}

#[test]
fn html_export_cannot_turn_artwork_into_markup_or_script() {
    let text = "</script><img src=x onerror=alert(1)>&\"";
    let html = export::html(&Animation::still(Frame::from_text(text).unwrap()));
    assert!(!html.contains(text));
    assert!(!html.contains("<img"));
    assert!(!html.contains("<canvas"));
    assert!(html.contains("\\u003c/script\\u003e"));
    assert!(html.contains("art.textContent"));
    assert_eq!(html.matches("</script>").count(), 2);
}

/// Replay asciicast output on a `width` x `height` screen, as a terminal would. Only the
/// sequences the export may use are accepted; scrolling or wrapping off the screen panics.
fn replay(screen: &mut [Vec<u8>], cursor: &mut (usize, usize), output: &str) {
    let width = screen[0].len();
    let mut pending_wrap = false;
    let mut bytes = output.bytes();
    while let Some(byte) = bytes.next() {
        match byte {
            0x1b => {
                assert_eq!(bytes.next(), Some(b'['));
                let mut sequence = String::new();
                for b in bytes.by_ref() {
                    sequence.push(char::from(b));
                    if (0x40..=0x7e).contains(&b) {
                        break;
                    }
                }
                match sequence.as_str() {
                    "H" => *cursor = (0, 0),
                    "2J" => screen.iter_mut().for_each(|row| row.fill(b' ')),
                    "?25l" | "?25h" => {}
                    other => panic!("unexpected escape sequence {other:?}"),
                }
                pending_wrap = false;
            }
            b'\r' => {
                cursor.1 = 0;
                pending_wrap = false;
            }
            b'\n' => {
                cursor.0 += 1;
                assert!(cursor.0 < screen.len(), "the output scrolled the screen");
            }
            32..=126 => {
                assert!(!pending_wrap, "the output wrapped past the right edge");
                screen[cursor.0][cursor.1] = byte;
                if cursor.1 + 1 == width {
                    pending_wrap = true;
                } else {
                    cursor.1 += 1;
                }
            }
            other => panic!("unexpected byte {other}"),
        }
    }
}

#[test]
fn asciicast_export_replays_each_frame_at_its_start_time() {
    let frames = vec![
        timed("ab\ncd", 120),
        timed("\"\\\n  ", 250),
        timed("x \n y", 30),
    ];
    let project = Animation::new(frames, true).unwrap();
    let cast = export::asciicast(&project);
    // The file is ASCII text even though the frames are drawn with escape sequences.
    assert!(cast.bytes().all(|b| b == b'\n' || (32..=126).contains(&b)));
    assert!(cast.ends_with('\n'));
    let mut lines = cast.lines();
    let header: serde_json::Value = serde_json::from_str(lines.next().unwrap()).unwrap();
    assert_eq!(
        header,
        // Players such as agg shorten pauses over 5 seconds unless the header allows them;
        // a frame may last 60 seconds.
        serde_json::json!({"version": 2, "width": 2, "height": 2, "idle_time_limit": 60})
    );
    let events: Vec<(f64, String, String)> = lines
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    assert_eq!(events.len(), project.frames().len() + 1);
    assert!(events.iter().all(|(_, kind, _)| kind == "o"));
    let times: Vec<f64> = events.iter().map(|(time, _, _)| *time).collect();
    assert_eq!(times, [0.0, 0.12, 0.37, 0.4]);

    let mut screen = vec![vec![b' '; 2]; 2];
    let mut cursor = (0, 0);
    for (index, (_, _, output)) in events.iter().enumerate() {
        replay(&mut screen, &mut cursor, output);
        // After the last event the screen still shows the last frame, for its full duration.
        let shown = &project.frames()[index.min(project.frames().len() - 1)].frame;
        assert_eq!(
            screen.join(&b'\n'),
            shown.text().as_bytes(),
            "event {index}"
        );
    }
}

#[test]
fn asciicast_export_of_a_still_lasts_its_one_frame() {
    let cast = export::asciicast(&Animation::still(Frame::from_text("a").unwrap()));
    let events: Vec<(f64, String, String)> = cast
        .lines()
        .skip(1)
        .map(|line| serde_json::from_str(line).unwrap())
        .collect();
    let times: Vec<f64> = events.iter().map(|(time, _, _)| *time).collect();
    assert_eq!(times, [0.0, 0.1]);
}

/// The JSON array after `prefix` on the line that starts with it, read back.
fn literal<T: serde::de::DeserializeOwned>(code: &str, prefix: &str, open: char) -> T {
    let line = code
        .lines()
        .find_map(|line| line.strip_prefix(prefix))
        .unwrap_or_else(|| panic!("no {prefix} in\n{code}"));
    let line = line.trim_end_matches(';');
    let array = match open {
        '{' => format!("[{}]", &line[1..line.len() - 1]),
        _ => line.to_string(),
    };
    serde_json::from_str(&array).unwrap()
}

#[test]
fn code_exports_carry_every_frame_as_a_literal_that_cannot_break_out() {
    // Quotes, backslashes, template syntax and a closing script tag stay inside the strings.
    let texts = ["`${a}`\n\"\\'/  ", "</scri\npt>   "];
    let project = Animation::new(vec![timed(texts[0], 120), timed(texts[1], 30)], true).unwrap();
    let shown: Vec<String> = project.frames().iter().map(|e| e.frame.text()).collect();
    for code in [
        export::react(&project),
        export::ink(&project),
        export::opentui(&project),
    ] {
        assert!(code.bytes().all(|b| b == b'\n' || (32..=126).contains(&b)));
        assert_eq!(literal::<Vec<String>>(&code, "const frames = ", '['), shown);
        assert_eq!(
            literal::<Vec<u32>>(&code, "const durations = ", '['),
            [120, 30]
        );
        assert!(code.contains("const loop = true;\n"));
    }
    let go = export::bubbletea(&project);
    assert!(go.starts_with("// ApollinaireASCII artwork as a Bubble Tea program.\npackage main\n"));
    assert_eq!(
        literal::<Vec<String>>(&go, "var frames = []string", '{'),
        shown
    );
    assert_eq!(
        literal::<Vec<u32>>(&go, "var durations = []int", '{'),
        [120, 30]
    );
    assert!(go.contains("\nconst loop = true\n"));
    // Python and C# read the JSON literals as Go does; Ruby escapes `#`, which would start
    // `#{...}` interpolation, so its literals read back as JSON once that escape is undone.
    for (code, frames, durations, looping) in [
        (
            export::python(&project),
            "FRAMES = ",
            "DURATIONS = ",
            "\nLOOP = True\n",
        ),
        (
            export::csharp(&project),
            "    public static readonly string[] Frames = ",
            "    public static readonly int[] Durations = ",
            " Loop = true;\n",
        ),
        (
            export::ruby(&project)
                .replace("\\#", "#")
                .replace("].freeze", "]"),
            "  FRAMES = ",
            "  DURATIONS = ",
            "\n  LOOP = true\n",
        ),
    ] {
        assert!(code.bytes().all(|b| b == b'\n' || (32..=126).contains(&b)));
        assert_eq!(literal::<Vec<String>>(&code, frames, '['), shown);
        assert_eq!(literal::<Vec<u32>>(&code, durations, '['), [120, 30]);
        assert!(code.contains(looping), "{looping}");
    }
    let hashes = Animation::new(vec![timed("#{x}\\#", 50)], false).unwrap();
    assert!(export::ruby(&hashes).contains("FRAMES = [\"\\#{x}\\\\\\#\"].freeze"));
    let once = Animation::new(vec![timed("a", 50)], false).unwrap();
    assert!(export::react(&once).contains("const loop = false;\n"));
    assert!(export::bubbletea(&once).contains("\nconst loop = false\n"));
    assert!(export::python(&once).contains("\nLOOP = False\n"));
    assert!(export::ruby(&once).contains("\n  LOOP = false\n"));
    assert!(export::csharp(&once).contains(" Loop = false;\n"));
}

#[test]
fn speech_bubbles_bound_the_message_before_wrapping_it() {
    use apollinaire_ascii::bubble::say;
    let limit = apollinaire_ascii::MAX_INPUT_BYTES;
    assert_eq!(
        say(&"x".repeat(limit + 1), 40, BorderStyle::Plain, None).unwrap_err(),
        "Message exceeds the 16 MiB input limit"
    );
    // A 16 MiB word at width 1 stops at the first row the bubble cannot hold.
    assert_eq!(
        say(&"x".repeat(limit), 1, BorderStyle::Plain, None).unwrap_err(),
        "The message wraps to more than 252 rows"
    );
}

/// The editor page and the HTML player name an empty icon. Without one the browser asks the
/// site root for /favicon.ico, which a project page on a shared host does not own, and logs the
/// 404 as an error on every visit.
#[test]
fn served_pages_name_an_icon() {
    let icon = r#"<link rel="icon" href="data:,">"#;
    assert!(
        include_str!("../../web/index.html").contains(icon),
        "web/index.html"
    );
    let player = export::html(&Animation::still(Frame::from_text("a").unwrap()));
    assert!(player.contains(icon), "HTML player");
}

#[test]
fn editor_page_declares_canonical_share_metadata_and_mobile_touch_targets() {
    let html = include_str!("../../web/index.html");
    for required in [
        r#"<link rel="canonical" href="https://yungsnat.github.io/ApollinaireASCII/">"#,
        r#"<meta property="og:type" content="website">"#,
        r#"<meta property="og:url" content="https://yungsnat.github.io/ApollinaireASCII/">"#,
        r#"<meta property="og:title" content="ApollinaireASCII | Art made of characters">"#,
        r#"<meta property="og:description" content="Make static ASCII art, block letters and animated ASCII. Edit and export real, selectable text.">"#,
        r#"<meta property="og:image" content="https://yungsnat.github.io/ApollinaireASCII/share.png">"#,
        r#"<meta property="og:image:width" content="1200">"#,
        r#"<meta property="og:image:height" content="630">"#,
        r#"<meta property="og:image:alt" content="ApollinaireASCII: Static art, lettering and animation in real ASCII text.">"#,
        r#"<meta name="twitter:card" content="summary_large_image">"#,
        r#"<meta name="twitter:title" content="ApollinaireASCII | Art made of characters">"#,
        r#"<meta name="twitter:description" content="Make static ASCII art, block letters and animated ASCII. Edit and export real, selectable text.">"#,
        r#"<meta name="twitter:image" content="https://yungsnat.github.io/ApollinaireASCII/share.png">"#,
        r#"<meta name="twitter:image:alt" content="ApollinaireASCII: Static art, lettering and animation in real ASCII text.">"#,
    ] {
        assert!(html.contains(required), "missing {required}");
    }
    let png = include_bytes!("../../web/share.png");
    assert!(png.len() >= 24, "truncated PNG");
    assert!(png.starts_with(b"\x89PNG\r\n\x1a\n"), "invalid PNG header");
    assert_eq!(&png[12..16], b"IHDR", "missing PNG IHDR chunk");
    let width = u32::from_be_bytes(png[16..20].try_into().unwrap());
    let height = u32::from_be_bytes(png[20..24].try_into().unwrap());
    assert_eq!((width, height), (1200, 630));

    let css = include_str!("../../web/style.css");
    assert!(css.contains(".check input{width:24px;height:24px;"));
    assert!(
        css.contains(
            ".masthead a,footer a{display:inline-flex;align-items:center;min-height:44px}"
        )
    );
    let base = css
        .find("#char-picker{display:grid;grid-template-columns:repeat(16,minmax(0,1fr));gap:2px}#char-picker button{min-width:0;min-height:36px;")
        .expect("missing base #char-picker rules");
    let mobile = css
        .find("@media(max-width:760px){#char-picker{grid-template-columns:repeat(8,minmax(0,1fr));gap:4px}#char-picker button{min-height:44px}}")
        .expect("missing mobile #char-picker override");
    assert!(
        base < mobile,
        "mobile #char-picker rules must follow base rules in CSS cascade order"
    );
}
