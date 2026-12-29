// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use crate::mermaid_support;

use apollinaire_ascii::{
    MAX_INPUT_BYTES,
    diagram::{gantt, mermaid_with_max_width},
};

#[test]
fn gantt_fixtures_match_their_golden_drawings() {
    mermaid_support::golden("gantt", 9, None);
}

fn rows(source: &str) -> Vec<String> {
    mermaid_support::rows(gantt(source).unwrap())
}

#[test]
fn gantt_reads_counts_times_months_and_short_years() {
    // Seconds and milliseconds since 1970, each 1 column wide.
    for (format, axis, drawn) in [
        (
            "X",
            "%s",
            [
                "A ====================",
                "B                     ==============================",
                "  +---------+---------+---------+---------+---------",
                "  0         1         2         3         4",
            ],
        ),
        (
            "x",
            "%L",
            [
                "A ====================",
                "B                     ==============================",
                "  +---------+---------+---------+---------+---------",
                "  000       001       002       003       004",
            ],
        ),
    ] {
        let chart = format!("gantt\ndateFormat {format}\naxisFormat {axis}\nA :0, 2\nB :2, 5");
        assert_eq!(rows(&chart)[..4], drawn, "{chart}");
    }
    // The same dates, however they are written.
    let plain = rows("gantt\ndateFormat YYYY-MM-DD\nA :2026-02-01, 2026-03-01\nB :1999-01-01, 1d");
    for (format, [a, b, c]) in [
        ("YYYY-MM", ["2026-02", "2026-03", "1999-01"]),
        ("MM/DD/YY", ["02/01/26", "03/01/26", "01/01/99"]),
        ("YYYY-M-D", ["2026-2-1", "2026-3-1", "1999-1-1"]),
        ("D/MM/YYYY", ["1/02/2026", "1/03/2026", "1/01/1999"]),
        ("MMM YYYY", ["Feb 2026", "Mar 2026", "Jan 1999"]),
        (
            "DD MMMM YYYY",
            ["01 February 2026", "01 March 2026", "01 January 1999"],
        ),
    ] {
        let chart = format!("gantt\ndateFormat {format}\nA :{a}, {b}\nB :{c}, 1d");
        assert_eq!(rows(&chart), plain, "{chart}");
    }
    // A time with no date starts at midnight, and its axis shows times.
    let times = rows("gantt\ndateFormat HH:mm\nA :00:00, 02:00\nB :02:00, 1h");
    assert_eq!(
        times[..4],
        [
            "A ====================",
            "B                     ==========",
            "  +---------+---------+---------",
            "  00:00     01:00     02:00"
        ]
    );
    // Every field at its most.
    let last = "gantt\ndateFormat HH:mm:ss.SSS\naxisFormat %H:%M:%S.%L\nA :23:59:59.999, 1s";
    assert!(rows(last).concat().contains("00:00:00.000"), "{last}");
    assert!(gantt(&last.replace("23:", "24:")).is_err());
    let short = rows("gantt\ndateFormat YY-MM-DD\nA :68-01-01, 1d").concat();
    assert!(short.contains("2068-01-01"), "{short}");
    // A count since 1970 is a date, so its axis shows dates.
    let days = rows("gantt\ndateFormat X\nA :1700000000, 7d").concat();
    assert!(days.contains("2023-11-14"), "{days}");
    for format in [
        "YYYY-DD",
        "MM-DD",
        "hh:mm",
        "YYYY-MM-DD HH:MM",
        "YYYY-MM-DD[T]HH:mm",
        "YYYY-MM-DDTHH:mm:ssZ",
        "Q",
        "-",
    ] {
        let error = gantt(&format!("gantt\ndateFormat {format}\nA :a, 1d")).unwrap_err();
        assert!(
            error.starts_with("Line 2: dateFormat is X, x or made of"),
            "{format}: {error}"
        );
    }
    let timed = rows("gantt\ndateFormat YYYY-MM-DDTHH:mm\nA :2026-01-05T06:07, 1d");
    assert!(timed.concat().contains("2026-01-05"), "{timed:?}");
    let quarters = rows("gantt\naxisFormat Q%q\nA :2026-01-01, 300d");
    // A tick whose label repeats the last one shows none.
    assert_eq!(
        quarters[2],
        "  Q1                        Q2                   Q3                   Q4"
    );
}

#[test]
fn gantt_places_bars_by_date_and_dependency() {
    assert_eq!(
        rows(
            "gantt
  A :a, 2026-01-01, 2d
  B :b, after a, 3d
  C :2026-01-02, until b
  D :1d"
        ),
        [
            "A ====================",
            "B                     ==============================",
            "C           ==========",
            "D                     ==========",
            "  +-------------------+-------------------+---------",
            "  2026-01-01          2026-01-03          2026-01-05",
            "= task",
        ]
    );
}

#[test]
fn gantt_reads_an_end_date_only_once_a_date_format_is_written() {
    // Mermaid's dateFormat starts empty, so with no dateFormat line an end date is neither a
    // date nor a length, and the task ends at its start.
    let chart = |settings: &str, end: &str| {
        rows(&format!("gantt\n{settings}  A :2026-01-01, {end}\n  B :1d"))
    };
    let format = "  dateFormat YYYY-MM-DD\n";
    assert_eq!(chart("", "2026-01-05"), chart("", "0d"));
    assert_eq!(
        chart("  inclusiveEndDates\n", "2026-01-05"),
        chart("", "0d")
    );
    assert_eq!(
        chart("  excludes 2026-01-02\n", "2026-01-05"),
        chart("  excludes 2026-01-02\n", "0d")
    );
    assert_eq!(chart(format, "2026-01-05"), chart(format, "4d"));
    assert_ne!(chart(format, "2026-01-05"), chart(format, "0d"));
    // Mermaid sets the format before it reads any task's dates, wherever the line is.
    assert_eq!(
        rows("gantt\n  A :2026-01-01, 2026-01-05\n  B :1d\n  dateFormat YYYY-MM-DD"),
        chart(format, "4d")
    );
    // A length and a start date are read either way.
    assert_eq!(chart("", "4d"), chart(format, "4d"));
    // An end that is no date is still refused.
    assert_eq!(
        gantt("gantt\n  A :2026-01-01, soon").unwrap_err(),
        "Line 2: 'soon' is neither a date in the dateFormat YYYY-MM-DD nor a length in ms, s, m, h, d, w, M or y"
    );
}

