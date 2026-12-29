// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Fixtures in `tests/fixtures/lettering` are reference output from the bundled fonts:
//! horizontal layout, wrap and right-to-left from figlet 2.2.5 (cmatsuoka/figlet `202a0a8`,
//! `figlet -l` with `-W`, `-k`, `-S` or `-s`; wrap width `w` is `-w w+1`), vertical layout from
//! figlet.js 1.12.0 `textSync`.
use apollinaire_ascii::lettering::{self, Alignment, Layout, Options};

fn fixture(name: &str) -> String {
    let path = format!(
        "{}/tests/fixtures/lettering/{name}.txt",
        env!("CARGO_MANIFEST_DIR")
    );
    let text = std::fs::read_to_string(path).unwrap();
    let rows: Vec<&str> = text.trim_end_matches('\n').split('\n').collect();
    let width = rows.iter().map(|r| r.len()).max().unwrap();
    rows.iter()
        .map(|r| format!("{r:width$}"))
        .collect::<Vec<_>>()
        .join("\n")
}

fn render(text: &str, font: &str, options: Options) -> String {
    lettering::render_with(text, font, None, &options)
        .unwrap()
        .text()
}

fn layout(horizontal: Layout, vertical: Layout) -> Options {
    Options {
        horizontal,
        vertical,
        ..Options::default()
    }
}

#[test]
fn horizontal_layouts_match_figlet() {
    let sample = "Ab_|/\\[]{}()<>";
    for (mode, name) in [
        (Layout::Full, "standard-full"),
        (Layout::Fitted, "standard-fitted"),
        (Layout::Smush, "standard-smush"),
        (Layout::Default, "standard-default"),
    ] {
        assert_eq!(
            render(sample, "standard", layout(mode, Layout::Full)),
            fixture(name),
            "{name}"
        );
    }
    // FIGlet's Block font fits by default; forced smushing without rules overlaps universally.
    let smushed = render(
        "Lo/\\X",
        "figlet-block",
        layout(Layout::Smush, Layout::Full),
    );
    assert_eq!(smushed, fixture("block-smush"));
    assert_ne!(
        smushed,
        render(
            "Lo/\\X",
            "figlet-block",
            layout(Layout::Default, Layout::Full)
        )
    );
    // Ivrit prints right to left.
    assert_eq!(
        render("Ab c", "ivrit", Options::default()),
        fixture("ivrit-default")
    );
    // Bubble, digital and term are bundled with empty German FIGcharacters; figlet draws the
    // same with them as with the distribution's files.
    for font in ["bubble", "digital", "term"] {
        assert_eq!(
            render("Ab_|/\\[]{}()<> 9!", font, Options::default()),
            fixture(&format!("{font}-default")),
            "{font}"
        );
    }
}

/// Bundled fonts are embedded in the WebAssembly module as they are, so their total size is
/// held to a budget of 192 KiB. On 17 November 2026 the 24 fonts were 181,374 bytes, and the
/// optimised module that holds them 1,415,859 bytes, 7,657 more than without the last 3 fonts.
#[test]
fn bundled_fonts_fit_their_share_of_the_browser_module() {
    let dir = format!("{}/src/fonts", env!("CARGO_MANIFEST_DIR"));
    let total: u64 = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().metadata().unwrap().len())
        .sum();
    assert!(total <= 192 * 1024, "{total} bytes of fonts");
}

#[test]
fn vertical_layouts_match_figlet_js() {
    let text = "|_|\n-_-\n[/]";
    for (mode, name) in [
        (Layout::Full, "standard-vertical-full"),
        (Layout::Fitted, "standard-vertical-fitted"),
        (Layout::Smush, "standard-vertical-smush"),
        // Standard's header selects vertical smushing with all 5 rules.
        (Layout::Default, "standard-vertical-smush"),
    ] {
        assert_eq!(
            render(text, "standard", layout(Layout::Full, mode)),
            fixture(name),
            "{name}"
        );
    }
    // Banner has no vertical rules, so smushing is universal.
    assert_eq!(
        render("Hi\nyo", "banner", layout(Layout::Full, Layout::Smush)),
        fixture("banner-vertical-smush")
    );
}

