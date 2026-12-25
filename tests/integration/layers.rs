// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use apollinaire_ascii::{
    Animation, Frame, Layer, Layered, MAX_INPUT_BYTES, TimedFrame, layers::DEFAULT_NAME,
    motion::Motion,
};
use serde_json::{Value, json};

fn art(texts: &[&str], looping: bool) -> Animation {
    let frames = texts
        .iter()
        .enumerate()
        .map(|(i, text)| TimedFrame {
            frame: Frame::from_text(text).unwrap(),
            duration_ms: 10 * (i as u32 + 1),
        })
        .collect();
    Animation::new(frames, looping).unwrap()
}
fn layer(name: &str, visible: bool, texts: &[&str]) -> Layer {
    Layer {
        name: name.into(),
        visible,
        locked: false,
        art: art(texts, true),
        motion: Motion::default(),
        group: None,
        elements: Vec::new(),
    }
}
/// Sky stays still while the bird moves across it; a hidden layer covers everything.
fn scene() -> Layered {
    Layered::new(vec![
        layer("Sky", true, &["* * *", "* * *"]),
        layer("Bird", true, &[" v   ", "   v "]),
        layer("Fog", false, &["#####", "#####"]),
    ])
    .unwrap()
}

#[test]
fn layers_with_their_own_contents_survive_json_and_flatten_visible_layers_only() {
    let project = scene();
    let json = project.to_json();
    let value: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["version"], 2);
    assert_eq!(
        value["layers"],
        json!([{"name":"Sky","visible":true},{"name":"Bird","visible":true},{"name":"Fog","visible":false}])
    );
    assert_eq!(
        value["frames"][1],
        json!({"duration_ms":20,"layers":["* * *","   v ","#####"]})
    );
    assert_eq!(Layered::from_json(&json).unwrap(), project);

    let flat = project.flatten();
    assert_eq!(flat, art(&["*v* *", "* *v*"], true));
    assert_eq!(project.frame(1).text(), "* *v*");
    // Every command that reads one animation sees the flattened project.
    assert_eq!(Animation::from_json(&json).unwrap(), flat);
}

#[test]
fn a_plain_single_layer_is_written_as_version_1_and_anything_else_as_version_2() {
    let plain = Layered::single(art(&["ab"], false));
    assert_eq!(plain.plain(), Some(&art(&["ab"], false)));
    assert_eq!(plain.flatten(), art(&["ab"], false));
    assert_eq!(plain.to_json(), art(&["ab"], false).to_json());
    assert_eq!(Layered::from_json(&plain.to_json()).unwrap(), plain);
    for (name, visible) in [("Sky", true), (DEFAULT_NAME, false)] {
        let one = Layered::new(vec![layer(name, visible, &["ab"])]).unwrap();
        assert_eq!(one.plain(), None);
        let value: Value = serde_json::from_str(&one.to_json()).unwrap();
        assert_eq!(value["version"], 2, "{name} {visible}");
        assert_eq!(Layered::from_json(&one.to_json()).unwrap(), one);
    }
    let hidden = Layered::new(vec![layer(DEFAULT_NAME, false, &["ab"])]).unwrap();
    assert_eq!(hidden.flatten().frames()[0].frame.text(), "  ");
}