#[test]
fn gantt_pushes_a_length_past_excluded_days() {
    // 2026-01-02 is a Friday: 2 working days run Friday and Monday, so the bar ends on Monday.
    let weekends = rows(
        "gantt
  excludes weekends
  A :2026-01-02, 2d
  B :1d",
    );
    assert_eq!(
        weekends[..2],
        [
            "A ========================================",
            "B                                         =========="
        ]
    );
    let included = rows(
        "gantt
  excludes weekends
  includes 2026-01-03
  A :2026-01-02, 2d
  B :1d",
    );
    // The included Saturday counts; Sunday pushes the end to Monday, and the bar stops at Sunday.
    assert_eq!(
        included[..2],
        [
            "A ====================",
            "B                               =========="
        ]
    );
    let friday = rows(
        "gantt
  weekend friday
  excludes weekends
  A :2026-01-01, 2d
  B :1d",
    );
    assert_eq!(
        friday[..2],
        [
            "A ========================================",
            "B                                         =========="
        ]
    );
    // An end given as a date is kept, excluded days or not; inclusiveEndDates adds its day.
    let dated = rows(
        "gantt
  dateFormat YYYY-MM-DD
  excludes weekends
  A :2026-01-02, 2026-01-05
  B :1d",
    );
    assert_eq!(
        dated[..2],
        [
            "A ==============================",
            "B                               =========="
        ]
    );
    let inclusive = rows(
        "gantt
  dateFormat YYYY-MM-DD
  inclusiveEndDates
  A :2026-01-02, 2026-01-03
  B :1d",
    );
    assert_eq!(
        inclusive[..2],
        ["A ====================", "B                     =========="]
    );
}

#[test]
fn gantt_draws_what_mermaid_forgives() {
    // The later of 2 tasks with 1 id is the one that others follow.
    assert_eq!(
        rows("gantt\nA :a, 2026-01-01, 1d\nB :a, 2026-01-03, 1d\nC :after a, 1d")[..3],
        [
            "A ==========",
            "B                     ==========",
            "C                               ==========",
        ]
    );
    let plain = rows("gantt\nA :2026-01-01, 1d");
    assert_eq!(rows("gantt\nexcludes 2026-13-01\nA :2026-01-01, 1d"), plain);
    let count = rows("gantt\naxisFormat %Q\nA :2026-01-01, 1d");
    assert_eq!(count[2], "  1767225600000");
    // A lone % at the end shows nothing, and the axis stays at the bottom.
    let day = rows("gantt\naxisFormat %d%\nA :2026-01-01, 1d");
    assert_eq!(day[2], "  01");
    let bare = rows("gantt\naxisFormat %\nA :2026-01-01, 1d");
    assert_eq!(bare, ["A ==========", "  +---------", "= task"]);
    let below = rows("gantt\nA :2026-01-01, 1d");
    for top in ["topAxis", "TOPAXIS % note"] {
        assert_eq!(rows(&format!("gantt\n{top}\nA :2026-01-01, 1d")), below);
    }
    // Every other field of d3's, with its padding.
    let fields =
        rows("gantt\naxisFormat %G %g %j %U %W %V %u %w %I %p %-d %_d %0d\nA :2026-01-05, 1d");
    assert_eq!(fields[2], "  2026 26 005 01 01 02 1 1 12 AM 5  5 05");
    let clock = "gantt\ndateFormat YYYY-MM-DD HH:mm\naxisFormat %c\nA :2026-01-05 15:04, 1d";
    assert_eq!(rows(clock)[2], "  1/5/2026, 3:04:00 PM");
    let fraction = clock
        .replace("%c", "%S.%f")
        .replace("HH:mm", "HH:mm:ss.SSS");
    let fraction = rows(&fraction.replace("15:04", "15:04:05.678"));
    assert_eq!(fraction[2], "  05.678000");
    assert_eq!(
        gantt(&clock.replace("%c", "%Z")).unwrap_err(),
        "Line 3: axisFormat %Z is not drawn; %Y, %m, %d, %b, %a, %H and %M are common ones"
    );
    // Part of a month is whole months.
    let months = |length: &str| rows(&format!("gantt\nA :2026-01-01, {length}"));
    assert_eq!(months("1.5M"), months("1M"));
}

#[test]
fn gantt_legend_names_only_the_kinds_drawn() {
    let drawn = rows(
        "gantt
  A :done, 2026-01-01, 2d
  B :milestone, 2026-01-02, 0d",
    );
    assert_eq!(drawn[..2], ["A ####################", "B           *"]);
    assert_eq!(drawn.last().unwrap(), "# done  * milestone");
}

#[test]
fn gantt_fits_a_max_width_and_scales_long_spans() {
    let source = "gantt\n  title Year\n  section Plan\n  Long task with a long name :2026-01-01, 365d\n  Next :30d";
    for width in [3, 12, 40, 80] {
        let chart = mermaid_with_max_width(source, width).unwrap();
        assert!(chart.width() <= width, "{width}:\n{}", chart.text());
        let joined: String = chart.text().lines().map(str::trim).collect();
        assert!(joined.contains("2026-01-01"), "{width}:\n{}", chart.text());
    }
    // Without a width a year of days is scaled into the default 100 columns.
    assert!(gantt(source).unwrap().width() <= 100);
    let long_axis = format!(
        "gantt\n  axisFormat {}\n  Task :2026-01-01, 1d",
        "x".repeat(800)
    );
    assert_eq!(
        mermaid_with_max_width(&long_axis, 3).unwrap_err(),
        "The Gantt axis label is too long for a drawing of 256 rows"
    );
}