#[test]
fn word_wrap_matches_figlet_and_is_separate_from_canvas_width() {
    let wrap = |columns| Options {
        wrap: Some(columns),
        vertical: Layout::Full,
        ..Options::default()
    };
    assert_eq!(
        render("Present day, present time", "standard", wrap(30)),
        fixture("standard-wrap-30")
    );
    // A word wider than the wrap width breaks between letters.
    assert_eq!(render("Overlong", "big", wrap(12)), fixture("big-wrap-12"));
    let canvas = Options {
        alignment: Alignment::Center,
        width: Some(80),
        ..Options::default()
    };
    let centred = lettering::render_with("Hello there", "standard", None, &canvas).unwrap();
    assert_eq!((centred.width(), centred.height()), (80, 6));
    let narrow = Options {
        width: Some(30),
        ..Options::default()
    };
    assert!(lettering::render_with("Hello there", "standard", None, &narrow).is_err());
    assert!(lettering::render_with("W", "big", None, &wrap(3)).is_err());
    assert!(lettering::render_with("W", "big", None, &wrap(0)).is_err());
}

#[test]
fn multiline_alignment_centres_each_line() {
    let options = Options {
        alignment: Alignment::Center,
        vertical: Layout::Full,
        ..Options::default()
    };
    let frame = lettering::render_with("I\nIII", "mnemonic", None, &options).unwrap();
    assert_eq!(frame.text(), " I \nIII");
    // An empty line is a blank line of lettering, as in figlet.
    let blank = lettering::render_with("\n", "standard", None, &Options::default()).unwrap();
    assert_eq!((blank.width(), blank.text().trim()), (1, ""));
}

fn toilet_font() -> String {
    let mut font =
        String::from("tlf2a$ 1 1 4 -1 1 0 0 0\nComments may use UTF-8: \u{201c}Letter\u{201d}\n");
    for byte in 32..=126u8 {
        let c = char::from(byte);
        let marker = if c == '@' { '#' } else { '@' };
        font.push_str(&format!("{c}{marker}\n"));
    }
    font
}

#[test]
fn toilet_fonts_import_only_when_every_glyph_is_printable_ascii() {
    let font = toilet_font();
    let frame = lettering::render("Hi $", "custom", Some(&font), Alignment::Left, None).unwrap();
    assert_eq!(frame.text(), "Hi  ", "the hardblank renders as a space");
    let mut extended = font.clone();
    extended.push_str(&"xx@\n".repeat(7));
    extended.push_str("0x2500 BOX DRAWINGS LIGHT HORIZONTAL \u{2500}\n--@\n");
    assert!(lettering::render("Hi", "custom", Some(&extended), Alignment::Left, None).is_ok());
    let separated = extended.replacen("0x2500 ", "\n0x2500 ", 1);
    assert!(lettering::render("Hi", "custom", Some(&separated), Alignment::Left, None).is_ok());
    let refuse = |font: &str, needle: &str| {
        let error =
            lettering::render("Hi", "custom", Some(font), Alignment::Left, None).unwrap_err();
        assert!(error.contains(needle), "{error}");
    };
    refuse(
        &extended.replace("--@\n", "\u{2500}@\n"),
        "0x2500 row 1 has byte 0xe2",
    );
    refuse(&extended.replacen("xx@\n", "\u{c4}@\n", 1), "196 row 1");
    refuse(&font.replace("A@\n", "\u{c1}@\n"), "'A' row 1");
    refuse(&format!("{font}x@\n"), "missing rows");
    refuse(&font.replace("A@\n", "A@\t\n"), "'A' row 1 has byte 0x09");
    refuse(
        &format!("{extended}not a tag\n"),
        "neither a glyph row nor a code tag",
    );
    // Fonts are checked without rendering, so glyphs too wide for a sample word still load.
    let mut wide = font.clone();
    for c in "ACIS".chars() {
        wide = wide.replace(&format!("{c}@\n"), &format!("{}@\n", "x".repeat(110)));
    }
    lettering::validate_font(&wide).unwrap();
    assert!(lettering::render("ASCII", "custom", Some(&wide), Alignment::Left, None).is_err());
    refuse("PK\u{3}\u{4}tlf2a$ 1 1 4 -1 0", "Compressed fonts");
    refuse("tlf2\u{2500} 1 1 4 -1 0", "header");
}

