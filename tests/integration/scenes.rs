// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! The seamless scenes, and the calligram and panel that work on any frame.

use apollinaire_ascii::lettering::{self, Alignment};
use apollinaire_ascii::{
    Animation, BorderStyle, EffectOptions, Frame, SceneOptions, animation, effects,
};

/// The scenes timed by the clock or the frame number, each with its reference frames.
const TIMED: [(&str, &str); 5] = [
    ("donut", include_str!("../fixtures/scenes/donut.txt")),
    (
        "starfield",
        include_str!("../fixtures/scenes/starfield.txt"),
    ),
    ("rain", include_str!("../fixtures/scenes/rain.txt")),
    ("reveal", include_str!("../fixtures/scenes/reveal.txt")),
    ("scroll", include_str!("../fixtures/scenes/scroll.txt")),
];

/// The scenes that loop without a seam, each with its reference frames.
const SEAMLESS: [(&str, &str); 17] = [
    ("ghost", include_str!("../fixtures/scenes/ghost.txt")),
    ("wave", include_str!("../fixtures/scenes/wave.txt")),
    ("fire", include_str!("../fixtures/scenes/fire.txt")),
    ("leak", include_str!("../fixtures/scenes/leak.txt")),
    ("vortex", include_str!("../fixtures/scenes/vortex.txt")),
    ("roots", include_str!("../fixtures/scenes/roots.txt")),
    ("cascade", include_str!("../fixtures/scenes/cascade.txt")),
    ("pulse", include_str!("../fixtures/scenes/pulse.txt")),
    ("horizon", include_str!("../fixtures/scenes/horizon.txt")),
    ("tunnel", include_str!("../fixtures/scenes/tunnel.txt")),
    ("ribbons", include_str!("../fixtures/scenes/ribbons.txt")),
    ("twinkle", include_str!("../fixtures/scenes/twinkle.txt")),
    ("ripples", include_str!("../fixtures/scenes/ripples.txt")),
    (
        "fireworks",
        include_str!("../fixtures/scenes/fireworks.txt"),
    ),
    (
        "kaleidoscope",
        include_str!("../fixtures/scenes/kaleidoscope.txt"),
    ),
    ("plasma", include_str!("../fixtures/scenes/plasma.txt")),
    ("lava", include_str!("../fixtures/scenes/lava.txt")),
];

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

/// Frames 1, 4 and 6, each under a rule.
fn sample(animation: &Animation) -> String {
    [1, 4, 6]
        .map(|index| {
            let frame = animation.frames()[index].frame.text();
            format!("-- {index}\n{frame}\n")
        })
        .concat()
}

/// `apollinaire animate SCENE --width 40 --height 16 --frames 8 --seed 7 --text Leak --format text
/// --frame N` prints a scene's frame.
#[test]
fn every_scene_draws_its_reference_frames() {
    let pinned: Vec<_> = TIMED.into_iter().chain(SEAMLESS).collect();
    assert_eq!(pinned.len(), animation::SCENES.len());
    for (scene, expected) in pinned {
        let drawn = sample(&animation::generate(scene, &options()).unwrap());
        assert_eq!(drawn, expected, "{scene}");
    }
}

/// `apollinaire text "Leak" --font small | apollinaire effect NAME - --duration 800 --fps 10
/// --seed 27 --format text --frame N` prints an effect's frame.
#[test]
fn glitch_life_and_dissolve_draw_their_reference_frames() {
    let source = lettering::render("Leak", "small", None, Alignment::Left, None).unwrap();
    let options = EffectOptions {
        duration_ms: 800,
        fps: 10,
        seed: 27,
        reverse: false,
    };
    for (effect, expected) in [
        ("glitch", include_str!("../fixtures/effects/glitch.txt")),
        ("life", include_str!("../fixtures/effects/life.txt")),
        ("dissolve", include_str!("../fixtures/effects/dissolve.txt")),
    ] {
        let drawn = sample(&effects::apply(effect, &source, &options).unwrap());
        assert_eq!(drawn, expected, "{effect}");
    }
}

#[test]
fn life_follows_conways_rules_from_the_source_and_ends_on_it() {
    let two_frames = EffectOptions {
        duration_ms: 100,
        fps: 1,
        ..EffectOptions::default()
    };
    // A blinker turns, a block stays, and nothing wraps round the edges.
    for (source, before) in [
        ("   \nabc\n   ", " o \n b \n o "),
        ("ab  \ncd  ", "ab  \ncd  "),
        ("a  b\nc  d\ne  f", "    \ncood\n    "),
    ] {
        let source = Frame::from_text(source).unwrap();
        let life = effects::apply("life", &source, &two_frames).unwrap();
        assert_eq!(life.frames()[1].frame, source);
        assert_eq!(life.frames()[0].frame.text(), before);
    }
}

