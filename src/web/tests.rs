// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Headless-browser tests of the editor. The body of `web/index.html` and `web/style.css` are
//! embedded once and the editor started; tests then drive the page only through DOM events and
//! controls. Run them with `cargo test-editor` (see `.cargo/config.toml`).

use super::{document, now};
use std::cell::RefCell;
use std::sync::Once;
use wasm_bindgen::{JsCast, prelude::Closure};
use wasm_bindgen_futures::JsFuture;
use wasm_bindgen_test::{wasm_bindgen_test, wasm_bindgen_test_configure};
use web_sys::{
    ClipboardEvent, ClipboardEventInit, DataTransfer, Element, HtmlAnchorElement, HtmlElement,
    HtmlInputElement, HtmlProgressElement, HtmlSelectElement, HtmlTextAreaElement, KeyboardEvent,
    KeyboardEventInit, PointerEvent, PointerEventInit,
};

use crate::gif::common as gif_writer;

wasm_bindgen_test_configure!(run_in_browser);

const PAGE: &str = include_str!("../../web/index.html");
const STYLE: &str = include_str!("../../web/style.css");
/// A 3-second, 32 x 24 pixel, 25 fps grey VP8 clip from FFmpeg's `color` source.
const CLIP: &[u8] = include_bytes!("../../tests/fixtures/video/grey-3s.webm");

fn element<T: JsCast>(id: &str) -> T {
    document()
        .get_element_by_id(id)
        .unwrap_or_else(|| panic!("missing #{id}"))
        .dyn_into()
        .unwrap_or_else(|_| panic!("#{id} has the wrong type"))
}
fn set_value(id: &str, value: &str) {
    element::<HtmlInputElement>(id).set_value(value);
}
fn click(id: &str) {
    let button = element::<HtmlElement>(id);
    assert!(!button.has_attribute("disabled"), "#{id} is disabled");
    button.click();
}
/// Click a checkbox only when it must change, so its change listener runs as for a user.
fn check(id: &str, on: bool) {
    let input = element::<HtmlInputElement>(id);
    if input.checked() != on {
        input.click();
    }
}
fn tool(name: &str) {
    let input: HtmlInputElement = document()
        .query_selector(&format!("input[name=tool][value={name}]"))
        .unwrap()
        .unwrap_or_else(|| panic!("missing tool {name}"))
        .dyn_into()
        .unwrap();
    input.click();
    assert!(input.checked());
}
fn status() -> String {
    element::<Element>("status")
        .text_content()
        .unwrap_or_default()
}
fn rows(lines: &[&str]) -> String {
    lines.join("\n")
}

/// The artwork text, checked against the ASCII-only contract on every read: printable bytes
/// 32..=126 in equal-width rows separated by LF.
fn art() -> String {
    let text = element::<Element>("art").text_content().unwrap_or_default();
    assert!(
        text.bytes().all(|b| b == b'\n' || (32..=126).contains(&b)),
        "#art holds a byte outside printable ASCII: {text:?}"
    );
    let widths: Vec<usize> = text.split('\n').map(str::len).collect();
    assert!(
        widths.iter().all(|w| *w == widths[0]),
        "#art rows differ in width: {widths:?}"
    );
    text
}
fn grid_size() -> (usize, usize) {
    let text = art();
    (
        text.split('\n').next().unwrap().len(),
        text.split('\n').count(),
    )
}

/// Load the page once, start the editor, then reset to a blank canvas with default tool
/// options. History and the area clipboard carry over between tests, as in one session.
fn blank(width: usize, height: usize) {
    static LOAD: Once = Once::new();
    LOAD.call_once(|| {
        let body = PAGE
            .split_once("<body>")
            .and_then(|(_, rest)| rest.rsplit_once("</body>"))
            .expect("index.html has a body")
            .0;
        let host = document().create_element("div").unwrap();
        // Scripts inserted as HTML do not run, so only `start` loads the editor.
        host.set_inner_html(&format!("<style>{STYLE}</style>{body}"));
        document().body().unwrap().append_child(&host).unwrap();
        super::start().expect("editor starts");
    });
    if enabled("layer-merge") {
        click("layer-merge");
    }
    tool("select-text");
    if element::<HtmlSelectElement>("palette").value() != "0" {
        choose_palette(0);
    }
    check("diagram", false);
    check("arrow", true);
    check("onion-skin", false);
    check("mirror-glyphs", false);
    check("stamp-transparent", true);
    check("constrain", false);
    check("gradient-radial", false);
    check("gradient-dither", false);
    set_value("gradient-ramp", " .:-=+*#%@");
    check("border", false);
    element::<HtmlSelectElement>("border-style").set_value("plain");
    set_value("brush", "#");
    set_value("stamp", "");
    element::<HtmlSelectElement>("mode").set_value("blank");
    set_value("width", &width.to_string());
    set_value("height", &height.to_string());
    click("generate");
    assert_eq!(art(), rows(&vec![" ".repeat(width).as_str(); height]));
}

fn pointer(kind: &str, cell: (usize, usize)) {
    pointer_as(kind, cell, 1, "mouse");
}
/// A pointer event from pointer `id` of `kind` (mouse, pen or touch) at the centre of a cell.
fn pointer_as(kind: &str, (x, y): (usize, usize), id: i32, device: &str) {
    let (columns, lines) = grid_size();
    let rect = element::<Element>("art").get_bounding_client_rect();
    let init = PointerEventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    init.set_pointer_id(id);
    init.set_pointer_type(device);
    init.set_is_primary(true);
    init.set_button(if kind == "pointermove" { -1 } else { 0 });
    // Aim at the centre of the cell.
    init.set_client_x(
        (rect.left() + (x as f64 + 0.5) * rect.width() / columns as f64).round() as i32,
    );
    init.set_client_y(
        (rect.top() + (y as f64 + 0.5) * rect.height() / lines as f64).round() as i32,
    );
    let event = PointerEvent::new_with_event_init_dict(kind, &init).unwrap();
    element::<Element>("art").dispatch_event(&event).unwrap();
}
/// Press at the first cell, move through the others and release at the last.
fn drag(path: &[(usize, usize)]) {
    pointer("pointerdown", path[0]);
    for point in &path[1..] {
        pointer("pointermove", *point);
    }
    pointer("pointerup", *path.last().unwrap());
}
fn key_with(key: &str, ctrl: bool, shift: bool) -> bool {
    let init = KeyboardEventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    init.set_key(key);
    init.set_ctrl_key(ctrl);
    init.set_shift_key(shift);
    let event = KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init).unwrap();
    let art = element::<HtmlElement>("art");
    art.focus().unwrap();
    art.dispatch_event(&event).unwrap();
    event.default_prevented()
}
fn keys(sequence: &[&str]) {
    for key in sequence {
        key_with(key, false, false);
    }
}
fn repeat(key: &str, times: usize) {
    for _ in 0..times {
        key_with(key, false, false);
    }
}
/// Move the keyboard cursor to a cell from the top-left corner.
fn cursor_to((x, y): (usize, usize)) {
    let (columns, lines) = grid_size();
    repeat("ArrowUp", lines);
    repeat("ArrowLeft", columns);
    repeat("ArrowDown", y);
    repeat("ArrowRight", x);
    assert_eq!(
        element::<Element>("cursor-position")
            .text_content()
            .unwrap(),
        format!("Column {}, row {}", x + 1, y + 1)
    );
}
/// Dispatch a clipboard event on the artwork and return the text it left on the clipboard.
fn clipboard(kind: &str, text: &str) -> String {
    let data = DataTransfer::new().unwrap();
    data.set_data("text/plain", text).unwrap();
    let init = ClipboardEventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    init.set_clipboard_data(Some(&data));
    let event = ClipboardEvent::new_with_event_init_dict(kind, &init).unwrap();
    element::<Element>("art").dispatch_event(&event).unwrap();
    data.get_data("text/plain").unwrap()
}

#[wasm_bindgen_test]
fn generate_draws_the_chosen_border_style() {
    blank(2, 1);
    check("border", true);
    for (style, expected) in [
        ("plain", ["+--+", "|  |", "+--+"]),
        ("rounded", [".--.", "|  |", "'--'"]),
        ("dotted", ["....", ":  :", ":..:"]),
        ("heavy", ["#==#", "#  #", "#==#"]),
        ("curly", [".~~~~.", "{    }", "'~~~~'"]),
        ("zigzag", ["+/\\/\\+", "<    >", "+\\/\\/+"]),
    ] {
        element::<HtmlSelectElement>("border-style").set_value(style);
        click("generate");
        assert_eq!(art(), rows(&expected), "{style}");
    }
}

#[wasm_bindgen_test]
fn border_style_is_disabled_whilst_the_border_is_off() {
    blank(2, 1);
    let style = element::<HtmlSelectElement>("border-style");
    assert!(style.disabled(), "enabled without a border");
    check("border", true);
    assert!(!style.disabled(), "disabled with a border");
    style.set_value("rounded");
    check("border", false);
    assert!(style.disabled(), "enabled after the border was turned off");
    assert_eq!(style.value(), "rounded");
    check("border", true);
    click("generate");
    assert_eq!(art(), rows(&[".--.", "|  |", "'--'"]));
}

#[wasm_bindgen_test]
fn the_artwork_is_a_text_box_editable_only_with_a_drawing_tool() {
    blank(4, 2);
    let art = element::<Element>("art");
    assert_eq!(art.get_attribute("role").as_deref(), Some("textbox"));
    assert_eq!(art.get_attribute("aria-multiline").as_deref(), Some("true"));
    tool("pencil");
    assert_eq!(art.get_attribute("aria-readonly").as_deref(), Some("false"));
    tool("select-text");
    assert_eq!(art.get_attribute("aria-readonly").as_deref(), Some("true"));
}

#[wasm_bindgen_test]
fn pencil_draws_by_pointer_and_keyboard() {
    blank(8, 4);
    tool("pencil");
    drag(&[(1, 0), (4, 0), (4, 2)]);
    assert_eq!(
        art(),
        rows(&[" ####   ", "    #   ", "    #   ", "        "])
    );
    set_value("brush", "*");
    cursor_to((0, 3));
    keys(&[" ", "ArrowRight", "ArrowRight", " "]);
    assert_eq!(
        art(),
        rows(&[" ####   ", "    #   ", "    #   ", "***     "])
    );
}

#[wasm_bindgen_test]
fn saved_art_stamps_preview_cancel_clip_and_commit_as_one_undo_step() {
    blank(8, 4);
    tool("type");
    drag(&[(0, 0)]);
    keys(&["A", " ", "B", "Enter", " ", "C", " "]);
    let original = rows(&["A B     ", " C      ", "        ", "        "]);
    assert_eq!(art(), original);
    tool("area");
    drag(&[(0, 0), (2, 1)]);
    click("save-stamp");
    let picker = element::<HtmlSelectElement>("art-stamp");
    let count = picker.child_element_count();
    click("save-stamp");
    assert_eq!(
        picker.child_element_count(),
        count,
        "same grid is not saved twice"
    );
    tool("stamp-art");
    pointer("pointerdown", (3, 1));
    assert_eq!(
        art(),
        rows(&["A B     ", " C A B  ", "    C   ", "        "])
    );
    pointer("pointermove", (5, 2));
    let placed = rows(&["A B     ", " C      ", "     A B", "      C "]);
    assert_eq!(art(), placed, "moving a preview leaves no trail");
    pointer("pointercancel", (5, 2));
    assert_eq!(art(), original);
    drag(&[(5, 2)]);
    assert_eq!(art(), placed);
    click("undo");
    assert_eq!(art(), original);
    click("redo");
    assert_eq!(art(), placed);
    // A stamp survives frame and project changes, but is not part of their history.
    blank(4, 2);
    tool("fill");
    drag(&[(0, 0)]);
    tool("stamp-art");
    cursor_to((1, 0));
    keys(&[" ", "Enter"]);
    assert_eq!(art(), rows(&["#A#B", "##C#"]));
    click("undo");
    check("stamp-transparent", false);
    cursor_to((1, 0));
    keys(&[" ", "Enter"]);
    assert_eq!(art(), rows(&["#A B", "# C "]));
    click("undo");
    cursor_to((3, 1));
    keys(&[" ", "Enter"]);
    assert_eq!(
        art(),
        rows(&["####", "###A"]),
        "edge placement clips safely"
    );
    click("undo");
    cursor_to((0, 0));
    keys(&[" ", "ArrowRight", "Escape"]);
    assert_eq!(art(), rows(&["####", "####"]));
    click("delete-stamp");
}

fn make_outline(kind: &str, separator: &str, text: &str) {
    element::<HtmlTextAreaElement>("outline-text").set_value(text);
    element::<HtmlSelectElement>("outline-kind").set_value(kind);
    element::<HtmlSelectElement>("outline-separator").set_value(separator);
    click("outline-stamp");
}

#[wasm_bindgen_test]
fn mermaid_help_and_stamps_follow_the_renderer() {
    blank(64, 24);
    let headers = element::<Element>("mermaid-headers")
        .text_content()
        .unwrap();
    assert!(
        headers.split(", ").eq(crate::diagram::mermaid_families()
            .flat_map(|(_, names)| names)
            .copied()),
        "the help lists other headers than the renderer: {headers}"
    );
    // However narrow the panel, each name stays on one line.
    let list = element::<HtmlElement>("mermaid-headers");
    let panels = [
        element::<Element>("outline-panel"),
        list.parent_element().unwrap(),
    ];
    for panel in &panels {
        panel.set_attribute("open", "").unwrap();
    }
    list.set_attribute("style", "width:1px").unwrap();
    let names = list.children();
    for index in 0..names.length() {
        let name = names.item(index).unwrap();
        assert_eq!(
            name.get_client_rects().length(),
            1,
            "{} is split or hidden",
            name.text_content().unwrap()
        );
    }
    list.remove_attribute("style").unwrap();
    for panel in &panels {
        panel.remove_attribute("open").unwrap();
    }
    for (source, label) in [
        ("C4Context\nSystem(s, \"Shop\")", "Shop"),
        ("usecase-beta\nPay(\"Checkout\")", "Checkout"),
        ("wardley-beta\ncomponent Kettle [0.45, 0.35]", "Kettle"),
        ("eventmodeling\ntf 01 ui Cart", "Cart"),
        ("swimlane-beta LR\nsubgraph Store\nShip[Ship]\nend", "Ship"),
        (
            "agentflow TB\nflow review[\"Review\"]\na[\"Check\"]@{ shape: task }\nend",
            "Check",
        ),
        ("zenuml\nAlice->Bob: Hello", "Hello"),
        ("railroad-ebnf-beta\nsign = \"+\" | \"-\" ;", "sign:"),
    ] {
        make_outline("flowchart", "|", source);
        assert!(
            status().starts_with("Diagram saved as a stamp"),
            "{source}: {}",
            status()
        );
        drag(&[(0, 0)]);
        assert!(art().contains(label), "{source}: {}", art());
        click("undo");
        click("delete-stamp");
    }
}

#[wasm_bindgen_test]
fn making_a_stamp_with_stamp_art_chosen_enables_the_stamp_controls() {
    blank(4, 2);
    while enabled("delete-stamp") {
        click("delete-stamp");
    }
    // Stamp art is not chosen the first time and already chosen the second.
    for _ in 0..2 {
        make_outline("tree", "|", "Reef");
        assert!(enabled("art-stamp") && enabled("delete-stamp"));
        click("delete-stamp");
        assert!(!enabled("art-stamp") && !enabled("delete-stamp"));
    }
}

