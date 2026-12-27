// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! The scenes that shade with the caller's words, and the calligram that does it to any frame.

use apollinaire_ascii::{Animation, Frame, SceneOptions, animation};

const WORDED: [&str; 6] = ["leak", "vortex", "roots", "cascade", "pulse", "horizon"];

fn options() -> SceneOptions {
    SceneOptions {
        width: 40,
        height: 16,
        frames: 8,
        fps: 20,
        seed: 7,
        text: "Leak".into(),
    }
}

fn frame(scene: &str, options: &SceneOptions, index: usize) -> String {
    let animation = animation::generate(scene, options).unwrap();
    animation.frames()[index].frame.text()
}

/// Each fixture holds frames 1, 4 and 6 under a rule. `apollinaire animate SCENE --width 40
/// --height 16 --frames 8 --seed 7 --text Leak --format text --frame N` prints one.
#[test]
fn worded_scenes_draw_their_reference_frames() {
    for (scene, expected) in [
        ("leak", include_str!("../fixtures/scenes/leak.txt")),
        ("vortex", include_str!("../fixtures/scenes/vortex.txt")),
        ("roots", include_str!("../fixtures/scenes/roots.txt")),
        ("cascade", include_str!("../fixtures/scenes/cascade.txt")),
        ("pulse", include_str!("../fixtures/scenes/pulse.txt")),
        ("horizon", include_str!("../fixtures/scenes/horizon.txt")),
    ] {
        let drawn: String = [1, 4, 6]
            .map(|index| format!("-- {index}\n{}\n", frame(scene, &options(), index)))
            .concat();
        assert_eq!(drawn, expected, "{scene}");
    }
}

#[test]
fn worded_scenes_loop_and_depend_only_on_how_far_through_the_loop_they_are() {
    for scene in WORDED {
        let coarse = animation::generate(scene, &options()).unwrap();
        let fine = SceneOptions {
            frames: 16,
            ..options()
        };
        let fine = animation::generate(scene, &fine).unwrap();
        assert!(coarse.looping(), "{scene}");
        assert!(
            coarse.frames().iter().eq(fine.frames().iter().step_by(2)),
            "{scene}"
        );
    }
}

#[test]
fn worded_scenes_accept_any_size_and_draw_blank_text_as_hashes() {
    for scene in WORDED {
        for (width, height) in [(1, 1), (1, 256), (512, 1), (3, 2), (17, 5)] {
            for text in ["", "   ", "a much longer line of text than fits"] {
                let small = SceneOptions {
                    width,
                    height,
                    frames: 3,
                    text: text.into(),
                    ..options()
                };
                let drawn = animation::generate(scene, &small).unwrap();
                assert_eq!((drawn.width(), drawn.height()), (width, height), "{scene}");
            }
        }
        let blank = SceneOptions {
            text: "  ".into(),
            ..options()
        };
        let drawn = frame(scene, &blank, 3);
        assert!(!drawn.contains(|c: char| c.is_ascii_alphanumeric() && c != 'o'));
        if matches!(scene, "vortex" | "roots" | "cascade") {
            assert!(drawn.contains('#'), "{scene}");
        }
    }
}

#[test]
fn the_leak_title_shrinks_to_leave_room_and_then_falls_back_to_a_plain_line() {
    let sized = |height, text: &str| SceneOptions {
        height,
        text: text.into(),
        ..options()
    };
    // Large letters are drawn in the scene's words, small ones in the font's own strokes.
    assert!(frame("leak", &sized(16, "HI"), 0).contains("HI"));
    let small = frame("leak", &sized(15, "HI"), 0);
    assert!(small.contains("| || |_ _|"), "{small}");
    assert!(frame("leak", &sized(9, "HI there"), 0).contains("HI there"));
}

#[test]
fn a_calligram_spells_its_message_in_reading_order_and_keeps_faint_marks() {
    let source = Frame::from_text("#@ .,:;\nx  '`\"-\n/|\\_~^=").unwrap();
    assert_eq!(
        source.calligram("a B c").unwrap().text(),
        "aB .,:;\nc  '`\"-\naBc_~^a"
    );
    for (message, refusal) in [
        ("", "at least 1 letter"),
        ("  ", "at least 1 letter"),
        ("caf\u{e9}", "Only printable ASCII"),
    ] {
        let error = source.calligram(message).unwrap_err();
        assert!(error.contains(refusal), "{message:?}: {error}");
    }
    let blank = Frame::blank(3, 2).unwrap();
    assert_eq!(blank.calligram("a").unwrap(), blank);
    let project = Animation::still(source.calligram("a").unwrap());
    assert_eq!(Animation::from_json(&project.to_json()).unwrap(), project);
}