#[test]
fn gantt_refuses_invalid_charts() {
    let cases: &[(&str, &str)] = &[
        ("flowchart\n", "Line 1: a Gantt chart starts with gantt"),
        ("", "A Gantt chart starts with gantt"),
        (
            "gantt\n  title Empty",
            "A Gantt chart needs at least one task",
        ),
        (
            "gantt\n  A :1d",
            "Line 2: the first task needs a start date",
        ),
        (
            "gantt\n  A",
            "Line 2: 'A' is not a Gantt statement; a task is written Name : metadata",
        ),
        ("gantt\n  : 1d", "Line 2: a task needs a name before ':'"),
        (
            "gantt\n  A :a, b, c, d",
            "Line 2: a task's metadata is tags, then [id,] [start,] end",
        ),
        (
            "gantt\n  A :, 1d",
            "Line 2: a task's metadata has an empty item",
        ),
        (
            "gantt\n  A :2026-01-01, after b",
            "Line 2: 'after b' is neither a date in the dateFormat YYYY-MM-DD nor a length in ms, s, m, h, d, w, M or y",
        ),
        (
            "gantt\n  A :2026-02-30, 1d",
            "Line 2: '2026-02-30' is neither a date in the dateFormat YYYY-MM-DD nor a length in ms, s, m, h, d, w, M or y",
        ),
        (
            "gantt\n  A :2026-01-01, 3q",
            "Line 2: '3q' is neither a date in the dateFormat YYYY-MM-DD nor a length in ms, s, m, h, d, w, M or y",
        ),
        ("gantt\n  A :after b, 1d", "Line 2: no task has the id 'b'"),
        (
            "gantt\n  A :a, after b, 1d\n  B :b, after a, 1d",
            "Line 2: the task's start or end refers to tasks in a loop",
        ),
        (
            "gantt\n  dateFormat YYYY-MM-DD\n  A :2026-01-02, 2026-01-01",
            "Line 3: the task ends before it starts",
        ),
        (
            "gantt\n  A :2026-01-01, 36526d",
            "Line 2: a task lasts at most 100 years",
        ),
        (
            "gantt\n  excludes monday,tuesday,wednesday,thursday,friday,saturday,sunday\n  A :2026-01-01, 1d",
            "Line 3: a task lasts at most 100 years",
        ),
        (
            "gantt\n  dateFormat DD.MM\n  A :01.01, 1d",
            "Line 2: dateFormat is X, x or made of YYYY or YY, MMMM, MMM, MM or M, DD or D, HH or H, mm or m, ss or s and SSS, each once, with a year if it has a month and a month if it has a day",
        ),
        (
            "gantt\n  dateFormat HH:mm\n  axisFormat %%H %d\n  A :10:00, 1h",
            "Line 3: axisFormat names a date, but the dateFormat has times alone",
        ),
        (
            "gantt\n  dateFormat HH:mm\n  excludes monday\n  A :10:00, 1h",
            "Line 3: excludes needs a dateFormat with a year",
        ),
        ("gantt\n  dateFormat", "Line 2: dateFormat needs a format"),
        (
            "gantt\n  weekend sunday",
            "Line 2: weekend is friday or saturday, not 'sunday'",
        ),
        (
            "gantt\n  B#8734; :2026-01-01, 1d",
            "Line 2: #8734; is not an entity for a printable ASCII character",
        ),
    ];
    for (source, message) in cases {
        assert_eq!(gantt(source).unwrap_err(), *message, "{source}");
    }
    assert_eq!(
        mermaid_with_max_width("gantt\n  A :2026-01-01, 1d", 2).unwrap_err(),
        "A Gantt chart needs a --max-width of at least 3 columns"
    );
    // 200 tasks, each under its own section, need 403 rows.
    let many: String = std::iter::once("gantt\n  section S\n  A :2026-01-01, 1d\n".to_owned())
        .chain((0..199).map(|i| format!("  section S{i}\n  T{i} :1d\n")))
        .collect();
    assert_eq!(
        gantt(&many).unwrap_err(),
        "The Gantt chart needs 403 rows; a drawing has at most 256"
    );
    let too_many: String = std::iter::once("gantt\n  A :2026-01-01, 1d\n".to_owned())
        .chain((0..256).map(|i| format!("  T{i} :1d\n")))
        .collect();
    assert_eq!(
        gantt(&too_many).unwrap_err(),
        "Line 258: a Gantt chart has at most 256 tasks"
    );
    let huge = "gantt\n".to_owned() + &" ".repeat(MAX_INPUT_BYTES);
    assert_eq!(
        gantt(&huge).unwrap_err(),
        "The Gantt chart exceeds the 16 MiB input limit"
    );
}

#[test]
fn gantt_skips_display_and_interaction_statements() {
    let plain = gantt("gantt\n  A :2026-01-01, 2d").unwrap();
    let decorated = gantt(
        "gantt\n  todayMarker off\n  tickInterval 1week\n  weekday monday\n  accTitle: Plan\n  accDescr {\n    long\n    text\n  }\n  A :a, 2026-01-01, 2d\n  click a href \"https://example.com\"",
    )
    .unwrap();
    assert_eq!(plain.text(), decorated.text());
}

#[test]
fn gantt_reads_times_and_writes_every_axis_field() {
    let drawn = rows(
        "gantt\n  dateFormat YYYY-MM-DD HH:mm:ss\n  axisFormat %Y %y %m %d %e %H %M %S %b %B %a %A %%\n  weekend saturday\n  A :2026-01-04 05:06:07, 1s",
    );
    assert_eq!(
        drawn[2],
        "2026 26 01 04  4 05 06 07 Jan January Sun Sunday %"
    );
    let not_read = |text: &str| {
        format!(
            "Line 2: '{text}' is neither a date in the dateFormat YYYY-MM-DD nor a length in ms, s, m, h, d, w, M or y"
        )
    };
    for (source, message) in [
        (
            "gantt\n  axisFormat",
            "Line 2: axisFormat needs a format".to_owned(),
        ),
        ("gantt\n  A :2026-0a-01, 1d", not_read("2026-0a-01")),
        ("gantt\n  A :2026/01/01, 1d", not_read("2026/01/01")),
        ("gantt\n  A :2026-01-01x, 1d", not_read("2026-01-01x")),
        ("gantt\n  A :2026-01-01, 1..2d", not_read("1..2d")),
    ] {
        assert_eq!(gantt(source).unwrap_err(), message, "{source}");
    }
    let sections: String = std::iter::once("gantt\n".to_owned())
        .chain((0..257).map(|i| format!("  section S{i}\n")))
        .collect();
    assert_eq!(
        gantt(&sections).unwrap_err(),
        "Line 258: a Gantt chart has at most 256 sections"
    );
}

#[test]
fn gantt_walks_exclusions_from_the_day_after_the_start() {
    // B starts on Saturday 3 January: only Sunday pushes its end, to Monday; its bar stops at
    // Sunday, before the day that pushed it.
    let saturday = rows(
        "gantt\n  dateFormat YYYY-MM-DD\n  excludes weekends\n  A :2026-01-02, 2026-01-03\n  B :1d",
    );
    assert_eq!(saturday[..2], ["A ==========", "B           =========="]);
    // An excluded start date does not push the end.
    let excluded = rows("gantt\n  excludes 2026-01-05\n  A :2026-01-05, 2d");
    assert_eq!(excluded[0], "A ====================");
    // A 0d milestone on an excluded Saturday stays on Saturday.
    let milestone = rows(
        "gantt\n  dateFormat YYYY-MM-DD\n  excludes weekends\n  A :2026-01-01, 2026-01-05\n  M :milestone, 2026-01-03, 0d",
    );
    assert_eq!(
        milestone[..2],
        [
            "A ========================================",
            "M                     *"
        ]
    );
}

