// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! How the commands read files and options as shells, Windows ones above all, hand them over.

use crate::cli_support::{cli, cli_stdin, scratch};
use apollinaire_ascii::{
    Animation, Frame, TimedFrame,
    animation::{SCENES, SceneOptions, generate},
    export,
    generator::{SkyOptions, sky},
    model,
};
use std::process::Output;

fn out(run: &Output) -> String {
    String::from_utf8(run.stdout.clone())
        .unwrap()
        .replace("\r\n", "\n")
}

fn error(run: &Output) -> String {
    assert!(!run.status.success(), "{}", out(run));
    String::from_utf8(run.stderr.clone())
        .unwrap()
        .replace("\r\n", "\n")
}

const PROJECT: &str = r#"{"format":"asciiforge","version":1,"width":1,"height":1,"loop":false,"frames":[{"text":"A","duration_ms":100}]}"#;

/// `text` as UTF-16 with a byte order mark.
fn utf16(text: &str, unit: fn(u16) -> [u8; 2]) -> Vec<u8> {
    let units = "\u{feff}".encode_utf16().chain(text.encode_utf16());
    units.flat_map(unit).collect()
}

#[test]
fn text_with_a_byte_order_mark_is_read_everywhere() {
    let chart = "flowchart LR\n  A --> B";
    let markdown = "```mermaid\ngraph LR\nA\n```\n";
    for (args, text) in [
        (&["import", "-"] as &[&str], "ab\ncd\n"),
        (&["import", "-"], PROJECT),
        (&["check", "-"], "ab\ncd\n"),
        (&["check", "-"], PROJECT),
        (&["say"], "hello"),
        (&["table", "-", "--separator", ","], "a,b\nc,d"),
        (&["tree", "-"], "a\n  b"),
        (&["diagram", "-"], chart),
    ] {
        let plain = cli_stdin(args, text.as_bytes());
        assert!(plain.status.success(), "{args:?}");
        for marked in [
            [b"\xef\xbb\xbf", text.as_bytes()].concat(),
            utf16(text, u16::to_le_bytes),
            utf16(text, u16::to_be_bytes),
        ] {
            let run = cli_stdin(args, &marked);
            assert_eq!(out(&run), out(&plain), "{args:?}");
            assert!(run.status.success());
        }
    }
    // Markdown keeps a UTF-8 mark, and is written as UTF-8 without one from UTF-16.
    let plain = out(&cli_stdin(
        &["diagram", "-", "--markdown"],
        markdown.as_bytes(),
    ));
    let marked = [b"\xef\xbb\xbf", markdown.as_bytes()].concat();
    let run = cli_stdin(&["diagram", "-", "--markdown"], &marked);
    assert_eq!(out(&run), format!("\u{feff}{plain}"));
    let run = cli_stdin(
        &["diagram", "-", "--markdown"],
        &utf16(markdown, u16::to_le_bytes),
    );
    assert_eq!(out(&run), plain);
    for cut in [b"\xff\xfea".as_slice(), b"\xff\xfea\0b", b"\xfe\xff\xd8\0"] {
        assert_eq!(
            error(&cli_stdin(&["import", "-"], cut)),
            "apollinaire: The input starts as UTF-16 text but is not valid UTF-16\n"
        );
    }
}