#[test]
fn font_import_rejects_bad_headers_and_oversized_rows() {
    let oversized = "x".repeat(1024 * 1024 + 1);
    let font = toilet_font();
    let wide_row = font.replace("A@\n", &format!("{}@\n", "x".repeat(256)));
    for (contents, expected) in [
        (oversized.as_str(), "Font exceeds 1 MiB"),
        ("flf2a$ 1 1 4 -1", "Font header needs"),
        ("flf2a$ 1 1 4 -1 1", "Font comment lines are missing"),
        (wide_row.as_str(), "'A' row 1 exceeds 256 bytes"),
    ] {
        let error = lettering::validate_font(contents).unwrap_err();
        assert!(error.contains(expected), "{error}");
    }
    let error = lettering::render("Hi", "missing", None, Alignment::Left, None).unwrap_err();
    assert!(error.contains("Unknown font missing"));
}

fn rule_font(header: &str, glyphs: &[(char, &str)]) -> String {
    let mut font = format!("{header}\n");
    for byte in 32..=126 {
        let character = char::from(byte);
        let row = glyphs
            .iter()
            .find(|(key, _)| *key == character)
            .map_or(" .", |(_, row)| *row);
        font.push_str(row);
        font.push_str("@@\n");
    }
    font
}

#[test]
fn legacy_horizontal_rules_join_facing_figlet_glyphs() {
    let font = rule_font(
        "flf2a$ 1 1 4 24 0",
        &[
            ('A', "a/"),
            ('B', "\\b"),
            ('C', "c\\"),
            ('D', "/d"),
            ('E', "e>"),
            ('F', "<f"),
            ('G', "g["),
            ('H', "]h"),
        ],
    );
    for (text, expected) in [
        ("AB", "a|b"),
        ("CD", "cYd"),
        ("EF", "eXf"),
        ("GH", "g|h"),
        ("AC", "a/c\\"),
    ] {
        let frame = lettering::render(text, "custom", Some(&font), Alignment::Left, None).unwrap();
        assert_eq!(frame.text(), expected, "{text}");
    }
    let pair_only = rule_font("flf2a$ 1 1 4 8 0", &[('A', "a/"), ('B', "\\b")]);
    let frame = lettering::render("AB", "custom", Some(&pair_only), Alignment::Left, None).unwrap();
    assert_eq!(frame.text(), "a/\\b");
}

#[test]
fn universal_smushing_keeps_visible_strokes_over_hardblanks() {
    let glyphs = [('A', "a$"), ('B', "xb"), ('C', "c!"), ('D', "$d")];
    let universal = rule_font("flf2a$ 1 1 4 -1 0 0 128", &glyphs);
    let hardblank = rule_font("flf2a$ 1 1 4 -1 0 0 160", &glyphs);
    for (text, font, expected) in [
        ("AB", &universal, "axb"),
        ("CD", &universal, "c!d"),
        ("CB", &universal, "cxb"),
        ("AD", &hardblank, "a d"),
    ] {
        let frame = lettering::render(text, "custom", Some(font), Alignment::Left, None).unwrap();
        assert_eq!(frame.text(), expected, "{text}");
    }
}

