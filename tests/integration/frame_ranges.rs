// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

use apollinaire_ascii::{Animation, Frame, MAX_FRAMES, TimedFrame};

fn project() -> Animation {
    // A small Croft Manor storyboard, with distinct timings to follow every frame.
    Animation::new(
        "ABCDE"
            .chars()
            .enumerate()
            .map(|(i, c)| TimedFrame {
                frame: Frame::from_text(&c.to_string()).unwrap(),
                duration_ms: (i as u32 + 1) * 100,
            })
            .collect(),
        true,
    )
    .unwrap()
}

fn labels(project: &Animation) -> String {
    project.frames().iter().map(|f| f.frame.text()).collect()
}

#[test]
fn duplicate_range_preserves_order_timings_and_looping() {
    let mut p = project();
    p.duplicate_frames(1..3).unwrap();
    assert_eq!(labels(&p), "ABCBCDE");
    assert_eq!(
        p.frames().iter().map(|f| f.duration_ms).collect::<Vec<_>>(),
        [100, 200, 300, 200, 300, 400, 500]
    );
    assert!(p.looping());
    let mut p = project();
    p.duplicate_frames(0..5).unwrap();
    assert_eq!(labels(&p), "ABCDEABCDE");
    let mut p = project();
    p.duplicate_frames(4..5).unwrap();
    assert_eq!(labels(&p), "ABCDEE");
}

#[test]
fn delete_range_keeps_survivors_in_order_and_at_least_one_frame() {
    let mut p = project();
    p.remove_frames(1..3).unwrap();
    assert_eq!(labels(&p), "ADE");
    let before = p.clone();
    assert!(p.remove_frames(0..3).is_err());
    assert_eq!(p, before);
    p.remove_frames(1..3).unwrap();
    assert_eq!(labels(&p), "A");
    assert!(p.remove_frames(0..1).is_err());
}

#[test]
fn move_range_uses_destination_in_the_result_and_preserves_order() {
    let mut p = project();
    p.move_frames(1..3, 0).unwrap();
    assert_eq!(labels(&p), "BCADE");
    p.move_frames(0..2, 1).unwrap();
    assert_eq!(labels(&p), "ABCDE");
    p.move_frames(1..3, 2).unwrap();
    assert_eq!(labels(&p), "ADBCE");
    p.move_frames(2..4, 3).unwrap();
    assert_eq!(labels(&p), "ADEBC");
    p.move_frames(3..5, 0).unwrap();
    assert_eq!(labels(&p), "BCADE");
    let before = p.clone();
    p.move_frames(0..5, 0).unwrap();
    assert_eq!(p, before);
}

#[test]
fn duration_range_changes_only_its_members_and_validates_atomically() {
    let mut p = project();
    p.set_frame_durations(1..4, 10).unwrap();
    assert_eq!(labels(&p), "ABCDE");
    assert_eq!(
        p.frames().iter().map(|f| f.duration_ms).collect::<Vec<_>>(),
        [100, 10, 10, 10, 500]
    );
    p.set_frame_durations(1..4, 60_000).unwrap();
    for duration in [0, 9, 60_001, u32::MAX] {
        let before = p.clone();
        assert!(p.set_frame_durations(1..4, duration).is_err());
        assert_eq!(p, before);
    }
    let entry = project().frames()[0].clone();
    let mut p = Animation::new(vec![entry; 61], false).unwrap();
    let before = p.clone();
    assert!(p.set_frame_durations(0..61, 60_000).is_err());
    assert_eq!(p, before);
}

#[test]
fn invalid_ranges_and_destinations_leave_the_project_unchanged() {
    for (start, end) in [(0, 0), (2, 2), (3, 1), (0, 6), (5, 6), (0, usize::MAX)] {
        let range = start..end;
        let mut p = project();
        let before = p.clone();
        assert!(p.duplicate_frames(range.clone()).is_err());
        assert_eq!(p, before);
        assert!(p.remove_frames(range.clone()).is_err());
        assert_eq!(p, before);
        assert!(p.move_frames(range.clone(), 0).is_err());
        assert_eq!(p, before);
        assert!(p.set_frame_durations(range, 100).is_err());
        assert_eq!(p, before);
    }
    for destination in [4, 5, usize::MAX] {
        let mut p = project();
        let before = p.clone();
        assert!(p.move_frames(1..3, destination).is_err());
        assert_eq!(p, before);
    }
}