#[test]
fn layers_must_share_one_timeline_a_limit_and_valid_names() {
    let base = || layer("A", true, &["ab", "cd"]);
    for (other, expected) in [
        (layer("B", true, &["ab"]), "same dimensions, frames"),
        (layer("B", true, &["abc", "def"]), "same dimensions, frames"),
        (
            Layer {
                art: art(&["ab", "cd"], false),
                ..base()
            },
            "same dimensions, frames",
        ),
        (
            Layer {
                art: Animation::new(
                    vec![
                        TimedFrame {
                            frame: Frame::from_text("ab").unwrap(),
                            duration_ms: 10,
                        };
                        2
                    ],
                    true,
                )
                .unwrap(),
                ..base()
            },
            "same dimensions, frames",
        ),
        (layer("", true, &["ab", "cd"]), "1 to 32 printable ASCII"),
        (layer(&"n".repeat(33), true, &["ab", "cd"]), "1 to 32"),
        (layer("caf\u{e9}", true, &["ab", "cd"]), "1 to 32"),
        (layer("tab\there", true, &["ab", "cd"]), "1 to 32"),
    ] {
        let error = Layered::new(vec![base(), other]).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
    assert!(Layered::new(vec![]).unwrap_err().contains("1..=16 layers"));
    assert!(Layered::new(vec![base(); 16]).is_ok());
    assert!(
        Layered::new(vec![base(); 17])
            .unwrap_err()
            .contains("1..=16 layers")
    );
    let big = || Layer {
        name: "Big".into(),
        visible: true,
        locked: false,
        art: Animation::new(
            vec![
                TimedFrame {
                    frame: Frame::blank(512, 256).unwrap(),
                    duration_ms: 10,
                };
                4
            ],
            false,
        )
        .unwrap(),
        motion: Motion::default(),
        group: None,
        elements: Vec::new(),
    };
    // 16 layers of 4 frames of 131,072 cells is 8,388,608 cells.
    assert!(
        Layered::new(vec![big(); 16])
            .unwrap_err()
            .contains("8,000,000 cells")
    );
    assert!(Layered::new(vec![big(); 15]).is_ok());
}

#[test]
fn replacing_a_frame_changes_one_layer_and_keeps_the_timing() {
    let mut project = scene();
    project
        .replace_frame(1, 0, Frame::from_text("  >  ").unwrap())
        .unwrap();
    assert_eq!(project.layers()[1].art.frames()[0].frame.text(), "  >  ");
    assert_eq!(project.layers()[1].art.frames()[0].duration_ms, 10);
    assert_eq!(project.layers()[0], scene().layers()[0]);
    let before = project.clone();
    for (layer, index, text) in [(3, 0, "     "), (0, 2, "     "), (0, 0, "    ")] {
        assert!(
            project
                .replace_frame(layer, index, Frame::from_text(text).unwrap())
                .is_err()
        );
    }
    assert_eq!(project, before);
}

#[test]
fn a_lock_is_saved_only_when_set_and_kept_through_frame_changes() {
    // Files written before locks existed read and write as they did.
    let unlocked = scene().to_json();
    assert!(!unlocked.contains("locked"));
    assert_eq!(Layered::from_json(&unlocked).unwrap().to_json(), unlocked);

    let mut layers = scene().layers().to_vec();
    layers[1].locked = true;
    let mut project = Layered::new(layers).unwrap();
    let json = project.to_json();
    assert_eq!(json.matches("\"locked\":true").count(), 1);
    assert_eq!(Layered::from_json(&json).unwrap(), project);
    // An explicit false reads as unlocked; anything but a boolean is refused.
    let explicit = two_layer_json(|v| v["layers"][0]["locked"] = json!(false));
    assert!(
        Layered::from_json(&explicit)
            .unwrap()
            .layers()
            .iter()
            .all(|l| !l.locked)
    );
    let wrong = two_layer_json(|v| v["layers"][0]["locked"] = json!("yes"));
    assert!(Layered::from_json(&wrong).is_err());

    // Frame changes reach every layer and keep the lock; a lone locked layer is not version 1.
    project.insert_blank_frame(1, 50).unwrap();
    project.remove_frames(0..1).unwrap();
    assert!(project.layers()[1].locked);
    let mut one = Layered::single(art(&["ab"], false)).layers().to_vec();
    one[0].locked = true;
    let one = Layered::new(one).unwrap();
    assert_eq!(one.plain(), None);
    let value: Value = serde_json::from_str(&one.to_json()).unwrap();
    assert_eq!(value["version"], 2);
    assert_eq!(Layered::from_json(&one.to_json()).unwrap(), one);
}

/// Sky, Bird and Fog with the groups given bottom to top.
fn grouped(groups: [Option<&str>; 3]) -> Result<Layered, String> {
    let mut layers = scene().layers().to_vec();
    for (layer, group) in layers.iter_mut().zip(groups) {
        layer.group = group.map(Into::into);
    }
    Layered::new(layers)
}

#[test]
fn a_group_is_saved_only_when_set_kept_through_frame_changes_and_never_drawn() {
    let mut project = grouped([Some("Back"), Some("Back"), None]).unwrap();
    let json = project.to_json();
    let value: Value = serde_json::from_str(&json).unwrap();
    assert_eq!(value["version"], 2);
    assert_eq!(
        value["layers"],
        json!([{"name":"Sky","visible":true,"group":"Back"},{"name":"Bird","visible":true,"group":"Back"},{"name":"Fog","visible":false}])
    );
    assert_eq!(Layered::from_json(&json).unwrap(), project);
    // Every reader that flattens sees the ungrouped project's artwork.
    assert_eq!(project.flatten(), scene().flatten());
    assert_eq!(Animation::from_json(&json).unwrap(), scene().flatten());
    assert_eq!(project.block(0), 0..2);
    assert_eq!(project.block(1), 0..2);
    assert_eq!(project.block(2), 2..3);

    project.insert_blank_frame(1, 50).unwrap();
    project.move_frames(0..1, 2).unwrap();
    project.remove_frames(0..1).unwrap();
    let groups: Vec<_> = project.layers().iter().map(|l| l.group.clone()).collect();
    assert_eq!(groups, [Some("Back".into()), Some("Back".into()), None]);

    // A lone grouped layer is not version 1, which has no groups.
    let mut one = Layered::single(art(&["ab"], false)).layers().to_vec();
    one[0].group = Some("G".into());
    let one = Layered::new(one).unwrap();
    assert_eq!(one.plain(), None);
    let value: Value = serde_json::from_str(&one.to_json()).unwrap();
    assert_eq!(value["version"], 2);
    assert_eq!(Layered::from_json(&one.to_json()).unwrap(), one);
}

#[test]
fn a_group_keeps_its_layers_together_and_a_valid_name() {
    // Neighbouring groups and a group above or below a lone layer are fine.
    for groups in [
        [Some("A"), Some("B"), Some("B")],
        [None, Some("a"), Some("A")],
        [Some("A"), Some("A"), Some("A")],
    ] {
        let project = grouped(groups).unwrap();
        assert_eq!(Layered::from_json(&project.to_json()).unwrap(), project);
    }
    let split = grouped([Some("A"), None, Some("A")]).unwrap_err();
    assert_eq!(split, "The layers in group A must be next to each other");
    assert!(
        grouped([Some("A"), Some("B"), Some("A")])
            .unwrap_err()
            .contains("group A ")
    );
    for name in ["", &"g".repeat(33), "tab\t", "caf\u{e9}"] {
        let error = grouped([Some(name), None, None]).unwrap_err();
        assert_eq!(
            error,
            "A group name needs 1 to 32 printable ASCII characters"
        );
    }
    assert!(grouped([Some(&"g".repeat(32)), None, None]).is_ok());

    // The parser refuses what the constructor refuses, and anything but a string.
    let split = two_layer_json(|v| {
        v["layers"][0]["group"] = json!("A");
        v["layers"][2]["group"] = json!("A");
    });
    assert!(
        Layered::from_json(&split)
            .unwrap_err()
            .contains("must be next to each other")
    );
    for group in [json!(null), json!(1), json!(["A"]), json!("")] {
        let input = two_layer_json(|v| v["layers"][0]["group"] = group.clone());
        assert!(Layered::from_json(&input).is_err(), "{group}");
    }
    let twice = two_layer_json(|v| v["layers"][0]["group"] = json!("A"))
        .replace("\"group\":\"A\"", "\"group\":\"A\",\"group\":\"A\"");
    assert!(
        Layered::from_json(&twice)
            .unwrap_err()
            .contains("duplicate field `group`")
    );
}

fn two_layer_json(edit: impl FnOnce(&mut Value)) -> String {
    let mut value: Value = serde_json::from_str(&scene().to_json()).unwrap();
    edit(&mut value);
    value.to_string()
}

#[test]
fn version_2_json_is_strict() {
    for (input, expected) in [
        (
            two_layer_json(|v| {
                v["version"] = json!(1);
                v.as_object_mut().unwrap().remove("layers");
            }),
            "Each version 1 frame needs",
        ),
        (
            two_layer_json(|v| {
                v["frames"][0].as_object_mut().unwrap().remove("layers");
            }),
            "missing field `text`",
        ),
        (
            two_layer_json(|v| v["layers"][0] = json!(true)),
            "a layer with name and visible",
        ),
        (
            two_layer_json(|v| {
                v.as_object_mut().unwrap().remove("layers");
            }),
            "missing field `layers`",
        ),
        (
            two_layer_json(|v| v["frames"][0]["layers"].as_array_mut().unwrap().truncate(2)),
            "one text per layer",
        ),
        (
            two_layer_json(|v| v["frames"][0] = json!({"duration_ms":10,"text":"* * *"})),
            "one text per layer",
        ),
        (
            two_layer_json(|v| {
                v["version"] = json!(3);
                v["frames"][0]["layers"].as_array_mut().unwrap().truncate(2);
            }),
            "Each version 3 frame needs \"layers\" with one text per layer",
        ),
        (
            two_layer_json(|v| v["frames"][0]["text"] = json!("* * *")),
            "text or layers, not both",
        ),
        (
            two_layer_json(|v| v["layers"][0]["extra"] = json!(1)),
            "unknown field `extra`",
        ),
        (
            two_layer_json(|v| {
                v["layers"][0].as_object_mut().unwrap().remove("visible");
            }),
            "missing field `visible`",
        ),
        (
            two_layer_json(|v| v["layers"][0]["name"] = json!("")),
            "1 to 32 printable ASCII",
        ),
        (
            two_layer_json(|v| v["layers"] = json!([])),
            "1 to 16 layers",
        ),
        (
            two_layer_json(|v| {
                v["layers"] = json!(vec![json!({"name":"x","visible":true}); 17]);
            }),
            "Too many layers",
        ),
        (
            two_layer_json(|v| v["frames"][0]["layers"] = json!(vec!["* * *"; 17])),
            "Too many layers",
        ),
        (
            two_layer_json(|v| v["frames"][1]["layers"][2] = json!("####")),
            "Frame dimensions do not match",
        ),
        (
            two_layer_json(|v| v["version"] = json!(1)),
            "unknown field `layers`",
        ),
        (
            art(&["ab"], false)
                .to_json()
                .replace("\"version\":1", "\"version\":2"),
            "missing field `layers`",
        ),
    ] {
        let error = Layered::from_json(&input).unwrap_err();
        assert!(error.contains(expected), "{input}: {error}");
        assert!(Animation::from_json(&input).is_err());
    }
}

#[test]
fn version_2_json_is_refused_once_its_cells_pass_the_limit() {
    let big = Frame::blank(512, 256).unwrap().text();
    let project = |frames: usize| {
        json!({
            "format": "asciiforge", "version": 2, "width": 512, "height": 256, "loop": false,
            "layers": vec![json!({"name": "x", "visible": true}); 16],
            "frames": vec![json!({"duration_ms": 10, "layers": vec![big.as_str(); 16]}); frames],
        })
        .to_string()
    };
    assert_eq!(Layered::from_json(&project(3)).unwrap().layers().len(), 16);
    assert!(
        Layered::from_json(&project(4))
            .unwrap_err()
            .contains("8,000,000 cells")
    );
}

/// 16 layers of `frames` frames, 3 by 256: every frame backslashes, which JSON doubles, except
/// layer 0's frames from `spaces` on.
fn narrow(frames: usize, spaces: usize) -> Result<Layered, String> {
    let slash = Frame::from_text(&vec!["\\".repeat(3); 256].join("\n")).unwrap();
    let space = Frame::blank(3, 256).unwrap();
    Layered::new(
        (0..16)
            .map(|i| Layer {
                name: format!("L{i}"),
                visible: true,
                locked: false,
                art: Animation::new(
                    (0..frames)
                        .map(|f| TimedFrame {
                            frame: if i == 0 && f >= spaces {
                                space.clone()
                            } else {
                                slash.clone()
                            },
                            duration_ms: 10,
                        })
                        .collect(),
                    false,
                )
                .unwrap(),
                motion: Motion::default(),
                group: None,
                elements: Vec::new(),
            })
            .collect(),
    )
}

#[test]
fn every_project_that_can_be_built_or_edited_loads_again() {
    // 7,372,800 cells is within the cell limit, but its JSON would be over 19 MiB.
    assert!(narrow(600, 600).unwrap_err().contains("16 MiB input limit"));
    // Find the most backslashes layer 0 can hold in 512 frames.
    assert!(narrow(512, 512).is_err());
    let (mut fits, mut over) = (0, 512);
    while over - fits > 1 {
        let middle = (fits + over) / 2;
        if narrow(512, middle).is_ok() {
            fits = middle;
        } else {
            over = middle;
        }
    }
    let mut project = narrow(512, fits).unwrap();
    let json = project.to_json();
    // A frame of backslashes in place of spaces adds 768 bytes, so the limit is exact.
    assert!(json.len() <= MAX_INPUT_BYTES, "{}", json.len());
    assert!(json.len() + 768 > MAX_INPUT_BYTES, "{}", json.len());
    assert_eq!(Layered::from_json(&json).unwrap(), project);
    // One more frame of backslashes, as typing would make, is refused and changes nothing.
    let before = project.clone();
    let slash = before.layers()[1].art.frames()[0].frame.clone();
    assert!(
        project
            .replace_frame(0, fits, slash)
            .unwrap_err()
            .contains("16 MiB input limit")
    );
    assert_eq!(project, before);
}

/// The fuzz workflow seeds `project_json` with these files, so it starts from projects that load,
/// and each survives the round trip the fuzz target checks. `version-3-curve-digits.json` is the
/// fuzz crash 8f92414f: a curve point whose shortest form serde_json did not read back exactly.
#[test]
fn the_project_json_fuzz_seeds_load_and_round_trip_with_and_without_layers_and_keys() {
    let dir = concat!(env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/project_json");
    let mut layer_counts: Vec<(String, usize)> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let project = Layered::from_json(&std::fs::read_to_string(&path).unwrap())
                .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
            let reloaded = Layered::from_json(&project.to_json());
            assert_eq!(reloaded, Ok(project.clone()), "{}", path.display());
            let flat = project.flatten();
            assert_eq!(Animation::from_json(&flat.to_json()), Ok(flat));
            let name = path.file_name().unwrap().to_string_lossy().into_owned();
            (name, project.layers().len())
        })
        .collect();
    layer_counts.sort();
    assert_eq!(
        layer_counts,
        [
            ("version-1.json".to_owned(), 1),
            ("version-2-hidden-layer.json".to_owned(), 3),
            ("version-2.json".to_owned(), 2),
            ("version-3-curve-digits.json".to_owned(), 2),
            ("version-3-groups.json".to_owned(), 4),
            ("version-3-keyframes.json".to_owned(), 2),
            ("version-4-elements.json".to_owned(), 2),
        ]
    );
}