#[test]
fn vertical_line_and_super_smushing_join_overlapping_rows() {
    let font = rule_font(
        "flf2a$ 1 1 4 -1 0 0 22528",
        &[
            ('A', "-|"),
            ('B', "_|"),
            ('C', "||"),
            ('D', "x|"),
            (' ', "  "),
        ],
    );
    for (text, expected) in [("A\nB", "=|"), ("C\nC\nC", "||"), ("A\nD\n ", "-|\nx|")] {
        let frame = lettering::render(text, "custom", Some(&font), Alignment::Left, None).unwrap();
        assert_eq!(frame.text(), expected, "{text:?}");
    }
}

#[test]
fn wrap_drops_separators_at_automatic_and_explicit_breaks() {
    let font = rule_font(
        "flf2a$ 1 1 4 -1 0",
        &[('A', "aa"), ('B', "bb"), ('C', "cc"), (' ', "  ")],
    );
    for (text, wrap) in [("AB \nC", 4), ("AB   C", 6)] {
        let options = Options {
            wrap: Some(wrap),
            ..Options::default()
        };
        let frame = lettering::render_with(text, "custom", Some(&font), &options).unwrap();
        assert_eq!(frame.text(), "aabb\ncc  ", "{text:?}");
    }
}

#[test]
fn typed_punctuation_is_drawn_as_its_ascii() {
    // Phones type these; figlet.js v1.13.0 added glyphs for them. ASCII art draws the ASCII.
    let typed = "\u{201c}Hi\u{201d} \u{2013} it\u{2019}s 5\u{2026}\u{a0}\u{2014}";
    let plain = "\"Hi\" - it's 5... -";
    for font in ["standard", "small"] {
        assert_eq!(
            render(typed, font, Options::default()),
            render(plain, font, Options::default())
        );
    }
    // Other text that is not ASCII is still refused.
    let error =
        lettering::render_with("5\u{20ac}", "standard", None, &Options::default()).unwrap_err();
    assert_eq!(error, "Only printable ASCII is allowed: byte 1 is 0xe2");
    // The offset is in the line as typed, before any punctuation is replaced.
    for (text, error) in [
        ("\u{2019}\u{20ac}", "byte 3 is 0xe2"),
        ("ok\n\u{2026}\tx", "byte 3 is 0x09"),
    ] {
        let refused = lettering::render_with(text, "standard", None, &Options::default());
        assert_eq!(
            refused.unwrap_err(),
            format!("Only printable ASCII is allowed: {error}")
        );
    }
}

#[test]
fn a_font_saved_with_a_byte_order_mark_loads() {
    let marked = format!("\u{feff}{}", include_str!("../../src/fonts/big.flf"));
    lettering::validate_font(&marked).unwrap();
    let drawn = lettering::render_with("Hi", "big", Some(&marked), &Options::default());
    assert_eq!(
        drawn.unwrap().text(),
        render("Hi", "big", Options::default())
    );
}

const ASCII_PUNCTUATION: &str = "!\"#$%&'()*+,-./:;<=>?@[\\]^_`{|}~";