#[test]
fn seamless_scenes_loop_and_depend_only_on_how_far_through_the_loop_they_are() {
    for (scene, _) in SEAMLESS {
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
fn seamless_scenes_accept_any_size_and_draw_blank_text_as_hashes() {
    for (scene, _) in SEAMLESS {
        for (width, height) in [(1, 1), (1, 256), (512, 1), (3, 2), (17, 5)] {
            let longest = "x".repeat(512);
            for text in ["", "   ", "a much longer line of text than fits", &longest] {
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
        assert!(!drawn.contains(|c: char| c.is_ascii_alphanumeric() && !"ox".contains(c)));
        if matches!(scene, "vortex" | "roots" | "cascade" | "tunnel") {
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
    // Words that do not fit across go on lines of their own, each in the middle.
    let narrow = SceneOptions {
        width: 24,
        ..sized(20, "Hi Leak")
    };
    let wrapped = frame("leak", &narrow, 0);
    let rows: Vec<&str> = wrapped.lines().collect();
    assert!(rows[2].starts_with("       | || (_)"), "{wrapped}");
    assert!(rows[5].starts_with("  | |__/ -_) _` | / /"), "{wrapped}");
}

#[test]
fn a_calligram_spells_its_message_in_reading_order_and_keeps_faint_marks() {
    let source = Frame::from_text("#@ .,:;\nx  '`\"-\n/|\\_~^=").unwrap();
    assert_eq!(
        source.calligram("a B c").unwrap().text(),
        "aB .,:;\nc  '`\"-\naBc_~^a"
    );
    // Each letter once took a pass over every space, so this frame took a minute.
    let full = Frame::new(512, 256, vec![b'#'; 512 * 256]).unwrap();
    let spaced = full.calligram(&format!("x{:30000}", "")).unwrap();
    assert_eq!(spaced, full.calligram("x").unwrap());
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

#[test]
fn a_panel_centres_its_title_above_a_rule_in_each_style() {
    let art = Frame::from_text("ab\ncd").unwrap();
    for (style, expected) in [
        (
            BorderStyle::Plain,
            "+-----+\n| THE |\n|-----|\n| ab  |\n| cd  |\n+-----+",
        ),
        (
            BorderStyle::Rounded,
            ".-----.\n| THE |\n|-----|\n| ab  |\n| cd  |\n'-----'",
        ),
        (
            BorderStyle::Dotted,
            ".......\n: THE :\n:.....:\n: ab  :\n: cd  :\n:.....:",
        ),
        (
            BorderStyle::Heavy,
            "#=====#\n# THE #\n#=====#\n# ab  #\n# cd  #\n#=====#",
        ),
    ] {
        assert_eq!(art.panel(style, "THE").unwrap().text(), expected);
    }
    let wide = Frame::from_text("abcdefg").unwrap();
    assert_eq!(
        wide.panel(BorderStyle::Plain, "I").unwrap().text(),
        "+-------+\n|   I   |\n|-------|\n|abcdefg|\n+-------+"
    );
    assert!(art.panel(BorderStyle::Plain, "a\nb").is_err());
    // 70,000 is wider than the standard library can pad to.
    for length in [510, 512, 70_000] {
        let title = "a".repeat(length);
        assert!(art.panel(BorderStyle::Plain, &title).is_err(), "{length}");
    }
}

#[test]
fn the_donut_keeps_its_shape_in_a_narrow_drawing() {
    let turned = |width, height| {
        let options = SceneOptions {
            width,
            height,
            frames: 40,
            fps: 10,
            ..SceneOptions::default()
        };
        let text = animation::generate("donut", &options).unwrap().frames()[10]
            .frame
            .text();
        let rows: Vec<&str> = text.lines().map(str::trim_end).collect();
        rows.join("\n").trim_matches('\n').to_owned()
    };
    assert_eq!(
        turned(20, 16),
        [
            "           *",
            "       $$$!;!$$",
            "      !#$!=*$$$",
            "      ==**#####",
            "       ;!****:",
        ]
        .join("\n")
    );
    assert_eq!(
        turned(24, 30),
        [
            "           ####$",
            "        !$$#*!;#$$",
            "       :#$#*~!#$$$",
            "       :!*#######*",
            "        =!**###*=",
        ]
        .join("\n")
    );
}