#[test]
fn duplicating_over_any_project_budget_fails_atomically() {
    for (frame, count, duration) in [
        (Frame::from_text("A").unwrap(), MAX_FRAMES, 10),
        // Exactly 8,000,000 cells must fit before the extra frame is added.
        (Frame::blank(400, 250).unwrap(), 80, 10),
        (Frame::from_text("A").unwrap(), 60, 60_000),
    ] {
        let mut p = Animation::new(
            vec![
                TimedFrame {
                    frame,
                    duration_ms: duration
                };
                count
            ],
            false,
        )
        .unwrap();
        let before = p.clone();
        assert!(p.duplicate_frames(0..1).is_err());
        assert_eq!(p, before);
    }
}

fn timed(text: &str, duration_ms: u32) -> TimedFrame {
    TimedFrame {
        frame: Frame::from_text(text).unwrap(),
        duration_ms,
    }
}

fn full_hour_project() -> Animation {
    Animation::new(vec![timed("A", 60_000); 60], false).unwrap()
}

#[test]
fn replace_frame_validates_in_place_and_matches_new() {
    // Valid edits at start, middle and end preserve other frames and looping.
    let mut p = project();
    p.replace_frame(0, timed("Z", 10)).unwrap();
    p.replace_frame(2, timed("Y", 60_000)).unwrap();
    p.replace_frame(4, timed("X", 250)).unwrap();
    assert_eq!(labels(&p), "ZBYDX");
    assert_eq!(
        p.frames().iter().map(|f| f.duration_ms).collect::<Vec<_>>(),
        [10, 200, 60_000, 400, 250]
    );
    assert!(p.looping());

    // Replacing the lone frame may resize it, matching Animation::new(vec![frame], looping).
    let mut single = Animation::still(Frame::from_text("A").unwrap());
    let wide = timed("XYZ\n123", 50);
    single.replace_frame(0, wide.clone()).unwrap();
    assert_eq!(single, Animation::new(vec![wide], false).unwrap());

    // Exact 3,600,000 ms boundary passes; exceeding by 1 ms fails atomically.
    let mut full = full_hour_project();
    full.replace_frame(0, timed("B", 60_000)).unwrap();
    assert_eq!(full.duration_ms(), 3_600_000);
    assert_eq!(full.frames()[0].frame.text(), "B");

    let mut almost = Animation::new(vec![timed("A", 60_000); 59], false).unwrap();
    almost.insert_frame(59, timed("B", 59_990)).unwrap();
    almost.insert_frame(60, timed("C", 10)).unwrap();
    assert_eq!(almost.duration_ms(), 3_600_000);
    let before = almost.clone();
    let err = almost.replace_frame(60, timed("D", 11)).unwrap_err();
    assert_eq!(err, "Project duration exceeds one hour");
    assert_eq!(almost, before);

    // Index, dimension and duration errors leave the project unchanged and match Animation::new.
    let mut p = project();
    let cases = [
        (5, timed("Z", 100), "Frame index is outside the project"),
        (
            usize::MAX,
            timed("Z", 100),
            "Frame index is outside the project",
        ),
        (
            1,
            timed("ZZ", 100),
            "Every frame must have the same dimensions",
        ),
        (
            1,
            timed("Z\nZ", 100),
            "Every frame must have the same dimensions",
        ),
        (
            1,
            timed("Z", 9),
            "Frame duration must be 10..=60000 milliseconds",
        ),
        (
            1,
            timed("Z", 60_001),
            "Frame duration must be 10..=60000 milliseconds",
        ),
    ];
    for (index, replacement, expected) in cases {
        let before = p.clone();
        let err = p.replace_frame(index, replacement.clone()).unwrap_err();
        assert_eq!(err, expected);
        assert_eq!(p, before);
        if index < before.frames().len() {
            let mut frames = before.frames().to_vec();
            frames[index] = replacement;
            assert_eq!(Animation::new(frames, before.looping()).unwrap_err(), err);
        }
    }
}