#[wasm_bindgen_test]
fn tables_and_trees_become_stamps_placed_by_keyboard() {
    blank(18, 7);
    make_outline("header", "|", "Item|Qty\nLobster|28");
    assert!(
        status().starts_with("Table saved as a stamp"),
        "{}",
        status()
    );
    let stamp_art: HtmlInputElement = document()
        .query_selector("input[name=tool][value=stamp-art]")
        .unwrap()
        .unwrap()
        .dyn_into()
        .unwrap();
    assert!(stamp_art.checked());
    cursor_to((0, 0));
    keys(&[" ", "Enter"]);
    let table = [
        "+---------+-----+ ",
        "| Item    | Qty | ",
        "+---------+-----+ ",
        "| Lobster | 28  | ",
        "+---------+-----+ ",
    ];
    let blank_row = " ".repeat(18);
    let blank_row = blank_row.as_str();
    assert_eq!(art(), rows(&[&table[..], &[blank_row; 2]].concat()));
    make_outline("tree", "|", "Varrock\n  Palace");
    assert!(
        status().starts_with("Tree saved as a stamp"),
        "{}",
        status()
    );
    cursor_to((0, 5));
    keys(&[" ", "Enter"]);
    let tree = ["Varrock           ", "`-- Palace        "];
    assert_eq!(art(), rows(&[&table[..], &tree].concat()));
    // Placing is one undo step, and a refused outline keeps the artwork and the stamps.
    click("undo");
    assert_eq!(art(), rows(&[&table[..], &[blank_row; 2]].concat()));
    let saved = element::<HtmlSelectElement>("art-stamp").child_element_count();
    make_outline("tree", "|", "a\n    b\n  c");
    assert_eq!(
        status(),
        "Error: Line 3: its indentation matches no outer line"
    );
    assert_eq!(
        element::<HtmlSelectElement>("art-stamp").child_element_count(),
        saved
    );
    blank(18, 7);
    make_outline(
        "flowchart",
        "|",
        "graph LR
  A[#65;] --> B",
    );
    assert!(
        status().starts_with("Diagram saved as a stamp"),
        "{}",
        status()
    );
    cursor_to((0, 0));
    keys(&[" ", "Enter"]);
    let chart = [
        "+---+ +---+       ",
        "| A +>| B |       ",
        "+---+ +---+       ",
    ];
    assert_eq!(art(), rows(&[&chart[..], &[blank_row; 4]].concat()));
    // The same choice reads a Mermaid sequence diagram.
    blank(12, 8);
    make_outline("flowchart", "|", "sequenceDiagram\n  A->>B: hi");
    assert!(
        status().starts_with("Diagram saved as a stamp"),
        "{}",
        status()
    );
    cursor_to((0, 0));
    keys(&[" ", "Enter"]);
    assert_eq!(
        art(),
        rows(&[
            "+---+  +---+",
            "| A |  | B |",
            "+-+-+  +-+-+",
            "  |  hi  |  ",
            "  |----->|  ",
            "+-+-+  +-+-+",
            "| A |  | B |",
            "+---+  +---+",
        ])
    );
    while !element::<Element>("delete-stamp").has_attribute("disabled") {
        click("delete-stamp");
    }
}

#[wasm_bindgen_test]
fn saved_art_stamp_library_is_bounded_and_removal_keeps_artwork() {
    blank(1, 1);
    // Each test starts with no saved entries, without inspecting application state.
    while !element::<Element>("delete-stamp").has_attribute("disabled") {
        click("delete-stamp");
    }
    for i in 0..16u8 {
        tool("type");
        cursor_to((0, 0));
        keys(&[&(char::from(b'A' + i)).to_string()]);
        tool("area");
        drag(&[(0, 0)]);
        click("save-stamp");
    }
    assert_eq!(element::<Element>("art-stamp").child_element_count(), 16);
    tool("type");
    cursor_to((0, 0));
    keys(&["Z"]);
    tool("area");
    drag(&[(0, 0)]);
    click("save-stamp");
    assert!(status().contains("limited to 16"));
    assert_eq!(element::<Element>("art-stamp").child_element_count(), 16);
    let picker = element::<HtmlSelectElement>("art-stamp");
    picker.set_value("0");
    change_event("art-stamp");
    tool("stamp-art");
    drag(&[(0, 0)]);
    assert_eq!(art(), "A", "choosing an earlier stamp uses that grid");
    click("undo");
    tool("area");
    drag(&[(0, 0)]);
    click("delete-stamp");
    assert_eq!(art(), "Z");
    click("save-stamp");
    assert_eq!(element::<Element>("art-stamp").child_element_count(), 16);
    while !element::<Element>("delete-stamp").has_attribute("disabled") {
        click("delete-stamp");
    }
    tool("stamp-art");
    drag(&[(0, 0)]);
    assert!(status().contains("save it as a stamp first"));
    assert_eq!(art(), "Z");
    assert_eq!(
        element::<Element>("art-stamp").text_content().unwrap(),
        "No stamps yet"
    );
}

#[wasm_bindgen_test]
fn saved_art_stamps_limit_total_cells_before_the_entry_limit() {
    blank(1, 1);
    while !element::<Element>("delete-stamp").has_attribute("disabled") {
        click("delete-stamp");
    }
    for i in 0..8u8 {
        blank(512, 256);
        tool("type");
        drag(&[(0, 0)]);
        keys(&[&char::from(b'A' + i).to_string()]);
        tool("area");
        drag(&[(0, 0), (511, 255)]);
        click("save-stamp");
        assert_eq!(
            element::<Element>("art-stamp").child_element_count(),
            usize::from((i + 1).min(7)) as u32
        );
    }
    assert!(status().contains("1,000,000 cells"));
    // A duplicate remains selectable even when a new full-size entry cannot fit.
    tool("type");
    drag(&[(0, 0)]);
    keys(&["A"]);
    tool("area");
    drag(&[(0, 0), (511, 255)]);
    click("save-stamp");
    assert!(status().contains("saved as a stamp"));
    assert_eq!(element::<HtmlSelectElement>("art-stamp").value(), "0");
    while !element::<Element>("delete-stamp").has_attribute("disabled") {
        click("delete-stamp");
    }
}

#[wasm_bindgen_test]
fn directional_mirror_is_optional_and_undoable() {
    blank(4, 2);
    tool("type");
    drag(&[(0, 0)]);
    keys(&["/", "(", "<", "v", "Enter", "\\", ")", ">", "^"]);
    let original = rows(&["/(<v", "\\)>^"]);
    assert_eq!(art(), original);
    click("flip-horizontal");
    assert_eq!(art(), rows(&["v<(/", "^>)\\"]));
    click("undo");
    check("mirror-glyphs", true);
    click("flip-horizontal");
    assert_eq!(art(), rows(&["v>)\\", "^<(/"]));
    click("undo");
    assert_eq!(art(), original);
    click("flip-vertical");
    assert_eq!(art(), rows(&["/)>v", "\\(<^"]));
    click("undo");
    assert_eq!(art(), original);
}

#[wasm_bindgen_test]
fn eraser_clears_by_pointer_and_keyboard() {
    blank(6, 3);
    tool("fill");
    drag(&[(0, 0)]);
    assert_eq!(art(), rows(&["######"; 3]));
    tool("eraser");
    drag(&[(0, 0), (3, 0)]);
    cursor_to((5, 2));
    keys(&[" ", "ArrowLeft", "ArrowUp", " "]);
    assert_eq!(art(), rows(&["    ##", "#### #", "####  "]));
}

#[wasm_bindgen_test]
fn line_previews_from_its_start_and_draws_by_keyboard() {
    blank(7, 4);
    tool("line");
    set_value("brush", "-");
    // The preview redraws from the start each move, so the detour leaves no trace.
    pointer("pointerdown", (0, 0));
    pointer("pointermove", (3, 3));
    assert_eq!(art(), rows(&["-      ", " -     ", "  -    ", "   -   "]));
    pointer("pointermove", (6, 0));
    assert_eq!(art(), rows(&["-------", "       ", "       ", "       "]));
    pointer("pointerup", (6, 0));
    assert_eq!(art(), rows(&["-------", "       ", "       ", "       "]));
    set_value("brush", "|");
    cursor_to((3, 1));
    keys(&[" ", "ArrowDown", "ArrowDown"]);
    let drawn = rows(&["-------", "   |   ", "   |   ", "   |   "]);
    assert_eq!(art(), drawn);
    keys(&[" "]);
    assert_eq!(art(), drawn);
    // Escape abandons a keyboard line and its preview without changing the frame.
    keys(&[" ", "ArrowLeft"]);
    assert_eq!(art(), rows(&["-------", "   |   ", "   |   ", "  ||   "]));
    keys(&["Escape"]);
    assert_eq!(art(), drawn);
    click("undo");
    assert_eq!(art(), rows(&["-------", "       ", "       ", "       "]));
}

#[wasm_bindgen_test]
fn rectangle_draws_by_pointer_and_keyboard() {
    blank(9, 4);
    tool("rectangle");
    // Corners in either order give the same outline.
    drag(&[(3, 2), (0, 0)]);
    set_value("brush", "o");
    cursor_to((5, 1));
    keys(&[
        " ",
        "ArrowRight",
        "ArrowRight",
        "ArrowRight",
        "ArrowDown",
        "ArrowDown",
        " ",
    ]);
    assert_eq!(
        art(),
        rows(&["####     ", "#  # oooo", "#### o  o", "     oooo"])
    );
}

#[wasm_bindgen_test]
fn curve_bends_by_pointer_and_keyboard() {
    blank(9, 3);
    tool("curve");
    drag(&[(0, 2), (8, 2)]);
    assert!(status().starts_with("End set."), "{}", status());
    assert_eq!(art(), rows(&["         ", "         ", "#########"]));
    // The released pointer bends the curve as it moves; a click finishes it.
    pointer("pointermove", (4, 0));
    assert_eq!(art(), rows(&["         ", "  #####  ", "##     ##"]));
    pointer("pointerdown", (4, 0));
    pointer("pointerup", (4, 0));
    let drawn = art();
    assert_eq!(drawn, rows(&["         ", "  #####  ", "##     ##"]));
    pointer("pointermove", (4, 2));
    assert_eq!(
        art(),
        drawn,
        "a finished curve no longer follows the pointer"
    );
    assert!(key_with("z", true, false));
    assert_eq!(art(), rows(&["         "; 3]), "the curve is one undo step");
    cursor_to((0, 2));
    keys(&[" "]);
    repeat("ArrowRight", 8);
    keys(&[" ", "ArrowUp", "ArrowUp"]);
    assert_eq!(art(), rows(&["         ", "   ######", "###     #"]));
    keys(&["Escape"]);
    assert_eq!(art(), rows(&["         "; 3]));
    cursor_to((8, 2));
    keys(&[" "]);
    repeat("ArrowLeft", 8);
    keys(&[" ", "ArrowUp", "ArrowUp", " "]);
    assert_eq!(art(), rows(&["         ", "######   ", "#     ###"]));
}

#[wasm_bindgen_test]
fn a_waiting_curve_takes_a_new_contact_draws_its_own_cells_and_ends_on_blur() {
    blank(9, 3);
    tool("curve");
    drag(&[(0, 2), (8, 2)]);
    // The capture the first release gives up does not cancel the curve.
    pointer("lostpointercapture", (8, 2));
    assert!(status().starts_with("End set."), "{}", status());
    // A touch screen has no hover: a new contact, with its own id, bends and finishes it.
    pointer_as("pointerdown", (2, 0), 2, "touch");
    pointer_as("pointerup", (2, 0), 2, "touch");
    assert_eq!(art(), rows(&["         ", " #####   ", "##    ###"]));
    assert!(key_with("z", true, false));
    // A curve started by keyboard finishes with a click, not a new stroke.
    cursor_to((0, 2));
    keys(&[" "]);
    repeat("ArrowRight", 8);
    keys(&[" "]);
    pointer("pointerdown", (4, 0));
    pointer("pointerup", (4, 0));
    assert_eq!(art(), rows(&["         ", "  #####  ", "##     ##"]));
    // Finishing without bending draws the curve's own cells, not the straight line shown
    // before the end was set.
    blank(4, 2);
    tool("curve");
    cursor_to((0, 0));
    keys(&[" "]);
    repeat("ArrowRight", 3);
    keys(&["ArrowDown", " ", " "]);
    assert_eq!(art(), rows(&["#   ", " ###"]));
    // Leaving the artwork drops a curve waiting to be bent.
    drag(&[(0, 1), (3, 1)]);
    element::<Element>("art")
        .dispatch_event(&web_sys::Event::new("blur").unwrap())
        .unwrap();
    assert_eq!(status(), "Cancelled.");
    assert_eq!(art(), rows(&["#   ", " ###"]));
}

#[wasm_bindgen_test]
fn gradient_fills_the_touching_run_by_pointer_and_keyboard() {
    blank(7, 3);
    tool("rectangle");
    drag(&[(0, 0), (6, 2)]);
    let boxed = art();
    tool("gradient");
    set_value("gradient-ramp", "abc");
    drag(&[(1, 1), (3, 1), (5, 1)]);
    assert_eq!(art(), rows(&["#######", "#abbcc#", "#######"]));
    assert!(key_with("z", true, false));
    assert_eq!(art(), boxed, "the gradient is one undo step");
    check("gradient-radial", true);
    cursor_to((3, 1));
    keys(&[" ", "ArrowRight", "ArrowRight", " "]);
    assert_eq!(art(), rows(&["#######", "#cbabc#", "#######"]));
    // Columns 1 to 5 sit 0, 0.5, 1, 1.5 and 2 steps along. Rounding took the later character at
    // both half steps; row 1's pattern thresholds there (0.91 and 0.78) keep the earlier one.
    assert!(key_with("z", true, false));
    check("gradient-radial", false);
    check("gradient-dither", true);
    drag(&[(1, 1), (5, 1)]);
    assert_eq!(art(), rows(&["#######", "#aabbc#", "#######"]));
    assert!(key_with("z", true, false));
    check("gradient-dither", false);
    check("gradient-radial", true);
    drag(&[(3, 1), (5, 1)]);
    assert_eq!(art(), rows(&["#######", "#cbabc#", "#######"]));
    set_value("gradient-ramp", "");
    drag(&[(1, 1), (2, 1)]);
    assert!(status().contains("at least one character"), "{}", status());
    assert_eq!(art(), rows(&["#######", "#cbabc#", "#######"]));
}

#[wasm_bindgen_test]
fn ellipse_draws_by_pointer_and_keyboard() {
    blank(11, 5);
    tool("ellipse");
    // Corners in either order give the same outline.
    drag(&[(4, 2), (0, 0)]);
    let first = rows(&[
        " ###       ",
        "#   #      ",
        " ###       ",
        "           ",
        "           ",
    ]);
    assert_eq!(art(), first);
    set_value("brush", "o");
    cursor_to((6, 2));
    keys(&[
        " ",
        "ArrowRight",
        "ArrowRight",
        "ArrowRight",
        "ArrowRight",
        "ArrowDown",
        "ArrowDown",
        " ",
    ]);
    assert_eq!(
        art(),
        rows(&[
            " ###       ",
            "#   #      ",
            " ###   ooo ",
            "      o   o",
            "       ooo ",
        ])
    );
    click("undo");
    assert_eq!(art(), first);
}

#[wasm_bindgen_test]
fn constraint_keeps_shapes_square_inside_the_drag_by_pointer_and_keyboard() {
    blank(12, 5);
    check("constrain", true);
    tool("ellipse");
    drag(&[(0, 0), (9, 4)]);
    assert_eq!(
        art(),
        rows(&[
            "  #####     ",
            "##     ##   ",
            "#       #   ",
            "##     ##   ",
            "  #####     ",
        ])
    );
    click("undo");
    // The shape stays anchored at the start, whichever way the drag leaves it.
    tool("rectangle");
    drag(&[(11, 4), (4, 0)]);
    assert_eq!(
        art(),
        rows(&[
            "            ",
            "     #######",
            "     #     #",
            "     #     #",
            "     #######",
        ])
    );
    click("undo");
    cursor_to((1, 0));
    keys(&[
        " ",
        "ArrowRight",
        "ArrowRight",
        "ArrowRight",
        "ArrowDown",
        " ",
    ]);
    assert_eq!(
        art(),
        rows(&[
            " ###        ",
            " ###        ",
            "            ",
            "            ",
            "            ",
        ])
    );
    click("undo");
    // A diagram box judges its label against the box it drew, not the drag.
    check("diagram", true);
    set_value("stamp", "Hello");
    drag(&[(0, 0), (11, 2)]);
    assert!(status().contains("Make it larger"), "{}", status());
}

#[wasm_bindgen_test]
fn fill_replaces_the_touching_run_by_pointer_and_keyboard() {
    blank(7, 5);
    tool("rectangle");
    drag(&[(1, 1), (5, 3)]);
    tool("fill");
    set_value("brush", ".");
    drag(&[(3, 2)]);
    assert_eq!(
        art(),
        rows(&["       ", " ##### ", " #...# ", " ##### ", "       "])
    );
    set_value("brush", ":");
    cursor_to((0, 4));
    keys(&[" "]);
    assert_eq!(
        art(),
        rows(&[":::::::", ":#####:", ":#...#:", ":#####:", ":::::::"])
    );
}

#[wasm_bindgen_test]
fn type_writes_rows_by_pointer_keyboard_and_stamp() {
    blank(8, 3);
    tool("type");
    drag(&[(2, 0)]);
    keys(&["H", "i", "x", "Backspace", "Enter", "y", "o"]);
    assert_eq!(art(), rows(&["  Hi    ", "  yo    ", "        "]));
    // The keyboard alone chooses the cell; Stamp text needs no keyboard typing.
    cursor_to((5, 2));
    set_value("stamp", "ok!");
    click("stamp-text");
    assert_eq!(art(), rows(&["  Hi    ", "  yo    ", "     ok!"]));
    // At the right edge typing stops instead of overwriting the last cell, and Backspace
    // erases the character just typed.
    cursor_to((5, 1));
    keys(&["a", "b", "c", "d"]);
    assert_eq!(art(), rows(&["  Hi    ", "  yo abc", "     ok!"]));
    assert!(status().contains("row is full"), "{}", status());
    keys(&["Backspace", "Backspace"]);
    assert_eq!(art(), rows(&["  Hi    ", "  yo a  ", "     ok!"]));
    // The same holds when the first key of a run lands on the last column.
    cursor_to((7, 0));
    keys(&["x", "y"]);
    assert_eq!(art(), rows(&["  Hi   x", "  yo a  ", "     ok!"]));
    // Moving the cursor or starting the next row takes typing again.
    keys(&["ArrowLeft", "w"]);
    assert_eq!(art(), rows(&["  Hi  wx", "  yo a  ", "     ok!"]));
    cursor_to((6, 1));
    keys(&["b", "c", "Enter", "d"]);
    assert_eq!(art(), rows(&["  Hi  wx", "  yo abc", "     od!"]));
}

#[wasm_bindgen_test]
fn enter_on_the_bottom_row_keeps_typing_where_it_was() {
    blank(4, 2);
    tool("type");
    cursor_to((0, 1));
    keys(&["a", "b", "Enter", "c"]);
    assert_eq!(art(), rows(&["    ", "abc "]));
    assert!(status().contains("no row below"), "{}", status());
    // A full bottom row stops typing without pointing to Enter.
    keys(&["d", "e", "Enter", "f"]);
    assert_eq!(art(), rows(&["    ", "abcd"]));
    keys(&["g"]);
    assert!(
        status().contains("row is full") && !status().contains("Enter"),
        "{}",
        status()
    );
}

#[wasm_bindgen_test]
async fn a_full_row_does_not_stop_typing_on_the_frame_playback_moves_to() {
    blank(1, 1);
    let project = super::Animation::new(
        ["ab", "cd"]
            .iter()
            .map(|text| super::TimedFrame {
                frame: super::Frame::from_text(text).unwrap(),
                duration_ms: 10,
            })
            .collect(),
        false,
    )
    .unwrap();
    open("playback-typing.json", &project.to_json()).await;
    tool("type");
    cursor_to((1, 0));
    keys(&["x"]);
    assert_eq!(art(), "ax");
    click("play");
    wait_for(|| {
        art() == "cd" && element::<Element>("play").text_content().as_deref() == Some("Play")
    })
    .await;
    keys(&["y"]);
    assert_eq!(art(), "cy");
}

#[wasm_bindgen_test]
async fn area_selects_moves_copies_pastes_and_clears() {
    blank(10, 5);
    tool("type");
    drag(&[(1, 1)]);
    keys(&["A", "B", "Enter", "C", "D"]);
    tool("area");
    drag(&[(1, 1), (2, 2)]);
    assert!(!element::<Element>("selection").has_attribute("hidden"));
    assert_eq!(clipboard("copy", ""), "AB\nCD");
    // Dragging inside the selection moves its contents.
    drag(&[(1, 1), (5, 2)]);
    let moved = rows(&[
        "          ",
        "          ",
        "     AB   ",
        "     CD   ",
        "          ",
    ]);
    assert_eq!(art(), moved);
    // Pasting at the keyboard cursor selects the pasted area; Delete clears it.
    cursor_to((7, 0));
    clipboard("paste", "xy");
    assert_eq!(&art()[..10], "       xy ");
    keys(&["Delete"]);
    assert_eq!(art(), moved);
    // Keyboard selection and move, then cut, then paste and clear with the buttons.
    cursor_to((5, 2));
    keys(&[" ", "ArrowRight", "ArrowDown", " "]);
    // Space inside the selection lifts it; the arrow keys carry it.
    keys(&[" ", "ArrowLeft", "ArrowLeft", " "]);
    assert_eq!(
        art(),
        rows(&[
            "          ",
            "          ",
            "   AB     ",
            "   CD     ",
            "          ",
        ])
    );
    assert_eq!(clipboard("cut", ""), "AB\nCD");
    assert_eq!(art(), rows(&["          "; 5]));
    cursor_to((0, 0));
    click("area-paste");
    assert_eq!(&art()[..21], "AB        \nCD        ");
    click("area-clear");
    assert_eq!(art(), rows(&["          "; 5]));
    // The Copy area button fills the editor clipboard even where the system one is blocked.
    tool("type");
    drag(&[(0, 4)]);
    keys(&["z"]);
    tool("area");
    drag(&[(0, 4), (0, 4)]);
    click("area-copy");
    wait_for(|| {
        matches!(
            status().as_str(),
            "Area copied as ASCII text."
                | "Error: Copy was blocked. Select the artwork and copy it with your keyboard."
        )
    })
    .await;
    cursor_to((9, 0));
    click("area-paste");
    assert_eq!(
        art(),
        rows(&[
            "         z",
            "          ",
            "          ",
            "          ",
            "z         "
        ])
    );
}

#[wasm_bindgen_test]
fn diagram_boxes_and_connectors_join_with_plus() {
    blank(21, 7);
    check("diagram", true);
    tool("rectangle");
    set_value("stamp", "CLI");
    drag(&[(0, 0), (6, 2)]);
    set_value("stamp", "LIB");
    drag(&[(14, 0), (20, 2)]);
    // By keyboard, a box below the first.
    set_value("stamp", "OUT");
    cursor_to((0, 4));
    keys(&[" "]);
    repeat("ArrowRight", 6);
    keys(&["ArrowDown", "ArrowDown", " "]);
    tool("line");
    // Ending on the far box's edge keeps the edge; the arrowhead stops before it.
    drag(&[(6, 1), (14, 1)]);
    cursor_to((3, 2));
    keys(&[" ", "ArrowDown", "ArrowDown", " "]);
    assert_eq!(
        art(),
        rows(&[
            "+-----+       +-----+",
            "| CLI +------>| LIB |",
            "+--+--+       +-----+",
            "   v                 ",
            "+-----+              ",
            "| OUT |              ",
            "+-----+              ",
        ])
    );
}

#[wasm_bindgen_test]
fn onion_skin_stays_out_of_the_frame_and_selected_text() {
    blank(6, 2);
    tool("pencil");
    drag(&[(0, 0), (5, 0)]);
    click("add-frame");
    drag(&[(2, 1)]);
    check("onion-skin", true);
    let onion = element::<Element>("onion");
    assert!(!onion.has_attribute("hidden"));
    // The ghost shows only where the current frame is blank.
    assert_eq!(onion.text_content().unwrap(), rows(&["######", "      "]));
    assert_eq!(art(), rows(&["      ", "  #   "]));
    assert_eq!(
        element::<HtmlTextAreaElement>("editor").value(),
        rows(&["      ", "  #   "])
    );
    tool("select-text");
    let selection = web_sys::window().unwrap().get_selection().unwrap().unwrap();
    selection
        .select_all_children(&element::<Element>("grid"))
        .unwrap();
    let selected = String::from(js_sys::Object::to_string(&selection));
    selection.remove_all_ranges().unwrap();
    assert_eq!(selected.matches('#').count(), 1, "{selected:?}");
    // The first frame has no previous frame, so the ghost hides.
    click("previous");
    assert!(onion.has_attribute("hidden"));
    // Playback hides the ghost; pausing shows it again.
    click("next");
    assert!(!onion.has_attribute("hidden"));
    click("play");
    assert!(onion.has_attribute("hidden"));
    click("play");
    assert!(!onion.has_attribute("hidden"));
}

#[wasm_bindgen_test]
fn undo_and_redo_a_stroke_by_button_and_keyboard() {
    blank(5, 1);
    tool("pencil");
    drag(&[(0, 0), (2, 0)]);
    assert_eq!(art(), "###  ");
    click("undo");
    assert_eq!(art(), "     ");
    click("redo");
    assert_eq!(art(), "###  ");
    assert!(key_with("z", true, false));
    assert_eq!(art(), "     ");
    assert!(key_with("y", true, false));
    assert_eq!(art(), "###  ");
    key_with("z", true, false);
    assert!(key_with("Z", true, true));
    assert_eq!(art(), "###  ");
}

#[wasm_bindgen_test]
fn undo_reverts_a_typing_run_as_one_step() {
    blank(6, 1);
    tool("type");
    drag(&[(0, 0)]);
    keys(&["a", "b", "c"]);
    // Moving the cursor ends the run, so this character is a step of its own.
    keys(&["ArrowRight", "d"]);
    assert_eq!(art(), "abc d ");
    key_with("z", true, false);
    assert_eq!(art(), "abc   ");
    key_with("z", true, false);
    assert_eq!(art(), "      ");
    key_with("y", true, false);
    assert_eq!(art(), "abc   ");
}

#[wasm_bindgen_test]
fn non_ascii_input_never_reaches_the_artwork() {
    blank(4, 2);
    tool("type");
    drag(&[(0, 0)]);
    keys(&["é", "\u{1F600}", "\t", "a"]);
    assert_eq!(art(), rows(&["a   ", "    "]));
    // Choosing a tool replaces the status, so each error below is that step's own.
    tool("select-text");
    tool("type");
    clipboard("paste", "é");
    assert!(status().contains("printable ASCII"), "{}", status());
    tool("select-text");
    tool("type");
    set_value("stamp", "café");
    click("stamp-text");
    assert!(status().contains("printable ASCII"), "{}", status());
    assert_eq!(art(), rows(&["a   ", "    "]));
    tool("pencil");
    set_value("brush", "é");
    drag(&[(0, 1), (3, 1)]);
    assert!(status().contains("one printable ASCII"), "{}", status());
    set_value("brush", "\t");
    drag(&[(0, 1), (3, 1)]);
    assert_eq!(art(), rows(&["a   ", "    "]));
}

fn frame_count() -> String {
    element::<Element>("frame-count").text_content().unwrap()
}
fn choose_range(first: usize, last: usize) {
    set_value("range-first", &first.to_string());
    set_value("range-last", &last.to_string());
    click("select-range");
}
fn selected_range() -> (String, String) {
    (
        element::<HtmlInputElement>("range-first").value(),
        element::<HtmlInputElement>("range-last").value(),
    )
}
fn seek_frame(index: usize) {
    input_event("timeline", &index.to_string());
}
fn input_event(id: &str, value: &str) {
    let field = element::<HtmlElement>(id);
    if let Some(input) = field.dyn_ref::<HtmlInputElement>() {
        input.set_value(value);
    } else {
        element::<HtmlTextAreaElement>(id).set_value(value);
    }
    field
        .dispatch_event(&web_sys::Event::new("input").unwrap())
        .unwrap();
}
async fn sleep(milliseconds: i32) {
    let tick = js_sys::Promise::new(&mut |resolve, _| {
        web_sys::window()
            .unwrap()
            .set_timeout_with_callback_and_timeout_and_arguments_0(&resolve, milliseconds)
            .unwrap();
    });
    JsFuture::from(tick).await.unwrap();
}
async fn wait_for(condition: impl FnMut() -> bool) {
    wait_up_to(5_000, condition).await;
}
async fn wait_up_to(milliseconds: i32, mut condition: impl FnMut() -> bool) {
    for _ in 0..milliseconds / 10 {
        if condition() {
            return;
        }
        sleep(10).await;
    }
    panic!("Timed out waiting for the editor: {}", status());
}
/// Put one file in a file control, as choosing it in the browser's picker would.
fn choose(id: &str, name: &str, bytes: &[u8]) {
    let parts = js_sys::Array::of1(&js_sys::Uint8Array::from(bytes));
    let file = web_sys::File::new_with_u8_array_sequence(&parts, name).unwrap();
    let data = DataTransfer::new().unwrap();
    data.items().add_with_file(&file).unwrap();
    element::<HtmlInputElement>(id).set_files(data.files().as_ref());
}
/// Convert a picture with the image control as a user would, then wait for the read to finish.
async fn convert(contents: &str) {
    choose("media-file", "step.pgm", contents.as_bytes());
    click("convert");
    wait_for(|| !status().starts_with("Reading")).await;
    assert!(status().contains("File opened"), "{}", status());
}
#[wasm_bindgen_test]
async fn the_converter_turns_a_3d_model_into_a_looping_animation() {
    blank(4, 1);
    preset("standard");
    set_value("width", "20");
    check("auto-height", true);
    let triangle = "v -1 -1 0\nv 1 -1 0\nv 0 1 0\nf 1 2 3\n";
    choose("media-file", "triangle.obj", triangle.as_bytes());
    click("convert");
    wait_for(|| !status().starts_with("Reading")).await;
    assert!(status().contains("File opened"), "{}", status());
    assert_eq!(grid_size(), (20, 10));
    assert!(frame_count().ends_with("/ 36"), "{}", frame_count());
    assert!(art().bytes().any(|b| b != b' ' && b != b'\n'));
    choose("media-file", "broken.stl", b"solid\nfacet\n");
    click("convert");
    wait_for(|| !status().starts_with("Reading")).await;
    assert!(status().contains("ends inside a facet"), "{}", status());
    // Shape matching is for pictures; a model asks for a ramp instead of being drawn without.
    check("shapes", true);
    choose("media-file", "triangle.obj", triangle.as_bytes());
    click("convert");
    wait_for(|| !status().starts_with("Reading")).await;
    assert!(status().contains("shaded with a ramp"), "{}", status());
    // The page is shared by the tests, so the standard preset turns shape matching off again.
    preset("standard");
}
fn preset(name: &str) {
    let picker = element::<HtmlSelectElement>("preset");
    picker.set_value(name);
    change_event("preset");
}
/// Choose a file in the Open control as a user would, then wait for the read to finish.
async fn open(name: &str, contents: impl AsRef<[u8]>) -> String {
    choose("open-file", name, contents.as_ref());
    change_event("open-file");
    for _ in 0..500 {
        // Clipboard messages can replace the status whilst the file is still loading.
        if enabled("generate") {
            return status();
        }
        sleep(10).await;
    }
    panic!("{name} is still loading: {}", status());
}

thread_local! {
    /// Downloads the page asked for, as (file name, object URL), oldest first.
    static DOWNLOADS: RefCell<Vec<(String, String)>> = const { RefCell::new(Vec::new()) };
}
/// Click a Save button and return the file name and text the page offered. The click on the
/// download link is stopped before the browser acts on it, and its object URL read instead.
async fn save(id: &str) -> (String, String) {
    static HOOK: Once = Once::new();
    HOOK.call_once(|| {
        let hook = Closure::<dyn FnMut(web_sys::Event)>::new(|event: web_sys::Event| {
            if let Some(link) = event
                .target()
                .and_then(|target| target.dyn_into::<HtmlAnchorElement>().ok())
                .filter(|link| link.has_attribute("download"))
            {
                event.prevent_default();
                DOWNLOADS.with(|list| list.borrow_mut().push((link.download(), link.href())));
            }
        });
        document()
            .add_event_listener_with_callback_and_bool("click", hook.as_ref().unchecked_ref(), true)
            .unwrap();
        hook.forget();
    });
    let earlier = DOWNLOADS.with(|list| list.borrow().len());
    click(id);
    let (name, url) = DOWNLOADS
        .with(|list| list.borrow().get(earlier).cloned())
        .unwrap_or_else(|| panic!("#{id} offered no download: {}", status()));
    let response: web_sys::Response =
        JsFuture::from(web_sys::window().unwrap().fetch_with_str(&url))
            .await
            .unwrap()
            .dyn_into()
            .unwrap();
    let text = JsFuture::from(response.text().unwrap()).await.unwrap();
    (name, text.as_string().unwrap())
}
/// Everything a refused or cancelled import must leave alone: the whole project as Save would
/// write it, the frame on show and the unsaved-work prompt on leaving.
async fn project_now() -> (String, String, String, bool) {
    (
        save("download-json").await.1,
        frame_count(),
        art(),
        leaving_warns(),
    )
}
/// Whether leaving the page now would raise the browser's unsaved-work prompt.
fn leaving_warns() -> bool {
    let init = web_sys::EventInit::new();
    init.set_cancelable(true);
    let event = web_sys::Event::new_with_event_init_dict("beforeunload", &init).unwrap();
    web_sys::window().unwrap().dispatch_event(&event).unwrap();
    event.default_prevented()
}
fn enabled(id: &str) -> bool {
    !element::<Element>(id).has_attribute("disabled")
}

#[wasm_bindgen_test]
async fn frame_ranges_duplicate_move_time_and_restore_the_view_with_history() {
    blank(1, 1);
    let project = super::Animation::new(
        "ABCDE"
            .chars()
            .enumerate()
            .map(|(i, c)| super::TimedFrame {
                frame: super::Frame::from_text(&c.to_string()).unwrap(),
                duration_ms: (i as u32 + 1) * 100,
            })
            .collect(),
        true,
    )
    .unwrap();
    open("range.json", &project.to_json()).await;
    seek_frame(2);
    choose_range(2, 3);
    assert_eq!(art(), "C");
    click("duplicate");
    assert_eq!(frame_count(), "Frame 5 / 7");
    assert_eq!(selected_range(), ("4".into(), "5".into()));
    assert_eq!(art(), "C");
    click("undo");
    assert_eq!(frame_count(), "Frame 3 / 5");
    assert_eq!(selected_range(), ("2".into(), "3".into()));
    click("redo");
    assert_eq!(frame_count(), "Frame 5 / 7");
    assert_eq!(selected_range(), ("4".into(), "5".into()));
    click("undo");
    click("move-left");
    assert_eq!(frame_count(), "Frame 2 / 5");
    assert_eq!(selected_range(), ("1".into(), "2".into()));
    assert!(element::<Element>("move-left").has_attribute("disabled"));
    click("move-right");
    assert_eq!(frame_count(), "Frame 3 / 5");
    assert_eq!(selected_range(), ("2".into(), "3".into()));
    set_value("range-duration", "170");
    click("apply-range-duration");
    assert_eq!(element::<HtmlInputElement>("duration").value(), "170");
    click("undo");
    assert_eq!(element::<HtmlInputElement>("duration").value(), "300");
    assert_eq!(selected_range(), ("2".into(), "3".into()));
    click("delete-frame");
    assert_eq!(frame_count(), "Frame 2 / 3");
    assert_eq!(art(), "D");
    click("undo");
    assert_eq!(art(), "C");
    assert_eq!(frame_count(), "Frame 3 / 5");
    assert_eq!(selected_range(), ("2".into(), "3".into()));
    // A failed duration change must not add a history entry.
    set_value("range-duration", "9");
    click("apply-range-duration");
    assert!(status().contains("duration"), "{}", status());
    click("undo");
    assert_eq!(frame_count(), "Frame 2 / 5");
    assert_eq!(selected_range(), ("1".into(), "2".into()));
    choose_range(1, 5);
    assert!(element::<Element>("delete-frame").has_attribute("disabled"));
    assert!(element::<Element>("move-right").has_attribute("disabled"));
    set_value("range-first", "4");
    set_value("range-last", "2");
    click("select-range");
    assert!(status().contains("range"), "{}", status());
    // A manual seek collapses the range.
    seek_frame(4);
    assert_eq!(selected_range(), ("5".into(), "5".into()));
    // Replacing the project retains the previous view in undo history.
    choose_range(3, 5);
    element::<HtmlSelectElement>("mode").set_value("blank");
    click("generate");
    click("undo");
    assert_eq!(art(), "E");
    assert_eq!(frame_count(), "Frame 5 / 5");
    assert_eq!(selected_range(), ("3".into(), "5".into()));
}

#[wasm_bindgen_test]
async fn playback_keeps_the_frame_range_at_completion_and_restart() {
    blank(1, 1);
    let project = super::Animation::new(
        "ABC"
            .chars()
            .map(|c| super::TimedFrame {
                frame: super::Frame::from_text(&c.to_string()).unwrap(),
                duration_ms: 10,
            })
            .collect(),
        false,
    )
    .unwrap();
    open("playback-range.json", &project.to_json()).await;
    choose_range(2, 3);
    click("play");
    wait_for(|| {
        art() == "C" && element::<Element>("play").text_content().as_deref() == Some("Play")
    })
    .await;
    assert_eq!(selected_range(), ("2".into(), "3".into()));
    click("play");
    assert_eq!(selected_range(), ("2".into(), "3".into()));
    wait_for(|| element::<Element>("play").text_content().as_deref() == Some("Play")).await;
    assert_eq!(selected_range(), ("2".into(), "3".into()));
}

fn recovery_phase() -> String {
    element::<Element>("recovery-status")
        .get_attribute("data-state")
        .unwrap_or_default()
}
async fn recovery_settled() {
    wait_for(|| {
        !element::<HtmlInputElement>("recovery-enabled").disabled()
            && !matches!(recovery_phase().as_str(), "checking" | "saving" | "pending")
    })
    .await;
}
async fn saved_project() -> Option<super::Animation> {
    let value = super::recovery::read_record().await.unwrap();
    if value.is_undefined() {
        return None;
    }
    let raw = value.as_string().unwrap();
    let (_, json) = raw.split_once('\n').unwrap();
    if json.is_empty() {
        None
    } else {
        Some(super::Animation::from_json(json).unwrap())
    }
}

#[wasm_bindgen_test]
async fn local_recovery_is_opt_in_serialised_restoreable_and_undoable() {
    blank(4, 1);
    recovery_settled().await;
    check("recovery-enabled", false);
    if !element::<Element>("discard-recovery").has_attribute("disabled") {
        click("discard-recovery");
        recovery_settled().await;
    }
    let initial = super::recovery::read_record().await.unwrap();
    tool("type");
    keys(&["A"]);
    assert_eq!(
        super::recovery::read_record().await.unwrap(),
        initial,
        "No artwork is stored without opt-in"
    );
    check("recovery-enabled", true);
    // Editing and pausing while the first save is in flight must not lose the
    // captured revision or silently schedule a later write after pausing.
    keys(&["B", "C"]);
    check("recovery-enabled", false);
    assert!(element::<HtmlInputElement>("recovery-enabled").disabled());
    recovery_settled().await;
    assert_eq!(
        saved_project().await.unwrap().frames()[0].frame.text(),
        "A   "
    );
    check("recovery-enabled", true);
    recovery_settled().await;
    assert_eq!(recovery_phase(), "saved");
    assert_eq!(
        saved_project().await.unwrap().frames()[0].frame.text(),
        "ABC "
    );
    // This character follows the existing grouped-typing path, not commit().
    keys(&["D"]);
    wait_for(|| recovery_phase() == "saved").await;
    assert_eq!(
        saved_project().await.unwrap().frames()[0].frame.text(),
        "ABCD"
    );
    check("recovery-enabled", false);
    element::<HtmlSelectElement>("mode").set_value("blank");
    click("generate");
    assert_eq!(art(), "    ");
    tool("pencil");
    pointer("pointerdown", (0, 0));
    click("restore-recovery");
    assert!(element::<Element>("apply").has_attribute("disabled"));
    pointer("pointerup", (3, 0));
    assert_eq!(art(), "    ", "Recovery cancels unfinished stroke previews");
    // Mutation entry points must reject late synthetic events too.
    element::<Element>("apply")
        .dispatch_event(&web_sys::Event::new("click").unwrap())
        .unwrap();
    assert!(status().contains("recovery operation"), "{}", status());
    recovery_settled().await;
    assert_eq!(art(), "ABCD");
    click("undo");
    assert_eq!(art(), "    ");
    wait_for(|| recovery_phase() == "saved").await;
    assert_eq!(
        saved_project().await.unwrap().frames()[0].frame.text(),
        "    "
    );
    click("redo");
    wait_for(|| recovery_phase() == "saved").await;
    assert_eq!(
        saved_project().await.unwrap().frames()[0].frame.text(),
        "ABCD"
    );
    // Identical JSON with a new revision still represents a competing claim.
    let previous = super::recovery::read_record().await.unwrap();
    let json = saved_project().await.unwrap().to_json();
    let other: wasm_bindgen::JsValue = format!("other-tab\n{json}").into();
    assert!(
        super::recovery::replace_record(previous, other.clone())
            .await
            .is_ok()
    );
    tool("type");
    cursor_to((0, 0));
    keys(&["X"]);
    wait_for(|| recovery_phase() == "conflict").await;
    assert_eq!(art(), "XBCD");
    assert!(!element::<HtmlInputElement>("recovery-enabled").checked());
    assert_eq!(super::recovery::read_record().await.unwrap(), other);
    check("recovery-enabled", true);
    assert_eq!(recovery_phase(), "error");
    assert_eq!(super::recovery::read_record().await.unwrap(), other);
    tool("pencil");
    pointer("pointerdown", (0, 0));
    click("discard-recovery");
    pointer("pointerup", (3, 0));
    assert_eq!(art(), "XBCD");
    recovery_settled().await;
    assert!(saved_project().await.is_none());
    assert!(!element::<HtmlInputElement>("recovery-enabled").checked());
}

#[wasm_bindgen_test]
async fn recovery_compare_and_write_rejects_stale_claims_and_discards() {
    use std::{future::poll_fn, pin::pin, task::Poll};
    let expected = super::recovery::read_record().await.unwrap();
    let project = super::Animation::still(super::Frame::from_text("claim").unwrap());
    let a: wasm_bindgen::JsValue = format!("claim-a\n{}", project.to_json()).into();
    let b: wasm_bindgen::JsValue = format!("claim-b\n{}", project.to_json()).into();
    let mut first = pin!(super::recovery::replace_record(expected.clone(), a.clone()));
    let mut second = pin!(super::recovery::replace_record(expected.clone(), b.clone()));
    let (mut first_result, mut second_result) = (None, None);
    let (first_result, second_result) = poll_fn(|cx| {
        if first_result.is_none()
            && let Poll::Ready(result) = first.as_mut().poll(cx)
        {
            first_result = Some(result);
        }
        if second_result.is_none()
            && let Poll::Ready(result) = second.as_mut().poll(cx)
        {
            second_result = Some(result);
        }
        if first_result.is_some() && second_result.is_some() {
            Poll::Ready((first_result.take().unwrap(), second_result.take().unwrap()))
        } else {
            Poll::Pending
        }
    })
    .await;
    assert_ne!(
        first_result.is_ok(),
        second_result.is_ok(),
        "Only one competing claim may win"
    );
    let winner = super::recovery::read_record().await.unwrap();
    assert!(winner == a || winner == b);
    // Stale discard cannot erase the winner.
    assert!(
        super::recovery::replace_record(expected.clone(), "discarded\n".into())
            .await
            .is_err()
    );
    assert_eq!(super::recovery::read_record().await.unwrap(), winner);
    assert!(
        super::recovery::replace_record(winner, "discarded\n".into())
            .await
            .is_ok()
    );
    // A discard marker also fences an old empty-slot writer.
    assert!(
        super::recovery::replace_record(wasm_bindgen::JsValue::UNDEFINED, a)
            .await
            .is_err()
    );
    // Leave the editor's observed slot unchanged for the other browser cases.
    let marker = super::recovery::read_record().await.unwrap();
    assert!(
        super::recovery::replace_record(marker, expected)
            .await
            .is_ok()
    );
}

/// Enable recovery from a slot this tab may claim and wait until the tab is idle at 'saved'.
async fn recovery_saved_and_idle() {
    recovery_settled().await;
    check("recovery-enabled", false);
    if !element::<Element>("discard-recovery").has_attribute("disabled") {
        click("discard-recovery");
        recovery_settled().await;
    }
    check("recovery-enabled", true);
    recovery_settled().await;
    assert_eq!(recovery_phase(), "saved");
}
/// Stand in for another tab, or browser clearing, replacing this tab's saved record.
async fn replace_saved_record(value: wasm_bindgen::JsValue) {
    let ours = super::recovery::read_record().await.unwrap();
    assert!(super::recovery::replace_record(ours, value).await.is_ok());
}

#[wasm_bindgen_test]
async fn idle_recovery_stops_when_the_tab_returns_after_another_tab_or_clearing() {
    blank(3, 1);
    assert!(!document().hidden());
    recovery_saved_and_idle().await;
    // Another tab discards; this tab has nothing to write, so only returning to it can tell.
    replace_saved_record("other-tab\n".into()).await;
    assert_eq!(recovery_phase(), "saved");
    web_sys::window()
        .unwrap()
        .dispatch_event(&web_sys::Event::new("focus").unwrap())
        .unwrap();
    wait_for(|| recovery_phase() == "conflict").await;
    assert!(!element::<HtmlInputElement>("recovery-enabled").checked());
    // Clearing site data leaves an empty slot; showing the page again must notice that too.
    recovery_saved_and_idle().await;
    replace_saved_record(wasm_bindgen::JsValue::UNDEFINED).await;
    document()
        .dispatch_event(&web_sys::Event::new("visibilitychange").unwrap())
        .unwrap();
    wait_for(|| recovery_phase() == "conflict").await;
    assert!(!element::<HtmlInputElement>("recovery-enabled").checked());
}

#[wasm_bindgen_test]
async fn recovery_conflict_reaches_the_main_status_with_the_panel_closed() {
    blank(3, 1);
    recovery_saved_and_idle().await;
    assert!(!element::<Element>("recovery-panel").has_attribute("open"));
    replace_saved_record("other-tab\n".into()).await;
    tool("type");
    keys(&["Z"]);
    wait_for(|| recovery_phase() == "conflict").await;
    assert!(
        status().contains("another tab changed the saved record"),
        "{}",
        status()
    );
}

#[wasm_bindgen_test]
async fn discard_removes_a_corrupt_object_record_but_not_a_newer_one() {
    blank(3, 1);
    recovery_saved_and_idle().await;
    // Another program leaves a non-text record; each read returns a fresh copy of it.
    replace_saved_record(js_sys::Object::new().into()).await;
    web_sys::window()
        .unwrap()
        .dispatch_event(&web_sys::Event::new("focus").unwrap())
        .unwrap();
    wait_for(|| recovery_phase() == "conflict").await;
    assert!(element::<Element>("restore-recovery").has_attribute("disabled"));
    click("discard-recovery");
    recovery_settled().await;
    assert_eq!(recovery_phase(), "off", "{}", status());
    assert!(saved_project().await.is_none());
    // A stale view of a corrupt record must not erase a project saved since, or an emptied slot.
    let marker = super::recovery::read_record().await.unwrap();
    replace_saved_record(js_sys::Object::new().into()).await;
    let stale = super::recovery::read_record().await.unwrap();
    let project = super::Animation::still(super::Frame::from_text("newer").unwrap());
    let newer: wasm_bindgen::JsValue = format!("other-tab\n{}", project.to_json()).into();
    replace_saved_record(newer.clone()).await;
    assert!(
        super::recovery::replace_record(stale.clone(), "discarded\n".into())
            .await
            .is_err()
    );
    assert_eq!(super::recovery::read_record().await.unwrap(), newer);
    replace_saved_record(wasm_bindgen::JsValue::UNDEFINED).await;
    assert!(
        super::recovery::replace_record(stale, "discarded\n".into())
            .await
            .is_err()
    );
    assert!(super::recovery::read_record().await.unwrap().is_undefined());
    // Leave the slot as this tab last observed it for the other browser cases.
    replace_saved_record(marker).await;
}

#[wasm_bindgen_test]
async fn presets_fill_the_conversion_settings_and_reach_the_output() {
    const STEP: &str = "P2\n5 1\n255\n0 0 0 255 255\n";
    let settings = || {
        (
            element::<HtmlInputElement>("ramp").value(),
            element::<HtmlInputElement>("dither").checked(),
            element::<HtmlInputElement>("edges").checked(),
            element::<HtmlInputElement>("edge-glyphs").checked(),
            element::<HtmlInputElement>("gamma").value(),
            element::<HtmlInputElement>("contrast").value(),
        )
    };
    let chosen = || element::<HtmlSelectElement>("preset").value();
    blank(5, 1);
    let standard = settings();
    assert_eq!(chosen(), "standard", "the page starts on its own defaults");
    convert(STEP).await;
    assert_eq!(art(), "   @@");

    preset("line-art");
    assert!(status().contains("Preset applied"), "{}", status());
    convert(STEP).await;
    assert_eq!(art(), "  || ");
    // The options stay independent: direction alone overlays the picture, and edges alone use
    // the ramp.
    check("edges", false);
    assert_eq!(chosen(), "custom", "a changed setting leaves the preset");
    convert(STEP).await;
    assert_eq!(art(), "  ||@");
    check("edges", true);
    check("edge-glyphs", false);
    convert(STEP).await;
    assert_eq!(art(), "  @@ ");

    preset("photo");
    assert_eq!(settings().0, crate::image_renderer::RAMPS[1].1);
    assert!(settings().1 && !settings().2 && !settings().3);
    preset("poster");
    assert_eq!(settings().0, crate::image_renderer::RAMPS[2].1);
    assert_eq!(settings().5, "1.5");
    // Choosing Custom keeps what is there; every other preset is a full set of values.
    input_event("ramp", " .#");
    assert_eq!(chosen(), "custom");
    let edited = settings();
    preset("custom");
    assert_eq!(settings(), edited);
    preset("standard");
    assert_eq!(settings(), standard);

    // Shape matching chooses from every character, so a black cell is a space and a white one
    // is inked; it refuses dithering, and a preset turns it off.
    check("shapes", true);
    assert_eq!(chosen(), "custom");
    convert(STEP).await;
    let shaped = art();
    assert!(
        shaped.starts_with("   ") && !shaped.ends_with(' '),
        "{shaped:?}"
    );
    check("dither", true);
    choose("media-file", "step.pgm", STEP.as_bytes());
    click("convert");
    wait_for(|| !status().starts_with("Reading")).await;
    assert!(status().contains("Shape matching"), "{}", status());
    assert_eq!(art(), shaped);
    preset("standard");
    assert!(!element::<HtmlInputElement>("shapes").checked());
    assert_eq!(settings(), standard);
}

#[wasm_bindgen_test]
async fn open_pads_text_restores_projects_and_refuses_unicode() {
    blank(3, 1);
    assert!(
        open("ragged.txt", "ab\r\ncd e")
            .await
            .contains("File opened")
    );
    assert_eq!(art(), rows(&["ab  ", "cd e"]));
    assert_eq!(element::<HtmlInputElement>("width").value(), "4");
    let project = crate::Animation::new(
        vec![
            crate::TimedFrame {
                frame: crate::Frame::from_text("ab").unwrap(),
                duration_ms: 70,
            },
            crate::TimedFrame {
                frame: crate::Frame::from_text("cd").unwrap(),
                duration_ms: 20,
            },
        ],
        false,
    )
    .unwrap();
    assert!(
        open("project.json", &project.to_json())
            .await
            .contains("File opened")
    );
    assert_eq!(
        (frame_count().as_str(), art().as_str()),
        ("Frame 1 / 2", "ab")
    );
    assert_eq!(element::<HtmlInputElement>("duration").value(), "70");
    assert!(!element::<HtmlInputElement>("loop").checked());
    click("next");
    assert_eq!(art(), "cd");
    assert_eq!(element::<HtmlInputElement>("duration").value(), "20");
    // A refused file leaves the current project in place.
    assert!(
        open("bad.txt", "caf\u{e9}")
            .await
            .contains("printable ASCII")
    );
    assert_eq!(
        (frame_count().as_str(), art().as_str()),
        ("Frame 2 / 2", "cd")
    );
}

#[wasm_bindgen_test]
async fn open_reads_ansi_art_as_ascii_without_its_colour() {
    blank(3, 1);
    // A blue double-line box from an ANSI editor, 80 columns wide with no SAUCE record.
    let box_art = b"\x1b[1;34m\xc9\xcd\xbb\r\n\xc8\xcd\xbc\x1b[0m\x1a";
    assert!(open("BOX.ANS", box_art).await.contains("File opened"));
    let line = format!("+=+{}", " ".repeat(77));
    assert_eq!(art(), rows(&[line.as_str(), line.as_str()]));
    assert_eq!(element::<HtmlInputElement>("width").value(), "80");
    // The same bytes in a .txt file are refused as text, and the box stays.
    assert!(open("box.txt", box_art).await.contains("printable ASCII"));
    assert_eq!(grid_size(), (80, 2));
    // The same box saved as UTF-8 ANSI is as wide as its rows.
    let utf8 = "\x1b[1;34m╔═╗\r\n╚═╝\x1b[0m";
    assert!(open("box.utf8.ans", utf8).await.contains("File opened"));
    assert_eq!(art(), rows(&["+=+", "+=+"]));
    assert_eq!(grid_size(), (3, 2));
}

#[wasm_bindgen_test]
async fn open_reads_binary_text_art_and_bin_only_when_asked() {
    blank(3, 1);
    // A 2 by 1 XBIN screen of a shaded block and a heart, with no palette or font.
    let xbin = b"XBIN\x1a\x02\x00\x01\x00\x10\x00\xdb\x1f\x03\x4f";
    assert!(open("heart.xb", xbin).await.contains("File opened"));
    assert_eq!(art(), "#*");
    // BIN has no signature, so a .bin name is refused until the user says it is BIN art.
    let bin = [b"\xc4\x07".repeat(160), b"\xb3\x07".repeat(160)].concat();
    assert!(
        open("line.bin", &bin)
            .await
            .contains("Read the file as BIN art")
    );
    assert_eq!(art(), "#*");
    click("open-bin");
    assert!(open("line.bin", &bin).await.contains("File opened"));
    let (dashes, bars) = ("-".repeat(160), "|".repeat(160));
    assert_eq!(art(), rows(&[dashes.as_str(), bars.as_str()]));
    click("open-bin");
}

#[wasm_bindgen_test]
async fn open_reads_a_rexpaint_image_into_one_layer_for_each_of_its_layers() {
    blank(3, 1);
    let image = include_bytes!("../../tests/fixtures/rexpaint/mltest.xp");
    assert!(open("mltest.xp", image).await.contains("File opened"));
    assert_eq!(layer_list(), ["Layer 2", "Layer 1"]);
    assert_eq!(
        art(),
        rows(&["AAAAAAAA", "AABBBBAA", "AABBBBAA", "AAAAAAAA"])
    );
    assert!(
        open("broken.xp", b"not gzip")
            .await
            .contains("Not a REXPaint .xp file")
    );
    assert_eq!(layer_list(), ["Layer 2", "Layer 1"]);
}

#[wasm_bindgen_test]
async fn refused_and_cancelled_picture_imports_leave_the_project_and_history() {
    const PICTURE: &[u8] = b"P2\n4 1\n255\n0 0 255 255\n";
    blank(4, 1);
    tool("pencil");
    drag(&[(0, 0), (1, 0)]);
    let before = project_now().await;
    assert_eq!(before.2, "##  ");
    assert!(before.3, "the stroke is unsaved, so leaving warns");

    choose(
        "media-file",
        "broken.png",
        b"\x89PNG\r\n\x1a\nnot a picture",
    );
    click("convert");
    wait_for(|| !status().starts_with("Reading")).await;
    assert!(status().starts_with("Error: Image header"), "{}", status());
    assert_eq!(project_now().await, before);

    // 62 frames of 512 x 256 cells exceed the 8,000,000 cell project budget.
    check("auto-height", false);
    set_value("width", "512");
    set_value("height", "256");
    let frames: Vec<_> = (0..62)
        .map(|_| gif_writer::GifFrame::full(2, 2, vec![0, 1, 1, 0], 10))
        .collect();
    let gif = gif_writer::gif(2, 2, Some(&[[255, 255, 255], [0, 0, 0]]), &frames);
    choose("media-file", "long.gif", &gif);
    click("convert");
    wait_for(|| !status().starts_with("Reading")).await;
    assert!(status().contains("output cell"), "{}", status());
    check("auto-height", true);
    set_value("width", "4");
    assert_eq!(project_now().await, before);

    // Cancel releases the controls at once and the read is discarded when it arrives.
    choose("media-file", "step.pgm", PICTURE);
    click("convert");
    click("media-cancel");
    assert_eq!(status(), "Cancelled. The artwork is unchanged.");
    assert!(enabled("convert"));
    assert!(element::<Element>("media-busy").has_attribute("hidden"));
    sleep(250).await;
    assert_eq!(status(), "Cancelled. The artwork is unchanged.");
    assert_eq!(project_now().await, before);

    // Left alone, the same picture replaces the artwork. Undo then reaches the stroke and the
    // blank canvas, so none of the refused or cancelled imports left a step.
    choose("media-file", "step.pgm", PICTURE);
    click("convert");
    wait_for(|| !status().starts_with("Reading")).await;
    assert_eq!(art(), "  @@");
    click("undo");
    assert_eq!(project_now().await, before);
    click("undo");
    assert_eq!(art(), "    ");
}

#[wasm_bindgen_test]
async fn refused_and_cancelled_video_conversions_leave_the_project_and_history() {
    blank(4, 1);
    // The stroke goes on a second layer, so a conversion must replace both layers.
    click("layer-add");
    tool("pencil");
    drag(&[(0, 0), (1, 0)]);
    let before = project_now().await;
    assert!(before.3, "the stroke is unsaved, so leaving warns");
    check("auto-height", true);
    set_value("media-fps", "30");
    set_value("video-start", "0");
    set_value("video-end", "");

    // Left alone, the clip becomes 90 frames; how long that takes bounds the cancel check below.
    let started = now();
    choose("video-file", "clip.webm", CLIP);
    click("video-convert");
    wait_up_to(30_000, || !status().starts_with("Reading")).await;
    let whole = now() - started;
    assert!(
        status().starts_with("Video converted to 90"),
        "{}",
        status()
    );
    assert_eq!(layer_list(), ["Layer 1"]);
    click("undo");
    assert_eq!(project_now().await, before);
    assert_eq!(layer_list(), ["Layer 2", "Layer 1"]);

    for (name, video, end, width, refusal) in [
        ("broken.webm", &b"not a video"[..], "", "4", "cannot play"),
        (
            "clip.webm",
            CLIP,
            "4",
            "4",
            "within the video's 3.00 seconds",
        ),
        // 90 frames of 512 x 192 cells exceed the 8,000,000 cell project budget.
        ("clip.webm", CLIP, "", "512", "8,000,000 cell"),
    ] {
        set_value("video-end", end);
        set_value("width", width);
        choose("video-file", name, video);
        click("video-convert");
        wait_up_to(30_000, || !status().starts_with("Reading")).await;
        assert!(status().contains(refusal), "{refusal}: {}", status());
        set_value("width", "4");
        assert_eq!(project_now().await, before, "{refusal}");
    }
    set_value("video-end", "");

    // Cancel part-way, then wait twice as long as the whole conversion took: nothing arrives.
    choose("video-file", "clip.webm", CLIP);
    click("video-convert");
    wait_up_to(30_000, || {
        element::<HtmlProgressElement>("media-progress").value() >= 2.0
            || !status().starts_with("Reading")
    })
    .await;
    assert!(
        status().starts_with("Reading"),
        "the conversion finished before it could be cancelled: {}",
        status()
    );
    click("media-cancel");
    assert_eq!(status(), "Cancelled. The artwork is unchanged.");
    assert!(enabled("video-convert") && enabled("convert"));
    assert!(element::<Element>("media-busy").has_attribute("hidden"));
    sleep(2 * whole as i32 + 100).await;
    assert_eq!(status(), "Cancelled. The artwork is unchanged.");
    assert_eq!(project_now().await, before);
    click("undo");
    assert_eq!(art(), "    ");
}

#[wasm_bindgen_test]
async fn playback_and_saves_keep_unsaved_edits() {
    blank(3, 1);
    let still = || super::TimedFrame {
        frame: super::Frame::from_text("   ").unwrap(),
        duration_ms: 50,
    };
    let project = super::Animation::new(vec![still(), still()], true).unwrap();
    assert!(
        open("two.json", &project.to_json())
            .await
            .contains("File opened")
    );
    tool("pencil");
    drag(&[(0, 0)]);
    click("next");
    cursor_to((2, 0));
    keys(&[" ", "Enter"]);
    assert_eq!(art(), "  #");

    // Unapplied frame-editor text holds playback back rather than being lost to it.
    input_event("editor", "x");
    click("play");
    assert!(status().contains("Apply or discard"), "{}", status());
    assert_eq!(element::<HtmlTextAreaElement>("editor").value(), "x");
    click("discard");

    // Playback shows each edited frame in turn and leaves them in place when paused.
    click("play");
    wait_for(|| art() == "#  ").await;
    wait_for(|| art() == "  #").await;
    click("play");
    seek_frame(1);
    assert_eq!(art(), "  #");

    // Each save carries both edits: the project with its timing, the frame on show and the player.
    let (name, json) = save("download-json").await;
    assert_eq!(name, "artwork.ascii.json");
    let saved = super::Animation::from_json(&json).unwrap();
    let frames: Vec<_> = saved
        .frames()
        .iter()
        .map(|entry| (entry.frame.text(), entry.duration_ms))
        .collect();
    assert_eq!(frames, [("#  ".to_string(), 50), ("  #".to_string(), 50)]);
    assert_eq!(
        save("download-text").await,
        ("frame.txt".to_string(), "  #\n".to_string())
    );
    let (name, player) = save("download-html").await;
    assert_eq!(name, "artwork.html");
    assert!(player.contains(&json));
    for (format, file, data) in [
        (
            "react",
            "artwork-react.js",
            "const frames = [\"#  \",\"  #\"];",
        ),
        ("ink", "artwork-ink.js", "const frames = [\"#  \",\"  #\"];"),
        (
            "opentui",
            "artwork-opentui.js",
            "const durations = [50,50];",
        ),
        (
            "bubbletea",
            "artwork.go",
            "var frames = []string{\"#  \", \"  #\"}",
        ),
        ("python", "artwork.py", "FRAMES = [\"#  \", \"  #\"]"),
        (
            "ruby",
            "artwork.rb",
            "FRAMES = [\"\\#  \", \"  \\#\"].freeze",
        ),
        ("csharp", "artwork.cs", "Frames = [\"#  \", \"  #\"];"),
    ] {
        element::<web_sys::HtmlSelectElement>("code-format").set_value(format);
        let (name, code) = save("download-code").await;
        assert_eq!(
            (name.as_str(), code.contains(data)),
            (file, true),
            "{format}"
        );
    }

    // A save is only a request, so leaving still warns, and undo still reaches both edits.
    assert!(leaving_warns());
    click("undo");
    click("undo");
    let reverted = super::Animation::from_json(&save("download-json").await.1).unwrap();
    assert_eq!(reverted.to_json(), project.to_json());
}

/// Wait for a file read begun at `started` to finish and return the longest gap between timer
/// turns since then, the click's own work included: the longest time the page could not respond,
/// in milliseconds. Nested timers are clamped to about 4 ms, which sets the floor.
async fn longest_freeze(started: f64) -> f64 {
    let (mut last, mut longest) = (started, 0.0_f64);
    while status().starts_with("Reading") {
        sleep(1).await;
        let time = now();
        longest = longest.max(time - last);
        last = time;
    }
    longest
}
/// Median and slowest of the runs, in milliseconds.
fn spread(mut runs: Vec<f64>) -> String {
    runs.sort_by(f64::total_cmp);
    format!("{:.0} | {:.0}", runs[runs.len() / 2], runs[runs.len() - 1])
}

/// Not a check: measures how long the page freezes whilst the editor converts GIFs and opens
/// projects up to the accepted limits. Run it on demand with
/// `cargo test-editor --release -- --include-ignored --nocapture conversion_freeze` and record
/// the table in `docs/VALIDATION.md`.
#[wasm_bindgen_test]
#[ignore = "benchmark; run on demand"]
async fn conversion_freeze() {
    const RUNS: usize = 3;
    blank(1, 1);
    check("auto-height", true);
    let mut table = vec![
        "| Input | Size | Median freeze (ms) | Slowest freeze (ms) |".to_string(),
        "|---|---|--:|--:|".to_string(),
    ];
    let palette: Vec<[u8; 3]> = (0..16u8).map(|i| [i * 17; 3]).collect();
    // The last GIF is within 0.4% of the 64 million decoded pixel budget.
    for (count, side, columns) in [(60u16, 160u16, 80), (300, 320, 120), (600, 326, 160)] {
        let frames: Vec<_> = (0..count)
            .map(|f| {
                let side = usize::from(side);
                let indices = (0..side * side)
                    .map(|i| ((i % side / 8 + i / side / 8 + usize::from(f)) % 16) as u8)
                    .collect();
                gif_writer::GifFrame::full(side as u16, side as u16, indices, 4)
            })
            .collect();
        let gif = gif_writer::gif(side, side, Some(&palette), &frames);
        assert!(gif.len() <= crate::MAX_INPUT_BYTES, "{} bytes", gif.len());
        set_value("width", &columns.to_string());
        let mut runs = Vec::new();
        for _ in 0..RUNS {
            choose("media-file", "bench.gif", &gif);
            let started = now();
            click("convert");
            runs.push(longest_freeze(started).await);
            assert!(status().contains("File opened"), "{}", status());
        }
        table.push(format!(
            "| GIF to {columns} columns | {count} frames of {side} x {side} px, {:.1} MiB | {} |",
            gif.len() as f64 / 1_048_576.0,
            spread(runs)
        ));
    }
    // The last project is within 0.06% of the 8,000,000 cell budget.
    let mut largest = String::new();
    for (count, width, height) in [(60, 80, 24), (600, 160, 80), (61, 512, 256)] {
        let frames = (0..count)
            .map(|f| {
                let text = (0..height)
                    .map(|y| {
                        (0..width)
                            .map(|x| char::from(b'!' + ((x + y + f) % 94) as u8))
                            .collect::<String>()
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                super::TimedFrame {
                    frame: super::Frame::from_text(&text).unwrap(),
                    duration_ms: 100,
                }
            })
            .collect();
        let json = super::Animation::new(frames, true).unwrap().to_json();
        let mut runs = Vec::new();
        for _ in 0..RUNS {
            choose("open-file", "bench.json", json.as_bytes());
            let started = now();
            change_event("open-file");
            runs.push(longest_freeze(started).await);
            assert!(status().contains("File opened"), "{}", status());
        }
        table.push(format!(
            "| Open project | {count} frames of {width} x {height}, {:.1} MiB | {} |",
            json.len() as f64 / 1_048_576.0,
            spread(runs)
        ));
        largest = json;
    }
    // Saving is synchronous, so the click's own duration is the freeze.
    save("download-json").await;
    let runs = (0..RUNS)
        .map(|_| {
            let started = now();
            click("download-json");
            now() - started
        })
        .collect();
    table.push(format!(
        "| Save project | the last project, {:.1} MiB | {} |",
        largest.len() as f64 / 1_048_576.0,
        spread(runs)
    ));
    let navigator = web_sys::window().unwrap().navigator();
    wasm_bindgen_test::console_log!(
        "{}, {} logical cores, {}\n{}",
        js_sys::Date::new_0().to_iso_string(),
        navigator.hardware_concurrency(),
        navigator.user_agent().unwrap(),
        table.join("\n")
    );
}

#[wasm_bindgen_test]
fn frames_edit_reorder_flip_and_delete_from_the_timeline() {
    blank(3, 1);
    tool("type");
    drag(&[(0, 0)]);
    keys(&["a"]);
    click("duplicate");
    assert_eq!(
        (frame_count().as_str(), art().as_str()),
        ("Frame 2 / 2", "a  ")
    );
    // Unapplied edits block other actions until applied or discarded.
    input_event("editor", "b");
    click("previous");
    assert!(status().contains("Apply or discard"), "{}", status());
    assert_eq!(frame_count(), "Frame 2 / 2");
    input_event("duration", "120");
    click("apply");
    assert_eq!(art(), "b  ");
    input_event("timeline", "0");
    assert_eq!(
        (frame_count().as_str(), art().as_str()),
        ("Frame 1 / 2", "a  ")
    );
    click("move-right");
    assert_eq!(
        (frame_count().as_str(), art().as_str()),
        ("Frame 2 / 2", "a  ")
    );
    click("previous");
    assert_eq!(art(), "b  ");
    assert_eq!(element::<HtmlInputElement>("duration").value(), "120");
    click("flip-horizontal");
    assert_eq!(art(), "  b");
    input_event("editor", "zzz");
    click("discard");
    assert_eq!(art(), "  b");
    assert_eq!(element::<HtmlTextAreaElement>("editor").value(), "  b");
    click("delete-frame");
    assert_eq!(
        (frame_count().as_str(), art().as_str()),
        ("Frame 1 / 1", "a  ")
    );
    click("undo");
    assert_eq!(
        (frame_count().as_str(), art().as_str()),
        ("Frame 1 / 2", "  b")
    );
}

#[wasm_bindgen_test]
fn effect_animates_the_selected_frame_and_undoes() {
    blank(6, 1);
    tool("type");
    drag(&[(0, 0)]);
    keys(&["h", "i"]);
    element::<HtmlSelectElement>("effect").set_value("reveal");
    set_value("effect-duration", "500");
    set_value("effect-fps", "10");
    check("effect-reverse", false);
    click("apply-effect");
    assert!(
        status().contains("Effect applied: 5 frames"),
        "{}",
        status()
    );
    let mut frames = vec![art()];
    for _ in 1..5 {
        click("next");
        frames.push(art());
    }
    assert_eq!(frame_count(), "Frame 5 / 5");
    assert_eq!(frames.last().unwrap(), "hi    ");
    assert!(frames.iter().any(|frame| frame != "hi    "), "{frames:?}");
    click("undo");
    assert_eq!(
        (frame_count().as_str(), art().as_str()),
        ("Frame 1 / 1", "hi    ")
    );
}

#[wasm_bindgen_test]
fn the_generator_source_draws_mazes_skies_and_patterns_with_only_their_settings_shown() {
    use crate::generator;
    blank(4, 1);
    let shown = |id: &str| !element::<HtmlElement>(id).hidden();
    let mode = element::<HtmlSelectElement>("mode");
    let source = element::<HtmlSelectElement>("generator");
    mode.set_value("generator");
    change_event("mode");
    assert!(shown("generator-fields") && shown("maze-fields") && shown("seed-fields"));
    assert!(!shown("sky-fields") && !shown("scene-fields") && !shown("text-fields"));
    set_value("width", "9");
    set_value("height", "5");
    set_value("seed", "7");
    element::<HtmlSelectElement>("maze-algorithm").set_value("wilson");
    element::<HtmlSelectElement>("maze-style").set_value("lines");
    check("maze-solution", true);
    click("generate");
    let solved = generator::maze(
        9,
        5,
        7,
        &generator::MazeOptions {
            algorithm: generator::Algorithm::Wilson,
            style: generator::MazeStyle::Lines,
            solution: true,
        },
    )
    .unwrap();
    assert_eq!(art(), solved.text());
    check("maze-solution", false);
    source.set_value("sky");
    change_event("generator");
    assert!(shown("sky-fields") && !shown("maze-fields") && shown("seed-fields"));
    set_value("width", "20");
    set_value("sky-stars", "6");
    for id in ["sky-big-stars", "sky-moons", "sky-asteroids"] {
        set_value(id, "0");
    }
    click("generate");
    assert_eq!(art().bytes().filter(|b| !b" \n".contains(b)).count(), 6);
    set_value("sky-moons", "21");
    click("generate");
    assert_eq!(status(), "Error: A sky has at most 20 moons");
    for (id, value) in [
        ("sky-stars", "60"),
        ("sky-big-stars", "4"),
        ("sky-moons", "1"),
        ("sky-asteroids", "2"),
    ] {
        set_value(id, value);
    }
    source.set_value("pattern");
    change_event("generator");
    assert!(shown("pattern-fields") && shown("text-fields") && !shown("seed-fields"));
    let options = element::<HtmlSelectElement>("pattern").children();
    let names: Vec<String> = (0..options.length())
        .map(|i| {
            options
                .item(i)
                .unwrap()
                .get_attribute("value")
                .unwrap_or_else(|| options.item(i).unwrap().text_content().unwrap())
        })
        .collect();
    assert_eq!(names, generator::PATTERNS);
    element::<HtmlSelectElement>("pattern").set_value("bricks");
    set_value("width", "8");
    set_value("height", "2");
    click("generate");
    assert_eq!(art(), rows(&["|___|___", "__|___|_"]));
    source.set_value("maze");
    mode.set_value("scene");
    change_event("mode");
    assert!(!shown("generator-fields") && shown("scene-fields") && shown("seed-fields"));
    set_value("seed", "42");
}

#[wasm_bindgen_test]
fn every_scene_is_listed_and_draws_the_message() {
    blank(4, 1);
    let list = element::<HtmlSelectElement>("scene");
    let names: Vec<String> = (0..list.length())
        .filter_map(|index| list.item(index)?.text_content())
        .collect();
    assert_eq!(names, crate::animation::SCENES);
    element::<HtmlSelectElement>("mode").set_value("scene");
    change_event("mode");
    set_value("width", "40");
    set_value("height", "16");
    set_value("frames", "2");
    input_event("message", "Q");
    list.set_value("vortex");
    click("generate");
    assert!(art().contains("QQQ"), "{}", art());
    input_event("message", "HELLO, FRIEND");
    set_value("frames", "80");
    list.set_value("ghost");
}

#[wasm_bindgen_test]
fn a_border_title_makes_a_panel_and_needs_the_border() {
    blank(4, 1);
    let title = element::<HtmlInputElement>("border-title");
    assert!(title.disabled());
    check("border", true);
    assert!(!title.disabled());
    let style = element::<HtmlSelectElement>("border-style");
    for (name, titled) in [("film", false), ("plain", true)] {
        style.set_value(name);
        change_event("border-style");
        assert_eq!(!title.disabled(), titled, "{name}");
    }
    title.set_value("Hi");
    click("generate");
    assert_eq!(
        art(),
        rows(&["+----+", "| Hi |", "|----|", "|    |", "+----+"])
    );
    set_value("width", "4");
    title.set_value("");
    click("generate");
    assert_eq!(art(), rows(&["+----+", "|    |", "+----+"]));
}

#[wasm_bindgen_test]
fn a_calligram_redraws_the_frame_in_words_as_one_undo_step() {
    blank(4, 2);
    apply_frame("## .\n:##-");
    let start = rows(&["## .", ":##-"]);
    assert_eq!(art(), start);
    input_event("calligram-text", "a b c");
    click("calligram");
    assert_eq!(art(), rows(&["ab .", ":ca-"]));
    click("undo");
    assert_eq!(art(), start);
    input_event("calligram-text", "  ");
    click("calligram");
    assert!(status().starts_with("Error: A calligram needs a message"));
    assert_eq!(art(), start);
    input_event("calligram-text", "HELLO, FRIEND");
}

#[wasm_bindgen_test]
fn artwork_search_filters_the_catalogue() {
    blank(4, 1);
    input_event("art-search", "bird");
    let matches = element::<Element>("art-matches").text_content().unwrap();
    assert!(
        matches.ends_with(" pieces") && !matches.starts_with("0 "),
        "{matches}"
    );
    let choice = element::<HtmlSelectElement>("art-name").value();
    assert!(!choice.is_empty());
    element::<HtmlSelectElement>("mode").set_value("art");
    click("generate");
    assert!(art().bytes().any(|b| b != b' ' && b != b'\n'));
    input_event("art-search", "no-such-piece");
    assert!(
        element::<Element>("art-matches")
            .text_content()
            .unwrap()
            .starts_with("No artwork matches")
    );
    input_event("art-search", "");
}

#[wasm_bindgen_test]
fn errors_say_so_name_the_field_by_its_label_and_stay_in_view() {
    blank(4, 1);
    element::<HtmlSelectElement>("mode").set_value("scene");
    set_value("frames", "");
    click("generate");
    assert_eq!(status(), "Error: Frames must be a whole number, 0 or more");
    let region = element::<Element>("status");
    assert_eq!(region.get_attribute("data-kind").as_deref(), Some("error"));
    assert_eq!(region.get_attribute("role").as_deref(), Some("status"));
    assert_eq!(region.get_attribute("aria-live").as_deref(), Some("polite"));
    let style = web_sys::window()
        .unwrap()
        .get_computed_style(&region)
        .unwrap()
        .unwrap();
    assert_eq!(style.get_property_value("position").unwrap(), "sticky");
    set_value("frames", "80");

    choose("font-file", "large.flf", &vec![b'a'; 1024 * 1024 + 1]);
    change_event("font-file");
    assert_eq!(status(), "Error: File exceeds the 1 MiB input limit");
    blank(4, 1);
    assert_eq!(region.get_attribute("data-kind").as_deref(), Some("info"));
}

/// Put text in the frame editor and apply it to the active layer's frame.
fn apply_frame(text: &str) {
    input_event("editor", text);
    click("apply");
}
#[wasm_bindgen_test]
fn rotating_an_area_turns_it_in_place_as_one_undo_step() {
    blank(4, 3);
    apply_frame("ab  \n-   \nxy  ");
    let start = rows(&["ab  ", "-   ", "xy  "]);
    tool("area");
    drag(&[(0, 0), (1, 1)]);
    click("area-rotate");
    let turned = rows(&["|a  ", " b  ", "xy  "]);
    assert_eq!(art(), turned);
    assert_eq!(status(), "Area rotated.");
    // The selection is the turned area, so turning back restores it.
    click("area-rotate-back");
    assert_eq!(art(), start);
    click("undo");
    assert_eq!(art(), turned);
    click("undo");
    assert_eq!(art(), start);
    // Cells turned past the canvas edge are cut off, and the status says so.
    drag(&[(0, 2), (1, 2)]);
    click("area-rotate");
    assert_eq!(art(), rows(&["ab  ", "-   ", "x   "]));
    assert!(status().contains("cut off"), "{}", status());
}

#[wasm_bindgen_test]
fn an_area_turned_taller_than_the_row_limit_is_clipped_not_refused() {
    blank(512, 256);
    let start = art();
    apply_frame(&format!("{}{}", "x".repeat(300), &start[300..]));
    let full = art();
    tool("area");
    drag(&[(0, 0), (299, 0)]);
    click("area-rotate");
    assert!(status().contains("cut off"), "{}", status());
    let turned = art();
    let lines: Vec<&str> = turned.lines().collect();
    assert_eq!(lines.len(), 256);
    // The first column holds the first 256 cells, turned to stand on end; the rest are cut.
    assert!(lines.iter().all(|line| line.starts_with('x')));
    assert_eq!(turned.bytes().filter(|&b| b == b'x').count(), 256);
    click("undo");
    assert_eq!(art(), full);
    blank(4, 1);
}

/// The character picker's button for `code`.
fn pick(code: u8) -> HtmlElement {
    document()
        .query_selector(&format!("#char-picker [data-code=\"{code}\"]"))
        .unwrap()
        .unwrap()
        .dyn_into()
        .unwrap()
}
/// Press `key` on the focused picker button and return the code of the button focused after.
fn pick_key(key: &str) -> u8 {
    let init = KeyboardEventInit::new();
    init.set_bubbles(true);
    init.set_cancelable(true);
    init.set_key(key);
    let event = KeyboardEvent::new_with_keyboard_event_init_dict("keydown", &init).unwrap();
    let focused = document().active_element().unwrap();
    focused.dispatch_event(&event).unwrap();
    let focused = document().active_element().unwrap();
    focused.get_attribute("data-code").unwrap().parse().unwrap()
}

#[wasm_bindgen_test]
fn the_character_picker_sets_the_brush_and_moves_by_keyboard() {
    blank(3, 1);
    assert_eq!(element::<Element>("char-picker").children().length(), 95);
    assert_eq!(
        pick(b' ').get_attribute("aria-label").as_deref(),
        Some("Space")
    );
    // The brush's character is pressed and is the one tab stop.
    input_event("brush", "#");
    let state = |code: u8| {
        let button = pick(code);
        (
            button.get_attribute("aria-pressed").unwrap(),
            button.tab_index(),
        )
    };
    assert_eq!(state(b'#'), ("true".into(), 0));
    assert_eq!(state(b'@'), ("false".into(), -1));

    pick(b'@').click();
    assert_eq!(element::<HtmlInputElement>("brush").value(), "@");
    assert_eq!(state(b'@'), ("true".into(), 0));
    assert_eq!(state(b'#'), ("false".into(), -1));
    tool("pencil");
    drag(&[(1, 0)]);
    assert_eq!(art(), " @ ");

    // Arrows move by one and by a row of 16; Home and End go to the ends; the edges hold.
    pick(b'@').focus().unwrap();
    assert_eq!(pick_key("ArrowRight"), b'A');
    assert_eq!(pick_key("ArrowDown"), b'Q');
    assert_eq!(pick_key("ArrowUp"), b'A');
    assert_eq!(pick_key("ArrowLeft"), b'@');
    assert_eq!(pick_key("End"), b'~');
    assert_eq!(pick_key("ArrowRight"), b'~');
    assert_eq!(pick_key("ArrowDown"), b'~');
    assert_eq!(pick_key("Home"), b' ');
    assert_eq!(pick_key("ArrowLeft"), b' ');
    assert_eq!(pick_key("ArrowUp"), b' ');
    assert_eq!(pick(b' ').tab_index(), 0);
    input_event("brush", "#");
}

fn choose_palette(index: usize) {
    element::<HtmlSelectElement>("palette").set_value(&index.to_string());
    change_event("palette");
}
/// The picker's characters, in order.
fn picker_text() -> String {
    element::<Element>("char-picker")
        .text_content()
        .unwrap_or_default()
}
fn palette_names() -> Vec<String> {
    let options = element::<HtmlSelectElement>("palette").children();
    (0..options.length())
        .map(|i| options.item(i).unwrap().text_content().unwrap())
        .collect()
}

/// Up and Down move 16 buttons, so every button must sit straight above the one 16 after it,
/// whatever the palette and wherever its space is.
#[wasm_bindgen_test]
fn picker_columns_line_up_on_every_palette() {
    blank(3, 1);
    set_value("palette-name", "Eighteen");
    set_value("palette-characters", "a bcdefghijklmnopq");
    click("palette-add");
    let added = palette_names().len() - 1;
    for index in [0, 2, added] {
        choose_palette(index);
        let buttons = element::<Element>("char-picker").children();
        let left: Vec<f64> = (0..buttons.length())
            .map(|i| buttons.item(i).unwrap().get_bounding_client_rect().left())
            .collect();
        assert!(left.len() > 16, "palette {index}");
        assert!(left[1] > left[0], "palette {index} is not laid out");
        for i in 0..left.len() - 16 {
            assert_eq!(left[i], left[i + 16], "palette {index}, button {i}");
        }
    }
    click("palette-remove");
}

#[wasm_bindgen_test]
async fn palettes_fill_the_picker_feed_gradients_and_conversion_and_round_trip() {
    blank(3, 1);
    assert_eq!(
        palette_names(),
        [
            "All 95 printable characters",
            "Ramp: standard",
            "Ramp: fine",
            "Ramp: simple",
            "Ramp: binary",
            "Ramp: letters"
        ]
    );
    choose_palette(3);
    assert_eq!(picker_text(), " .oO#");
    assert!(
        !enabled("palette-remove"),
        "a built-in palette was removable"
    );
    pick(b'O').click();
    assert_eq!(element::<HtmlInputElement>("brush").value(), "O");
    assert_eq!(pick(b'O').tab_index(), 0);
    pick(b'O').focus().unwrap();
    assert_eq!(pick_key("ArrowRight"), b'#');
    assert_eq!(pick_key("ArrowRight"), b'#');
    assert_eq!(pick_key("ArrowDown"), b'#');
    assert_eq!(pick_key("Home"), b' ');

    set_value("palette-name", " Lines ");
    set_value("palette-characters", "-|/\\");
    click("palette-add");
    assert_eq!(palette_names().len(), 7);
    assert_eq!(element::<HtmlSelectElement>("palette").value(), "6");
    assert_eq!(picker_text(), "-|/\\");
    // The brush, O, is not in the palette, so the first button is the tab stop.
    assert_eq!(pick(b'-').tab_index(), 0);
    assert!(enabled("palette-remove"));
    click("palette-gradient");
    assert_eq!(
        element::<HtmlInputElement>("gradient-ramp").value(),
        "-|/\\"
    );
    click("palette-convert");
    assert_eq!(element::<HtmlInputElement>("ramp").value(), "-|/\\");
    assert_eq!(element::<HtmlSelectElement>("preset").value(), "custom");
    let (name, file) = save("palette-save").await;
    assert_eq!(name, "Lines.json");
    let saved: serde_json::Value = serde_json::from_str(&file).unwrap();
    assert_eq!(saved["name"], "Lines");
    assert_eq!(
        saved["characters"],
        serde_json::json!(["-", "|", "/", "\\"])
    );

    set_value("palette-characters", "abca");
    click("palette-add");
    assert!(status().contains("repeated"), "{}", status());
    assert_eq!(picker_text(), "-|/\\");

    // An imported palette file of the same name replaces the added palette; a repeated character
    // keeps its first place and is reported.
    choose(
        "palette-file",
        "lines.json",
        br#"{"name": "Lines", "characters": ["+", "=", "+"], "category": "custom"}"#,
    );
    change_event("palette-file");
    wait_for(|| status().starts_with("Palette opened")).await;
    assert!(
        status().ends_with(" 1 repeated character was left out."),
        "{}",
        status()
    );
    assert_eq!(palette_names().len(), 7);
    assert_eq!(picker_text(), "+=");
    choose(
        "palette-file",
        "blocks.json",
        "{\"name\": \"Blocks\", \"characters\": [\" \", \"\u{2588}\"], \"category\": \"blocks\"}"
            .as_bytes(),
    );
    change_event("palette-file");
    wait_for(|| status().contains("not one ASCII character")).await;
    assert_eq!(palette_names().len(), 7);

    click("palette-remove");
    assert_eq!(palette_names().len(), 6);
    assert_eq!(element::<HtmlSelectElement>("palette").value(), "0");
    assert_eq!(element::<Element>("char-picker").children().length(), 95);
    assert!(!enabled("palette-remove"));
    preset("standard");
    input_event("brush", "#");
}

/// The Layers list as shown, top layer first.
fn layer_list() -> Vec<String> {
    let list = element::<HtmlSelectElement>("layer");
    let options = list.children();
    (0..options.length())
        .map(|i| options.item(i).unwrap().text_content().unwrap())
        .collect()
}
fn change_event(id: &str) {
    element::<Element>(id)
        .dispatch_event(&web_sys::Event::new("change").unwrap())
        .unwrap();
}

#[wasm_bindgen_test]
async fn layers_draw_separately_share_frames_and_save_as_version_2() {
    blank(5, 1);
    apply_frame("* * *");
    click("layer-add");
    assert_eq!(layer_list(), ["Layer 2", "Layer 1"]);
    assert_eq!(element::<HtmlTextAreaElement>("editor").value(), "     ");
    apply_frame(" v   ");
    assert_eq!(art(), "*v* *");

    // Hiding and renaming apply to the active layer and can be undone.
    check("layer-visible", false);
    assert_eq!(art(), "* * *");
    assert_eq!(layer_list(), ["Layer 2 (hidden)", "Layer 1"]);
    click("undo");
    assert_eq!(art(), "*v* *");
    set_value("layer-name", "Bird");
    change_event("layer-name");
    assert_eq!(layer_list(), ["Bird", "Layer 1"]);
    set_value("layer-name", "");
    change_event("layer-name");
    assert!(status().contains("1 to 32 printable ASCII"), "{}", status());
    assert_eq!(element::<HtmlInputElement>("layer-name").value(), "Bird");

    // Frame operations change every layer alike.
    click("add-frame");
    assert_eq!(frame_count(), "Frame 2 / 2");
    apply_frame("   v ");
    seek_frame(0);
    assert_eq!(art(), "*v* *");
    seek_frame(1);
    assert_eq!(art(), "   v ");

    let (name, json) = save("download-json").await;
    assert_eq!(name, "artwork.ascii.json");
    let saved = super::Layered::from_json(&json).unwrap();
    let names: Vec<&str> = saved.layers().iter().map(|l| l.name.as_str()).collect();
    assert_eq!(names, ["Layer 1", "Bird"]);
    assert_eq!(saved.layers()[0].art.frames()[1].frame.text(), "     ");
    assert_eq!(saved.layers()[1].art.frames()[1].frame.text(), "   v ");
    seek_frame(0);
    assert_eq!(save("download-text").await.1, "*v* *\n");

    // Choosing the bottom layer edits it under the bird.
    let list = element::<HtmlSelectElement>("layer");
    list.set_selected_index(1);
    change_event("layer");
    assert_eq!(element::<HtmlTextAreaElement>("editor").value(), "* * *");
    apply_frame("-----");
    assert_eq!(art(), "-v---");
    click("undo");
    assert_eq!(art(), "*v* *");

    // A new size or frame count is refused and leaves the project as it was.
    let before = project_now().await;
    element::<HtmlSelectElement>("mode").set_value("blank");
    set_value("width", "3");
    click("generate");
    assert!(status().contains("Merge layers first"), "{}", status());
    set_value("width", "5");
    click("apply-effect");
    assert!(status().contains("Merge layers first"), "{}", status());
    assert_eq!(project_now().await, before);

    // Merging keeps what was shown, as one plain layer saved as version 1, and can be undone.
    click("layer-merge");
    assert_eq!(layer_list(), ["Layer 1"]);
    assert_eq!(art(), "*v* *");
    let merged: serde_json::Value = serde_json::from_str(&save("download-json").await.1).unwrap();
    assert_eq!(merged["version"], 1);
    click("undo");
    assert_eq!(layer_list(), ["Bird", "Layer 1"]);
    click("layer-merge");
}

#[wasm_bindgen_test]
async fn a_locked_layer_keeps_its_art_and_solo_changes_only_the_stage() {
    blank(5, 1);
    apply_frame("* * *");
    click("layer-add");
    apply_frame(" v   ");
    check("layer-locked", true);
    assert_eq!(layer_list(), ["Layer 2", "Layer 1"]);

    // The frame editor is read-only and refuses edits, drawing, typing and keys are refused,
    // and the art stays.
    assert!(element::<HtmlTextAreaElement>("editor").read_only());
    apply_frame(" w   ");
    assert!(status().contains("Layer 2 is locked"), "{}", status());
    click("discard");
    tool("pencil");
    drag(&[(4, 0)]);
    tool("type");
    cursor_to((2, 0));
    keys(&["x"]);
    click("key-set");
    assert!(status().contains("Layer 2 is locked"), "{}", status());
    assert_eq!(art(), "*v* *");
    // Its name, deletion and merging wait until it is unlocked.
    for id in ["layer-name", "layer-delete", "layer-merge"] {
        assert!(!enabled(id), "#{id}");
    }
    // Timing changes every layer, so it still applies.
    set_value("range-duration", "170");
    click("apply-range-duration");
    let saved = super::Layered::from_json(&save("download-json").await.1).unwrap();
    assert!(saved.layers()[1].locked && !saved.layers()[0].locked);
    assert_eq!(saved.layers()[1].art.frames()[0].duration_ms, 170);
    assert_eq!(saved.layers()[1].art.frames()[0].frame.text(), " v   ");

    // Another layer is not locked.
    let list = element::<HtmlSelectElement>("layer");
    list.set_selected_index(1);
    change_event("layer");
    assert!(!element::<HtmlInputElement>("layer-locked").checked());
    apply_frame("*****");
    assert_eq!(art(), "*v***");

    // Showing only the chosen layer changes the stage, not what is copied or saved.
    check("layer-solo", true);
    assert_eq!(art(), "*****");
    assert_eq!(save("download-text").await.1, "*v***\n");
    list.set_selected_index(0);
    change_event("layer");
    assert_eq!(art(), " v   ");
    check("layer-solo", false);
    assert_eq!(art(), "*v***");
    // Unticking says the stage shows every layer again, not the message from ticking.
    assert_eq!(status(), "Showing every visible layer.");

    check("layer-locked", false);
    click("layer-merge");
}

/// Put the chosen layer in `name`'s group, or none, as typing and leaving the field does.
fn group_as(name: &str) {
    set_value("layer-group", name);
    change_event("layer-group");
}
/// Choose the layer at `row` of the list, the top layer being row 0.
fn choose_row(row: i32) {
    element::<HtmlSelectElement>("layer").set_selected_index(row);
    change_event("layer");
}

#[wasm_bindgen_test]
async fn groups_keep_their_layers_together_and_change_them_in_one_step() {
    blank(4, 1);
    let group_controls = [
        "group-name",
        "group-visible",
        "group-locked",
        "group-solo",
        "group-up",
        "group-down",
        "group-delete",
    ];
    for id in group_controls {
        assert!(!enabled(id), "#{id} without a group");
    }
    // A group holding every layer cannot be deleted; clearing the field leaves it.
    group_as("All");
    assert_eq!(layer_list(), ["All > Layer 1"]);
    assert!(!enabled("group-delete"));
    group_as("");
    assert_eq!(layer_list(), ["Layer 1"]);

    apply_frame("a   ");
    click("layer-add");
    apply_frame(" b  ");
    click("layer-add");
    apply_frame("  c ");
    group_as("Top");
    // A new layer joins the chosen layer's group.
    click("layer-add");
    apply_frame("   d");
    assert_eq!(
        layer_list(),
        ["Top > Layer 4", "Top > Layer 3", "Layer 2", "Layer 1"]
    );
    assert_eq!(art(), "abcd");

    // Layer 1 cannot join Top from below Layer 2, and the field shows its group again.
    choose_row(3);
    group_as("Top");
    assert!(
        status().contains("The layers in group Top must be next to each other"),
        "{}",
        status()
    );
    assert_eq!(element::<HtmlInputElement>("layer-group").value(), "");
    assert_eq!(
        layer_list(),
        ["Top > Layer 4", "Top > Layer 3", "Layer 2", "Layer 1"]
    );
    assert_eq!(art(), "abcd");
    // A layer outside a group moves past the whole group, not into it.
    click("layer-up");
    click("layer-up");
    assert_eq!(
        layer_list(),
        ["Layer 1", "Top > Layer 4", "Top > Layer 3", "Layer 2"]
    );
    click("layer-down");
    assert_eq!(
        layer_list(),
        ["Top > Layer 4", "Top > Layer 3", "Layer 1", "Layer 2"]
    );
    // Inside the group a layer moves; at the group's edge it does not.
    choose_row(1);
    assert!(!enabled("layer-down"), "Layer 3 left its group");
    click("layer-up");
    assert_eq!(
        layer_list(),
        ["Top > Layer 3", "Top > Layer 4", "Layer 1", "Layer 2"]
    );

    // A mixed group shows a dash; ticking shows every layer, unticking hides every layer, and
    // one Undo restores the group.
    check("layer-visible", false);
    let shown = element::<HtmlInputElement>("group-visible");
    assert!(shown.indeterminate() && !shown.checked());
    check("group-visible", true);
    assert!(!shown.indeterminate() && shown.checked());
    assert_eq!(art(), "abcd");
    check("group-visible", false);
    assert_eq!(art(), "ab  ");
    assert_eq!(
        layer_list()[..2],
        ["Top > Layer 3 (hidden)", "Top > Layer 4 (hidden)"]
    );
    click("undo");
    assert_eq!(art(), "abcd");
    assert!(shown.checked());

    // Locking the group blocks deleting it and merging; solo shows only the group on the
    // stage, not in what is saved.
    check("group-locked", true);
    assert!(!enabled("group-delete") && !enabled("layer-merge"));
    check("group-solo", true);
    assert_eq!(art(), "  cd");
    assert_eq!(save("download-text").await.1, "abcd\n");
    check("group-solo", false);
    assert_eq!(art(), "abcd");
    assert_eq!(status(), "Showing every visible layer.");
    check("group-locked", false);

    // Renaming changes every member; a name another group holds is refused.
    set_value("group-name", "Front");
    change_event("group-name");
    assert_eq!(layer_list()[..2], ["Front > Layer 3", "Front > Layer 4"]);
    choose_row(3);
    group_as("Back");
    choose_row(0);
    set_value("group-name", "Back");
    change_event("group-name");
    assert!(
        status().contains("There is already a group named Back"),
        "{}",
        status()
    );
    assert_eq!(element::<HtmlInputElement>("group-name").value(), "Front");
    let saved = super::Layered::from_json(&save("download-json").await.1).unwrap();
    let groups: Vec<Option<&str>> = saved
        .layers()
        .iter()
        .map(|layer| layer.group.as_deref())
        .collect();
    assert_eq!(groups, [Some("Back"), None, Some("Front"), Some("Front")]);

    // The group moves as a block, keeping the chosen layer; deleting it is one undo step.
    click("group-down");
    click("group-down");
    assert_eq!(
        layer_list(),
        [
            "Layer 1",
            "Back > Layer 2",
            "Front > Layer 3",
            "Front > Layer 4"
        ]
    );
    assert_eq!(element::<HtmlInputElement>("layer-name").value(), "Layer 3");
    assert!(!enabled("group-down"));
    click("group-delete");
    assert_eq!(layer_list(), ["Layer 1", "Back > Layer 2"]);
    assert_eq!(art(), "ab  ");
    click("undo");
    assert_eq!(art(), "abcd");
    assert_eq!(layer_list().len(), 4);
}

#[wasm_bindgen_test]
async fn a_lock_is_undone_with_the_art_and_whole_project_changes_still_apply() {
    blank(5, 1);
    apply_frame("* * *");
    click("layer-add");
    apply_frame(" v   ");
    check("layer-locked", true);
    let locked = || element::<HtmlInputElement>("layer-locked").checked();
    // Locking is one step of history, undone and redone with the art.
    click("undo");
    assert!(!locked());
    assert_eq!(art(), "*v* *");
    click("redo");
    assert!(locked());
    assert_eq!(art(), "*v* *");

    // Adding frames changes every layer, the locked one too, keeping its characters.
    let list = element::<HtmlSelectElement>("layer");
    list.set_selected_index(1);
    change_event("layer");
    click("duplicate");
    let saved = super::Layered::from_json(&save("download-json").await.1).unwrap();
    let top = &saved.layers()[1];
    assert!(top.locked);
    let texts: Vec<String> = top.art.frames().iter().map(|f| f.frame.text()).collect();
    assert_eq!(texts, [" v   ", " v   "]);
    click("undo");

    // Opening a file replaces every layer, locked ones too; Undo brings them back, locked.
    assert!(open("plain.txt", "abc").await.contains("File opened"));
    assert_eq!(layer_list(), ["Layer 1"]);
    click("undo");
    assert_eq!(layer_list(), ["Layer 2", "Layer 1"]);
    let saved = super::Layered::from_json(&save("download-json").await.1).unwrap();
    assert!(saved.layers()[1].locked);
    assert_eq!(saved.layers()[1].art.frames().len(), 1);
    assert_eq!(saved.layers()[1].art.frames()[0].frame.text(), " v   ");

    list.set_selected_index(0);
    change_event("layer");
    check("layer-locked", false);
    click("layer-merge");
}

#[wasm_bindgen_test]
async fn a_layered_project_opens_with_its_layers() {
    blank(3, 1);
    let two = r#"{"format":"asciiforge","version":2,"width":3,"height":1,"loop":false,"layers":[{"name":"Back","visible":true},{"name":"Front","visible":false},{"name":"Top","visible":true}],"frames":[{"duration_ms":100,"layers":["abc","XYZ"," - "]}]}"#;
    open("scene.json", two).await;
    assert_eq!(layer_list(), ["Top", "Front (hidden)", "Back"]);
    assert_eq!(art(), "a-c");
    // Opening chooses the bottom layer, so Move down is off.
    assert!(!enabled("layer-down"));
    click("layer-up");
    assert_eq!(layer_list(), ["Top", "Back", "Front (hidden)"]);
    click("layer-delete");
    assert_eq!(layer_list(), ["Top", "Front (hidden)"]);
    assert_eq!(art(), " - ");
    click("layer-merge");
}

/// Every Layers control is a native, focusable form control, so the panel works from the
/// keyboard alone.
#[wasm_bindgen_test]
fn layer_controls_take_keyboard_focus() {
    blank(3, 1);
    let panel = element::<Element>("layers-panel");
    panel.set_attribute("open", "").unwrap();
    click("layer-add");
    for id in [
        "layer",
        "layer-name",
        "layer-visible",
        "layer-add",
        "layer-down",
        "layer-delete",
        "layer-merge",
    ] {
        let control = element::<HtmlElement>(id);
        assert!(
            ["SELECT", "INPUT", "BUTTON"].contains(&control.tag_name().as_str()),
            "#{id}"
        );
        assert!(control.tab_index() >= 0, "#{id}");
        control.focus().unwrap();
        assert_eq!(
            document().active_element().map(|e| e.id()).as_deref(),
            Some(id),
            "#{id}"
        );
    }
    click("layer-merge");
    panel.remove_attribute("open").unwrap();
}

#[wasm_bindgen_test]
async fn converting_a_picture_replaces_every_layer_and_undo_brings_them_back() {
    blank(5, 1);
    apply_frame("ab   ");
    click("layer-add");
    apply_frame("   cd");
    assert_eq!(art(), "ab cd");
    // The picture has the project's size and frame count, yet still replaces both layers.
    convert("P2\n5 1\n255\n0 0 0 255 255\n").await;
    assert_eq!(layer_list(), ["Layer 1"]);
    assert_eq!(art(), "   @@");
    click("undo");
    assert_eq!(layer_list(), ["Layer 2", "Layer 1"]);
    assert_eq!(art(), "ab cd");
    click("layer-merge");
}

async fn saved_layers() -> super::Layered {
    let raw = super::recovery::read_record()
        .await
        .unwrap()
        .as_string()
        .unwrap();
    super::Layered::from_json(raw.split_once('\n').unwrap().1).unwrap()
}

#[wasm_bindgen_test]
async fn typing_undo_and_recovery_keep_every_layer() {
    blank(4, 1);
    recovery_saved_and_idle().await;
    apply_frame("a  b");
    click("layer-add");
    tool("type");
    cursor_to((1, 0));
    // The first key commits; the second takes the grouped typing path.
    keys(&["X", "Y"]);
    assert_eq!(art(), "aXYb");
    wait_for(|| recovery_phase() == "saved").await;
    let saved = saved_layers().await;
    let texts: Vec<String> = saved
        .layers()
        .iter()
        .map(|l| l.art.frames()[0].frame.text())
        .collect();
    assert_eq!(texts, ["a  b", " XY "]);
    click("undo");
    assert_eq!(art(), "a  b");
    click("redo");
    assert_eq!(art(), "aXYb");
    wait_for(|| recovery_phase() == "saved").await;
    let before = save("download-json").await.1;
    check("recovery-enabled", false);
    click("layer-merge");
    click("generate");
    assert_eq!(art(), "    ");
    click("restore-recovery");
    recovery_settled().await;
    assert_eq!(layer_list(), ["Layer 2", "Layer 1"]);
    assert_eq!(save("download-json").await.1, before);
    check("recovery-enabled", false);
    recovery_settled().await;
    click("layer-merge");
}

/// Key the chosen property at the selected frame.
fn set_key(property: &str, value: &str, easing: &str) {
    element::<HtmlSelectElement>("key-property").set_value(property);
    set_value("key-value", value);
    element::<HtmlSelectElement>("key-easing").set_value(easing);
    click("key-set");
}
fn key_list() -> Vec<String> {
    let options = element::<HtmlSelectElement>("key-list").children();
    (0..options.length())
        .map(|i| options.item(i).unwrap().text_content().unwrap())
        .collect()
}

#[wasm_bindgen_test]
async fn keyframes_move_a_layer_draw_where_it_sits_and_save_as_version_3() {
    blank(5, 1);
    apply_frame("v    ");
    for _ in 0..3 {
        click("duplicate");
    }
    assert_eq!(frame_count(), "Frame 4 / 4");
    assert!(!enabled("key-remove") && !enabled("key-list"));
    seek_frame(0);
    set_key("x", "0", "linear");
    assert_eq!(status(), "Position across 0 keyed at frame 1.");
    seek_frame(3);
    set_key("x", "3", "linear");
    assert_eq!(art(), "   v ");
    seek_frame(1);
    assert_eq!(art(), " v   ");
    assert_eq!(
        key_list(),
        [
            "Frame 1: Position across 0, linear",
            "Frame 4: Position across 3, linear"
        ]
    );

    // Choosing a key goes to its frame and fills the fields.
    let list = element::<HtmlSelectElement>("key-list");
    list.set_selected_index(1);
    change_event("key-list");
    assert_eq!(frame_count(), "Frame 4 / 4");
    assert_eq!(element::<HtmlInputElement>("key-value").value(), "3");
    // Choosing a property fills in its value at this frame.
    element::<HtmlSelectElement>("key-property").set_value("scale_x");
    change_event("key-property");
    assert_eq!(element::<HtmlInputElement>("key-value").value(), "100");
    // Remove key removes the chosen property's key, so it waits for one here.
    assert!(!enabled("key-remove"));
    element::<HtmlSelectElement>("key-property").set_value("x");
    change_event("key-property");
    assert!(enabled("key-remove"));

    // A drawing tool shows the layer where its characters sit, so the pencil lands under the
    // pointer; Select text shows it moved again.
    tool("pencil");
    assert_eq!(art(), "v    ");
    set_value("brush", "o");
    drag(&[(4, 0)]);
    assert_eq!(art(), "v   o");
    tool("select-text");
    assert_eq!(art(), "   v ");

    let (_, json) = save("download-json").await;
    let saved: serde_json::Value = serde_json::from_str(&json).unwrap();
    assert_eq!(saved["version"], 3);
    assert_eq!(saved["layers"][0]["motion"]["x"][1]["value"], 3.0);
    assert_eq!(save("download-text").await.1, "   v \n");

    // Removing a key is one undo step.
    click("key-remove");
    assert_eq!(art(), "v   o");
    assert_eq!(key_list(), ["Frame 1: Position across 0, linear"]);
    assert!(!enabled("key-remove"));
    click("undo");
    assert_eq!(art(), "   v ");
    seek_frame(2);
    assert!(!enabled("key-remove"));

    // Keys move with their frames: deleting the first frame takes its key with it.
    seek_frame(0);
    click("delete-frame");
    assert_eq!(key_list(), ["Frame 3: Position across 3, linear"]);
    click("undo");
    assert_eq!(key_list().len(), 2);
}

#[wasm_bindgen_test]
fn custom_easing_curves_are_drawn_and_checked() {
    blank(4, 1);
    element::<HtmlSelectElement>("key-property").set_value("x");
    element::<HtmlSelectElement>("key-easing").set_value("linear");
    input_event("key-x1", "0.25");
    let fields = element::<Element>("key-curve-fields");
    assert!(fields.has_attribute("hidden"));
    let graph = || element::<Element>("key-curve").text_content().unwrap();
    let linear = graph();
    assert_eq!(linear.lines().count(), 9);
    assert!(
        linear.contains('*')
            && linear
                .bytes()
                .all(|b| b == b'\n' || (32..=126).contains(&b))
    );
    element::<HtmlSelectElement>("key-easing").set_value("custom");
    input_event("key-y1", "1.4");
    assert!(!fields.has_attribute("hidden"));
    assert_ne!(graph(), linear);
    input_event("key-x2", "2");
    assert!(graph().contains("x1 and x2 from 0 to 1"), "{}", graph());
    set_value("key-value", "1");
    click("key-set");
    assert!(status().contains("x1 and x2 from 0 to 1"), "{}", status());
    input_event("key-x2", "0.25");
    click("key-set");
    assert_eq!(key_list(), ["Frame 1: Position across 1, custom curve"]);
    // Choosing the key puts its curve back in the fields.
    element::<HtmlSelectElement>("key-easing").set_value("linear");
    set_value("key-y1", "0");
    let list = element::<HtmlSelectElement>("key-list");
    list.set_selected_index(0);
    change_event("key-list");
    assert_eq!(element::<HtmlSelectElement>("key-easing").value(), "custom");
    assert_eq!(element::<HtmlInputElement>("key-y1").value(), "1.4");
    set_value("key-value", "9999");
    click("key-set");
    assert!(status().contains("from -1024 to 1024"), "{}", status());
}

#[wasm_bindgen_test]
fn live_bridge_targets_layers_frames_batches_dry_runs_and_generations() {
    use serde_json::json;

    let live = |request: serde_json::Value| -> super::Result<serde_json::Value> {
        super::state(|app| super::live::handle(app, &request))
    };

    // 1x1 resize via live_write updates dimensions and DOM width/height inputs.
    blank(4, 2);
    let r1 = live(json!({"id": 1, "op": "read"})).unwrap()["result"].clone();
    let res = live(json!({
        "id": 2, "op": "write",
        "revision": r1["revision"],
        "expected_sha256": r1["sha256"],
        "text": "12345\n67890\nabcde"
    }))
    .unwrap();
    assert!(res["result"]["revision"].is_string());
    assert_eq!(element::<HtmlInputElement>("width").value(), "5");
    assert_eq!(element::<HtmlInputElement>("height").value(), "3");
    assert_eq!(grid_size(), (5, 3));

    // Set up 2 frames x 2 layers; active = 1, shown = 1; Layer 0 has motion key.
    click("add-frame");
    seek_frame(0);
    apply_frame(".....\n.....\n.....");
    click("layer-add");
    apply_frame("  *  \n     \n     ");
    set_key("x", "2", "linear");
    seek_frame(1);

    let gen_before_dirty = super::state(|app| Ok(app.project_generation)).unwrap();
    // Unapplied draft edits block committing writes, but dry_run still succeeds without touching history.
    input_event("editor", "draft");
    let non_active =
        live(json!({"id": 3, "op": "read", "layer": 0, "frame": 0})).unwrap()["result"].clone();
    let active_f1 = live(json!({"id": 4, "op": "read"})).unwrap()["result"].clone();
    assert_eq!(non_active["layer"], 0);
    assert_eq!(non_active["frame"], 0);
    assert_eq!(non_active["active"], 1);
    assert_eq!(non_active["shown"], 1);
    assert_eq!(non_active["layers"].as_array().unwrap().len(), 2);

    let comp =
        live(json!({"id": 5, "op": "read", "composite": true, "frame": 0})).unwrap()["result"]
            .clone();
    assert_eq!(comp["composite"], true);
    assert!(comp.get("revision").is_none());
    assert!(comp.get("sha256").is_none());
    assert_eq!(comp["text"], "....*\n.....\n.....");

    let dry = live(json!({
        "id": 6, "op": "write",
        "layer": 0, "frame": 0,
        "revision": non_active["revision"],
        "text": "Hi", "x": 1, "y": 1, "dry_run": true
    }))
    .unwrap();
    assert_eq!(dry["result"]["dry_run"], true);
    assert_eq!(dry["result"]["changed"], 2);
    assert_eq!(
        super::state(|app| Ok(app.project_generation)).unwrap(),
        gen_before_dirty
    );

    let blocked = live(json!({
        "id": 7, "op": "write",
        "layer": 0, "frame": 0,
        "revision": non_active["revision"],
        "text": "Hi", "x": 1, "y": 1
    }));
    assert!(blocked.unwrap_err().contains("Apply or discard"));
    click("discard");

    // Batch rollback on stale second write leaves layer 0 frame 0 untouched.
    let rollback = live(json!({
        "id": 8, "op": "batch",
        "writes": [
            {"layer": 0, "frame": 0, "revision": non_active["revision"], "text": "AA", "x": 0, "y": 0},
            {"layer": 1, "frame": 1, "revision": "stale", "text": "BB", "x": 0, "y": 0},
        ]
    }))
    .unwrap();
    assert!(rollback["error"].as_str().unwrap().starts_with("Write 2:"));
    let check_00 =
        live(json!({"id": 9, "op": "read", "layer": 0, "frame": 0})).unwrap()["result"].clone();
    assert_eq!(check_00["text"], non_active["text"]);

    // Committing batch across non-active (0,0) and active (1,1) is one undo step and advances generation.
    let gen_pre_batch = super::state(|app| Ok(app.project_generation)).unwrap();
    let ok = live(json!({
        "id": 10, "op": "batch",
        "writes": [
            {"layer": 0, "frame": 0, "revision": non_active["revision"], "expected_sha256": non_active["sha256"], "text": "AA", "x": 0, "y": 0},
            {"revision": active_f1["revision"], "text": "ZZ", "x": 0, "y": 0},
        ]
    }))
    .unwrap();
    let revs = ok["result"]["revisions"].as_array().unwrap();
    assert_eq!(revs.len(), 2);
    let gen_post_batch = super::state(|app| Ok(app.project_generation)).unwrap();
    assert_ne!(gen_post_batch, gen_pre_batch);

    // One undo reverts both (0,0) and (1,1) and advances generation again (never restoring gen_pre_batch).
    click("undo");
    let gen_post_undo = super::state(|app| Ok(app.project_generation)).unwrap();
    assert_ne!(gen_post_undo, gen_pre_batch);
    assert_ne!(gen_post_undo, gen_post_batch);
    let after_undo_00 =
        live(json!({"id": 11, "op": "read", "layer": 0, "frame": 0})).unwrap()["result"].clone();
    assert_eq!(after_undo_00["text"], non_active["text"]);
    // Old revision from before the batch is still refused after undo restored identical text!
    let stale_after_undo = live(json!({
        "id": 12, "op": "write",
        "layer": 0, "frame": 0,
        "revision": non_active["revision"],
        "text": "XX", "x": 0, "y": 0
    }))
    .unwrap();
    assert!(stale_after_undo["error"].is_string());

    // Redo restores both writes and advances generation again.
    click("redo");
    let gen_post_redo = super::state(|app| Ok(app.project_generation)).unwrap();
    assert_ne!(gen_post_redo, gen_post_undo);
    assert_ne!(gen_post_redo, gen_post_batch);
    let after_redo_00 =
        live(json!({"id": 13, "op": "read", "layer": 0, "frame": 0})).unwrap()["result"].clone();
    assert!(after_redo_00["text"].as_str().unwrap().starts_with("AA"));
}

#[wasm_bindgen_test]
fn typing_continuation_advances_project_generation_and_invalidates_reads() {
    use serde_json::json;

    let live = |request: serde_json::Value| -> super::Result<serde_json::Value> {
        super::state(|app| super::live::handle(app, &request))
    };

    blank(4, 1);
    click("add-frame");
    seek_frame(0);
    tool("type");
    cursor_to((0, 0));
    keys(&["a"]);
    assert_eq!(art(), "a   ");
    let gen_after_first = super::state(|app| Ok(app.project_generation)).unwrap();
    let read_f0 = live(json!({"id": 1, "op": "read", "frame": 0})).unwrap()["result"].clone();
    let read_f1 = live(json!({"id": 2, "op": "read", "frame": 1})).unwrap()["result"].clone();

    // Continuation key (`b`) mutates in place; project_generation must still advance.
    keys(&["b"]);
    assert_eq!(art(), "ab  ");
    let gen_after_second = super::state(|app| Ok(app.project_generation)).unwrap();
    assert_ne!(gen_after_second, gen_after_first);
    let stale_f1 = live(json!({
        "id": 3, "op": "write",
        "frame": 1, "revision": read_f1["revision"], "text": "zzzz"
    }))
    .unwrap();
    assert!(stale_f1["error"].is_string(), "{stale_f1}");

    // Backspace restores identical bytes, yet pre-edit revision must stay refused.
    keys(&["Backspace"]);
    assert_eq!(art(), "a   ");
    let gen_after_backspace = super::state(|app| Ok(app.project_generation)).unwrap();
    assert_ne!(gen_after_backspace, gen_after_second);
    let stale_f0 = live(json!({
        "id": 4, "op": "write",
        "frame": 0, "revision": read_f0["revision"],
        "expected_sha256": read_f0["sha256"],
        "text": "xxxx"
    }))
    .unwrap();
    assert!(stale_f0["error"].is_string(), "{stale_f0}");

    // Undo still reverts the typing run in one step and advances generation.
    click("undo");
    assert_eq!(art(), "    ");
    assert_ne!(
        super::state(|app| Ok(app.project_generation)).unwrap(),
        gen_after_backspace
    );
}

#[wasm_bindgen_test]
async fn element_ids_belong_to_their_project_and_an_old_file_keeps_its_version() {
    use serde_json::{Value, json};

    let live = |request: Value| -> Value {
        super::state(|app| super::live::handle(app, &request)).unwrap()["result"].clone()
    };
    let add = json!({"id": 1, "op": "element_add", "kind": "text", "x": 0, "y": 0, "text": "A"});
    let old =
        |text: &str| super::Animation::still(super::Frame::from_text(text).unwrap()).to_json();
    blank(4, 2);
    open("first.json", old("....\n....")).await;
    assert_eq!(live(add.clone())["element"], "e1");
    // Undoing an add does not give its id out again in the same project.
    click("undo");
    assert_eq!(live(add.clone())["element"], "e2");
    // Another project opened in the same page has its own ids, and saves as it was opened.
    open("old.json", old("ab\ncd")).await;
    let saved: Value = serde_json::from_str(&save("download-json").await.1).unwrap();
    assert_eq!(saved["version"], 1);
    assert_eq!(live(add.clone())["element"], "e1");
    let saved: Value = serde_json::from_str(&save("download-json").await.1).unwrap();
    assert_eq!(
        (saved["version"].clone(), saved["next_element"].clone()),
        (json!(4), json!(2))
    );
    // Undoing back into the first project resumes its ids.
    click("undo");
    click("undo");
    assert_eq!(live(add)["element"], "e3");
}

#[path = "../../tests/common/tdf.rs"]
mod tdf_fixture;

async fn choose_font(name: &str, bytes: &[u8]) -> String {
    choose("font-file", name, bytes);
    change_event("font-file");
    for _ in 0..500 {
        if enabled("generate") {
            return status();
        }
        sleep(10).await;
    }
    panic!("{name} is still loading: {}", status());
}

fn sample_tdf_fonts() -> (Vec<u8>, Vec<u8>) {
    let first = tdf_fixture::font(
        1,
        1,
        "Blocky",
        &[
            (b'H', 3, 2, b"\xdb \xdb\r\xdb\xdc\xdb"),
            (b'I', 1, 2, b"\xdb\r\xdb"),
        ],
    );
    let second = tdf_fixture::font(
        1,
        1,
        "Dots",
        &[
            (b'H', 3, 2, b"\xb0 \xb0\r\xb0\xb0\xb0"),
            (b'I', 1, 2, b"\xb0\r\xb0"),
        ],
    );
    (first, second)
}

fn enter_letters_mode(message: &str) {
    blank(12, 4);
    let mode = element::<HtmlSelectElement>("mode");
    mode.set_value("letters");
    change_event("mode");
    element::<HtmlTextAreaElement>("message").set_value(message);
}

#[wasm_bindgen_test]
async fn uploading_single_and_broken_thedraw_tdf_fonts() {
    enter_letters_mode("HI");
    let (first, _) = sample_tdf_fonts();
    let single = tdf_fixture::file(&[first]);
    let msg = choose_font("blocky.tdf", &single).await;
    assert!(msg.contains("TheDraw font loaded"), "{msg}");
    assert!(element::<Element>("tdf-fields").has_attribute("hidden"));
    assert_eq!(element::<HtmlSelectElement>("font").value(), "custom");
    click("generate");
    let single_art = art();
    assert!(single_art.contains("# #") && single_art.contains("#_#"));

    let mut broken = tdf_fixture::MAGIC.to_vec();
    broken.extend([0x55, 0xaa, 0x00, 0xff]);
    let err = choose_font("broken.tdf", &broken).await;
    assert!(err.starts_with("Error:"), "{err}");
    let err = choose_font("invalid.flf", &[0xff]).await;
    assert!(err.contains("UTF-8"), "{err}");
    click("generate");
    assert_eq!(art(), single_art);
    blank(4, 1);
}

#[wasm_bindgen_test]
async fn uploading_multi_font_thedraw_tdf_bundle_and_clearing_on_flf() {
    enter_letters_mode("HI");
    let (first, second) = sample_tdf_fonts();
    let single = tdf_fixture::file(std::slice::from_ref(&first));
    let bundle = tdf_fixture::file(&[first, second]);
    let msg = choose_font("bundle.tdf", &bundle).await;
    assert!(msg.contains("2 fonts"), "{msg}");
    assert!(!element::<Element>("tdf-fields").has_attribute("hidden"));
    let picker = element::<HtmlSelectElement>("tdf-font");
    assert_eq!(picker.length(), 2);
    assert_eq!(picker.value(), "0");
    assert_eq!(picker.text_content().as_deref(), Some("1: Blocky2: Dots"));
    click("generate");
    let first_art = art();
    assert!(first_art.contains("# #") && first_art.contains("#_#"));

    picker.set_value("1");
    change_event("tdf-font");
    click("generate");
    let second_art = art();
    assert!(second_art.contains(". .") && second_art.contains("..."));
    assert_ne!(first_art, second_art);

    let flf = crate::thedraw::parse(&single).unwrap()[0].to_flf();
    let msg = choose_font("converted.flf", flf.as_bytes()).await;
    assert!(msg.contains("Font loaded"), "{msg}");
    assert!(element::<Element>("tdf-fields").has_attribute("hidden"));
    assert_eq!(picker.length(), 0);
    click("generate");
    assert_eq!(art(), first_art);
    blank(4, 1);
}

#[wasm_bindgen_test]
async fn unnamed_thedraw_font_has_a_number_and_can_be_selected() {
    enter_letters_mode("H");
    let (first, _) = sample_tdf_fonts();
    let unnamed = tdf_fixture::font(1, 1, "", &[(b'H', 3, 1, b"HI!")]);
    let bundle = tdf_fixture::file(&[first, unnamed]);
    let msg = choose_font("unnamed.tdf", &bundle).await;
    assert!(msg.contains("2 fonts"), "{msg}");
    let picker = element::<HtmlSelectElement>("tdf-font");
    assert_eq!(picker.text_content().as_deref(), Some("1: BlockyFont 2"));
    picker.set_value("1");
    change_event("tdf-font");
    click("generate");
    assert!(art().contains("HI!"));
    blank(4, 1);
}