#[test]
fn all_ascii_punctuation_glyphs_render_visibly_across_every_bundled_font() {
    assert_eq!(ASCII_PUNCTUATION.len(), 32);
    for &font in lettering::FONTS {
        // Every individual punctuation character must render as a rectangular printable ASCII
        // frame with at least one visible (non-space) cell, including `$` in `$`-hardblank fonts
        // and `@` in `@`-endmark fonts.
        for ch in ASCII_PUNCTUATION.chars() {
            let text = ch.to_string();
            let frame = lettering::render_with(&text, font, None, &Options::default()).unwrap();
            let drawn = frame.text();
            assert!(
                drawn.bytes().all(|b| b == b'\n' || (32..=126).contains(&b)),
                "{font} {ch:?} emitted non-ASCII"
            );
            assert!(
                drawn.bytes().any(|b| b != b' ' && b != b'\n'),
                "{font} {ch:?} rendered blank"
            );
            let rows: Vec<&str> = drawn.split('\n').collect();
            assert!(
                rows.iter().all(|row| row.len() == frame.width()),
                "{font} {ch:?} ragged rows"
            );
            if matches!(font, "block" | "outline") {
                assert!(
                    drawn.bytes().all(|b| matches!(b, b' ' | b'#' | b'\n')),
                    "{font} {ch:?} drew unexpected cell:\n{drawn}"
                );
            }
        }
        // Chunks of punctuation render cleanly under every horizontal layout mode, and smushed
        // width never exceeds fitted width, which never exceeds full width.
        for chunk in ["!\"#$%&'()", "*+,-./:;", "<=>?@[\\]", "^_`{|}~"] {
            let full =
                lettering::render_with(chunk, font, None, &layout(Layout::Full, Layout::Full))
                    .unwrap();
            let fitted =
                lettering::render_with(chunk, font, None, &layout(Layout::Fitted, Layout::Full))
                    .unwrap();
            let smush =
                lettering::render_with(chunk, font, None, &layout(Layout::Smush, Layout::Full))
                    .unwrap();
            let default = lettering::render_with(chunk, font, None, &Options::default()).unwrap();
            assert!(
                smush.width() <= fitted.width() && fitted.width() <= full.width(),
                "{font} {chunk:?}: full={} fitted={} smush={}",
                full.width(),
                fitted.width(),
                smush.width()
            );
            assert!(
                default.width() <= full.width(),
                "{font} {chunk:?}: default={} full={}",
                default.width(),
                full.width()
            );
        }
    }

    // `term` is an exact identity font for all 32 ASCII punctuation glyphs.
    assert_eq!(
        render(ASCII_PUNCTUATION, "term", Options::default()),
        ASCII_PUNCTUATION
    );

    // `digital` uses SM_EQUAL (rule 1) so adjacent `|` walls merge into a single shared wall.
    let digital_mid = render(ASCII_PUNCTUATION, "digital", Options::default())
        .lines()
        .nth(1)
        .unwrap()
        .to_owned();
    let expected_digital: String = format!(
        "|{}|",
        ASCII_PUNCTUATION
            .chars()
            .map(|c| c.to_string())
            .collect::<Vec<_>>()
            .join("|")
    );
    assert_eq!(digital_mid, expected_digital);

    // `bubble` keeps every punctuation glyph visible inside its bubble row in order.
    let bubble_mid = render(ASCII_PUNCTUATION, "bubble", Options::default())
        .lines()
        .nth(2)
        .unwrap()
        .to_owned();
    let mut cursor = 0usize;
    for ch in ASCII_PUNCTUATION.chars() {
        let needle = format!(" {ch} ");
        let found = bubble_mid[cursor..]
            .find(&needle)
            .unwrap_or_else(|| panic!("bubble missing {ch:?} in {bubble_mid:?}"));
        cursor += found + needle.len();
    }

    // `mnemonic` maps special punctuation to RFC 1345 mnemonics and leaves the rest literal.
    for (ch, expected) in [
        ("#", "&Nb"),
        ("$", "&DO"),
        ("@", "&At"),
        ("[", "&<("),
        ("\\", "&//"),
        ("]", "&)>"),
        ("^", "&'>"),
        ("`", "&'!"),
        ("{", "&(!"),
        ("|", "&!!"),
        ("}", "&!)"),
        ("~", "&'?"),
    ] {
        assert_eq!(render(ch, "mnemonic", Options::default()), expected, "{ch}");
    }

    // `ivrit` renders right-to-left: "!?" reverses relative to `standard` under full width.
    let ivrit_full = render("!?", "ivrit", layout(Layout::Full, Layout::Full));
    let standard_rev = render("?!", "standard", layout(Layout::Full, Layout::Full));
    assert_eq!(ivrit_full, standard_rev);
}