#[test]
fn gantt_draws_tabs_as_spaces_and_adds_calendar_months() {
    let tabs = rows("gantt\n  title X\tY\n  section S\tT\n  A\tB :2026-01-01, 1d");
    assert_eq!(tabs[..4], ["X Y", "", "S T", "  A B =========="]);
    // A month from 31 January ends on 28 February, where B starts.
    let month = rows("gantt\n  A :a, 2026-01-31, 1M\n  B :after a, 1d\n  C :2026-02-28, 1d");
    assert_eq!(month[1][1..], month[2][1..]);
    for source in [
        "gantt\n  A :2026-01-01, 1201M",
        "gantt\n  A :2026-01-01, 101y",
        "gantt\n  A :2026-01-01, 99999999999999999999999d",
    ] {
        assert_eq!(
            gantt(source).unwrap_err(),
            "Line 2: a task lasts at most 100 years"
        );
    }
    for length in [".5d", "5.d", "1.2.3d"] {
        let message = gantt(&format!("gantt\n  A :2026-01-01, {length}")).unwrap_err();
        assert!(
            message.contains("nor a length in ms, s, m, h, d, w, M or y"),
            "{message}"
        );
    }
}

#[test]
fn gantt_resolves_each_task_once_however_long_its_lists() {
    // 250 tasks in a reverse chain, each `after` every later task: about 31,000 references.
    let mut source = String::from("gantt\n");
    for i in 0..250 {
        let later: Vec<String> = (i + 1..250).map(|j| format!("t{j}")).collect();
        let start = if later.is_empty() {
            "2026-01-01".to_owned()
        } else {
            format!("after {}", later.join(" "))
        };
        source.push_str(&format!("  T{i} :t{i}, {start}, 1d\n"));
    }
    let drawn = rows(&source);
    assert_eq!(drawn.len(), 253);
    // Each task starts the day after the one below it ends, so T0 is the last bar.
    assert!(drawn[0].ends_with('='));
    assert!(drawn[249].starts_with("T249 ="));
    assert_eq!(
        gantt("gantt\n  A :a, 2026-01-01, 1d\n  B :after , 1d").unwrap_err(),
        "Line 3: 'after' is neither a date in the dateFormat YYYY-MM-DD nor a length in ms, s, m, h, d, w, M or y"
    );
}

#[test]
fn gantt_places_tasks_as_mermaid_draws_them() {
    // Each case was drawn by Mermaid 12.3.0 (mermaid-cli); the comments give its task times.
    let iso = rows(
        "gantt
  dateFormat YYYY-MM-DD
  excludes weekends
  A :a, 2026-01-05, 5d
  B :b, after a, 1d
  C :c, 2026-01-02, 2026-01-05
  D :d, after c, 1d
  E :e, 2026-01-13, until f
  F :f, 2026-01-17, 1d",
    );
    assert_eq!(
        iso[..6],
        [
            // 5 to 12 January, drawn to Saturday 10: the bar stops before the weekend.
            "A          ===============",
            // after a: Monday 12.
            "B                               ===",
            // An end written YYYY-MM-DD is kept: 2 to 5 January.
            "C =========",
            "D          ===",
            // until f moves past the weekend like a length, and is drawn to Saturday 17.
            "E                                  ============",
            "F                                              ===",
        ]
    );
    // Any other date format moves the end: 2 to 7 January, drawn to the 7th.
    let other = rows(
        "gantt
  dateFormat DD/MM/YYYY
  excludes weekends
  A :a, 02/01/2026, 05/01/2026
  B :b, after a, 1d",
    );
    assert_eq!(
        other[..2],
        [
            "A ==================================================",
            "B                                                   =========="
        ]
    );
}

#[test]
fn gantt_skips_accessibility_lines_in_any_case_and_draws_tasks_named_like_them() {
    // As Mermaid 12.3.0 draws it: its lexer takes accTitle and accDescr only before ':' or '{',
    // in any case, so accTitleX is a task.
    let drawn = rows(
        "gantt
  ACCTITLE: Plan
  AccDescr {
    Two tasks
  }
  accTitleX :a, 2026-01-01, 1d
  accDescr2 :b, after a, 1d",
    );
    assert_eq!(
        drawn[..2],
        ["accTitleX ==========", "accDescr2           =========="]
    );
}