#[test]
fn insert_frame_validates_in_place_and_matches_new() {
    let mut p = project();
    p.insert_frame(0, timed("0", 10)).unwrap();
    p.insert_frame(3, timed("M", 60_000)).unwrap();
    p.insert_frame(p.frames().len(), timed("Z", 250)).unwrap();
    assert_eq!(labels(&p), "0ABMCDEZ");
    assert_eq!(
        p.frames().iter().map(|f| f.duration_ms).collect::<Vec<_>>(),
        [10, 100, 200, 60_000, 300, 400, 500, 250]
    );

    // Exact 3,600,000 ms boundary passes; exceeding by 1 ms fails atomically.
    let mut almost = Animation::new(vec![timed("A", 60_000); 59], false).unwrap();
    almost.insert_frame(59, timed("B", 50_000)).unwrap();
    let before = almost.clone();
    let err = almost.insert_frame(60, timed("C", 10_001)).unwrap_err();
    assert_eq!(err, "Project duration exceeds one hour");
    assert_eq!(almost, before);
    almost.insert_frame(60, timed("C", 10_000)).unwrap();
    assert_eq!(almost.duration_ms(), 3_600_000);

    // Out-of-bounds, dimensions and duration errors match Animation::new.
    let mut p = project();
    let before = p.clone();
    assert_eq!(
        p.insert_frame(6, timed("Z", 100)).unwrap_err(),
        "Frame index is outside the project"
    );
    assert_eq!(
        p.insert_frame(usize::MAX, timed("Z", 100)).unwrap_err(),
        "Frame index is outside the project"
    );
    for (frame, expected) in [
        (
            timed("ZZ", 100),
            "Every frame must have the same dimensions",
        ),
        (
            timed("Z\nZ", 100),
            "Every frame must have the same dimensions",
        ),
        (
            timed("Z", 9),
            "Frame duration must be 10..=60000 milliseconds",
        ),
        (
            timed("Z", 60_001),
            "Frame duration must be 10..=60000 milliseconds",
        ),
    ] {
        let err = p.insert_frame(1, frame.clone()).unwrap_err();
        assert_eq!(err, expected);
        assert_eq!(p, before);
        let mut frames = before.frames().to_vec();
        frames.insert(1, frame);
        assert_eq!(Animation::new(frames, before.looping()).unwrap_err(), err);
    }

    // Frame count and cell budgets fail atomically with matching error messages.
    let mut max_frames = Animation::new(vec![timed("A", 10); MAX_FRAMES], false).unwrap();
    let before = max_frames.clone();
    assert_eq!(
        max_frames.insert_frame(0, timed("B", 10)).unwrap_err(),
        format!("A project needs 1..={MAX_FRAMES} frames")
    );
    assert_eq!(max_frames, before);

    let big = TimedFrame {
        frame: Frame::blank(512, 256).unwrap(),
        duration_ms: 10,
    };
    let mut max_cells = Animation::new(vec![big.clone(); 61], false).unwrap();
    let before = max_cells.clone();
    assert_eq!(
        max_cells.insert_frame(0, big).unwrap_err(),
        "Project exceeds 8,000,000 cells"
    );
    assert_eq!(max_cells, before);
}

#[test]
fn range_duration_and_duplicate_boundaries_match_new() {
    // Setting 60 frames already at 60,000 ms to 60,000 ms passes at exact 3,600,000 ms.
    let mut full = full_hour_project();
    full.set_frame_durations(0..60, 60_000).unwrap();
    assert_eq!(full.duration_ms(), 3_600_000);

    // Increasing one frame past 3,600,000 ms fails atomically with exact message.
    let mut p = Animation::new(vec![timed("A", 60_000); 59], false).unwrap();
    p.insert_frame(59, timed("B", 59_990)).unwrap();
    p.insert_frame(60, timed("C", 10)).unwrap();
    let before = p.clone();
    assert_eq!(
        p.set_frame_durations(60..61, 11).unwrap_err(),
        "Project duration exceeds one hour"
    );
    assert_eq!(p, before);

    // Duplicating into exact 3,600,000 ms passes; one extra ms fails.
    let mut dup_ok = Animation::new(vec![timed("A", 60_000); 59], false).unwrap();
    dup_ok.insert_frame(59, timed("B", 30_000)).unwrap();
    dup_ok.duplicate_frames(59..60).unwrap();
    assert_eq!(dup_ok.duration_ms(), 3_600_000);

    let mut dup_err = Animation::new(vec![timed("A", 60_000); 59], false).unwrap();
    dup_err.insert_frame(59, timed("B", 30_001)).unwrap();
    let before = dup_err.clone();
    assert_eq!(
        dup_err.duplicate_frames(59..60).unwrap_err(),
        "Project duration exceeds one hour"
    );
    assert_eq!(dup_err, before);
}