#[test]
fn punctuation_smushing_rules_match_figfont_2_across_all_rules() {
    // Rule 1 (SM_EQUAL = 1): equal visible punctuation merges; distinct chars and hardblanks do not.
    let equal_font = rule_font(
        "flf2a$ 1 1 4 -1 0 0 129",
        &[
            ('A', "a+"),
            ('B', "+b"),
            ('C', "c-"),
            ('D', "-d"),
            ('E', "e$"),
            ('F', "$f"),
        ],
    );
    for (text, expected) in [("AB", "a+b"), ("CD", "c-d"), ("AD", "a+-d"), ("EF", "e  f")] {
        let frame =
            lettering::render(text, "custom", Some(&equal_font), Alignment::Left, None).unwrap();
        assert_eq!(frame.text(), expected, "SM_EQUAL {text}");
    }

    // Rule 2 (SM_LOWLINE = 2): `_` is replaced by any of the 11 border punctuation characters in
    // either direction; non-border punctuation does not smush.
    let borders = b"|/\\[]{}()<>";
    for &border in borders {
        let b = char::from(border);
        let left_pair = format!("a{b}");
        let right_pair = format!("{b}b");
        let font = rule_font(
            "flf2a$ 1 1 4 -1 0 0 130",
            &[
                ('L', "a_"),
                ('R', &right_pair),
                ('P', &left_pair),
                ('Q', "_b"),
                ('N', "!b"),
            ],
        );
        assert_eq!(
            lettering::render("LR", "custom", Some(&font), Alignment::Left, None)
                .unwrap()
                .text(),
            format!("a{b}b"),
            "SM_LOWLINE _{b}"
        );
        assert_eq!(
            lettering::render("PQ", "custom", Some(&font), Alignment::Left, None)
                .unwrap()
                .text(),
            format!("a{b}b"),
            "SM_LOWLINE {b}_"
        );
        assert_eq!(
            lettering::render("LN", "custom", Some(&font), Alignment::Left, None)
                .unwrap()
                .text(),
            "a_!b",
            "SM_LOWLINE non-border"
        );
    }

    // Rule 3 (SM_HIERARCHY = 4): | < /\ < [] < {} < () < <> in both orders; same-class pairs
    // do not smush under Rule 3 alone.
    let hier_font = rule_font(
        "flf2a$ 1 1 4 -1 0 0 132",
        &[
            ('1', "a|"),
            ('2', "/b"),
            ('3', "a/"),
            ('4', "\\b"),
            ('5', "[b"),
            ('6', "a["),
            ('7', "{b"),
            ('8', "a{"),
            ('9', "(b"),
            ('a', "a("),
            ('b', "<b"),
            ('c', "a>"),
            ('d', "|b"),
        ],
    );
    for (text, expected) in [
        ("12", "a/b"),
        ("35", "a[b"),
        ("67", "a{b"),
        ("89", "a(b"),
        ("ab", "a<b"),
        ("cd", "a>b"),
        ("34", "a/\\b"),
    ] {
        let frame =
            lettering::render(text, "custom", Some(&hier_font), Alignment::Left, None).unwrap();
        assert_eq!(frame.text(), expected, "SM_HIERARCHY {text}");
    }

    // Rule 4 (SM_PAIR = 8): all 6 opposing bracket/brace/paren pairs merge into `|`; other pairs
    // do not.
    let pair_font = rule_font(
        "flf2a$ 1 1 4 -1 0 0 136",
        &[
            ('a', "x["),
            ('b', "]y"),
            ('c', "x]"),
            ('d', "[y"),
            ('e', "x{"),
            ('f', "}y"),
            ('g', "x}"),
            ('h', "{y"),
            ('i', "x("),
            ('j', ")y"),
            ('k', "x)"),
            ('l', "(y"),
            ('m', "x<"),
            ('n', ">y"),
        ],
    );
    for (text, expected) in [
        ("ab", "x|y"),
        ("cd", "x|y"),
        ("ef", "x|y"),
        ("gh", "x|y"),
        ("ij", "x|y"),
        ("kl", "x|y"),
        ("mn", "x<>y"),
        ("af", "x[}y"),
    ] {
        let frame =
            lettering::render(text, "custom", Some(&pair_font), Alignment::Left, None).unwrap();
        assert_eq!(frame.text(), expected, "SM_PAIR {text}");
    }

    // Rule 5 (SM_BIGX = 16): /\ -> |, \/ -> Y, >< -> X; <> does NOT smush.
    let bigx_font = rule_font(
        "flf2a$ 1 1 4 -1 0 0 144",
        &[
            ('a', "x/"),
            ('b', "\\y"),
            ('c', "x\\"),
            ('d', "/y"),
            ('e', "x>"),
            ('f', "<y"),
            ('g', "x<"),
            ('h', ">y"),
        ],
    );
    for (text, expected) in [("ab", "x|y"), ("cd", "xYy"), ("ef", "xXy"), ("gh", "x<>y")] {
        let frame =
            lettering::render(text, "custom", Some(&bigx_font), Alignment::Left, None).unwrap();
        assert_eq!(frame.text(), expected, "SM_BIGX {text}");
    }

    // Single-column punctuation glyphs (width < 2) never smush even with SM_EQUAL enabled.
    let narrow_font = rule_font("flf2a$ 1 1 2 -1 0 0 129", &[('!', "!"), ('?', "?")]);
    assert_eq!(
        lettering::render("!!", "custom", Some(&narrow_font), Alignment::Left, None)
            .unwrap()
            .text(),
        "!!"
    );

    // Right-to-left universal smushing keeps the left glyph over the right glyph.
    let rtl_font = rule_font("flf2a$ 1 1 4 -1 0 1 128", &[('!', "a!"), ('?', "?b")]);
    assert_eq!(
        lettering::render("!?", "custom", Some(&rtl_font), Alignment::Left, None)
            .unwrap()
            .text(),
        "?b!"
    );
}

