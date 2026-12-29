// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::cli_support;
use crate::common;
#[cfg(target_os = "linux")]
#[path = "cli/terminal_edit.rs"]
mod terminal_edit;
use apollinaire_ascii::Animation;
use cli_support::{cli, cli_stdin, scratch};
use std::io::Write;
use std::process::Command;
#[test]
fn native_commands_emit_real_text_and_validate_input() {
    let art = cli(&["art", "ghost"]);
    assert!(art.status.success());
    assert!(
        art.stdout
            .iter()
            .all(|b| *b == b'\n' || (32..=126).contains(b))
    );
    assert!(!art.stdout.contains(&27));
    // `--border` alone, before or after the name, keeps the plain style.
    let plain = cli(&["art", "ghost", "--border=plain"]);
    assert!(plain.stdout.starts_with(b"+-"), "{}", text(&plain.stderr));
    for args in [["art", "ghost", "--border"], ["art", "--border", "ghost"]] {
        assert_eq!(cli(&args).stdout, plain.stdout, "{args:?}");
    }
    let rounded = cli(&["art", "ghost", "--border=rounded"]);
    assert!(
        rounded.stdout.starts_with(b".-"),
        "{}",
        text(&rounded.stderr)
    );
    assert!(!cli(&["art", "ghost", "--border=wavy"]).status.success());
    assert!(text(&cli(&["art", "--help"]).stdout).contains("--border[=<STYLE>]"));
    let text = cli(&["text", "Hello", "--font", "small"]);
    assert!(text.status.success());
    let unicode = cli(&["text", "👻"]);
    assert!(!unicode.status.success());
    assert!(unicode.stdout.is_empty());
    let animation = cli(&[
        "animate", "wave", "--frames", "3", "--width", "20", "--height", "8",
    ]);
    assert!(animation.status.success());
    let project =
        apollinaire_ascii::Animation::from_json(std::str::from_utf8(&animation.stdout).unwrap())
            .unwrap();
    assert_eq!(project.frames().len(), 3);
    let ambiguous = cli(&["animate", "ghost", "--format", "text"]);
    assert!(!ambiguous.status.success());
    let selected = cli(&["animate", "ghost", "--format", "text", "--frame", "1"]);
    assert!(selected.status.success());
}
#[test]
fn output_files_are_never_overwritten_and_playback_refuses_redirection() {
    let path = std::env::temp_dir().join(format!("apollinaire-cli-{}.txt", std::process::id()));
    std::fs::write(&path, "keep this").unwrap();
    let output = cli(&["art", "cat", "--output", path.to_str().unwrap()]);
    assert!(!output.status.success());
    assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep this");
    let play = cli(&["play", path.to_str().unwrap()]);
    assert!(!play.status.success());
    assert!(play.stdout.is_empty());
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn output_names_of_files_the_tool_cannot_write_are_refused() {
    let dir = std::env::temp_dir().join(format!("apollinaire-names-{}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    let ghost = |name: &str, more: &[&str]| {
        let path = dir.join(name);
        let args = ["animate", "ghost", "--output", path.to_str().unwrap()];
        (cli(&[&args, more].concat()), path)
    };
    for (name, reason) in [
        (
            "a.gif",
            "it cannot be a .gif file; use .txt, .json, .html or .cast",
        ),
        ("a.PNG", "it cannot be a .png file"),
        ("a.svg", "it cannot be a .svg file"),
        ("a.mp4", "it cannot be a .mp4 file"),
        ("a.js", ".js output needs --format react, ink or opentui"),
        ("a.txt", "or select --frame N for text"),
        ("a.TXT", "or select --frame N for text"),
    ] {
        let (output, path) = ghost(name, &[]);
        assert!(!output.status.success(), "{name}");
        assert!(
            text(&output.stderr).contains(reason),
            "{}",
            text(&output.stderr)
        );
        assert!(!path.exists(), "{name}");
    }
    // --format says what to write, and an extension with no such promise is left alone.
    for (name, more) in [
        ("b.js", &["--format", "react"][..]),
        ("b.gif", &["--format", "json"]),
        ("b.art", &[]),
    ] {
        let (output, path) = ghost(name, more);
        assert!(output.status.success(), "{name}: {}", text(&output.stderr));
        assert!(path.exists(), "{name}");
    }
    // An extension picks its format in any letter case, for a still too.
    let still = dir.join("still.JSON");
    let output = cli(&["art", "cat", "--output", still.to_str().unwrap()]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let written = std::fs::read_to_string(still).unwrap();
    assert!(written.starts_with("{\"format\":"), "{written}");
    for (name, more, start) in [
        ("c.HTML", &[][..], "<!doctype html>"),
        ("c.Cast", &[], "{\"version\":"),
        ("c.JSON", &[], "{\"format\":"),
        ("c.PY", &[], "#"),
        ("c.txt", &["--frame", "0"], " "),
    ] {
        let (output, path) = ghost(name, more);
        assert!(output.status.success(), "{name}: {}", text(&output.stderr));
        let written = std::fs::read_to_string(path).unwrap();
        assert!(written.to_lowercase().starts_with(start), "{name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn a_byte_order_mark_before_a_diagram_table_or_tree_is_read_past() {
    for (args, source) in [
        (&["diagram", "-"][..], "flowchart TD\n  A --> B"),
        (&["table", "-"], "a,b\n1,2"),
        (&["tree", "-"], "a\n  b"),
    ] {
        let plain = cli_stdin(args, source.as_bytes());
        assert!(plain.status.success(), "{}", text(&plain.stderr));
        let marked = cli_stdin(args, format!("\u{feff}{source}").as_bytes());
        assert!(marked.status.success(), "{}", text(&marked.stderr));
        assert_eq!(marked.stdout, plain.stdout, "{args:?}");
        // Only the first one is a mark.
        let twice = cli_stdin(args, format!("\u{feff}\u{feff}{source}").as_bytes());
        assert!(!twice.status.success(), "{args:?}");
    }
    // Markdown is written back with its mark, and a diagram on its first line is drawn.
    let page = "```mermaid\nflowchart TD\n  A --> B\n```\n";
    let markdown = |page: &str| {
        let drawn = cli_stdin(&["diagram", "-", "--markdown"], page.as_bytes());
        assert!(drawn.status.success(), "{}", text(&drawn.stderr));
        text(&drawn.stdout).to_owned()
    };
    let plain = markdown(page);
    assert!(plain.contains("| A |"), "{plain}");
    assert_eq!(
        markdown(&format!("\u{feff}{page}")),
        format!("\u{feff}{plain}")
    );
}

#[test]
fn errors_send_no_control_characters_to_the_terminal() {
    let dir = scratch("control");
    let project = dir.join("shared.json");
    let field = "\\u001b]0;owned\\u0007\\u001b[2J\\u009b";
    std::fs::write(
        &project,
        format!("{{\"format\":\"asciiforge\",\"{field}\":1}}"),
    )
    .unwrap();
    let path = project.to_str().unwrap();
    for args in [&["check", path][..], &["import", path]] {
        let refused = cli(args);
        assert!(!refused.status.success(), "{args:?}");
        let shown = text(&refused.stderr);
        assert!(
            !shown.contains(|c: char| c.is_control() && !matches!(c, '\n' | '\r')),
            "{shown:?}"
        );
    }
    let shown = cli(&["import", path]);
    assert!(
        text(&shown.stderr).contains("?]0;owned??[2J?"),
        "{}",
        text(&shown.stderr)
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn transform_and_play_pad_uneven_art() {
    let path = std::env::temp_dir().join(format!("apollinaire-uneven-{}.txt", std::process::id()));
    std::fs::write(&path, "o\n/|\\\n").unwrap();
    let art = path.to_str().unwrap();
    let bordered = cli(&["transform", art, "border"]);
    assert_eq!(text(&bordered.stdout), "+---+\n|o  |\n|/|\\|\n+---+\n");
    // Play reads the art, then refuses because the test has no terminal.
    let play = cli(&["play", art]);
    assert!(!play.status.success());
    assert!(
        !text(&play.stderr).contains("widths"),
        "{}",
        text(&play.stderr)
    );
    // import stays strict unless it is told to pad.
    let import = cli(&["import", art]);
    assert!(text(&import.stderr).contains("pad short rows with spaces"));
    std::fs::remove_file(&path).unwrap();
}

#[test]
fn stdin_ascii_can_start_with_an_opening_brace() {
    let mut child = Command::new(env!("CARGO_BIN_EXE_apollinaire"))
        .args(["import", "-"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child.stdin.take().unwrap().write_all(b"{ a }").unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(output.stdout, b"{ a }\n");
}

fn text(bytes: &[u8]) -> &str {
    std::str::from_utf8(bytes).unwrap()
}

#[test]
fn bare_border_works_beside_the_global_export_options() {
    let dir = scratch("border-export");
    let out = |name: &str| dir.join(name).to_str().unwrap().to_owned();
    let expected = out("expected.json");
    let made = cli(&[
        "art",
        "ghost",
        "--border=plain",
        "--format",
        "json",
        "--output",
        &expected,
    ]);
    assert!(made.status.success(), "{}", text(&made.stderr));
    let expected = std::fs::read_to_string(&expected).unwrap();
    assert!(expected.contains("+-"));
    for (index, order) in ["name first", "flag first", "exports first"]
        .into_iter()
        .enumerate()
    {
        let path = out(&format!("{index}.json"));
        let exports = ["--format", "json", "--output", path.as_str()];
        let args: Vec<&str> = match order {
            "name first" => [&["art", "ghost", "--border"][..], &exports].concat(),
            "flag first" => [&["art", "--border", "ghost"][..], &exports].concat(),
            _ => [&exports[..], &["art", "--border", "ghost"]].concat(),
        };
        let result = cli(&args);
        assert!(result.status.success(), "{order}: {}", text(&result.stderr));
        assert!(result.stdout.is_empty(), "{order}");
        assert_eq!(std::fs::read_to_string(&path).unwrap(), expected, "{order}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_and_transform_report_dimensions_and_preserve_frame_content() {
    let dir = scratch("inspect");
    let input = dir.join("drawing.txt");
    std::fs::write(&input, "ab\ncd\n").unwrap();
    let path = input.to_str().unwrap();
    let check = cli(&["check", path]);
    assert!(check.status.success(), "{}", text(&check.stderr));
    assert!(text(&check.stdout).starts_with("Valid ASCII: 2 x 2, 1 frame(s), "));

    for (operation, expected) in [
        ("horizontal", "ba\ndc\n"),
        ("vertical", "cd\nab\n"),
        ("border", "+--+\n|ab|\n|cd|\n+--+\n"),
    ] {
        let result = cli(&["transform", path, operation]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        assert_eq!(text(&result.stdout), expected);
    }
    for (style, expected) in [
        ("plain", "+--+\n|ab|\n|cd|\n+--+\n"),
        ("rounded", ".--.\n|ab|\n|cd|\n'--'\n"),
        ("dotted", "....\n:ab:\n:cd:\n:..:\n"),
        ("heavy", "#==#\n#ab#\n#cd#\n#==#\n"),
    ] {
        let result = cli(&["transform", path, "border", "--style", style]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        assert_eq!(text(&result.stdout), expected);
    }
    let flip = cli(&["transform", path, "horizontal", "--style", "heavy"]);
    assert!(!flip.status.success());
    assert!(text(&flip.stderr).contains("Only the border operation takes --style"));
    for (turns, expected) in [
        (None, "ca\ndb\n"),
        (Some("2"), "dc\nba\n"),
        (Some("3"), "bd\nac\n"),
    ] {
        let mut args = vec!["transform", path, "rotate"];
        args.extend(turns.map(|turns| ["--turns", turns]).iter().flatten());
        let result = cli(&args);
        assert!(result.status.success(), "{}", text(&result.stderr));
        assert_eq!(text(&result.stdout), expected, "{turns:?}");
    }
    for args in [
        ["transform", path, "rotate", "--turns", "4"],
        ["transform", path, "vertical", "--turns", "1"],
    ] {
        assert!(!cli(&args).status.success(), "{args:?}");
    }
    assert!(
        text(&cli(&["transform", path, "vertical", "--turns", "1"]).stderr)
            .contains("Only the rotate operation takes --turns")
    );
    let panel = cli(&["transform", path, "border", "--title", "T"]);
    assert_eq!(
        text(&panel.stdout),
        "+---+\n| T |\n|---|\n|ab |\n|cd |\n+---+\n"
    );
    let calligram = cli(&["transform", path, "calligram", "--message", "x y z"]);
    assert!(calligram.status.success(), "{}", text(&calligram.stderr));
    assert_eq!(text(&calligram.stdout), "xy\nzx\n");
    for (args, refusal) in [
        (&["calligram"][..], "Calligram needs --message"),
        (
            &["vertical", "--message", "x"],
            "Only the calligram operation takes --message",
        ),
        (
            &["vertical", "--title", "x"],
            "Only the border operation takes --title",
        ),
    ] {
        let refused = cli(&[&["transform", path], args].concat());
        assert!(!refused.status.success(), "{args:?}");
        assert!(text(&refused.stderr).contains(refusal), "{args:?}");
    }
    let outside = cli(&[
        "transform",
        path,
        "crop",
        "--x",
        "2",
        "--width",
        "1",
        "--height",
        "1",
    ]);
    assert!(!outside.status.success());
    assert!(text(&outside.stderr).contains("Crop"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn check_lists_every_problem_in_text_and_agrees_with_import() {
    let dir = scratch("check-problems");
    let input = dir.join("art.txt");
    std::fs::write(&input, "a\u{2019}b\tc\nab\n").unwrap();
    let path = input.to_str().unwrap();
    let expected = format!(
        "apollinaire: 3 problems in {path}:\n  line 1, column 2: U+2019 is not ASCII; use '\n  line 1, column 4: a tab; use spaces\n  line 2, column 3: the row is shorter than line 1, which has 5 columns; pad it with spaces, or import with --pad\n"
    );
    let check = cli(&["check", path]);
    refused(&check, &expected);
    assert_eq!(text(&check.stderr), expected);
    // The first 200 are listed and the rest counted, from stdin too.
    let many = cli_stdin(&["check", "-"], "\t".repeat(250).as_bytes());
    refused(
        &many,
        "apollinaire: 250 problems in stdin:\n  line 1, column 1: a tab",
    );
    assert!(
        text(&many.stderr)
            .ends_with("\n  line 1, column 200: a tab; use spaces\n  ... and 50 more\n")
    );
    // JSON is checked as a project, not as text.
    let json = dir.join("art.json");
    std::fs::write(&json, "a\tb").unwrap();
    let project = cli(&["check", json.to_str().unwrap()]);
    assert!(!project.status.success());
    assert!(!text(&project.stderr).contains("problems in"));
    // Check refuses exactly the text that import refuses.
    let samples: [&[u8]; 15] = [
        b"ab\ncd",
        b"ab\r\ncd\r\n",
        b"x",
        "\u{feff}ab".as_bytes(),
        b"a\tb",
        b"ab\nc",
        b"",
        b"\n",
        b"\n\n",
        b"a\rb",
        "\u{a0}".as_bytes(),
        b"\xff",
        b"ab\r\n\r\n",
        b"a\r",
        b"ab\r\ncd\r",
    ];
    for (index, sample) in samples.iter().enumerate() {
        std::fs::write(&input, sample).unwrap();
        let check = cli(&["check", path]);
        let import = cli(&["import", path]);
        assert_eq!(
            check.status.success(),
            import.status.success(),
            "sample {index}: {}",
            text(&check.stderr)
        );
    }
    for (rows, columns) in [(256, 512), (257, 1), (1, 513)] {
        std::fs::write(&input, format!("{}\n", "x".repeat(columns)).repeat(rows)).unwrap();
        let check = cli(&["check", path]);
        assert_eq!(
            check.status.success(),
            cli(&["import", path]).status.success(),
            "{rows} x {columns}: {}",
            text(&check.stderr)
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn import_and_export_report_incompatible_options_and_bad_inputs() {
    let dir = scratch("bad-io");
    let input = dir.join("invalid.txt");
    let path = input.to_str().unwrap();
    std::fs::write(&input, [0xff]).unwrap();
    let bad_utf8 = cli(&["import", path]);
    assert!(!bad_utf8.status.success());
    assert!(text(&bad_utf8.stderr).contains("Text input must be UTF-8"));

    let file = std::fs::File::create(&input).unwrap();
    file.set_len(apollinaire_ascii::MAX_INPUT_BYTES as u64 + 1)
        .unwrap();
    drop(file);
    refused(
        &cli(&["import", path]),
        &format!(
            "{path} exceeds the 16 MiB input limit ({} bytes)",
            apollinaire_ascii::MAX_INPUT_BYTES + 1
        ),
    );

    let options = cli(&["completions", "bash", "--format", "json"]);
    assert!(!options.status.success());
    assert!(text(&options.stderr).contains("Completions does not accept export options"));
    let frame = cli(&["art", "cat", "--format", "html", "--frame", "0"]);
    assert!(!frame.status.success());
    assert!(text(&frame.stderr).contains("--frame applies only to text output"));

    let listed = dir.join("list.txt");
    for args in [
        vec!["list", "--output", listed.to_str().unwrap()],
        vec!["list", "--tag", "bird", "--format", "json"],
    ] {
        let list = cli(&args);
        assert!(!list.status.success(), "{args:?}");
        assert!(text(&list.stderr).contains("List does not accept export options"));
        assert!(list.stdout.is_empty());
    }
    assert!(!listed.exists());
    let drawing = dir.join("drawing.txt");
    std::fs::write(&drawing, "ab\n").unwrap();
    let check = cli(&["check", drawing.to_str().unwrap(), "--frame", "0"]);
    assert!(!check.status.success());
    assert!(text(&check.stderr).contains("Check does not accept export options"));
    assert!(check.stdout.is_empty());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn animation_commands_report_invalid_scene_and_effect_options() {
    let scene = cli(&["animate", "rain", "--fps", "0"]);
    assert!(!scene.status.success());
    assert!(text(&scene.stderr).contains("FPS must be 1..=60"));
    let effect = cli(&["effect", "scatter", "--art", "cat", "--duration", "0"]);
    assert!(!effect.status.success());
    assert!(text(&effect.stderr).contains("duration"));
}

#[test]
fn compose_clips_a_transparent_stamp_and_titles_an_animation() {
    let dir = scratch("compose");
    let background = dir.join("background.txt");
    let stamp = dir.join("stamp.txt");
    std::fs::write(&background, "abc\ndef").unwrap();
    std::fs::write(&stamp, " XZ").unwrap();
    let output = cli(&[
        "compose",
        background.to_str().unwrap(),
        stamp.to_str().unwrap(),
        "--x",
        "1",
        "--y",
        "1",
        "--transparent-spaces",
    ]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    assert_eq!(text(&output.stdout), "abc\ndeX\n");

    let animation = cli(&["animate", "wave", "--frames", "2"]);
    assert!(animation.status.success(), "{}", text(&animation.stderr));
    let project = dir.join("animation.json");
    std::fs::write(&project, animation.stdout).unwrap();
    let refused = cli(&[
        "compose",
        background.to_str().unwrap(),
        project.to_str().unwrap(),
    ]);
    assert!(!refused.status.success());
    assert!(text(&refused.stderr).contains("Compose needs a static overlay"));

    // Onto an animation, the overlay is drawn on every frame, whose timing is kept.
    let titled = cli(&[
        "compose",
        project.to_str().unwrap(),
        background.to_str().unwrap(),
    ]);
    assert!(titled.status.success(), "{}", text(&titled.stderr));
    let read = |json: &[u8]| Animation::from_json(std::str::from_utf8(json).unwrap()).unwrap();
    let (before, after) = (
        read(&std::fs::read(&project).unwrap()),
        read(&titled.stdout),
    );
    assert_eq!(after.frames().len(), 2);
    assert_eq!(after.looping(), before.looping());
    for (old, new) in before.frames().iter().zip(after.frames()) {
        assert_eq!(new.duration_ms, old.duration_ms);
        let (old, new) = (old.frame.text(), new.frame.text());
        for (row, (old, new)) in old.lines().zip(new.lines()).enumerate() {
            let title = ["abc", "def"].get(row).copied().unwrap_or(&old[..3]);
            assert_eq!(new, format!("{title}{}", &old[3..]));
        }
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn transform_border_draws_bundled_box_designs_or_those_in_a_design_file() {
    let dir = scratch("box-designs");
    let input = dir.join("drawing.txt");
    std::fs::write(&input, "ab\ncd\n").unwrap();
    let path = input.to_str().unwrap();
    let designs = dir.join("mine.cfg");
    std::fs::write(
        &designs,
        "BOX stars\nshapes { n (\"*\") s (\"*\") w (\"*\") e (\"*\") }\nelastic (n, e, s, w)\n\
         sample\nx\nends\nEND stars\n\
         BOX bars, pipes\nshapes { w (\"|\") e (\"|\") }\nelastic (e, w)\nsample\nx\nends\nEND bars\n",
    )
    .unwrap();
    let file = designs.to_str().unwrap();
    for (args, expected) in [
        (
            &["--design", "curly"][..],
            ".~~~~.\n{ ab }\n{ cd }\n'~~~~'\n",
        ),
        (&["--design-file", file], " ** \n*ab*\n*cd*\n ** \n"),
        (
            &["--design-file", file, "--design", "PIPES"],
            "|ab|\n|cd|\n",
        ),
    ] {
        let result = cli(&[&["transform", path, "border"][..], args].concat());
        assert!(result.status.success(), "{}", text(&result.stderr));
        assert_eq!(text(&result.stdout), expected, "{args:?}");
    }
    for (args, error) in [
        (
            &["border", "--design", "nope"][..],
            "Unknown box design nope; run `apollinaire list` for the designs",
        ),
        (
            &["border", "--design-file", file, "--design", "curly"],
            "The design file has no design curly",
        ),
        (
            &["horizontal", "--design", "curly"],
            "Only the border operation takes --design and --design-file",
        ),
        (
            &["border", "--design-file", path],
            "Line 1: expected BOX, found ab",
        ),
    ] {
        let result = cli(&[&["transform", path][..], args].concat());
        assert!(!result.status.success());
        assert_eq!(
            text(&result.stderr),
            format!("apollinaire: {error}\n"),
            "{args:?}"
        );
    }
    assert!(
        !cli(&[
            "transform",
            path,
            "border",
            "--style",
            "plain",
            "--design",
            "curly"
        ])
        .status
        .success()
    );
    assert!(
        text(&cli(&["list"]).stdout)
            .contains("Box designs: curly, zigzag, rail, film, ticket, shadow, bracket, crest\n")
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn transform_crops_every_frame_and_preserves_timing_and_looping() {
    use apollinaire_ascii::{Animation, Frame, TimedFrame};

    let dir = scratch("transform");
    let original = Animation::new(
        vec![
            TimedFrame {
                frame: Frame::from_text("abcd\nefgh\nijkl").unwrap(),
                duration_ms: 90,
            },
            TimedFrame {
                frame: Frame::from_text("mnop\nqrst\nuvwx").unwrap(),
                duration_ms: 150,
            },
        ],
        false,
    )
    .unwrap();
    let path = dir.join("animation.json");
    std::fs::write(&path, original.to_json()).unwrap();

    let cropped = cli(&[
        "transform",
        path.to_str().unwrap(),
        "crop",
        "--x",
        "1",
        "--y",
        "1",
        "--width",
        "2",
        "--height",
        "2",
    ]);
    assert!(cropped.status.success(), "{}", text(&cropped.stderr));
    let cropped = Animation::from_json(text(&cropped.stdout)).unwrap();
    assert!(!cropped.looping());
    let frames: Vec<_> = cropped
        .frames()
        .iter()
        .map(|f| (f.duration_ms, f.frame.text()))
        .collect();
    assert_eq!(
        frames,
        [(90, String::from("fg\njk")), (150, String::from("rs\nvw"))]
    );

    let incomplete = cli(&["transform", path.to_str().unwrap(), "crop", "--width", "2"]);
    assert!(!incomplete.status.success());
    assert!(text(&incomplete.stderr).contains("Crop needs --height"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn list_searches_tags_and_effects_animate_files_and_stdin() {
    let birds = cli(&["list", "--tag", "bird"]);
    assert!(birds.status.success());
    let names: Vec<_> = text(&birds.stdout)
        .lines()
        .map(|l| l.split(' ').next().unwrap())
        .collect();
    assert!(names.contains(&"duck") && names.contains(&"owl") && !names.contains(&"cat"));
    assert!(!cli(&["list", "--tag", "no-such-tag"]).status.success());
    assert!(text(&cli(&["list"]).stdout).contains("Effects: reveal"));

    let dir = scratch("effect");
    let art = dir.join("fox.txt");
    assert!(
        cli(&["art", "fox", "--output", art.to_str().unwrap()])
            .status
            .success()
    );
    let output = cli(&[
        "effect",
        "scatter",
        art.to_str().unwrap(),
        "--duration",
        "500",
        "--fps",
        "10",
    ]);
    assert!(output.status.success(), "{}", text(&output.stderr));
    let project = apollinaire_ascii::Animation::from_json(text(&output.stdout)).unwrap();
    assert_eq!(project.frames().len(), 5);
    let fox = apollinaire_ascii::art::template("fox").unwrap();
    assert_eq!(project.frames()[4].frame, fox);
    let leaving = cli(&[
        "effect",
        "scatter",
        "--art",
        "fox",
        "--reverse",
        "--duration",
        "500",
        "--fps",
        "10",
    ]);
    assert!(leaving.status.success(), "{}", text(&leaving.stderr));
    let leaving = apollinaire_ascii::Animation::from_json(text(&leaving.stdout)).unwrap();
    assert!(
        leaving.frames().iter().map(|f| &f.frame).eq(project
            .frames()
            .iter()
            .rev()
            .map(|f| &f.frame))
    );
    assert!(!cli(&["effect", "scatter"]).status.success());
    assert!(
        !cli(&["effect", "scatter", art.to_str().unwrap(), "--art", "fox"])
            .status
            .success()
    );
    assert!(
        !cli(&["effect", "scatter", "--art", "unicorn"])
            .status
            .success()
    );
    assert!(
        !cli(&["effect", "sparkle", art.to_str().unwrap()])
            .status
            .success()
    );

    let mut child = Command::new(env!("CARGO_BIN_EXE_apollinaire"))
        .args(["effect", "decrypt", "-", "--format", "text", "--frame", "0"])
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    child
        .stdin
        .take()
        .unwrap()
        .write_all(b"HELLO\nFRIEND\n")
        .unwrap();
    let output = child.wait_with_output().unwrap();
    assert!(output.status.success());
    assert!(
        output
            .stdout
            .iter()
            .all(|b| *b == b'\n' || (32..=126).contains(b))
    );
    assert_ne!(output.stdout, b"HELLO \nFRIEND\n");
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn image_edge_glyphs_overlay_the_picture_or_the_traced_edges() {
    let dir = scratch("edge-glyphs");
    let path = dir.join("step.png");
    image::RgbaImage::from_fn(4, 1, |x, _| {
        image::Rgba(if x < 2 { [0, 0, 0, 255] } else { [255; 4] })
    })
    .save(&path)
    .unwrap();
    let run = |flags: &[&str]| {
        let image = path.to_str().unwrap();
        let mut args = vec!["image", image, "--width", "4", "--height", "1"];
        args.extend(flags);
        let output = cli(&args);
        assert!(output.status.success());
        text(&output.stdout).to_string()
    };
    assert_eq!(run(&["--edges"]), " @@ \n");
    assert_eq!(run(&["--edge-glyphs"]), " ||@\n");
    assert_eq!(run(&["--edges", "--edge-glyphs"]), " || \n");
    std::fs::remove_dir_all(dir).unwrap();
}
#[test]
fn image_batches_create_one_file_per_input_and_never_overwrite() {
    let dir = scratch("batch");
    let picture = |name: &str| {
        let path = dir.join(name);
        image::DynamicImage::new_rgba8(16, 8).save(&path).unwrap();
        path.to_str().unwrap().to_string()
    };
    let (a, b) = (picture("a.png"), picture("b.png"));
    std::fs::create_dir(dir.join("sub")).unwrap();
    let nested = picture("sub/a.png");
    let bad = dir.join("notes.png");
    std::fs::write(&bad, "not an image").unwrap();
    let bad = bad.to_str().unwrap();
    let out = dir.join("out");
    let out_arg = out.to_str().unwrap();

    let first = cli(&["image", &a, &b, "--width", "8", "--output-dir", out_arg]);
    assert!(first.status.success(), "{}", text(&first.stderr));
    let a_text = std::fs::read(out.join("a.png.txt")).unwrap();
    assert!(a_text.iter().all(|b| *b == b'\n' || (32..=126).contains(b)));
    assert!(out.join("b.png.txt").exists());
    assert_eq!(text(&first.stdout).lines().count(), 2);

    std::fs::write(out.join("b.png.txt"), "keep this").unwrap();
    let again = cli(&["image", &a, &b, "--width", "8", "--output-dir", out_arg]);
    assert!(!again.status.success());
    assert!(text(&again.stderr).contains("2 of 2 inputs failed"));
    assert_eq!(std::fs::read(out.join("a.png.txt")).unwrap(), a_text);
    assert_eq!(
        std::fs::read_to_string(out.join("b.png.txt")).unwrap(),
        "keep this"
    );

    let partial = dir.join("partial");
    let mixed = cli(&[
        "image",
        bad,
        &a,
        "--width",
        "8",
        "--output-dir",
        partial.to_str().unwrap(),
    ]);
    assert!(!mixed.status.success());
    assert_eq!(mixed.status.code(), Some(1));
    assert_eq!(
        text(&mixed.stdout),
        format!("{a} -> {}\n", partial.join("a.png.txt").display())
    );
    let stderr = text(&mixed.stderr);
    assert!(
        stderr.contains(&format!("apollinaire: {bad}: ")),
        "{stderr}"
    );
    assert!(stderr.contains("1 of 2 inputs failed"), "{stderr}");
    assert!(partial.join("a.png.txt").exists() && !partial.join("notes.png.txt").exists());

    let clash = dir.join("clash");
    let same = cli(&[
        "image",
        &a,
        &nested,
        "--output-dir",
        clash.to_str().unwrap(),
    ]);
    assert!(!same.status.success());
    assert!(!clash.exists());
    let upper = picture("A.PNG");
    let case = cli(&["image", &a, &upper, "--output-dir", clash.to_str().unwrap()]);
    assert!(text(&case.stderr).contains("Several inputs would be named"));
    assert!(!clash.exists());
    let gif = dir.join("a.gif");
    let frame = common::GifFrame::full(16, 8, vec![0; 128], 0);
    std::fs::write(&gif, common::gif(16, 8, Some(&[[0, 0, 0]]), &[frame])).unwrap();
    let gif = gif.to_str().unwrap().to_string();
    let kinds = dir.join("kinds");
    let both = cli(&[
        "image",
        &a,
        &gif,
        "--width",
        "8",
        "--output-dir",
        kinds.to_str().unwrap(),
    ]);
    assert!(both.status.success(), "{}", text(&both.stderr));
    assert!(kinds.join("a.png.txt").exists() && kinds.join("a.gif.txt").exists());
    assert!(!cli(&["image", &a, &b]).status.success());
    assert!(
        !cli(&["image", "-", &a, "--output-dir", out_arg])
            .status
            .success()
    );

    let plain = cli(&["image", "http://127.0.0.1:9/a.png"]);
    assert!(!plain.status.success());
    assert!(text(&plain.stderr).contains("Only https:// URLs are accepted"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn a_cast_extension_or_format_writes_an_asciicast_recording() {
    let dir = scratch("cast");
    let file = dir.join("ghost.cast");
    let saved = cli(&["animate", "ghost", "--output", file.to_str().unwrap()]);
    assert!(saved.status.success(), "{}", text(&saved.stderr));
    let printed = cli(&["animate", "ghost", "--format", "cast"]);
    assert!(printed.status.success(), "{}", text(&printed.stderr));
    assert_eq!(std::fs::read(&file).unwrap(), printed.stdout);
    assert!(printed.stdout.starts_with(b"{\"version\":2,"));
    let frame = cli(&["animate", "ghost", "--format", "cast", "--frame", "0"]);
    assert!(!frame.status.success());
    assert!(text(&frame.stderr).contains("--frame applies only to text output"));
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn code_formats_write_components_and_a_go_name_writes_bubble_tea() {
    let dir = scratch("code");
    let file = dir.join("ghost.go");
    let saved = cli(&["animate", "ghost", "--output", file.to_str().unwrap()]);
    assert!(saved.status.success(), "{}", text(&saved.stderr));
    let printed = cli(&["animate", "ghost", "--format", "bubbletea"]);
    assert_eq!(std::fs::read(&file).unwrap(), printed.stdout);
    assert!(text(&printed.stdout).contains("tea \"charm.land/bubbletea/v2\""));
    for (format, signature) in [
        ("react", "from 'react';"),
        ("ink", "from 'ink';"),
        ("opentui", "from '@opentui/core';"),
    ] {
        let printed = cli(&["animate", "ghost", "--format", format]);
        assert!(printed.status.success(), "{}", text(&printed.stderr));
        assert!(text(&printed.stdout).contains(signature), "{format}");
    }
    // A .py, .rb or .cs name chooses the program in that language.
    for (extension, format, signature) in [
        ("py", "python", "import time\n"),
        ("rb", "ruby", "module ApollinaireArt\n"),
        ("cs", "csharp", "public static class ApollinaireArt\n"),
    ] {
        let file = dir.join(format!("ghost.{extension}"));
        let saved = cli(&["animate", "ghost", "--output", file.to_str().unwrap()]);
        assert!(saved.status.success(), "{}", text(&saved.stderr));
        let printed = cli(&["animate", "ghost", "--format", format]);
        assert_eq!(std::fs::read(&file).unwrap(), printed.stdout, "{format}");
        assert!(text(&printed.stdout).contains(signature), "{format}");
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn image_batches_use_safe_names_and_the_requested_export_format() {
    let dir = scratch("batch-formats");
    let input = dir.join("two words.pgm");
    std::fs::write(&input, b"P2\n2 1\n255\n0 255\n").unwrap();
    let input = input.to_str().unwrap();
    for (format, extension, signature) in [
        ("json", "json", "{"),
        ("html", "html", "<!doctype html>"),
        ("cast", "cast", "{\"version\":2,"),
        ("react", "js", "// ApollinaireASCII artwork as a React"),
        ("ink", "js", "// ApollinaireASCII artwork as an Ink"),
        ("opentui", "js", "// ApollinaireASCII artwork for OpenTUI"),
        (
            "bubbletea",
            "go",
            "// ApollinaireASCII artwork as a Bubble Tea",
        ),
        ("python", "py", "# ApollinaireASCII artwork as a Python"),
        ("ruby", "rb", "# ApollinaireASCII artwork as a Ruby"),
        ("csharp", "cs", "// ApollinaireASCII artwork as a C#"),
    ] {
        let output = dir.join(format);
        let result = cli(&[
            "image",
            input,
            "--format",
            format,
            "--width",
            "2",
            "--output-dir",
            output.to_str().unwrap(),
        ]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        let contents =
            std::fs::read_to_string(output.join(format!("two_words.pgm.{extension}"))).unwrap();
        assert!(contents.starts_with(signature));
    }

    let output = dir.join("conflict");
    let out_arg = output.to_str().unwrap();
    let mixed = cli(&["image", input, "--output-dir", out_arg, "--output", input]);
    assert!(!mixed.status.success());
    assert!(text(&mixed.stderr).contains("Use either --output or --output-dir"));

    for urls in [
        [
            "http://127.0.0.1:1/photo.png?q=1",
            "http://127.0.0.1:1/photo.png#crop",
        ],
        ["http://127.0.0.1:1/", "http://127.0.0.1:1/image"],
    ] {
        let collision = cli(&["image", urls[0], urls[1], "--output-dir", out_arg]);
        assert!(!collision.status.success());
        assert!(text(&collision.stderr).contains("Several inputs would be named"));
    }
    assert!(!output.exists());
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn image_files_and_stdin_take_up_to_128_mib_whilst_text_stops_at_16() {
    let dir = scratch("media-limit");
    // A 2400 x 2400 PPM: 502,801 bytes over the 16 MiB text limit.
    let mut ppm = b"P6\n2400 2400\n255\n".to_vec();
    ppm.resize(ppm.len() + 2400 * 2400 * 3, 200);
    assert!(ppm.len() > apollinaire_ascii::MAX_INPUT_BYTES);
    let picture = dir.join("large.ppm");
    std::fs::write(&picture, &ppm).unwrap();
    let path = picture.to_str().unwrap();
    let converted = cli(&["image", path, "--width", "4"]);
    assert!(converted.status.success(), "{}", text(&converted.stderr));
    assert_eq!(text(&converted.stdout).lines().count(), 2);
    let piped = cli_stdin(&["image", "-", "--width", "4"], &ppm);
    assert!(piped.status.success(), "{}", text(&piped.stderr));
    assert_eq!(piped.stdout, converted.stdout);
    // A file's size is checked before it is read, so the refusal can give it.
    refused(
        &cli(&["import", path]),
        &format!(
            "{path} exceeds the 16 MiB input limit ({} bytes)",
            ppm.len()
        ),
    );

    let huge = dir.join("huge.png");
    std::fs::File::create(&huge)
        .unwrap()
        .set_len(apollinaire_ascii::MAX_MEDIA_BYTES as u64 + 1)
        .unwrap();
    let huge = huge.to_str().unwrap();
    refused(
        &cli(&["image", huge]),
        &format!(
            "{huge} exceeds the 128 MiB input limit ({} bytes)",
            apollinaire_ascii::MAX_MEDIA_BYTES + 1
        ),
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn text_cli_applies_full_layout_and_alignment_to_the_requested_width() {
    use apollinaire_ascii::lettering::{self, Alignment, Layout, Options};

    let width = 24;
    let sample = "Ab";
    for (align, alignment) in [("center", Alignment::Center), ("right", Alignment::Right)] {
        let result = cli(&[
            "text",
            sample,
            "--align",
            align,
            "--width",
            "24",
            "--horizontal",
            "full",
        ]);
        assert!(result.status.success(), "{}", text(&result.stderr));
        let mut options = Options {
            alignment,
            width: Some(width),
            horizontal: Layout::Full,
            ..Default::default()
        };
        let expected = lettering::render_with(sample, "standard", None, &options)
            .unwrap()
            .text();
        options.horizontal = Layout::Default;
        let default = lettering::render_with(sample, "standard", None, &options).unwrap();
        assert_ne!(expected, default.text());
        assert_eq!(text(&result.stdout), format!("{expected}\n"));
    }
}

#[test]
fn text_accepts_layout_wrap_and_ascii_toilet_fonts_only() {
    let wrapped = cli(&[
        "text",
        "Present day",
        "--wrap",
        "40",
        "--horizontal",
        "fitted",
        "--vertical",
        "smush",
    ]);
    assert!(wrapped.status.success());
    let rows: Vec<&[u8]> = wrapped
        .stdout
        .trim_ascii_end()
        .split(|b| *b == b'\n')
        .collect();
    assert!(rows.len() > 6 && rows.iter().all(|r| r.len() <= 40));
    let mut font = String::from("tlf2a$ 1 1 4 -1 0\n");
    for byte in 32..=126u8 {
        let marker = if byte == b'@' { '#' } else { '@' };
        font.push_str(&format!("{}{marker}\n", char::from(byte)));
    }
    let path = std::env::temp_dir().join(format!("apollinaire-cli-{}.tlf", std::process::id()));
    std::fs::write(&path, &font).unwrap();
    let ok = cli(&["text", "Hi", "--font-file", path.to_str().unwrap()]);
    assert_eq!(ok.stdout, b"Hi\n");
    std::fs::write(&path, font.replace("H@\n", "\u{2588}@\n")).unwrap();
    let refused = cli(&["text", "Hi", "--font-file", path.to_str().unwrap()]);
    assert!(!refused.status.success() && refused.stdout.is_empty());
    assert!(String::from_utf8_lossy(&refused.stderr).contains("glyph 'H' row 1 has byte 0xe2"));
    std::fs::remove_file(&path).unwrap();
}

/// Run a checker on a generated file. A missing checker fails on CI, which installs them all,
/// and is reported and skipped elsewhere.
#[cfg(unix)]
fn check_with(program: &str, args: &[&str], env: &[(&str, &str)]) -> Option<(bool, String)> {
    match Command::new(program)
        .args(args)
        .envs(env.iter().copied())
        .output()
    {
        Ok(output) => Some((
            output.status.success() && output.stderr.is_empty(),
            format!("{}{}", text(&output.stdout), text(&output.stderr)),
        )),
        Err(error) if std::env::var_os("CI").is_none() => {
            eprintln!("skipped {program}: {error}");
            None
        }
        Err(error) => panic!("{program} is required on CI: {error}"),
    }
}

#[cfg(target_os = "linux")]
#[test]
fn playback_draws_each_frame_for_each_requested_loop_in_a_terminal() {
    use apollinaire_ascii::{Animation, Frame, TimedFrame};

    let Some((success, version)) = check_with("script", &["--version"], &[]) else {
        return;
    };
    if !success || !version.contains("util-linux") {
        assert!(
            std::env::var_os("CI").is_none(),
            "expected util-linux script: {version}"
        );
        eprintln!("skipped terminal playback: util-linux script is unavailable");
        return;
    }
    let project = Animation::new(
        ["first ", "second"]
            .into_iter()
            .map(|text| TimedFrame {
                frame: Frame::from_text(text).unwrap(),
                duration_ms: 10,
            })
            .collect(),
        true,
    )
    .unwrap();
    let dir = scratch("terminal");
    let path = dir.join("frames.json");
    std::fs::write(&path, project.to_json()).unwrap();
    let env = [
        ("APOLLINAIRE_TEST_BIN", env!("CARGO_BIN_EXE_apollinaire")),
        ("APOLLINAIRE_TEST_PROJECT", path.to_str().unwrap()),
        ("SHELL", "/bin/sh"),
    ];
    let run = r#"exec "$APOLLINAIRE_TEST_BIN" play "$APOLLINAIRE_TEST_PROJECT" --loops 2"#;
    if let Some((success, output)) =
        check_with("script", &["-q", "-e", "-c", run, "/dev/null"], &env)
    {
        assert!(success, "{output:?}");
        assert_eq!(
            output.replace("\r\n", "\n"),
            "\x1b[2J\x1b[H\x1b[Hfirst \x1b[Hsecond\x1b[Hfirst \x1b[Hsecond\n"
        );
    }
    std::fs::remove_dir_all(dir).unwrap();
}

#[cfg(unix)]
#[test]
fn completions_parse_in_each_shell_and_the_manual_renders() {
    // pwsh -Command appends any later argument to its command text, so the file comes by
    // environment variable.
    const PARSE_PS1: &str = "$errors = $null; \
        [System.Management.Automation.Language.Parser]::ParseFile($env:COMPLETIONS, [ref]$null, [ref]$errors) > $null; \
        if ($errors) { $errors; exit 1 }";
    let dir = scratch("completions");
    for (shell, file, program, check) in [
        ("bash", "apollinaire.bash", "bash", &["-n", "FILE"][..]),
        ("zsh", "_apollinaire", "zsh", &["-n", "FILE"][..]),
        (
            "fish",
            "apollinaire.fish",
            "fish",
            &["--no-execute", "FILE"][..],
        ),
        (
            "powershell",
            "apollinaire.ps1",
            "pwsh",
            &["-NoProfile", "-NonInteractive", "-Command", PARSE_PS1][..],
        ),
    ] {
        let script = cli(&["completions", shell]);
        assert!(script.status.success(), "{}", text(&script.stderr));
        assert!(text(&script.stdout).contains("apollinaire"));
        let path = dir.join(file);
        std::fs::write(&path, &script.stdout).unwrap();
        let path = path.to_str().unwrap();
        let args: Vec<_> = check
            .iter()
            .map(|arg| if *arg == "FILE" { path } else { *arg })
            .collect();
        if let Some((parsed, said)) = check_with(program, &args, &[("COMPLETIONS", path)]) {
            assert!(parsed, "{program} rejects the {shell} completions: {said}");
        }
    }
    let page = cli(&["man"]);
    assert!(page.status.success(), "{}", text(&page.stderr));
    let path = dir.join("apollinaire.1");
    std::fs::write(&path, &page.stdout).unwrap();
    // `man -l` is man-db's; other systems' man may not read a local file.
    let env = [("MANPAGER", "cat"), ("MANWIDTH", "80")];
    if cfg!(target_os = "linux")
        && let Some((rendered, shown)) = check_with("man", &["-l", path.to_str().unwrap()], &env)
    {
        assert!(rendered, "man cannot render the page: {shown}");
        assert!(
            shown.contains("APOLLINAIRE COMPLETIONS") && shown.contains("--solution"),
            "{shown}"
        );
    }
    let refused = cli(&["man", "--output", dir.join("copy.1").to_str().unwrap()]);
    assert!(!refused.status.success() && refused.stdout.is_empty());
    std::fs::remove_dir_all(&dir).unwrap();
}

/// The command fails, prints nothing on stdout and names `reason` on stderr.
fn refused(output: &std::process::Output, reason: &str) {
    assert!(!output.status.success(), "{}", text(&output.stdout));
    assert!(output.stdout.is_empty());
    assert!(
        text(&output.stderr).contains(reason),
        "{}",
        text(&output.stderr)
    );
}

#[test]
fn say_draws_each_border_style_with_a_tail() {
    let tail = "  \\            \n   \\           \n";
    for (style, top, side, bottom) in [
        ("plain", "+-------------+", '|', "+-------------+"),
        ("rounded", ".-------------.", '|', "'-------------'"),
        ("dotted", "...............", ':', ":.............:"),
        ("heavy", "#=============#", '#', "#=============#"),
    ] {
        let said = cli(&["say", "Hello there", "--style", style]);
        assert!(said.status.success(), "{}", text(&said.stderr));
        assert_eq!(
            text(&said.stdout),
            format!("{top}\n{side} Hello there {side}\n{bottom}\n{tail}"),
            "{style}"
        );
    }
    assert_eq!(
        cli(&["say", "Hello there"]).stdout,
        cli(&["say", "Hello there", "--style", "plain"]).stdout
    );
    assert!(
        !cli(&["say", "Hello there", "--style", "wavy"])
            .status
            .success()
    );
    let project = cli(&["say", "Hello there", "--format", "json"]);
    let project = apollinaire_ascii::Animation::from_json(text(&project.stdout)).unwrap();
    assert_eq!((project.width(), project.height()), (15, 5));
}

#[test]
fn say_wraps_at_spaces_and_splits_words_longer_than_the_width() {
    let said = cli(&["say", "a  supercalifragilistic word", "--width", "8"]);
    assert_eq!(
        text(&said.stdout),
        "+----------+\n| a        |\n| supercal |\n| ifragili |\n| stic     |\n| word     |\n\
         +----------+\n  \\         \n   \\        \n"
    );
    let lines = cli(&["say", "one\n\ntwo"]);
    assert_eq!(
        text(&lines.stdout),
        "+-----+\n| one |\n|     |\n| two |\n+-----+\n  \\    \n   \\   \n"
    );
    let widest = "x".repeat(508);
    let said = cli(&["say", &widest, "--width", "508"]);
    assert!(said.status.success(), "{}", text(&said.stderr));
    assert_eq!(text(&said.stdout).lines().next().unwrap().len(), 512);
    for width in ["0", "509"] {
        refused(
            &cli(&["say", "hi", "--width", width]),
            "Bubble width must be 1 to 508 columns",
        );
    }
    let fits = cli(&["say", &"x\n".repeat(252)]);
    assert_eq!(text(&fits.stdout).lines().count(), 256);
    refused(
        &cli(&["say", &"x\n".repeat(253)]),
        "The message wraps to more than 252 rows",
    );
}

#[test]
fn say_refuses_empty_messages_and_characters_outside_printable_ascii() {
    for message in ["", "   ", "\n\n"] {
        refused(&cli(&["say", message]), "The message is empty");
    }
    refused(&cli_stdin(&["say"], b""), "The message is empty");
    // Wide and combining characters, like tabs, are not printable ASCII.
    refused(
        &cli(&["say", "\u{4f60}\u{597d}"]),
        "Only printable ASCII is allowed: byte 0 is 0xe4",
    );
    refused(
        &cli(&["say", "cafe\u{301}"]),
        "Only printable ASCII is allowed: byte 4 is 0xcc",
    );
    refused(
        &cli(&["say", "one\ttwo"]),
        "Only printable ASCII is allowed: byte 3 is 0x09",
    );
    // The offset counts both bytes of a CRLF; a lone CR is refused.
    refused(
        &cli(&["say", "ok\r\n\t"]),
        "Only printable ASCII is allowed: byte 4 is 0x09",
    );
    refused(
        &cli(&["say", "a\rb"]),
        "Only printable ASCII is allowed: byte 1 is 0x0d",
    );
    refused(
        &cli_stdin(
            &["say"],
            &vec![b'x'; apollinaire_ascii::MAX_INPUT_BYTES + 1],
        ),
        "Standard input exceeds the 16 MiB input limit",
    );
}

#[test]
fn say_drops_spaces_at_the_ends_of_a_line() {
    let said = cli(&["say", "  a   b  "]);
    assert_eq!(
        text(&said.stdout),
        "+-----+\n| a b |\n+-----+\n  \\    \n   \\   \n"
    );
}

#[test]
fn say_reads_the_message_or_the_art_from_stdin() {
    let said = cli_stdin(&["say"], b"Hi from\r\nstdin\r\n");
    assert!(said.status.success(), "{}", text(&said.stderr));
    assert_eq!(
        text(&said.stdout),
        "+---------+\n| Hi from |\n| stdin   |\n+---------+\n  \\        \n   \\       \n"
    );
    let dir = scratch("say");
    let art = dir.join("cat.txt");
    std::fs::write(&art, " /\\_/\\\n( o.o )\n > ^ <\n").unwrap();
    let expected = "+----+ \n| Hi | \n+----+ \n  \\    \n   \\   \n /\\_/\\ \n( o.o )\n > ^ < \n";
    let from_file = cli(&["say", "Hi", "--art-file", art.to_str().unwrap()]);
    assert_eq!(
        text(&from_file.stdout),
        expected,
        "{}",
        text(&from_file.stderr)
    );
    let art_from_stdin = cli_stdin(
        &["say", "Hi", "--art-file", "-"],
        &std::fs::read(&art).unwrap(),
    );
    assert_eq!(text(&art_from_stdin.stdout), expected);
    let message_from_stdin = cli_stdin(&["say", "--art-file", art.to_str().unwrap()], b"Hi");
    assert_eq!(text(&message_from_stdin.stdout), expected);

    let catalogue = cli(&["say", "Hi", "--art", "cat"]);
    let frame = apollinaire_ascii::Frame::from_text(text(&catalogue.stdout)).unwrap();
    let cat = apollinaire_ascii::art::template("cat").unwrap();
    assert_eq!(frame.crop(0, 5, cat.width(), cat.height()).unwrap(), cat);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn say_draws_the_art_of_a_cow_file_without_running_it() {
    let dir = scratch("say-cow");
    let cow = dir.join("owl.COW");
    std::fs::write(
        &cow,
        "$the_cow = <<\"EOC\";\n  $thoughts\n   $thoughts ($eyes)\nEOC\n",
    )
    .unwrap();
    let said = cli_stdin(&["say", "--art-file", cow.to_str().unwrap()], b"Hoo");
    assert_eq!(
        text(&said.stdout),
        "+-----+  \n| Hoo |  \n+-----+  \n  \\      \n   \\ (oo)\n",
        "{}",
        text(&said.stderr)
    );
    // A line of Perl outside the art is refused.
    std::fs::write(&cow, "$eyes = '..';\n$the_cow = <<EOC;\nx\nEOC\n").unwrap();
    refused(
        &cli(&["say", "Hoo", "--art-file", cow.to_str().unwrap()]),
        "Line 1: only the art is read",
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn say_refuses_missing_animated_or_conflicting_art() {
    let dir = scratch("say-art");
    let missing = dir.join("missing.txt");
    refused(
        &cli(&["say", "Hi", "--art-file", missing.to_str().unwrap()]),
        "Cannot read",
    );
    refused(
        &cli_stdin(&["say", "--art-file", "-"], b"Hi"),
        "The message and --art-file cannot both come from stdin",
    );
    let movie = dir.join("movie.json");
    let animate = [
        "animate", "wave", "--frames", "2", "--width", "4", "--height", "2", "--output",
    ];
    assert!(
        cli(&[&animate[..], &[movie.to_str().unwrap()]].concat())
            .status
            .success()
    );
    refused(
        &cli(&["say", "Hi", "--art-file", movie.to_str().unwrap()]),
        "--art-file needs a static frame",
    );
    // 3 bubble rows and 2 tail rows leave 251 rows for the art.
    let tallest = dir.join("tallest.txt");
    std::fs::write(&tallest, "x\n".repeat(251)).unwrap();
    let fits = cli(&["say", "Hi", "--art-file", tallest.to_str().unwrap()]);
    assert_eq!(
        text(&fits.stdout).lines().count(),
        256,
        "{}",
        text(&fits.stderr)
    );
    let tall = dir.join("tall.txt");
    std::fs::write(&tall, "x\n".repeat(252)).unwrap();
    refused(
        &cli(&["say", "Hi", "--art-file", tall.to_str().unwrap()]),
        "Dimensions must be",
    );
    refused(
        &cli(&["say", "Hi", "--art", "no-such-piece"]),
        "Unknown artwork",
    );
    let both = cli(&[
        "say",
        "Hi",
        "--art",
        "cat",
        "--art-file",
        tall.to_str().unwrap(),
    ]);
    refused(&both, "cannot be used with");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn edit_checks_its_file_and_options_before_needing_a_terminal() {
    let dir = scratch("edit");
    let new = dir.join("new.txt");
    let existing = dir.join("old.txt");
    std::fs::write(&existing, "old\n").unwrap();
    let layered = dir.join("layered.json");
    let two = r#"{"format":"asciiforge","version":2,"width":1,"height":1,"loop":false,"layers":[{"name":"a","visible":true},{"name":"b","visible":true}],"frames":[{"duration_ms":10,"layers":["x"," "]}]}"#;
    std::fs::write(&layered, two).unwrap();
    let keyed = dir.join("keyed.json");
    let three = r#"{"format":"asciiforge","version":3,"width":1,"height":1,"loop":false,"layers":[{"name":"Layer 1","visible":true,"motion":{"x":[{"frame":0,"value":0.5,"easing":"hold"}]}}],"frames":[{"duration_ms":10,"layers":["x"]}]}"#;
    std::fs::write(&keyed, three).unwrap();
    // One visible layer named Layer 1, but in a group, which a plain animation cannot hold.
    let grouped = dir.join("grouped.json");
    let one = r#"{"format":"asciiforge","version":2,"width":1,"height":1,"loop":false,"layers":[{"name":"Layer 1","visible":true,"group":"G"}],"frames":[{"duration_ms":10,"layers":["x"]}]}"#;
    std::fs::write(&grouped, one).unwrap();
    let path = |p: &std::path::Path| p.to_str().unwrap().to_string();
    for (args, error) in [
        (
            vec![path(&new)],
            "Editing needs a terminal for input and output",
        ),
        (
            vec![path(&existing)],
            "Editing needs a terminal for input and output",
        ),
        (
            vec![path(&layered)],
            "This project uses layers, groups, keyframes or elements; merge its layers in the browser editor first",
        ),
        (
            vec![path(&keyed)],
            "This project uses layers, groups, keyframes or elements; merge its layers in the browser editor first",
        ),
        (
            vec![path(&grouped)],
            "This project uses layers, groups, keyframes or elements; merge its layers in the browser editor first",
        ),
        (vec!["-".into()], "Edit needs a .txt or .json file"),
        (
            vec![path(&dir.join("art.html"))],
            "Edit needs a .txt or .json file",
        ),
        // Saving would replace ANSI art with plain text, so it is imported to .txt instead.
        (
            vec![path(&dir.join("art.ans"))],
            "Edit needs a .txt or .json file",
        ),
        (
            vec![path(&existing), "--width".into(), "5".into()],
            "--width and --height apply only to a new file",
        ),
        (
            vec![path(&new), "--height".into(), "0".into()],
            "Dimensions must be 1..=512 columns and 1..=256 rows",
        ),
        (
            vec![path(&new), "--output".into(), path(&dir.join("x.txt"))],
            "Edit does not accept export options",
        ),
    ] {
        let mut argv = vec!["edit".to_string()];
        argv.extend(args);
        let argv: Vec<&str> = argv.iter().map(String::as_str).collect();
        let output = cli(&argv);
        assert!(!output.status.success(), "{argv:?}");
        assert_eq!(
            text(&output.stderr),
            format!("apollinaire: {error}\n"),
            "{argv:?}"
        );
        assert!(output.stdout.is_empty(), "{argv:?}");
    }
    assert!(!new.exists(), "nothing is created without a save");
    assert_eq!(std::fs::read_to_string(&existing).unwrap(), "old\n");
    assert_eq!(std::fs::read_to_string(&layered).unwrap(), two);
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn groups_change_no_export_or_check() {
    let dir = scratch("groups-ignored");
    let project = dir.join("project.json");
    // Every output of a file, for the same file name.
    let outputs = |json: &serde_json::Value| {
        std::fs::write(&project, json.to_string()).unwrap();
        let input = project.to_str().unwrap();
        let mut outputs: Vec<_> = [
            "json",
            "html",
            "cast",
            "react",
            "ink",
            "opentui",
            "bubbletea",
        ]
        .into_iter()
        .map(|format| cli(&["import", input, "--format", format]))
        .collect();
        // Text holds one frame; the second shows the keyframed layer moved.
        outputs.push(cli(&["import", input, "--format", "text", "--frame", "1"]));
        outputs.push(cli(&["check", input]));
        outputs
            .into_iter()
            .map(|output| (output.status.code(), output.stdout, output.stderr))
            .collect::<Vec<_>>()
    };
    let fixtures =
        std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/project_json");
    for name in ["version-3-groups.json", "version-2.json"] {
        let text = std::fs::read_to_string(fixtures.join(name)).unwrap();
        let mut plain: serde_json::Value = serde_json::from_str(&text).unwrap();
        let mut grouped = plain.clone();
        for layer in plain["layers"].as_array_mut().unwrap() {
            layer.as_object_mut().unwrap().remove("group");
        }
        for layer in grouped["layers"].as_array_mut().unwrap() {
            layer
                .as_object_mut()
                .unwrap()
                .entry("group")
                .or_insert("All".into());
        }
        let plain_outputs = outputs(&plain);
        assert!(
            plain_outputs.iter().all(|(code, ..)| *code == Some(0)),
            "{name}"
        );
        assert_eq!(outputs(&grouped), plain_outputs, "{name}");
    }
    std::fs::remove_dir_all(&dir).unwrap();
}

#[cfg(unix)]
#[test]
fn edit_refuses_a_link_to_a_missing_file() {
    let dir = scratch("edit-link");
    let link = dir.join("link.txt");
    std::os::unix::fs::symlink(dir.join("missing.txt"), &link).unwrap();
    let output = cli(&["edit", link.to_str().unwrap()]);
    assert!(!output.status.success());
    assert_eq!(
        text(&output.stderr),
        format!(
            "apollinaire: {} is a link to a missing file\n",
            link.display()
        )
    );
    std::fs::remove_dir_all(&dir).unwrap();
}

/// Run the CLI with the given stdout and return its exit status and stderr.
fn cli_stdout(args: &[&str], stdout: impl Into<std::process::Stdio>) -> std::process::Output {
    Command::new(env!("CARGO_BIN_EXE_apollinaire"))
        .args(args)
        .stdout(stdout)
        .stderr(std::process::Stdio::piped())
        .spawn()
        .unwrap()
        .wait_with_output()
        .unwrap()
}

// `apollinaire man | head -3`: the reader has what it asked for, so that is no failure.
#[test]
fn a_reader_that_closed_the_pipe_ends_every_command_quietly() {
    let dir = scratch("closed-pipe");
    let drawing = dir.join("drawing.txt");
    std::fs::write(&drawing, "ab\ncd\n").unwrap();
    let picture = dir.join("a.png");
    image::DynamicImage::new_rgba8(16, 8)
        .save(&picture)
        .unwrap();
    let out = dir.join("out");
    for args in [
        &["man"][..],
        &["completions", "bash"],
        &["list"],
        &["list", "--tag", "ghost"],
        &["art", "ghost"],
        &["check", drawing.to_str().unwrap()],
        &[
            "image",
            picture.to_str().unwrap(),
            "--width",
            "8",
            "--output-dir",
            out.to_str().unwrap(),
        ],
    ] {
        let (reader, writer) = std::io::pipe().unwrap();
        drop(reader);
        let output = cli_stdout(args, writer);
        assert!(
            output.status.success() && output.stderr.is_empty(),
            "{args:?}: {:?}, {}",
            output.status,
            text(&output.stderr)
        );
    }
    // The batch still converted its input after the reader left.
    assert!(out.join("a.png.txt").exists());
    std::fs::remove_dir_all(&dir).unwrap();
}

// Any other failure to write is still reported: only a closed pipe is the reader's choice.
#[cfg(target_os = "linux")]
#[test]
fn output_to_a_full_device_is_reported_as_a_failure() {
    for args in [
        &["man"][..],
        &["completions", "bash"],
        &["list"],
        &["art", "ghost"],
    ] {
        let full = std::fs::OpenOptions::new()
            .write(true)
            .open("/dev/full")
            .unwrap();
        let output = cli_stdout(args, full);
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(
            text(&output.stderr).starts_with("apollinaire: Output failed: "),
            "{args:?}: {}",
            text(&output.stderr)
        );
    }
}

#[test]
fn table_lays_out_tab_separated_rows_or_a_chosen_separator() {
    let drops = cli_stdin(&["table", "-"], b"Item\tQty\r\nLobster\t28\r\n");
    assert!(drops.status.success(), "{}", text(&drops.stderr));
    assert_eq!(
        text(&drops.stdout),
        "+---------+-----+\n| Item    | Qty |\n+---------+-----+\n| Lobster | 28  |\n+---------+-----+\n"
    );
    let dir = scratch("table");
    let rows = dir.join("rows.csv");
    std::fs::write(&rows, "a,b\nc\n").unwrap();
    let path = rows.to_str().unwrap();
    for (args, expected) in [
        (
            &["--separator", ",", "--rules", "every"][..],
            "+---+---+\n| a | b |\n+---+---+\n| c |   |\n+---+---+\n",
        ),
        (
            &["--separator", ",", "--rules", "none"][..],
            "+---+---+\n| a | b |\n| c |   |\n+---+---+\n",
        ),
        // A comma is not the default separator, so each line is one cell.
        (&[][..], "+-----+\n| a,b |\n+-----+\n| c   |\n+-----+\n"),
    ] {
        let output = cli(&[&["table", path][..], args].concat());
        assert_eq!(text(&output.stdout), expected, "{args:?}");
    }
    let tabbed = cli_stdin(&["table", "-", "--separator", "\t"], b"a\tb");
    assert_eq!(text(&tabbed.stdout), "+---+---+\n| a | b |\n+---+---+\n");
    refused(
        &cli(&["table", path, "--separator", "::"]),
        "Use tab or one printable ASCII character",
    );
    refused(
        &cli_stdin(&["table", "-"], b"\n\n"),
        "A table needs at least one row of text",
    );
    // Like every still result, a table can be saved as a JSON project.
    let json = cli_stdin(&["table", "-", "--format", "json"], b"x");
    assert!(
        text(&json.stdout).starts_with('{'),
        "{}",
        text(&json.stderr)
    );
}

#[test]
fn tree_draws_an_indented_outline_from_a_file_or_stdin() {
    let dir = scratch("tree");
    let outline = dir.join("outline.txt");
    std::fs::write(&outline, "Gielinor\n  Misthalin\n    Varrock\n  Asgarnia\n").unwrap();
    let expected = "Gielinor       \n|-- Misthalin  \n|   `-- Varrock\n`-- Asgarnia   \n";
    let from_file = cli(&["tree", outline.to_str().unwrap()]);
    assert_eq!(
        text(&from_file.stdout),
        expected,
        "{}",
        text(&from_file.stderr)
    );
    let from_stdin = cli_stdin(&["tree", "-"], &std::fs::read(&outline).unwrap());
    assert_eq!(text(&from_stdin.stdout), expected);
    refused(
        &cli_stdin(&["tree", "-"], b"a\n    b\n  c\n"),
        "Line 3: its indentation matches no outer line",
    );
}

#[test]
fn diagram_lays_out_a_mermaid_flowchart_from_a_file_or_stdin() {
    let dir = scratch("diagram");
    let source = dir.join("flow.md");
    std::fs::write(&source, "```mermaid\ngraph LR\n  Ask -->|yes| Go\n```\n").unwrap();
    let expected = "+-----+     +----+\n| Ask +-yes>| Go |\n+-----+     +----+\n";
    let from_file = cli(&["diagram", source.to_str().unwrap()]);
    assert_eq!(
        text(&from_file.stdout),
        expected,
        "{}",
        text(&from_file.stderr)
    );
    let from_stdin = cli_stdin(&["diagram", "-"], &std::fs::read(&source).unwrap());
    assert_eq!(text(&from_stdin.stdout), expected);
    refused(
        &cli_stdin(&["diagram", "-"], b"graph TD\nsubgraph one\n"),
        "Line 2: the subgraph has no end",
    );
    // Mermaid's entity codes print as their characters.
    let coded = cli_stdin(&["diagram", "-"], b"graph LR\n  A[a#59;b] -->|#quot;| B\n");
    assert_eq!(
        text(&coded.stdout),
        "+-----+   +---+\n| a;b +-\">| B |\n+-----+   +---+\n",
        "{}",
        text(&coded.stderr)
    );
    let sequence = cli_stdin(&["diagram", "-"], b"sequenceDiagram\n  A->>B: hi\n");
    assert_eq!(
        text(&sequence.stdout),
        "+---+  +---+\n| A |  | B |\n+-+-+  +-+-+\n  |  hi  |  \n  |----->|  \n+-+-+  +-+-+\n| A |  | B |\n+---+  +---+\n",
        "{}",
        text(&sequence.stderr)
    );
    refused(
        &cli_stdin(&["diagram", "-"], b"unknownDiagram\n"),
        "Line 1: a Mermaid diagram starts with flowchart, graph, sequenceDiagram, stateDiagram-v2, classDiagram, erDiagram, gantt, pie, gitGraph, timeline, journey, mindmap, block, architecture-beta, quadrantChart, xychart-beta, kanban, treemap-beta, packet-beta, treeView-beta, sankey-beta, info, radar-beta, requirementDiagram, ishikawa-beta, venn-beta, cynefin-beta, wardley-beta, C4Context, usecase-beta, eventmodeling, swimlane-beta, agentflow, railroad-beta or zenuml",
    );
    let quadrant = cli_stdin(
        &["diagram", "-"],
        b"quadrantChart\n  title Matrix\n  A: [0.8, 0.9]\n",
    );
    assert!(
        quadrant.status.success() && text(&quadrant.stdout).contains("Matrix"),
        "{}",
        text(&quadrant.stderr)
    );
    let xy = cli_stdin(
        &["diagram", "-"],
        b"xychart-beta\n  x-axis [Q1, Q2]\n  bar [10, 20]\n",
    );
    assert!(
        xy.status.success() && text(&xy.stdout).contains("Q1"),
        "{}",
        text(&xy.stderr)
    );
    let best = cli_stdin(
        &["diagram", "--best-effort", "-"],
        b"flowchart LR\n  A --> B\n  C -->\n",
    );
    assert!(
        best.status.success()
            && text(&best.stdout).contains("A")
            && text(&best.stderr).contains("warning:"),
        "{}",
        text(&best.stderr)
    );
    let state = cli_stdin(&["diagram", "-"], b"stateDiagram-v2\n  [*] --> Ready\n");
    assert!(
        text(&state.stdout).contains("| (*) |"),
        "{}",
        text(&state.stderr)
    );
    let class = cli_stdin(&["diagram", "-"], b"classDiagram\n  Animal <|-- Dog\n");
    assert!(
        text(&class.stdout).contains("Animal"),
        "{}",
        text(&class.stderr)
    );
    let er = cli_stdin(
        &["diagram", "-"],
        b"erDiagram\n  USER ||--o{ ORDER : places\n",
    );
    assert!(
        text(&er.stdout).contains("||--o{ places"),
        "{}",
        text(&er.stderr)
    );
    let gantt = cli_stdin(
        &["diagram", "-"],
        b"gantt
  Build :2026-01-01, 3d
",
    );
    assert_eq!(
        text(&gantt.stdout),
        "Build ==============================\n      +-------------------+---------\n      2026-01-01          2026-01-03\n= task                              \n",
        "{}",
        text(&gantt.stderr)
    );
    let block_out = cli_stdin(
        &["diagram", "-"],
        b"block-beta\n  columns 2\n  a[\"Alpha\"] b[\"Beta\"]\n",
    );
    assert!(
        text(&block_out.stdout).contains("Alpha") && text(&block_out.stdout).contains("Beta"),
        "{}",
        text(&block_out.stderr)
    );
    let arch_out = cli_stdin(
        &["diagram", "-"],
        b"architecture-beta\n  service api[API]\n  service db[DB]\n  api:R --> L:db\n",
    );
    assert!(
        text(&arch_out.stdout).contains("API") && text(&arch_out.stdout).contains("DB"),
        "{}",
        text(&arch_out.stderr)
    );
    let narrow = cli_stdin(
        &["diagram", "--max-width", "20", "-"],
        b"graph LR\n  A[Start] --> B[Middle] --> C[Finish]\n",
    );
    assert!(narrow.status.success(), "{}", text(&narrow.stderr));
    assert!(text(&narrow.stdout).lines().all(|line| line.len() <= 20));
    let md_in = "# Title\n\n```mermaid\ngraph LR\n  A --> B\n```\n\nFooter.\n";
    let md_out = cli_stdin(&["diagram", "--markdown", "-"], md_in.as_bytes());
    assert!(md_out.status.success(), "{}", text(&md_out.stderr));
    let md_text = text(&md_out.stdout);
    assert!(md_text.starts_with("# Title\n\n```text\n"), "{md_text}");
    assert!(md_text.ends_with("```\n\nFooter.\n"), "{md_text}");
    let md_file = dir.join("doc.md");
    let md_dest = dir.join("out.md");
    std::fs::write(&md_file, md_in).unwrap();
    let md_written = cli(&[
        "diagram",
        "--markdown",
        md_file.to_str().unwrap(),
        "--output",
        md_dest.to_str().unwrap(),
    ]);
    assert!(md_written.status.success(), "{}", text(&md_written.stderr));
    assert_eq!(std::fs::read_to_string(&md_dest).unwrap(), md_text);
    refused(
        &cli_stdin(
            &["diagram", "--markdown", "--format", "json", "-"],
            md_in.as_bytes(),
        ),
        "--markdown outputs Markdown text and does not take --format or --frame",
    );
    refused(
        &cli_stdin(
            &["diagram", "--markdown", "--frame", "0", "-"],
            md_in.as_bytes(),
        ),
        "--markdown outputs Markdown text and does not take --format or --frame",
    );
}

#[test]
fn ansi_and_cp437_art_files_load_as_ascii_by_their_extension() {
    let dir = scratch("ansi");
    // A red CP437 box with a SAUCE record giving 6 columns, as an ANSI editor saves it.
    let mut art = b"\x1b[31m\xda\xc4\xc4\xbf\r\n\xc0\xc4\xc4\xd9\x1b[0m\x1a".to_vec();
    let mut sauce = b"SAUCE00".to_vec();
    sauce.resize(94, b' ');
    sauce.extend([1, 1, 6, 0]);
    sauce.resize(128, 0);
    art.extend(sauce);
    let expected = "+--+  \n+--+  \n";
    for name in ["box.ans", "BOX.ASC", "box.nfo", "box.diz"] {
        let path = dir.join(name);
        std::fs::write(&path, &art).unwrap();
        let imported = cli(&["import", path.to_str().unwrap()]);
        assert_eq!(
            text(&imported.stdout),
            expected,
            "{name}: {}",
            text(&imported.stderr)
        );
    }
    // Every command that reads art takes it, and a broken file is refused by name.
    let path = dir.join("box.ans");
    let checked = cli(&["check", path.to_str().unwrap()]);
    assert_eq!(
        text(&checked.stdout),
        "Valid ASCII: 6 x 2, 1 frame(s), 100 ms\n"
    );
    let empty = dir.join("empty.ans");
    std::fs::write(&empty, b"\x1b[0m\x1a").unwrap();
    refused(
        &cli(&["import", empty.to_str().unwrap()]),
        "The file draws no characters",
    );
    // UTF-8 ANSI art is read by its .utf8.ans name.
    let utf8 = dir.join("box.utf8.ans");
    std::fs::write(&utf8, "\x1b[31m┌──┐\r\n└──┘\x1b[0m").unwrap();
    let imported = cli(&["import", utf8.to_str().unwrap(), "--format", "text"]);
    assert_eq!(
        text(&imported.stdout),
        "+--+\n+--+\n",
        "{}",
        text(&imported.stderr)
    );
    // The same bytes named .txt are still text, which must be printable ASCII.
    let txt = dir.join("box.txt");
    std::fs::write(&txt, &art).unwrap();
    refused(&cli(&["import", txt.to_str().unwrap()]), "UTF-8");
}

#[test]
fn model_draws_an_obj_or_stl_file_turning() {
    let dir = scratch("model");
    let cube = dir.join("cube.obj");
    let mut obj = String::new();
    for corner in 0..8 {
        let [x, y, z] = [corner & 1, (corner >> 1) & 1, (corner >> 2) & 1];
        obj += &format!("v {x} {y} {z}\n");
    }
    obj += "f 1 2 4 3\nf 5 6 8 7\nf 1 2 6 5\nf 3 4 8 7\nf 1 3 7 5\nf 2 4 8 6\n";
    std::fs::write(&cube, obj).unwrap();
    let path = cube.to_str().unwrap();
    let json = cli(&[
        "model", path, "--width", "20", "--height", "10", "--frames", "4",
    ]);
    let project = apollinaire_ascii::Animation::from_json(text(&json.stdout)).unwrap();
    assert_eq!(project.frames().len(), 4, "{}", text(&json.stderr));
    let frame = cli(&[
        "model", path, "--width", "20", "--height", "10", "--frames", "4", "--spin", "xy",
        "--light", "front", "--ramp", "simple", "--format", "text", "--frame", "1",
    ]);
    let drawn = text(&frame.stdout);
    assert_eq!(drawn.lines().count(), 10, "{}", text(&frame.stderr));
    assert!(drawn.bytes().all(|b| b" .oO#\n".contains(&b)) && drawn.contains('#'));
    // Every spin and light named on the command line reaches the library's own.
    use apollinaire_ascii::model::{self, ModelOptions};
    let mesh = model::read("cube.obj", &std::fs::read(&cube).unwrap()).unwrap();
    let spins = [
        ("y", model::Spin::Y),
        ("x", model::Spin::X),
        ("xy", model::Spin::XY),
    ];
    let lights = [
        ("top-left", model::Light::TopLeft),
        ("top", model::Light::Top),
        ("front", model::Light::Front),
        ("left", model::Light::Left),
        ("right", model::Light::Right),
    ];
    let choices = spins
        .map(|(name, spin)| {
            (
                ["--spin", name],
                ModelOptions {
                    spin,
                    ..Default::default()
                },
            )
        })
        .into_iter()
        .chain(lights.map(|(name, light)| {
            (
                ["--light", name],
                ModelOptions {
                    light,
                    ..Default::default()
                },
            )
        }));
    for (flag, options) in choices {
        let options = ModelOptions {
            width: 20,
            height: 10,
            frames: 4,
            ..options
        };
        let output = cli(&[
            &[
                "model", path, "--width", "20", "--height", "10", "--frames", "4",
            ][..],
            &flag[..],
        ]
        .concat());
        assert_eq!(
            apollinaire_ascii::Animation::from_json(text(&output.stdout)).unwrap(),
            model::render(&mesh, &options).unwrap(),
            "{flag:?}"
        );
    }
    refused(
        &cli(&["model", path, "--frames", "601"]),
        "An animation has 1 to 600 frames",
    );
    let gltf = dir.join("cube.gltf");
    std::fs::write(&gltf, "{}").unwrap();
    refused(&cli(&["model", gltf.to_str().unwrap()]), ".stl or .obj");
    refused(&cli(&["model", path, "--spin", "z"]), "invalid value");
}

#[test]
fn image_shapes_match_each_cell_and_refuse_ramp_options() {
    let dir = scratch("shapes");
    // font8x8's A, each bitmap row drawn twice, as a plain PGM.
    let a: [u8; 8] = [0x0C, 0x1E, 0x33, 0x33, 0x3F, 0x33, 0x33, 0x00];
    let mut pgm = String::from("P2\n8 16\n1\n");
    for y in 0..16 {
        for x in 0..8 {
            pgm.push_str(if a[y / 2] >> x & 1 == 1 { "1 " } else { "0 " });
        }
        pgm.push('\n');
    }
    let picture = dir.join("a.pgm");
    std::fs::write(&picture, pgm).unwrap();
    let path = picture.to_str().unwrap();
    let shaped = cli(&["image", path, "--shapes", "--width", "1", "--height", "1"]);
    assert!(shaped.status.success(), "{}", text(&shaped.stderr));
    assert_eq!(text(&shaped.stdout), "A\n");
    for option in ["--dither", "--edges", "--edge-glyphs"] {
        refused(
            &cli(&["image", path, "--shapes", option]),
            "cannot be used with",
        );
    }
    refused(
        &cli(&["image", path, "--shapes", "--ramp", "simple"]),
        "cannot be used with",
    );
    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn image_notices_dark_artwork_on_transparent_background() {
    let dir = scratch("blank-alpha");
    let mut emblem = image::RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 0, 0]));
    for i in 4..12 {
        emblem.put_pixel(8, i, image::Rgba([0, 0, 0, 255]));
        emblem.put_pixel(i, 8, image::Rgba([0, 0, 0, 255]));
    }
    let emblem_path = dir.join("emblem.png");
    emblem.save(&emblem_path).unwrap();
    let path = emblem_path.to_str().unwrap();

    let default_run = cli(&["image", path, "--width", "8", "--height", "4"]);
    assert!(default_run.status.success());
    assert!(
        text(&default_run.stdout)
            .chars()
            .all(|c| c == ' ' || c == '\n')
    );
    let notice = text(&default_run.stderr);
    assert!(
        notice.contains("dark artwork on a transparent background"),
        "{notice}"
    );
    assert!(notice.contains("--background 255 --invert"), "{notice}");

    let inverted = cli(&[
        "image",
        path,
        "--width",
        "8",
        "--height",
        "4",
        "--background",
        "255",
        "--invert",
    ]);
    assert!(inverted.status.success());
    assert!(
        text(&inverted.stdout)
            .chars()
            .any(|c| c != ' ' && c != '\n')
    );
    assert!(
        text(&inverted.stderr).is_empty(),
        "{}",
        text(&inverted.stderr)
    );

    let default_edges = cli(&["image", path, "--width", "8", "--height", "4", "--edges"]);
    assert!(default_edges.status.success());
    let edge_notice = text(&default_edges.stderr);
    assert!(
        edge_notice.contains("try --background 255"),
        "{edge_notice}"
    );
    assert!(!edge_notice.contains("--invert"), "{edge_notice}");

    let edged = cli(&[
        "image",
        path,
        "--width",
        "8",
        "--height",
        "4",
        "--background",
        "255",
        "--edges",
    ]);
    assert!(edged.status.success());
    let edged_out = text(&edged.stdout);
    assert!(edged_out.chars().any(|c| c != ' ' && c != '\n'));
    assert!(edged_out.starts_with(' '), "{edged_out:?}");
    assert!(text(&edged.stderr).is_empty(), "{}", text(&edged.stderr));

    // Partially transparent dark artwork still triggers the notice.
    let mut semi = image::RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 0, 0]));
    for i in 4..12 {
        semi.put_pixel(8, i, image::Rgba([0, 0, 0, 128]));
        semi.put_pixel(i, 8, image::Rgba([0, 0, 0, 128]));
    }
    let semi_path = dir.join("semi.png");
    semi.save(&semi_path).unwrap();
    let semi_run = cli(&[
        "image",
        semi_path.to_str().unwrap(),
        "--width",
        "8",
        "--height",
        "4",
    ]);
    assert!(semi_run.status.success());
    assert!(
        text(&semi_run.stderr).contains("--background 255 --invert"),
        "{}",
        text(&semi_run.stderr)
    );

    // Light artwork and faint light pixels on transparency do not trigger the notice.
    let mut light = image::RgbaImage::from_pixel(16, 16, image::Rgba([0, 0, 0, 0]));
    for i in 4..12 {
        light.put_pixel(8, i, image::Rgba([255, 255, 255, 255]));
    }
    let light_path = dir.join("light.png");
    light.save(&light_path).unwrap();
    let light_run = cli(&[
        "image",
        light_path.to_str().unwrap(),
        "--width",
        "8",
        "--height",
        "4",
    ]);
    assert!(light_run.status.success());
    assert!(
        text(&light_run.stdout)
            .chars()
            .any(|c| c != ' ' && c != '\n')
    );
    assert!(
        text(&light_run.stderr).is_empty(),
        "{}",
        text(&light_run.stderr)
    );

    let mut faint = image::RgbaImage::from_pixel(8, 8, image::Rgba([0, 0, 0, 0]));
    faint.put_pixel(4, 4, image::Rgba([255, 255, 255, 10]));
    let faint_path = dir.join("faint.png");
    faint.save(&faint_path).unwrap();
    let faint_run = cli(&[
        "image",
        faint_path.to_str().unwrap(),
        "--width",
        "4",
        "--height",
        "2",
    ]);
    assert!(faint_run.status.success());
    assert!(
        text(&faint_run.stderr).is_empty(),
        "{}",
        text(&faint_run.stderr)
    );

    // All-opaque black and all-transparent images do not trigger the notice.
    for (name, px) in [
        ("opaque.png", image::Rgba([0, 0, 0, 255])),
        ("empty.png", image::Rgba([0, 0, 0, 0])),
    ] {
        let p = dir.join(name);
        image::RgbaImage::from_pixel(8, 8, px).save(&p).unwrap();
        let run = cli(&[
            "image",
            p.to_str().unwrap(),
            "--width",
            "4",
            "--height",
            "2",
        ]);
        assert!(run.status.success());
        assert!(text(&run.stderr).is_empty(), "{}", text(&run.stderr));
    }

    // Two-frame GIF: opaque black frame 1, dark-on-transparent frame 2 triggers the notice.
    let gif_bytes: &[u8] = &[
        b'G', b'I', b'F', b'8', b'9', b'a', 2, 0, 1, 0, 0x80, 0, 0, 0, 0, 0, 0, 0, 0, 0x21, 0xF9,
        0x04, 0x08, 10, 0, 0, 0, 0x2C, 0, 0, 0, 0, 2, 0, 1, 0, 0x00, 0x02, 0x02, 0x04, 0x0A, 0x00,
        0x21, 0xF9, 0x04, 0x09, 10, 0, 1, 0, 0x2C, 0, 0, 0, 0, 2, 0, 1, 0, 0x00, 0x02, 0x02, 0x44,
        0x0A, 0x00, 0x3B,
    ];
    let gif_path = dir.join("anim.gif");
    std::fs::write(&gif_path, gif_bytes).unwrap();
    let gif_run = cli(&[
        "image",
        gif_path.to_str().unwrap(),
        "--width",
        "2",
        "--height",
        "1",
    ]);
    assert!(gif_run.status.success(), "{}", text(&gif_run.stderr));
    assert!(
        text(&gif_run.stderr).contains("--background 255 --invert"),
        "{}",
        text(&gif_run.stderr)
    );

    std::fs::remove_dir_all(dir).unwrap();
}

#[test]
fn generate_builds_mazes_skies_and_patterns_from_the_library() {
    let maze = cli(&[
        "generate", "maze", "--width", "9", "--height", "5", "--seed", "7",
    ]);
    assert_eq!(
        text(&maze.stdout).lines().count(),
        5,
        "{}",
        text(&maze.stderr)
    );
    assert!(text(&maze.stdout).starts_with("# #######\n"));
    let solved = cli(&[
        "generate",
        "maze",
        "--width",
        "9",
        "--height",
        "5",
        "--seed",
        "7",
        "--algorithm",
        "wilson",
        "--style",
        "lines",
        "--solution",
    ]);
    assert!(
        text(&solved.stdout).starts_with("+.+-+-+-+\n"),
        "{}",
        text(&solved.stdout)
    );
    let bricks = cli(&[
        "generate", "pattern", "bricks", "--width", "8", "--height", "2",
    ]);
    assert_eq!(text(&bricks.stdout), "|___|___\n__|___|_\n");
    let words = cli(&[
        "generate", "pattern", "text", "--text", "HI", "--width", "4", "--height", "1",
    ]);
    assert_eq!(text(&words.stdout), "HI H\n");
    let stars = cli(&[
        "generate",
        "sky",
        "--width",
        "20",
        "--height",
        "5",
        "--moons",
        "0",
        "--big-stars",
        "0",
        "--asteroids",
        "0",
        "--stars",
        "6",
        "--phase",
        "random",
    ]);
    let glyphs = text(&stars.stdout)
        .bytes()
        .filter(|b| !b" \n".contains(b))
        .count();
    assert_eq!(glyphs, 6, "{}", text(&stars.stderr));
    // Every algorithm and phase named on the command line reaches the library's own.
    use apollinaire_ascii::generator::{self, MazeOptions, SkyOptions};
    let same = |args: &[&str], frame: apollinaire_ascii::Frame| {
        let output = cli(args);
        assert_eq!(
            text(&output.stdout).trim_end_matches('\n'),
            frame.text().trim_end_matches('\n'),
            "{args:?}: {}",
            text(&output.stderr)
        );
    };
    for (name, algorithm) in [
        ("depth-first", generator::Algorithm::DepthFirst),
        ("prim", generator::Algorithm::Prim),
        ("wilson", generator::Algorithm::Wilson),
        ("sidewinder", generator::Algorithm::Sidewinder),
    ] {
        let options = MazeOptions {
            algorithm,
            style: generator::MazeStyle::Hash,
            solution: false,
        };
        same(
            &["generate", "maze", "--seed", "3", "--algorithm", name],
            generator::maze(72, 24, 3, &options).unwrap(),
        );
    }
    for (name, phase) in [
        ("full", generator::Phase::Full),
        ("waxing", generator::Phase::Waxing),
        ("waning", generator::Phase::Waning),
        ("random", generator::Phase::Random),
    ] {
        let options = SkyOptions {
            phase,
            ..SkyOptions::default()
        };
        same(
            &["generate", "sky", "--seed", "3", "--phase", name],
            generator::sky(72, 24, 3, &options).unwrap(),
        );
    }
    let listed = cli(&["list"]);
    assert!(text(&listed.stdout).contains("\nPatterns: checker, stripes, diagonal"));
    refused(
        &cli(&["generate", "pattern", "plaid"]),
        "Unknown pattern plaid",
    );
    refused(&cli(&["generate", "maze", "--width", "2"]), "at least 3");
    refused(
        &cli(&["generate", "maze", "--algorithm", "kruskal"]),
        "invalid value",
    );
    refused(
        &cli(&["generate", "sky", "--moons", "21"]),
        "at most 20 moons",
    );
}

#[test]
fn binary_text_art_loads_by_name_and_bin_only_with_its_flag() {
    let dir = scratch("binary-art");
    // A 2 by 1 XBIN screen: a full block and a heart.
    let xbin = dir.join("heart.xb");
    std::fs::write(&xbin, b"XBIN\x1a\x02\x00\x01\x00\x10\x00\xdb\x1f\x03\x4f").unwrap();
    let imported = cli(&["import", xbin.to_str().unwrap()]);
    assert_eq!(text(&imported.stdout), "#*\n", "{}", text(&imported.stderr));
    // BIN: 2 cells and a BinaryText SAUCE record of 2 columns (FileType holds half the width).
    let mut bin = b"\xc4\x07\xb3\x07\x1aSAUCE00".to_vec();
    bin.resize(5 + 94, b' ');
    bin.extend([5, 1]);
    bin.resize(5 + 128, 0);
    let path = dir.join("line.bin");
    std::fs::write(&path, &bin).unwrap();
    let imported = cli(&["import", "--bin", path.to_str().unwrap()]);
    assert_eq!(text(&imported.stdout), "-|\n", "{}", text(&imported.stderr));
    let piped = cli_stdin(&["import", "--bin", "-"], &bin);
    assert_eq!(text(&piped.stdout), "-|\n");
    // Without --bin the name alone does not make it art, and --bin cannot pad text.
    refused(&cli(&["import", path.to_str().unwrap()]), "UTF-8");
    refused(
        &cli(&["import", "--bin", "--pad", path.to_str().unwrap()]),
        "cannot be used with",
    );
}

#[test]
fn rexpaint_images_load_flattened_by_their_extension() {
    let dir = scratch("rexpaint");
    let fixture = include_bytes!("../fixtures/rexpaint/mltest.xp");
    for name in ["mltest.xp", "MLTEST.XP"] {
        let path = dir.join(name);
        std::fs::write(&path, fixture).unwrap();
        let imported = cli(&["import", path.to_str().unwrap()]);
        assert_eq!(
            text(&imported.stdout),
            "AAAAAAAA\nAABBBBAA\nAABBBBAA\nAAAAAAAA\n",
            "{}",
            text(&imported.stderr)
        );
        let check = cli(&["check", path.to_str().unwrap()]);
        assert!(
            text(&check.stdout).starts_with("Valid ASCII: 8 x 4, 1 frame(s)"),
            "{}",
            text(&check.stderr)
        );
    }
    // Other commands that take art read it the same way.
    let effect = cli(&[
        "effect",
        "scatter",
        dir.join("mltest.xp").to_str().unwrap(),
        "--duration",
        "500",
        "--fps",
        "10",
    ]);
    assert!(effect.status.success(), "{}", text(&effect.stderr));
    let effect = apollinaire_ascii::Animation::from_json(text(&effect.stdout)).unwrap();
    assert_eq!(
        effect.frames()[4].frame.text(),
        "AAAAAAAA\nAABBBBAA\nAABBBBAA\nAAAAAAAA"
    );
    let broken = dir.join("broken.xp");
    std::fs::write(&broken, b"not gzip").unwrap();
    for command in ["import", "check"] {
        refused(
            &cli(&[command, broken.to_str().unwrap()]),
            "Not a REXPaint .xp file",
        );
    }
}

#[test]
fn exit_codes_match_the_skill() {
    let refused = cli_stdin(&["check", "-"], b"\t");
    assert_eq!(refused.status.code(), Some(1));
    assert!(refused.stdout.is_empty());
    assert!(text(&refused.stderr).starts_with("apollinaire: "));
    // An unknown command, and a value outside an argument's choices, are both usage errors.
    for usage in [&["no-such-command"][..], &["effect", "sparkle", "cat.txt"]] {
        let failed = cli(usage);
        assert_eq!(failed.status.code(), Some(2), "{usage:?}");
        assert!(failed.stdout.is_empty(), "{usage:?}");
        assert!(text(&failed.stderr).starts_with("error:"), "{usage:?}");
    }
    let drawn = cli(&["art", "ghost"]);
    assert_eq!(drawn.status.code(), Some(0));
    assert!(!drawn.stdout.is_empty() && drawn.stderr.is_empty());
}

/// `diagram --capabilities` lists exactly the families the dispatcher reads, as JSON, and
/// reads no input.
#[test]
fn diagram_capabilities_lists_the_dispatched_families_without_reading_input() {
    use serde_json::Value;
    let listed = Command::new(env!("CARGO_BIN_EXE_apollinaire"))
        .args(["diagram", "--capabilities"])
        .stdin(std::process::Stdio::null())
        .output()
        .unwrap();
    assert!(listed.status.success(), "{}", text(&listed.stderr));
    assert!(listed.stderr.is_empty());
    let json: Value = serde_json::from_slice(&listed.stdout).unwrap();
    let keys = |value: &Value| {
        let mut keys: Vec<_> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort_unstable();
        keys
    };
    assert_eq!(keys(&json), ["families", "version"]);
    assert_eq!(json["version"], env!("CARGO_PKG_VERSION"));
    // The public contract: each family's name and keywords, with a body that every keyword
    // renders.
    #[rustfmt::skip]
    const EXPECTED: &[(&str, &[&str], &str)] = &[
        ("flowchart", &["flowchart", "graph", "flowchart-elk"], "  A --> B"),
        ("sequence", &["sequenceDiagram"], "  A->>B: hi"),
        ("state", &["stateDiagram-v2", "stateDiagram"], "  [*] --> Idle"),
        ("class", &["classDiagram", "classDiagram-v2"], "  Animal <|-- Dog"),
        ("er", &["erDiagram"], "  USER ||--o{ ORDER : places"),
        ("gantt", &["gantt"], "  section Build\n  Design :a1, 2026-01-05, 3d"),
        ("pie", &["pie"], "  \"Yes\" : 3"),
        ("gitgraph", &["gitGraph", "gitGraph:"], "  commit"),
        ("timeline", &["timeline"], "  2004 : Facebook"),
        ("journey", &["journey"], "  section Morning\n  Make tea: 5: Me"),
        ("mindmap", &["mindmap"], "  root"),
        ("block", &["block", "block-beta"], "  a"),
        ("architecture", &["architecture-beta", "architecture"], "  service api[API]"),
        ("quadrant", &["quadrantChart"], "  Item A: [0.2, 0.8]"),
        ("xychart", &["xychart-beta", "xychart"], "  x-axis [A, B]\n  bar [10, 20]"),
        ("kanban", &["kanban"], "  todo[Todo]\n    t1[Write tests]"),
        ("treemap", &["treemap-beta", "treemap"], "\"Budget\"\n  \"Eng\": 60\n  \"Ops\": 40"),
        ("packet", &["packet-beta", "packet"], "  0-15: \"Src\""),
        ("treeview", &["treeView-beta", "treeView"], "  A\n  B"),
        ("sankey", &["sankey-beta", "sankey"], "Solar,Grid,60"),
        ("info", &["info"], "  showInfo"),
        ("radar", &["radar-beta", "radar"], "  axis A, B\n  curve c{1, 2}"),
        ("requirement", &["requirementDiagram"], "  requirement r {\n    id: 1\n  }"),
        ("ishikawa", &["ishikawa-beta", "ishikawa"], "  Blurry Photo\n  Process\n    Out of focus"),
        ("venn", &["venn-beta", "venn"], "  set A\n  set B\n  union A,B"),
        ("cynefin", &["cynefin-beta", "cynefin"], "  complex\n    \"Probe\""),
        ("wardley", &["wardley-beta", "wardley"], "  component API [0.5, 0.5]"),
        ("c4", &["C4Context", "C4Container", "C4Component", "C4Dynamic", "C4Deployment"], "  System(app, \"App\")"),
        ("usecase", &["usecase-beta", "usecase"], "  actor User\n  Login(\"Sign in\")\n  User --> Login"),
        ("eventmodeling", &["eventmodeling"], "  tf 01 ui CartUI\n  tf 02 cmd AddItem"),
        ("swimlane", &["swimlane-beta", "swimlane"], "  subgraph A\n    N1[Step]\n  end"),
        ("agentflow", &["agentflow", "agentflow-beta"], "  a[\"Step\"]@{ shape: task }"),
        (
            "railroad",
            &[
                "railroad-beta", "railroad-ebnf-beta", "railroad-abnf-beta", "railroad-peg-beta", "railroad", "railroad-ebnf", "railroad-abnf", "railroad-peg",
            ],
            "  r = terminal(\"a\") ;",
        ),
        ("zenuml", &["zenuml"], "  Alice->Bob: Hi"),
    ];
    let families = json["families"].as_array().unwrap();
    assert_eq!(families.len(), EXPECTED.len());
    for (family, (name, keywords, body)) in families.iter().zip(EXPECTED) {
        assert_eq!(keys(family), ["keywords", "name"]);
        assert_eq!(family["name"], *name);
        assert_eq!(family["keywords"], serde_json::json!(keywords));
        for keyword in *keywords {
            let source = format!("{keyword}\n{body}\n");
            let drawn = apollinaire_ascii::diagram::mermaid(&source);
            assert!(drawn.is_ok(), "{source}: {drawn:?}");
        }
    }
    // It takes no input, file or other option, before or after the subcommand.
    for args in [
        &["diagram", "--capabilities", "chart.mmd"][..],
        &["diagram", "--capabilities", "--markdown"],
        &["diagram", "--capabilities", "--format", "json"],
        &["--format", "json", "diagram", "--capabilities"],
    ] {
        let refused = cli(args);
        assert_eq!(refused.status.code(), Some(2), "{args:?}");
        assert!(refused.stdout.is_empty(), "{args:?}");
    }
    assert_eq!(cli(&["diagram"]).status.code(), Some(2));
}