#[test]
fn an_extension_means_the_same_in_capitals() {
    let dir = scratch("capitals");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    std::fs::write(path("a.JSON"), PROJECT).unwrap();
    std::fs::write(path("b.TXT"), "{}").unwrap();
    std::fs::write(path("bad.JSON"), "A").unwrap();
    assert_eq!(out(&cli(&["import", &path("a.JSON")])), "A\n");
    assert_eq!(out(&cli(&["import", &path("b.TXT")])), "{}\n");
    assert!(error(&cli(&["import", &path("bad.JSON")])).contains("Invalid project"));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn an_output_name_gives_what_it_says() {
    let dir = scratch("outputs");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    let page = path("cat.HTM");
    assert!(cli(&["art", "cat", "--output", &page]).status.success());
    let html = std::fs::read_to_string(&page).unwrap();
    assert!(html.starts_with("<!doctype html>"), "{html}");
    assert_eq!(
        error(&cli(&["art", "cat", "--output", &path("cat.pdf")])),
        "apollinaire: Output is text, so it cannot be a .pdf file; use .txt, .json, .html or .cast\n"
    );
    let stdout = cli(&["art", "cat", "--output", "-"]);
    assert_eq!(out(&stdout), out(&cli(&["art", "cat"])));
    assert!(stdout.status.success());
    assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn image_finds_the_files_a_wildcard_matches() {
    let dir = scratch("wildcards");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    std::fs::create_dir(path("folder.pgm")).unwrap();
    for name in ["b1.pgm", "a12.PGM", "a1.pgm", "notes.txt", "aab.pgm"] {
        std::fs::write(path(name), b"P2 2 1 255 0 255").unwrap();
    }
    let drawn = |pattern: &str| {
        let made = scratch("wildcards-out");
        let run = cli(&[
            "image",
            &path(pattern),
            "--width",
            "2",
            "--output-dir",
            made.to_str().unwrap(),
        ]);
        let mut names: Vec<String> = std::fs::read_dir(&made)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().into_string().unwrap())
            .collect();
        names.sort();
        std::fs::remove_dir_all(&made).unwrap();
        if names.is_empty() {
            error(&run)
        } else {
            names.join(" ")
        }
    };
    assert_eq!(
        drawn("*.pgm"),
        "a1.pgm.txt a12.PGM.txt aab.pgm.txt b1.pgm.txt"
    );
    assert_eq!(drawn("?1.pgm"), "a1.pgm.txt b1.pgm.txt");
    assert_eq!(drawn("A*2*"), "a12.PGM.txt");
    assert_eq!(drawn("*a*b.p?m"), "aab.pgm.txt");
    assert_eq!(drawn("a1.pgm"), "a1.pgm.txt");
    let none = drawn("c*.pgm");
    assert!(none.starts_with("apollinaire: No file matches ") && none.ends_with("c*.pgm\n"));
    let nowhere = drawn("gone/*.pgm");
    assert!(
        nowhere.starts_with("apollinaire: Cannot read "),
        "{nowhere}"
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// A PNG of 1 white pixel with `chunk` before its picture.
fn png(chunk: &[u8]) -> Vec<u8> {
    let plain = b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR\0\0\0\x01\0\0\0\x01\x08\0\0\0\0\x3a\x7e\x9b\x55\0\0\0\nIDAT\x78\x9c\x63\xf8\x0f\0\x01\x01\x01\0\xb1\x38\xf6\x14\0\0\0\0IEND\xae\x42\x60\x82";
    [&plain[..33], chunk, &plain[33..]].concat()
}

#[test]
fn an_animated_png_or_webp_says_that_only_its_first_frame_is_drawn() {
    let animated = png(b"\0\0\0\x08acTL\0\0\0\x02\0\0\0\0\xf3\x8d\x93\x70");
    let notice = "is animated and only its first frame is drawn";
    // 2 frames of 2 by 2 pixels.
    let webp = b"RIFF\x84\0\0\0WEBPVP8X\x0a\0\0\0\x02\0\0\0\x01\0\0\x01\0\0ANIM\x06\0\0\0\0\0\0\0\0\0ANMF*\0\0\0\0\0\0\0\0\0\x01\0\0\x01\0\0d\0\0\x02VP8L\x11\0\0\0/\x01@\0\0\x07\xd0\xff\xfe\xf7\xbf\xff\x81\x88\xe8\x7f\0\0ANMF&\0\0\0\0\0\0\0\0\0\x01\0\0\x01\0\0d\0\0\0VP8L\x0e\0\0\0/\x01@\0\0\x07\x10\x11\xfd\x0fDD\xff\x03";
    // 1 picture of 2 by 2 pixels with an alpha channel.
    let still = b"RIFF\x30\0\0\0WEBPVP8X\x0a\0\0\0\x10\0\0\0\x01\0\0\x01\0\0VP8L\x11\0\0\0/\x01@\0\0\x07\xd0\xff\xfe\xf7\xbf\xff\x81\x88\xe8\x7f\0\0";
    for (bytes, noticed) in [
        (png(b""), false),
        (still.to_vec(), false),
        (animated, true),
        (webp.to_vec(), true),
    ] {
        let run = cli_stdin(&["image", "-", "--width", "1"], &bytes);
        let said = String::from_utf8(run.stderr).unwrap();
        assert!(run.status.success(), "{said}");
        assert_eq!(said.contains(notice), noticed, "{said}");
    }
}

#[test]
fn a_still_page_has_nothing_to_play() {
    let frame = Frame::from_text("a<b").unwrap();
    let still = export::html(&Animation::still(frame.clone()));
    assert!(still.contains("<title>ApollinaireASCII text art</title>"));
    assert!(still.contains(r#""text":"a\u003cb""#));
    assert!(still.ends_with("art.textContent=p.frames[0].text;\n</script></html>"));
    for part in ["<button", "id=\"count\"", "requestAnimationFrame"] {
        assert!(!still.contains(part), "{part}");
    }
    let entry = TimedFrame {
        frame,
        duration_ms: 100,
    };
    let moving = export::html(&Animation::new(vec![entry.clone(), entry], true).unwrap());
    assert!(moving.contains("<title>ApollinaireASCII text animation</title>"));
    for part in [
        "id=\"play\"",
        "id=\"step\"",
        "id=\"count\"",
        "requestAnimationFrame",
    ] {
        assert!(moving.contains(part), "{part}");
    }
}

#[test]
fn frames_at_any_rate_last_as_long_as_they_should() {
    let cube = b"v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nf 1 2 3\nf 1 2 4\nf 1 3 4\nf 2 3 4";
    let mesh = model::read("cube.obj", cube).unwrap();
    for fps in [1, 7, 12, 20, 24, 30, 60] {
        let scene = generate(
            "pulse",
            &SceneOptions {
                width: 8,
                height: 1,
                frames: fps as usize,
                fps,
                ..SceneOptions::default()
            },
        )
        .unwrap();
        let turning = model::render(
            &mesh,
            &model::ModelOptions {
                width: 8,
                height: 4,
                frames: fps as usize,
                fps,
                ..model::ModelOptions::default()
            },
        )
        .unwrap();
        for project in [scene, turning] {
            assert_eq!(project.duration_ms(), 1000, "{fps}");
            let share = 1000 / fps;
            for entry in project.frames() {
                assert!((share..=share + 1).contains(&entry.duration_ms), "{fps}");
            }
        }
    }
}

/// How many cells of 2 frames differ.
fn changed(a: &Frame, b: &Frame) -> usize {
    a.cells()
        .iter()
        .zip(b.cells())
        .filter(|(a, b)| a != b)
        .count()
}

#[test]
fn the_donut_meets_itself_where_it_loops() {
    for (frames, fps) in [(80, 20), (120, 30), (120, 20), (40, 20), (12, 24)] {
        let options = SceneOptions {
            frames,
            fps,
            ..SceneOptions::default()
        };
        let donut = generate("donut", &options).unwrap();
        let shown: Vec<&Frame> = donut.frames().iter().map(|entry| &entry.frame).collect();
        let steps: Vec<usize> = shown
            .windows(2)
            .map(|pair| changed(pair[0], pair[1]))
            .collect();
        let seam = changed(shown[frames - 1], shown[0]);
        let largest = *steps.iter().max().unwrap();
        assert!(seam <= largest, "{frames} at {fps}: {seam} over {largest}");
    }
}

#[test]
fn a_donut_turns_as_fast_however_long_it_is() {
    let shown = |frames| {
        let options = SceneOptions {
            frames,
            fps: 1,
            ..SceneOptions::default()
        };
        generate("donut", &options).unwrap()
    };
    let (short, long) = (shown(4), shown(8));
    for (a, b) in short.frames().iter().zip(long.frames()) {
        assert_eq!(a.frame.cells(), b.frame.cells());
    }
}

#[test]
fn a_large_donut_has_no_holes() {
    for (width, height) in [(72, 24), (180, 55), (300, 80), (512, 256)] {
        let options = SceneOptions {
            width,
            height,
            frames: 6,
            fps: 1,
            ..SceneOptions::default()
        };
        for entry in generate("donut", &options).unwrap().frames() {
            let cells = entry.frame.cells();
            let blank = |x: usize, y: usize| cells[y * width + x] == b' ';
            let holes = (1..height - 1)
                .flat_map(|y| (1..width - 1).map(move |x| (x, y)))
                // The tips of the hole in the middle may be 1 character.
                .filter(|&(x, y)| {
                    x.abs_diff(width / 2) > width / 16 || y.abs_diff(height / 2) > height / 8
                })
                .filter(|&(x, y)| {
                    blank(x, y)
                        && !blank(x - 1, y)
                        && !blank(x + 1, y)
                        && !blank(x, y - 1)
                        && !blank(x, y + 1)
                })
                .count();
            assert_eq!(holes, 0, "{width} by {height}:\n{}", entry.frame.text());
        }
    }
}

#[test]
fn a_default_sky_suits_its_size() {
    let full = SkyOptions::default();
    assert_eq!(SkyOptions::sized(72, 24), full);
    assert_eq!(SkyOptions::sized(512, 256), full);
    let half = SkyOptions::sized(36, 24);
    assert_eq!(
        (half.stars, half.big_stars, half.moons, half.asteroids),
        (29, 2, 1, 1)
    );
    assert_eq!(SkyOptions::sized(6, 4).moons, 1);
    assert_eq!(SkyOptions::sized(5, 4).moons, 0);
    assert_eq!(SkyOptions::sized(5, 100).stars, 18);
    assert_eq!(SkyOptions::sized(6, 3).moons, 0);
    for width in (1..=80).step_by(3) {
        for height in 1..=24 {
            for seed in 0..4 {
                let options = SkyOptions::sized(width, height);
                sky(width, height, seed, &options)
                    .unwrap_or_else(|error| panic!("{width} by {height}: {error}"));
            }
        }
    }
    // Too low or too narrow for a big star or an asteroid.
    for (width, height) in [(512, 1), (512, 2), (200, 2), (1, 256), (2, 256)] {
        sky(width, height, 1, &SkyOptions::sized(width, height)).unwrap();
    }
    let small = cli(&["generate", "sky", "--width", "40", "--height", "10"]);
    assert!(small.status.success());
    let asked = cli(&[
        "generate",
        "sky",
        "--width",
        "9",
        "--height",
        "4",
        "--stars",
        "0",
        "--moons",
        "2",
        "--big-stars",
        "0",
        "--asteroids",
        "0",
    ]);
    assert!(error(&asked).contains("no room for moon 2"));
}

#[test]
fn an_option_with_no_use_is_refused_and_a_negative_place_is_read() {
    let dir = scratch("places");
    let path = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    std::fs::write(path("back.txt"), "....\n....\n").unwrap();
    std::fs::write(path("over.txt"), "abc\ndef\n").unwrap();
    let placed = cli(&[
        "compose",
        &path("back.txt"),
        &path("over.txt"),
        "--x",
        "-1",
        "--y",
        "-1",
    ]);
    assert_eq!(out(&placed), "ef..\n....\n");
    let art = path("over.txt");
    for option in ["--x", "--y", "--width", "--height"] {
        assert_eq!(
            error(&cli(&["transform", &art, "horizontal", option, "1"])),
            "apollinaire: Only the crop operation takes --x, --y, --width and --height\n"
        );
    }
    let crop = |more: &[&str]| {
        let args = [
            &["transform", &art, "crop", "--width", "2", "--height", "1"],
            more,
        ]
        .concat();
        out(&cli(&args))
    };
    assert_eq!(crop(&[]), "ab\n");
    assert_eq!(crop(&["--x", "1", "--y", "1"]), "ef\n");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_size_error_says_what_is_too_large() {
    let rows = |count: usize| "a\n".repeat(count);
    let table = |count: usize, rules: &str| {
        cli_stdin(&["table", "-", "--rules", rules], rows(count).as_bytes())
    };
    for (rules, most) in [("none", 254), ("header", 253), ("every", 127)] {
        assert!(table(most, rules).status.success(), "{rules}");
        assert_eq!(
            error(&table(most + 1, rules)),
            "apollinaire: The table is taller than 256 rows\n",
            "{rules}"
        );
    }
    assert!(table(1, "header").status.success());
    for empty in ["", "\n", "\n\n"] {
        let run = cli_stdin(&["import", "-"], empty.as_bytes());
        assert_eq!(error(&run), "apollinaire: The art has no text\n");
    }
    for scene in [&["animate", "ghost"] as &[&str], &["animate", "wave"]] {
        for frames in ["0", "601"] {
            assert_eq!(
                error(&cli(&[scene, &["--frames", frames]].concat())),
                "apollinaire: An animation has 1 to 600 frames\n"
            );
        }
    }
    let large = [
        "animate", "ghost", "--width", "512", "--height", "256", "--frames", "600",
    ];
    assert_eq!(
        error(&cli(&large)),
        "apollinaire: An animation this large has too many characters in all; use fewer frames or a smaller size\n"
    );
    let long = "m".repeat(120);
    let lettering = error(&cli(&["text", &long]));
    assert!(
        lettering.ends_with("columns and the most is 512; choose a wrap width or shorter text\n"),
        "{lettering}"
    );
}

#[test]
fn a_reveal_wider_than_its_canvas_is_refused() {
    let options = |width: usize| SceneOptions {
        width,
        text: "12345".into(),
        ..SceneOptions::default()
    };
    assert!(generate("reveal", &options(5)).is_ok());
    assert_eq!(
        generate("reveal", &options(4)).unwrap_err(),
        "The text is 5 columns; make the scene that wide, or use the scroll scene"
    );
    for scene in SCENES.iter().filter(|scene| **scene != "reveal") {
        assert!(generate(scene, &options(4)).is_ok(), "{scene}");
    }
}

#[test]
fn windows_line_breaks_make_lines_of_lettering() {
    let unix = cli(&["text", "A\nB"]);
    assert_eq!(out(&cli(&["text", "A\r\nB"])), out(&unix));
    assert!(unix.status.success());
}

#[test]
fn an_error_in_a_markdown_block_names_the_line_in_the_file() {
    let run = |markdown: &str| {
        error(&cli_stdin(
            &["diagram", "-", "--markdown"],
            markdown.as_bytes(),
        ))
    };
    assert_eq!(
        run("x\n\n\n```mermaid\ngraph TD\nA-->\n```\n"),
        "apollinaire: Line 6: expected a node name at column 5\n"
    );
    assert!(
        run("```mermaid\nnothing\n```\n").starts_with("apollinaire: Line 2: a Mermaid diagram")
    );
    assert!(run("a\n```mermaid\n```\n").starts_with("apollinaire: Line 2: "));
}

#[test]
fn the_manual_page_holds_every_command() {
    let page = out(&cli(&["man"]));
    for part in [
        ".SH \"APOLLINAIRE TEXT\"",
        ".SH \"APOLLINAIRE GENERATE MAZE\"",
        "\\-\\-ramp",
        "\\-\\-solution",
    ] {
        assert!(page.contains(part), "{part}");
    }
    assert!(
        !page.contains("(1)\n") && !page.contains("HELP\""),
        "{page}"
    );
    assert_eq!(page.matches(".TH ").count(), 1);
}