#[test]
fn punctuation_word_wrap_and_all_typed_unicode_punctuation_match_ascii() {
    // Word wrap breaks cleanly between punctuation tokens without losing any glyph.
    let wrapped = render(
        "!@# $%^ &*()",
        "small",
        Options {
            wrap: Some(25),
            vertical: Layout::Full,
            ..Options::default()
        },
    );
    assert!(wrapped.lines().all(|line| line.len() <= 25), "{wrapped}");
    assert!(wrapped.lines().count() > 5, "{wrapped}");

    // Every typed Unicode punctuation character maps to its exact ASCII counterpart.
    let typed = "\u{2018}\u{2019}\u{201c}\u{201d}\u{2010}\u{2011}\u{2012}\u{2013}\u{2014}\u{2015}\u{2212}\u{2026}\u{a0}!";
    let ascii = "''\"\"-------... !";
    for font in ["standard", "term", "digital", "mnemonic"] {
        assert_eq!(
            render(typed, font, Options::default()),
            render(ascii, font, Options::default()),
            "{font}"
        );
    }
}

#[test]
fn lettering_may_fill_the_whole_width() {
    let options = Options {
        horizontal: Layout::Full,
        ..Options::default()
    };
    let width = |text: &str| {
        lettering::render_with(text, "standard", None, &options).map(|frame| frame.width())
    };
    let fills = ('A'..='z').find_map(|c| {
        let one = width(&c.to_string()).ok()?;
        (one > 1 && 512 % one == 0).then(|| c.to_string().repeat(512 / one))
    });
    let fills = fills.unwrap();
    assert_eq!(width(&fills), Ok(512), "{fills}");
    width(&(fills + "A")).unwrap_err();
}