#[test]
fn gantt_reads_keywords_in_any_case_and_semicolons_as_mermaid_does() {
    // As Mermaid 12.3.0's case-insensitive Gantt lexer reads them (its `getDiagramTitle`,
    // `getTasks`, `getDateFormat` and `getExcludes`): `Title Plan: 2026-01-01, 1d` is a title.
    let text = |source: &str| gantt(source).unwrap().text();
    for (written, lower) in [
        (
            "Title Plan: 2026-01-01, 1d\n  T :2026-01-01, 1d",
            "title Plan#58; 2026-01-01, 1d\n  T :2026-01-01, 1d",
        ),
        (
            "SECTION S\n  DATEFORMAT DD-MM-YYYY\n  AxisFormat %d\n  T :01-02-2026, 3d",
            "section S\n  dateFormat DD-MM-YYYY\n  axisFormat %d\n  T :01-02-2026, 3d",
        ),
        (
            "Excludes weekends\n  Includes 2026-01-03\n  InclusiveEndDates\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
            "excludes weekends\n  includes 2026-01-03\n  inclusiveEndDates\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
        ),
        (
            "Weekend FRIDAY\n  excludes weekends\n  T :2026-01-01, 3d",
            "weekend friday\n  excludes weekends\n  T :2026-01-01, 3d",
        ),
        // Only a task's metadata and a setting end at `;`: a title, section or name keep it.
        (
            "title a;b\n  section c;d\n  T;U :2026-01-01, 1d",
            "title a#59;b\n  section c#59;d\n  T#59;U :2026-01-01, 1d",
        ),
        // Skipped lines: an entity code or a lone `#` is no `;`, nor is a `;` in a link or in
        // call arguments (gantt.jison's `<href>[^"]*` and `<callbackargs>[^)]*`).
        (
            "T :t, 2026-01-01, 1d\n  Click t href \"https://example.com/#35;x#top\"",
            "T :t, 2026-01-01, 1d",
        ),
        (
            "TodayMarker stroke-width:5px,stroke:#0f0,opacity:0.5\n  T :2026-01-01, 1d",
            "T :2026-01-01, 1d",
        ),
        (
            "T :t, 2026-01-01, 1d\n  click t href \"https://example.com/?a=1;b=2\"",
            "T :t, 2026-01-01, 1d",
        ),
        (
            "T :t, 2026-01-01, 1d\n  click t call f(\"a;b\")\n  CLICK t CALL f() HREF \"x\"\n  click t href \"x\" call f(a)\n  click t href \"https://example.com\" %% docs\n  click t call f() % note\n  click t call () href \"x\"\n  click t href \"\" call f()",
            "T :t, 2026-01-01, 1d",
        ),
        // Mermaid deletes a `%%{` directive (a word after `%%{`, then arguments up to `}%%`)
        // before lexing, and its lexer skips a `%` comment after a space, `%%{` included.
        (
            "T :t, 2026-01-01, 1d\n  click t call f() %%{init: {}}%%\n  click t call f() %%{ init: {}}%% %% note\n  click t href \"x\" %%{wrap}%%\n  click t call f() %%{}%%\n  click t call f() %%{init: {}}%%%%{}%%\n  click t call f()%%{init: {}}%% %%{wrap}%%\n  click t href \"x\"%% note\n  click t call f() %%{init: foo}%%\n  click t href \"x\" %%{wrap x }%%",
            "T :t, 2026-01-01, 1d",
        ),
        // A directive closed on a later line is deleted whole, with every line it covers and
        // wherever it sits among a click's clauses, and what follows its `}%%` is read.
        (
            "T :t, 2026-01-01, 1d\n  click t call f() %%{init: {\n  }}%%\n  U :2026-01-02, 1d",
            "T :t, 2026-01-01, 1d\n  U :2026-01-02, 1d",
        ),
        (
            "T :t, 2026-01-01, 1d\n  click t call f() %%{init: {\n  U :2026-01-02, 1d\n  }}%% %% note\n  V :2026-01-03, 1d",
            "T :t, 2026-01-01, 1d\n  V :2026-01-03, 1d",
        ),
        (
            "T :t, 2026-01-01, 1d\n  click t call f() %%{init:\n  foo }%%\n  click t href \"x\" %%{init: {}}%% call f(a)",
            "T :t, 2026-01-01, 1d",
        ),
        (
            "T :t, 2026-01-01, 1d\n  click t call f() %%{init: {}}%% href \"x\"\n  click t call f() %%{init: {\n  }}%% href \"x\"\n  click t %%{init: {}}%% call f()\n  click %%{init: {}}%% t href \"x\" %%{init: {}}%% call f()",
            "T :t, 2026-01-01, 1d",
        ),
        // `%%{init: one` and `}%%` on the next line is one directive.
        (
            "T :t, 2026-01-01, 1d\n  click t call f() %%{init: foo\n  }%%\n  U :2026-01-02, 1d",
            "T :t, 2026-01-01, 1d\n  U :2026-01-02, 1d",
        ),
        (
            "inclusiveEndDates %%{init: {\n  }}%%\n  weekday monday %%{init: foo\n}%% %% note\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
            "inclusiveEndDates\n  weekday monday\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
        ),
        // Directives are stripped across title, section, dateFormat, axisFormat, tasks and
        // mid-line closings before a task, and after `%%` comments when closed.
        (
            "title Plan %%{init: {}}%%\n  section Build %%{init: {}}%%\n  dateFormat %%{init: {}}%% YYYY-MM-DD\n  axisFormat %Y-%m-%d %%{init: {}}%%\n  %%{init: {\n  }}%% T %%{init: {}}%% :2026-01-01, 1d\n  %% note %%{init: {\n  }}%% U :2026-01-02, 1d",
            "title Plan\n  section Build\n  dateFormat YYYY-MM-DD\n  axisFormat %Y-%m-%d\n  T :2026-01-01, 1d",
        ),
        // gantt.jison's `"topAxis"` and `"inclusiveEndDates"` end at a word boundary.
        (
            "TopAxis_x :2026-01-01, 1d\n  topAxis2 :2026-01-02, 1d\n  inclusiveEndDatesX :2026-01-03, 1d",
            "T#111;pAxis_x :2026-01-01, 1d\n  t#111;pAxis2 :2026-01-02, 1d\n  i#110;clusiveEndDatesX :2026-01-03, 1d",
        ),
        // After a setting or a day name the lexer skips a `%` comment as it does after a click.
        (
            "inclusiveEndDates %% note\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
            "inclusiveEndDates\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
        ),
        (
            "inclusiveEndDates%% note\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
            "inclusiveEndDates\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
        ),
        (
            "inclusiveEndDates%%{init: {}}%% %% a;b\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
            "inclusiveEndDates\n  dateFormat YYYY-MM-DD\n  T :2026-01-01, 2026-01-05",
        ),
        (
            "weekday monday %% note\n  weekend friday %% a;b\n  excludes weekends\n  T :2026-01-01, 3d",
            "weekend friday\n  excludes weekends\n  T :2026-01-01, 3d",
        ),
        // `weekday` is a setting only before a day name; otherwise the line is a task, as is one
        // starting `displayMode`, which gantt.jison has no token for.
        (
            "WEEKDAY Monday\n  weekday sunday\n  T :2026-01-01, 1d",
            "T :2026-01-01, 1d",
        ),
        (
            "A :2026-01-01, 1d\n  Weekday standup :2026-01-02, 1d",
            "A :2026-01-01, 1d\n  Weekday#32;standup :2026-01-02, 1d",
        ),
        (
            "Weekend plans :2026-01-01, 1d",
            "Weekend#32;plans :2026-01-01, 1d",
        ),
        // The lexer's `weekday\s+monday\b` needs the day name to end at a word boundary.
        (
            "Weekday Mondays meeting :2026-01-01, 1d",
            "Weekday#32;Mondays#32;meeting :2026-01-01, 1d",
        ),
        (
            "weekend friday_x :2026-01-01, 1d",
            "weekend#32;friday_x :2026-01-01, 1d",
        ),
        (
            "Displaymode check :2026-01-01, 1d",
            "Displaymode#32;check :2026-01-01, 1d",
        ),
        // `\d\d\d\d-\d\d-\d\d\b` and `href[\s]+["]` need the boundary and the quote.
        (
            "2026-01-01st launch :2026-01-01, 1d",
            "2026-01-01st#32;launch :2026-01-01, 1d",
        ),
        ("href x :2026-01-01, 1d", "href#32;x :2026-01-01, 1d"),
    ] {
        assert_eq!(
            text(&format!("gantt\n  {written}")),
            text(&format!("gantt\n  {lower}")),
            "{written}"
        );
    }
    let call =
        "Mermaid reads call only after click and a task id; start a task's name with another word";
    let click = "click needs a task id, then href \"link\" or call name(); start a task's name with another word";
    let unclosed_call = "Mermaid reads every later line into a call with no ( and ) after its name; add (), as in call name()";
    let unclosed_href =
        "Mermaid reads every later line into a link with no closing \"; end the link with \"";
    let empty = "Mermaid reads no token for an empty call name or link; name the function, as in call name(), or write the link";
    let next = "this tool reads only a directive or a % comment after a click's last clause; put the rest on its own line";
    let unclosed_directive = "Mermaid deletes a directive up to its first }%% or the end of the text, later lines included; end the directive with }%%";
    let word_directive = "Mermaid ends a directive whose arguments start with a word after that word, leaving the rest of the arguments in the line; write the arguments in braces, as in %%{init: {}}%%";
    let line_end = "this tool does not read %%{ at the end of a line, as Mermaid takes a word on the next line as the directive's name";
    let semicolon = "Mermaid ends a value or a task's metadata at a ;, so put each statement on its own line, or write #59; for a ; in text";
    for (source, message) in [
        // Mermaid ends the setting at `;` and reads `; T ` as a task's name.
        (
            "gantt\n  dateFormat YYYY-MM-DD; T :2026-01-01, 1d",
            format!("Line 2: {semicolon}"),
        ),
        (
            "gantt\n  A :2026-01-01, 1d; B :1d",
            format!("Line 2: {semicolon}"),
        ),
        // Mermaid reads the next line as the title or section.
        (
            "gantt\n  title\n  A :2026-01-01, 1d",
            "Line 2: title needs a value".to_owned(),
        ),
        (
            "gantt\n  Section\n  A :2026-01-01, 1d",
            "Line 2: Section needs a value".to_owned(),
        ),
        (
            "gantt; A :2026-01-01, 1d",
            "Line 1: a Gantt chart starts with gantt".to_owned(),
        ),
        // Mermaid's lexer reads `call` and `click` before a task's name and fails.
        (
            "gantt\n  Call client :2026-01-02, 1d",
            format!("Line 2: {call}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  Click me :2026-01-02, 1d",
            format!("Line 3: {click}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t",
            format!("Line 3: {click}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call",
            format!("Line 3: {click}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t href x",
            format!("Line 3: {click}"),
        ),
        // gantt.jison's `<callbackname>[^(]*`, `<callbackargs>[^)]*` and `<href>[^"]*` read
        // every later line until their `(`, `)` or `"`, so those tasks vanish in Mermaid.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f\n  U :2026-01-02, 1d",
            format!("Line 3: {unclosed_call}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f(x\n  U :2026-01-02, 1d",
            format!("Line 3: {unclosed_call}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t href \"https://example.com\n  U :2026-01-02, 1d",
            format!("Line 3: {unclosed_href}"),
        ),
        // Each clause is checked, not only the first.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() href \"https://example.com\n  U :2026-01-02, 1d",
            format!("Line 3: {unclosed_href}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t href \"x\" call f\n  U :2026-01-02, 1d",
            format!("Line 3: {unclosed_call}"),
        ),
        // gantt.jison's `clickStatement` takes `call` or `href` straight after the id, at most
        // one of each; the lexer reads other words there as a task's name, and the parse fails.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t foo call f()",
            format!("Line 3: {click}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() call g()",
            format!("Line 3: {click}"),
        ),
        // `<callbackname>\([\s]*\)` and `<href>["]` return no token for an empty name or link,
        // and `\(` before a name gives arguments with no name: `click` alone fails the parse.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call ()",
            format!("Line 3: {empty}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call (x)",
            format!("Line 3: {empty}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t href \"\"",
            format!("Line 3: {empty}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call ( ) href \"\"",
            format!("Line 3: {empty}"),
        ),
        // Text after the clauses is the lexer's next statement, unless a comment skips it.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t href \"x\" more",
            format!("Line 3: {next}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() U :2026-01-02, 1d",
            format!("Line 3: {next}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init: {}}%% U :2026-01-02, 1d",
            format!("Line 3: {next}"),
        ),
        // Without a space, the lexer reads `%%{` as a directive's opening, which no rule takes.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f()%%{}%%",
            format!("Line 3: {next}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f()%%{init: {}}%%%%{}%%",
            format!("Line 3: {next}"),
        ),
        // A directive runs over later lines to its `}%%` or the end of the text, and Mermaid
        // deletes them with it; this reader reads one line at a time.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init: {}} %%\n  U :2026-01-02, 1d",
            format!("Line 3: {unclosed_directive}"),
        ),
        // The same when no line closes it.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init: {\n  U :2026-01-02, 1d",
            format!("Line 3: {unclosed_directive}"),
        ),
        (
            "```mermaid\ngantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init: {\n```",
            format!("Line 4: {unclosed_directive}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init: foo",
            format!("Line 3: {unclosed_directive}"),
        ),
        // Nothing is left in the line when the text ends after the word.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init:\n  foo",
            format!("Line 3: {unclosed_directive}"),
        ),
        // A name that ends the line takes the next line's word as its arguments, and a word
        // ends the directive without a `}%%`.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init:\n  foo\n  U :u, 2026-01-02, 1d",
            format!("Line 3: {word_directive}"),
        ),
        (
            "gantt\n  inclusiveEndDates %%{init\n\n  foo\n  T :t, 2026-01-01, 1d",
            format!("Line 2: {word_directive}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init: foo\n  bar}%%",
            format!("Line 3: {word_directive}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init: {\n  }}%% U :2026-01-02, 1d",
            format!("Line 3: {next}"),
        ),
        // `directiveRegex` tries `(\w+)` for the arguments first, so `%%{init: ` and one word
        // are deleted and `bar}%%` is left to the lexer.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{init: foo bar}%%",
            format!("Line 3: {word_directive}"),
        ),
        (
            "gantt\n  inclusiveEndDates %%{init: a-b}%%",
            format!("Line 2: {word_directive}"),
        ),
        // Mermaid's `\s*` after `%%{` crosses the newline, so the next line's word is the
        // directive's name.
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{\n  X : {x}, 2026-01-05, 1d\n  section }%%\n  U :u, 2026-01-02, 1d",
            format!("Line 3: {line_end}"),
        ),
        (
            "gantt\n  inclusiveEndDates %%{  \n  title }%%\n  T :t, 2026-01-01, 1d",
            format!("Line 2: {line_end}"),
        ),
        (
            "gantt\n  weekday monday ;",
            "Line 2: Mermaid reads weekday monday as a setting; put the rest on its own line"
                .to_owned(),
        ),
        (
            "gantt\n  weekday monday %%{x",
            format!("Line 2: {unclosed_directive}"),
        ),
        // An unclosed directive after a `%%` comment still runs to the end of the text.
        (
            "gantt\n  %% note %%{init: {\n  T :2026-01-01, 1d",
            format!("Line 2: {unclosed_directive}"),
        ),
        // A directive before `gantt` is removed before the header check.
        (
            "%%{init: {\n  gantt\n  T :2026-01-01, 1d",
            format!("Line 1: {unclosed_directive}"),
        ),
        // `topAxis` and `inclusiveEndDates` end at a word boundary, and the rest of the line is
        // the next statement.
        (
            "gantt\n  topAxis Launch :2026-01-01, 1d",
            "Line 2: Mermaid reads topAxis as a setting; put the rest on its own line".to_owned(),
        ),
        (
            "gantt\n  InclusiveEndDates Launch :2026-01-01, 1d",
            "Line 2: Mermaid reads InclusiveEndDates as a setting; put the rest on its own line"
                .to_owned(),
        ),
        (
            "gantt\n  topAxis-x :2026-01-01, 1d",
            "Line 2: Mermaid reads topAxis as a setting; put the rest on its own line".to_owned(),
        ),
        (
            "gantt\n  inclusiveEndDates;",
            "Line 2: Mermaid reads inclusiveEndDates as a setting; put the rest on its own line"
                .to_owned(),
        ),
        // `%%{}%%` without a directive name is left for gantt.jison: 2+ spaces are skipped by
        // `\s+` (and leading whitespace before `gantt` is trimmed), so `%%{` hits `open_directive`.
        (
            "gantt\n  %%{}%%\n  T :2026-01-01, 1d",
            "Line 2: Mermaid reads %%{ without a directive name as an open directive after 2 or more spaces, after a whitespace line or before gantt; write a %% comment without { or name the directive".to_owned(),
        ),
        (
            "gantt\n   %%{}%%\n  T :2026-01-01, 1d",
            "Line 2: Mermaid reads %%{ without a directive name as an open directive after 2 or more spaces, after a whitespace line or before gantt; write a %% comment without { or name the directive".to_owned(),
        ),
        (
            "gantt\n \n%%{}%%\n  T :2026-01-01, 1d",
            "Line 3: Mermaid reads %%{ without a directive name as an open directive after 2 or more spaces, after a whitespace line or before gantt; write a %% comment without { or name the directive".to_owned(),
        ),
        (
            "gantt\n  %%{init: {}}%%\n %%{}%%\n  T :2026-01-01, 1d",
            "Line 3: Mermaid reads %%{ without a directive name as an open directive after 2 or more spaces, after a whitespace line or before gantt; write a %% comment without { or name the directive".to_owned(),
        ),
        (
            "%%{}%%\ngantt\n  T :2026-01-01, 1d",
            "Line 1: Mermaid reads %%{ without a directive name as an open directive after 2 or more spaces, after a whitespace line or before gantt; write a %% comment without { or name the directive".to_owned(),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t call f()  %%{}%%",
            format!("Line 3: {next}"),
        ),
        (
            "gantt\n  T :t, 2026-01-01, 1d\n  click t href \"x\"  %%{}%%",
            format!("Line 3: {next}"),
        ),
        (
            "gantt\n  inclusiveEndDates  %%{}%%\n  T :2026-01-01, 1d",
            "Line 2: Mermaid reads inclusiveEndDates as a setting; put the rest on its own line"
                .to_owned(),
        ),
        (
            "gantt\n  weekday monday  %%{}%%\n  T :2026-01-01, 1d",
            "Line 2: Mermaid reads weekday monday as a setting; put the rest on its own line"
                .to_owned(),
        ),
        // A lone multi-word directive line leaves trailing tokens, and a directive-only section
        // leaves `section` with no value.
        (
            "gantt\n  %%{init: foo bar}%%\n  T :2026-01-01, 1d",
            format!("Line 2: {word_directive}"),
        ),
        (
            "gantt\n  section %%{init: {}}%%\n  T :2026-01-01, 1d",
            "Line 2: section needs a value".to_owned(),
        ),
        // A lone one-word `init`/`initialize` returns a string from `detectInit`; Mermaid then
        // assigns `initDirective.wrap = true` on that string and throws when `%%{wrap}%%` exists.
        (
            "gantt\n  %%{init: foo}%%\n  %%{wrap}%%\n  T :2026-01-01, 1d",
            "Line 2: Mermaid fails when a lone one-word init directive sits beside %%{wrap}%% because it sets wrap on that string; write the init arguments in braces, as in %%{init: {}}%%".to_owned(),
        ),
        (
            "gantt\n  %%{wrap}%%\n  %%{initialize: bar}%%\n  T :2026-01-01, 1d",
            "Line 3: Mermaid fails when a lone one-word init directive sits beside %%{wrap}%% because it sets wrap on that string; write the init arguments in braces, as in %%{init: {}}%%".to_owned(),
        ),
        (
            "gantt\n  %%{xinit: foo}%% %%{wrap}%% %%{wrap}%%\n  T :2026-01-01, 1d",
            "Line 2: Mermaid fails when a lone one-word init directive sits beside %%{wrap}%% because it sets wrap on that string; write the init arguments in braces, as in %%{init: {}}%%".to_owned(),
        ),
        (
            "gantt\n  %%{init: foo}%%\n  %%{wrap}%%\n  %%{wrap}%%\n  T :2026-01-01, 1d",
            "Line 2: Mermaid fails when a lone one-word init directive sits beside %%{wrap}%% because it sets wrap on that string; write the init arguments in braces, as in %%{init: {}}%%".to_owned(),
        ),
        (
            "gantt\n  %%{init:\n  foo}%%\n  %%{wrap x }%% %%{wrap x }%%\n  T :2026-01-01, 1d",
            "Line 2: Mermaid fails when a lone one-word init directive sits beside %%{wrap}%% because it sets wrap on that string; write the init arguments in braces, as in %%{init: {}}%%".to_owned(),
        ),
        // The lexer reads a date or `href "` at a statement's start as a token no grammar rule
        // takes there.
        (
            "gantt\n  2026-01-01 release :milestone, 2026-01-01, 0d",
            "Line 2: Mermaid reads a date at a statement's start as no statement; start a task's name with another word".to_owned(),
        ),
        (
            "gantt\n  HREF \"x\" :2026-01-01, 1d",
            "Line 2: Mermaid reads href \" only after click and a task id; start a task's name with another word".to_owned(),
        ),
        (
            "gantt\n  displayMode compact",
            "Line 2: 'displayMode compact' is not a Gantt statement; a task is written Name : metadata".to_owned(),
        ),
        (
            "gantt\n  Weekday Monday meeting :2026-01-01, 1d",
            "Line 2: Mermaid reads Weekday Monday as a setting; put the rest on its own line".to_owned(),
        ),
        (
            "gantt\n  weekday someday",
            "Line 2: 'weekday someday' is not a Gantt statement; a task is written Name : metadata".to_owned(),
        ),
    ] {
        assert_eq!(gantt(source).unwrap_err(), message, "{source}");
    }
}

#[test]
fn a_directive_is_read_over_a_statement_and_its_later_lines_of_at_most_64_kib_together() {
    // The bound is on the held text: the statement's own line, then a newline and each later
    // line. Here the later lines are a line of `x` and the closing `}}%%`.
    let chart = |own: usize, held: usize| {
        let head = format!("  click t call f() {}%%{{init: {{", " ".repeat(own));
        let filler = held - head.len() - "\n\n}}%%".len();
        format!(
            "gantt\n  T :t, 2026-01-01, 1d\n{head}\n{}\n}}}}%%",
            "x".repeat(filler)
        )
    };
    let refusal = "Line 3: this tool reads a statement and the later lines of its directive over at most 64 KiB together; end the directive with }%% sooner";
    for own in [0, 65_000] {
        assert!(gantt(&chart(own, 65_536)).is_ok(), "{own}");
        assert_eq!(gantt(&chart(own, 65_537)).unwrap_err(), refusal, "{own}");
    }
}

#[test]
fn a_megabyte_of_statements_that_reread_their_directive_is_read_or_refused_in_seconds() {
    // Statements of just under 64 KiB, each a directive over many later lines. Reading every
    // line again for each of them took about 15 s a MB.
    let chain = |open: &str, line: &str, close: &str| {
        let room = 64 * 1024 - open.len() - close.len() - 2;
        let one = format!("{open}\n{}{close}\n", line.repeat(room / line.len()));
        format!(
            "gantt\n  T :t, 2026-01-01, 1d\n{}",
            one.repeat(1_048_576 / one.len() + 1)
        )
    };
    let started = std::time::Instant::now();
    // A line that closes the directive and opens another gives a reread each.
    let reopened = chain("  click t call f() %%{a: {", "}%% %%{a: {\n", "}%%");
    let _ = gantt(&reopened);
    // A word ends the directive's arguments, and blank lines leave them as they were.
    let blank = chain("  click t call f() %%{init: foo", "\n", "}%%");
    let _ = gantt(&blank);
    let spent = started.elapsed();
    assert!(spent.as_secs() < 5, "{spent:?}");
}

#[test]
fn a_statement_is_read_again_at_most_16_times_for_the_lines_of_its_directive() {
    let chart = |reopened: usize| {
        let lines = "}%% %%{a: {\n".repeat(reopened);
        format!("gantt\n  T :t, 2026-01-01, 1d\n  click t call f() %%{{a: {{\n{lines}}}%%")
    };
    // Each line that closes and reopens it, and the last that closes it, read the text again.
    assert!(gantt(&chart(15)).is_ok());
    assert_eq!(
        gantt(&chart(16)).unwrap_err(),
        "Line 3: this tool reads a statement again at most 16 times for the later lines of its directive; end the directive with }%% sooner"
    );
}

#[test]
fn directives_before_gantt_and_after_comments_follow_mermaid() {
    let expected = gantt("gantt\n  T :2026-01-01, 1d").unwrap().text();
    for source in [
        "%%{init: {}}%%\ngantt\n  T :2026-01-01, 1d",
        "%%{init: {}}%% gantt\n  T :2026-01-01, 1d",
        "gantt\t%%{init: {\n}}%%\n  T :2026-01-01, 1d",
        "%%{init: {\n}}%%\ngantt\n  T :2026-01-01, 1d",
        "gantt\n  %% note\n  %%{init: {\n  }}%% T :2026-01-01, 1d",
        "gantt\n  accDescr {\n    %%{init: {\n    }}%%\n  }\n  T :2026-01-01, 1d %%{init: {\n  }}%%",
        // 0 or 1 space before `%%{}%%` after `gantt` matches `[^\}]\%\%*` and is skipped;
        // a truly empty line before ` %%{}%%` leaves 1 space; `%%{!` and `%% ... }` inside
        // `accDescr {` stay comments/text without closing the block.
        "gantt\n%%{}%%\n %%{}%%\n\n %%{}%%\n  accDescr {\n  %%{!\n  %% note with }\n  still in block\n  }\n  T :2026-01-01, 1d",
        // A real statement or ordinary comment clears a preceding whitespace-only line before `%%{}%%`.
        "gantt\n  \n  T :2026-01-01, 1d\n %%{}%%",
        "gantt\n \n%% note\n%%{}%%\n  T :2026-01-01, 1d",
        // 2 `init` directives merge into an object, and `INIT`/`WRAP` do not match Mermaid's
        // case-sensitive `detectInit` / `wrap` checks.
        "gantt\n  %%{init: foo}%%\n  %%{init: {}}%%\n  %%{wrap}%%\n  T :2026-01-01, 1d",
        "gantt\n  %%{INIT: foo}%%\n  %%{wrap}%%\n  T :2026-01-01, 1d",
        "gantt\n  %%{init: foo}%%\n  %%{WRAP}%%\n  T :2026-01-01, 1d",
    ] {
        assert_eq!(gantt(source).unwrap().text(), expected, "{source}");
    }
    let with_section = gantt("gantt\n  section Build\n  T :2026-01-01, 1d")
        .unwrap()
        .text();
    assert_eq!(
        gantt("gantt\n  section Build %%{init: {\n  }}%%\n  T :2026-01-01, 1d")
            .unwrap()
            .text(),
        with_section
    );
    assert_eq!(
        gantt("gantt\n  %% note\n  %%{init: {\n  T :2026-01-01, 1d").unwrap_err(),
        "Line 3: Mermaid deletes a directive up to its first }%% or the end of the text, later lines included; end the directive with }%%"
    );
}

#[test]
fn gantt_keeps_every_row_within_any_width() {
    let chart =
        "gantt\naxisFormat %d %B\nsection One\nA :2026-01-28, 40d\nM :milestone, 2026-03-09, 0d";
    for width in 3..100 {
        let drawn = mermaid_with_max_width(chart, width).unwrap();
        assert!(drawn.width() <= width, "{width}:\n{}", drawn.text());
    }
    // The last label may end at the last column.
    for (width, shown) in [(27, false), (28, true)] {
        let drawn = mermaid_with_max_width("gantt\nA :2026-01-01, 3d", width).unwrap();
        assert_eq!(drawn.text().contains(" 2026-01-03"), shown, "{width}");
    }
}
