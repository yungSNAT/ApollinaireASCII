// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid flowcharts laid out in ranks of boxes joined by arrows; see [`flowchart`].

use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, MAX_LINKS, MAX_NODES, layout_fitted, parse_direction,
};
use crate::{Frame, MAX_HEIGHT, MAX_INPUT_BYTES, MAX_WIDTH, Result};
use std::collections::HashMap;

/// Lay out a Mermaid flowchart as boxes and arrows in printable ASCII.
///
/// The source starts with `flowchart` or `graph` and an optional direction: `TD` or `TB`
/// (top down, the default), `BT`, `LR` or `RL`. It may sit inside one Markdown code block
/// fenced with ```` ``` ```` or `~~~`. Statements end at a line end or `;`; lines starting `%%`
/// are comments.
///
/// - A node is a name of ASCII letters, digits and `_`, optionally with its text in a shape:
///   `[..]`, `(..)`, `{..}`, `((..))`, `(((..)))`, `([..])`, `[[..]]`, `[(..)]`, `{{..}}`,
///   `>..]`, `[/../]` and the like. Text may be double-quoted and breaks at `<br>`, `<br/>`,
///   `<br />` or `</br>`. Every shape is drawn as the same box, a decision included; a node's
///   text defaults to its name, and a later shape replaces it.
/// - Links: `-->`, `---`, `<-->`, dotted `-.->` and `-.-`, thick `==>` and `===`, drawn alike;
///   each extra `-`, `.` or `=` asks for one more rank. Text on a link, written
///   `-->|text|` or `-- text -->` (optionally double-quoted, with `<br>` line breaks), takes a
///   rank of its own between its ends.
/// - Entity codes in text: `#59;` for `;`, `#quot;` for `"`, and any decimal code or HTML name
///   for a printable ASCII character. Text Mermaid 12.3.0 draws as something else is refused:
///   an icon such as `fa:fa-user`, maths between 2 `$$`, a hexadecimal code such as `#x3B;`
///   (shown as `&x3B;`), a decimal code naming no character (shown as U+FFFD), and the `;` a
///   `style` or `classDef` rewrite drops (the line's last, on a line holding `style` or
///   `classDef`, then a `:` with no space before a `#` that has a `;` after it).
/// - Chains (`A --> B --> C`) and groups (`A & B --> C`, linking every pair), with a space on
///   each side of each `&`, as Mermaid requires.
/// - `classDef`, `class`, `style` and `linkStyle` statements and `:::class` suffixes are
///   skipped: the output has no colour.
///
/// - Node metadata straight after a node's name or shape, `A@{ shape: cyl, label: Text }`, as
///   Mermaid 12.3.0 reads it: keys `shape` (any shape name or alias Mermaid documents that it
///   draws with its text, or `doublecircle`, drawn as the same box) and `label` (the node's
///   text), each at most once, with values plain (starting with an ASCII letter, with no `: `,
///   `:` at the end, ` #` other than an entity code, or any of `[]{}^'"`) or quoted with no
///   quote of either kind or `\` inside, and no `^` in single quotes. A label holding any of
///   ``*_`~\<>&[]@``, `://`, `www.`, `:fa-` or `$$`, which Mermaid draws as Markdown, an icon or
///   maths, `#x` in any case, which may start a hexadecimal entity code, or a decimal code
///   naming no character, which Mermaid draws as U+FFFD, is refused, as are other keys, a value
///   YAML reads as a number, null or boolean, metadata after a `:::class`, metadata not closed
///   on its line and metadata on a line holding `style` or `classDef`, then a `:` with no
///   space before a `#` that has a `;` after it, where Mermaid may leave an entity code as
///   written.
/// - A node named twice in one `&` group, and a node name of the form `L_<from>_<to>_<n>`,
///   which Mermaid reads as a link's name, are refused.
///
/// Subgraphs, `click`, `direction`, a link with an
/// arrowhead at its start only (`A <-- B`), circle and cross link ends, Markdown strings, a link
/// from a node to itself and any other syntax are refused with their line number, as is a byte
/// outside printable ASCII. Where links cross, the vertical line is kept, so `+` marks only a
/// link's own bends and where it meets a box. At most 1,024 nodes, 4,096 links and 131,072
/// characters of link text, counted for each link it labels, and the drawing must fit 512
/// columns by 256 rows.
///
/// ```
/// use apollinaire_ascii::diagram::flowchart;
/// let chart = flowchart("flowchart TD\n  A[Start] -->|yes| B[Done]")?;
/// assert_eq!(
///     chart.text(),
///     "+-------+\n| Start |\n+---+---+\n    |    \n   yes   \n    v    \n +------+\n | Done |\n +------+"
/// );
/// # Ok::<(), String>(())
/// ```
pub fn flowchart(source: &str) -> Result<Frame> {
    flowchart_fitted(source, None)
}

pub(super) fn flowchart_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The flowchart exceeds the 16 MiB input limit".into());
    }
    layout_fitted(&parse(source)?, max_width)
}

// ---- Parsing ----

struct Cursor<'a> {
    line: &'a str,
    at: usize,
    number: usize,
    /// The line's `;`s that [`dropped`] finds, found once a line.
    dropped: Vec<usize>,
}
impl Cursor<'_> {
    fn rest(&self) -> &str {
        &self.line[self.at..]
    }
    fn peek(&self) -> Option<u8> {
        self.line.as_bytes().get(self.at).copied()
    }
    fn skip_spaces(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t')) {
            self.at += 1;
        }
    }
    fn eat(&mut self, token: &str) -> bool {
        let found = self.rest().starts_with(token);
        if found {
            self.at += token.len();
        }
        found
    }
    /// The run of `byte` at the cursor, consumed.
    fn run(&mut self, byte: u8) -> usize {
        let count = self.rest().bytes().take_while(|b| *b == byte).count();
        self.at += count;
        count
    }
    fn name(&self) -> &str {
        let rest = self.rest();
        &rest[..rest
            .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
            .unwrap_or(rest.len())]
    }
    fn error(&self, message: &str) -> String {
        format!("Line {}: {message}", self.number)
    }
}

/// Node shapes, as opening and closing marks; longer openings come first.
const SHAPES: &[(&str, &[&str])] = &[
    ("(((", &[")))"]),
    ("((", &["))"]),
    ("([", &["])"]),
    ("[[", &["]]"]),
    ("[(", &[")]"]),
    ("{{", &["}}"]),
    ("[/", &["/]", "\\]"]),
    ("[\\", &["\\]", "/]"]),
    ("[", &["]"]),
    ("(", &[")"]),
    ("{", &["}"]),
    (">", &["]"]),
];

/// Characters of link text in a chart: a canvas full, as each link draws its own copy.
const MAX_LINK_TEXT: usize = MAX_WIDTH * MAX_HEIGHT;

#[derive(Default)]
struct Parser {
    ids: HashMap<String, usize>,
    labels: Vec<Vec<String>>,
    links: Vec<Edge>,
    /// Characters of text over all the links.
    link_text: usize,
}

fn parse(source: &str) -> Result<Graph> {
    let mut reader = Reader::default();
    super::mermaid_lines(source, |number, text| reader.statement(number, text))?;
    reader.finish()
}

/// Statements in order: the header, then the nodes and links.
#[derive(Default)]
struct Reader {
    flow: Option<Flow>,
    parser: Parser,
}

impl Reader {
    fn statement(&mut self, number: usize, line: &str) -> Result<()> {
        if line.trim().is_empty() || line.trim_start().starts_with("%%") {
            return Ok(());
        }
        let line = match self.flow {
            Some(_) => line,
            None => {
                let (header, after) = line.split_once(';').unwrap_or((line, ""));
                self.flow = Some(direction(number, header)?);
                after
            }
        };
        self.parser.line(&mut Cursor {
            line,
            at: 0,
            number,
            dropped: dropped(line),
        })
    }
    fn finish(self) -> Result<Graph> {
        let flow = self
            .flow
            .ok_or("A flowchart starts with flowchart or graph")?;
        if self.parser.labels.is_empty() {
            return Err("A flowchart needs at least one node".into());
        }
        Ok(Graph {
            kind: "flowchart",
            flow,
            nodes: self
                .parser
                .labels
                .into_iter()
                .map(|lines| BoxNode {
                    sections: vec![lines],
                    self_loop: None,
                    body: Vec::new(),
                })
                .collect(),
            links: self.parser.links,
        })
    }
}

/// The direction in a header line such as `flowchart LR`.
fn direction(number: usize, header: &str) -> Result<Flow> {
    match header.split_whitespace().take(3).collect::<Vec<_>>()[..] {
        ["flowchart" | "graph"] => Ok(Flow::Down),
        ["flowchart" | "graph", dir] => parse_direction(number, dir),
        _ => Err(format!(
            "Line {number}: a flowchart starts with flowchart or graph and a direction"
        )),
    }
}

impl Parser {
    fn line(&mut self, c: &mut Cursor) -> Result<()> {
        loop {
            c.skip_spaces();
            match c.peek() {
                None => return Ok(()),
                Some(b';') => {
                    c.at += 1;
                    if c.dropped.contains(&(c.at - 1))
                        && !c
                            .rest()
                            .trim_matches(|ch: char| ch.is_whitespace() || ch == ';')
                            .is_empty()
                    {
                        return Err(c.error(
                            "Mermaid's style or classDef rewrite drops this ;, joining the statements either side; put the next statement on its own line",
                        ));
                    }
                    continue;
                }
                _ => {}
            }
            let start = c.at;
            let word = c.name();
            let keyword = matches!(
                c.line.as_bytes().get(c.at + word.len()),
                None | Some(b' ' | b'\t')
            );
            match word {
                // Colour and styling have nothing to draw in ASCII: skip to the statement's end.
                "classDef" | "class" | "style" | "linkStyle" if keyword => {
                    c.at += c.rest().find(';').unwrap_or(c.rest().len());
                }
                "subgraph" | "end" | "click" | "direction" if keyword => {
                    return Err(c.error(&format!("{word} is not supported")));
                }
                _ => self.chain(c)?,
            }
            // A statement that read nothing would be read again for ever.
            debug_assert_ne!(c.at, start);
        }
    }
    fn chain(&mut self, c: &mut Cursor) -> Result<()> {
        let mut sources = self.group(c)?;
        loop {
            c.skip_spaces();
            if matches!(c.peek(), None | Some(b';')) {
                return Ok(());
            }
            let (text, head, tail, length) = link(c)?;
            let characters: usize = text.iter().map(String::len).sum();
            c.skip_spaces();
            let targets = self.group(c)?;
            for &from in &sources {
                for &to in &targets {
                    if from == to {
                        return Err(c.error("a link from a node to itself is not drawn"));
                    }
                    if self.links.len() == MAX_LINKS {
                        return Err(format!("A flowchart has at most {MAX_LINKS} links"));
                    }
                    self.link_text += characters;
                    if self.link_text > MAX_LINK_TEXT {
                        return Err(c.error(&format!(
                            "a flowchart's link text holds at most {MAX_LINK_TEXT} characters, counted for each link it labels"
                        )));
                    }
                    self.links.push(Edge {
                        from,
                        to,
                        text: text.clone(),
                        head: head.then_some(EndMark::Arrow),
                        tail: tail.then_some(EndMark::Arrow),
                        dotted: false,
                        length,
                    });
                }
            }
            sources = targets;
        }
    }
    fn group(&mut self, c: &mut Cursor) -> Result<Vec<usize>> {
        let mut nodes = vec![self.node(c)?];
        loop {
            let before = c.at;
            c.skip_spaces();
            if !c.eat("&") {
                return Ok(nodes);
            }
            let spaced = c.at - 1 > before;
            c.skip_spaces();
            if !spaced || c.line.as_bytes()[c.at - 1] == b'&' {
                return Err(c.error("an & is read only with a space on each side"));
            }
            let node = self.node(c)?;
            if nodes.contains(&node) {
                return Err(c.error("a node named twice in one group is not read"));
            }
            nodes.push(node);
        }
    }
    fn node(&mut self, c: &mut Cursor) -> Result<usize> {
        let name = c.name().to_string();
        if name.is_empty() {
            return Err(c.error(&format!("expected a node name at column {}", c.at + 1)));
        }
        // Mermaid names an unnamed link `L_<from>_<to>_<n>` and reads a node of that name as
        // the link's settings, not as a node.
        let link_name = name
            .strip_prefix("L_")
            .and_then(|rest| rest.rsplit_once('_'))
            .is_some_and(|(ends, n)| {
                ends.contains('_') && !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit())
            });
        if link_name {
            return Err(c.error(&format!("the node name {name} can be a link's name")));
        }
        c.at += name.len();
        let index = match self.ids.get(&name) {
            Some(&index) => index,
            None if self.labels.len() == MAX_NODES => {
                return Err(format!("A flowchart has at most {MAX_NODES} nodes"));
            }
            None => {
                self.ids.insert(name.clone(), self.labels.len());
                self.labels.push(vec![name]);
                self.labels.len() - 1
            }
        };
        if let Some((open, closes)) = SHAPES.iter().find(|(open, _)| c.rest().starts_with(open)) {
            let column = c.at + 1;
            c.at += open.len();
            self.labels[index] = text(c, closes, column)?;
        }
        if c.rest().starts_with("@{") {
            if let Some(label) = metadata(c)? {
                self.labels[index] = vec![label];
            }
        } else if c.eat(":::") {
            c.at += c
                .rest()
                .bytes()
                .take_while(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
                .count();
            if c.rest().starts_with("@{") {
                return Err(c.error("node metadata after a class is not read"));
            }
        }
        Ok(index)
    }
}

/// Mermaid 12.3.0's shape names and aliases for a shape drawn with its text, each drawn here
/// as the same box.
const DRAWN_SHAPES: &[&str] = &[
    "rect",
    "proc",
    "process",
    "rectangle",
    "rounded",
    "event",
    "stadium",
    "terminal",
    "pill",
    "fr-rect",
    "subprocess",
    "subproc",
    "framed-rectangle",
    "subroutine",
    "cyl",
    "db",
    "database",
    "cylinder",
    "datastore",
    "data-store",
    "folder",
    "directory",
    "bucket",
    "console",
    "browser",
    "person",
    "circle",
    "circ",
    "bang",
    "cloud",
    "diam",
    "decision",
    "diamond",
    "question",
    "hex",
    "hexagon",
    "prepare",
    "lean-r",
    "lean-right",
    "in-out",
    "lean-l",
    "lean-left",
    "out-in",
    "trap-b",
    "priority",
    "trapezoid-bottom",
    "trapezoid",
    "trap-t",
    "manual",
    "trapezoid-top",
    "inv-trapezoid",
    "dbl-circ",
    "double-circle",
    "doublecircle",
    "text",
    "notch-rect",
    "card",
    "notched-rectangle",
    "lin-rect",
    "lined-rectangle",
    "lined-process",
    "lin-proc",
    "shaded-process",
    "brace",
    "comment",
    "brace-l",
    "brace-r",
    "braces",
    "doc",
    "document",
    "delay",
    "half-rounded-rectangle",
    "h-cyl",
    "das",
    "horizontal-cylinder",
    "lin-cyl",
    "disk",
    "lined-cylinder",
    "curv-trap",
    "curved-trapezoid",
    "display",
    "div-rect",
    "div-proc",
    "divided-rectangle",
    "divided-process",
    "tri",
    "extract",
    "triangle",
    "win-pane",
    "internal-storage",
    "window-pane",
    "notch-pent",
    "loop-limit",
    "notched-pentagon",
    "flip-tri",
    "manual-file",
    "flipped-triangle",
    "sl-rect",
    "manual-input",
    "sloped-rectangle",
    "docs",
    "documents",
    "st-doc",
    "stacked-document",
    "st-rect",
    "procs",
    "processes",
    "stacked-rectangle",
    "bow-rect",
    "stored-data",
    "bow-tie-rectangle",
    "tag-doc",
    "tagged-document",
    "tag-rect",
    "tagged-rectangle",
    "tag-proc",
    "tagged-process",
    "flag",
    "paper-tape",
    "odd",
    "lin-doc",
    "lined-document",
];

/// Mermaid 12.3.0's shapes drawn without their text, so not drawn here.
const TEXTLESS_SHAPES: &[&str] = &[
    "f-circ",
    "junction",
    "filled-circle",
    "fork",
    "join",
    "bolt",
    "com-link",
    "lightning-bolt",
    "cross-circ",
    "summary",
    "crossed-circle",
    "sm-circ",
    "start",
    "small-circle",
    "fr-circ",
    "stop",
    "framed-circle",
    "hourglass",
    "collate",
];

/// Node metadata such as `@{ shape: rect, label: Text }` at the cursor, consumed: the label, if
/// any. Mermaid reads it as a YAML flow mapping, closed at the first `}` outside double quotes,
/// and draws its label as Markdown; only the forms below are proven to read the same here.
fn metadata(c: &mut Cursor) -> Result<Option<String>> {
    let column = c.at + 1;
    let fault =
        |c: &Cursor, what: &str| c.error(&format!("node metadata at column {column} {what}"));
    let line = c.line;
    let start = c.at + 2;
    let mut quoted = false;
    let end = line[start..]
        .bytes()
        .position(|b| {
            quoted ^= b == b'"';
            b == b'}' && !quoted
        })
        .ok_or_else(|| {
            c.error(&format!(
                "the node metadata at column {column} is not closed"
            ))
        })?;
    let body = &line[start..start + end];
    if body.contains('\t') {
        return Err(c.error("text holds a tab"));
    }
    let mut seen: Vec<&str> = Vec::new();
    let mut label = None;
    for entry in entries(body) {
        let entry = entry.trim_matches(' ');
        if entry.is_empty() {
            if body.trim_matches(' ').is_empty() {
                break;
            }
            return Err(fault(c, "holds an empty entry"));
        }
        let (key, value) = entry
            .split_once(':')
            .filter(|(key, value)| {
                let key = key.trim_end_matches(' ');
                !key.is_empty()
                    && key.bytes().all(|b| b.is_ascii_alphabetic())
                    && (value.is_empty() || value.starts_with(' '))
            })
            .ok_or_else(|| fault(c, "is not key: value"))?;
        let key = key.trim_end_matches(' ');
        if !matches!(key, "shape" | "label") {
            return Err(c.error(&format!("node metadata {key} is not drawn")));
        }
        if seen.contains(&key) {
            return Err(c.error(&format!("node metadata names {key} twice")));
        }
        seen.push(key);
        let value = scalar(value.trim_matches(' ')).map_err(|what| fault(c, &what))?;
        if value.trim_matches(' ').is_empty() {
            return Err(fault(c, &format!("has an empty {key}")));
        }
        if key == "label" {
            label = Some(value.trim_matches(' '));
        } else if TEXTLESS_SHAPES.contains(&value) {
            return Err(c.error(&format!("the shape {value} is drawn with no text")));
        } else if !DRAWN_SHAPES.contains(&value) {
            return Err(c.error(&format!("no such shape: {value}")));
        }
    }
    c.at = start + end + 1;
    if !c.dropped.is_empty() {
        return Err(fault(
            c,
            "is on a line holding style or classDef before a #",
        ));
    }
    let Some(label) = label else {
        return Ok(None);
    };
    let lower = label.to_ascii_lowercase();
    if label.contains(['*', '_', '`', '~', '\\', '<', '>', '&', '[', ']', '@'])
        || lower.contains("://")
        || lower.contains("www.")
        || markup(label).is_some()
    {
        return Err(fault(c, "has a label Mermaid draws as other than text"));
    }
    if lower.contains("#x") {
        return Err(fault(
            c,
            "has a label holding #x, which may start a hexadecimal entity code",
        ));
    }
    let nameless = label
        .split('#')
        .skip(1)
        .filter_map(|after| after.split_once(';'))
        .any(|(code, _)| {
            !code.is_empty()
                && code.bytes().all(|b| b.is_ascii_digit())
                && code.parse::<u32>().ok().and_then(char::from_u32).is_none()
        });
    if nameless {
        return Err(fault(
            c,
            "has a label holding a decimal code that names no character",
        ));
    }
    super::decode(c.number, label).map(Some)
}

/// The offsets of the `;`s Mermaid 12.3.0's `/style.*:\S*#.*;/g` and `/classDef.*:\S*#.*;/g`
/// drop from `line`, in turn: each that matches drops the last `;` left.
fn dropped(line: &str) -> Vec<usize> {
    #[cfg(test)]
    tests::DROPPED_CALLS.set(tests::DROPPED_CALLS.get() + 1);
    let mut gone = Vec::new();
    for word in ["style", "classDef"] {
        let mut left = line.rmatch_indices(';').map(|(at, _)| at);
        let Some(last) = left.find(|at| !gone.contains(at)) else {
            break;
        };
        let matched = line.find(word).is_some_and(|at| {
            let from = (at + word.len()).min(last);
            // `:\S*#` in one pass: a `#` after a `:` with no white space between.
            let mut colon = false;
            line[from..last].chars().any(|c| {
                #[cfg(test)]
                tests::SCAN_STEPS.set(tests::SCAN_STEPS.get() + 1);
                match c {
                    ':' => colon = true,
                    '#' => return colon,
                    c if c.is_whitespace() => colon = false,
                    _ => {}
                }
                false
            })
        });
        if matched {
            gone.push(last);
        }
    }
    gone
}

/// Why Mermaid 12.3.0 draws `text` as an icon (`/(fa[bklrs]?):fa-([\w-]+)/g`) or maths
/// (`/\$\$(.*?)\$\$/g`), if it does.
fn markup(text: &str) -> Option<&'static str> {
    let icon = text.match_indices(":fa-").any(|(at, _)| {
        let before = text[..at].trim_end_matches(['b', 'k', 'l', 'r', 's']);
        before.ends_with("fa")
            && at - before.len() <= 1
            && text[at + 4..].starts_with(|c: char| c.is_ascii_alphanumeric() || "_-".contains(c))
    });
    if icon {
        return Some(
            "text holding fa:fa- before a word character is drawn by Mermaid as an icon; put a space before the :",
        );
    }
    text.find("$$")
        .is_some_and(|at| text[at + 2..].contains("$$"))
        .then_some(
            "text holding $$ twice is drawn by Mermaid as maths; put a space between 2 of the $",
        )
}

/// Node or link text split at `<br>` breaks and decoded, or refused where Mermaid 12.3.0
/// draws other than it: an icon or maths ([`markup`]), a hexadecimal code such as `#x3B;`
/// (shown as `&x3B;`), a decimal code naming no character (shown as U+FFFD), and a `;` that
/// the line's `style` or `classDef` rewrite drops. The text ran from `from` to the cursor.
fn drawn(c: &Cursor, text: &str, from: usize) -> Result<Vec<String>> {
    if let Some(why) = markup(text) {
        return Err(c.error(why));
    }
    if c.dropped.iter().any(|at| (from..c.at).contains(at)) {
        return Err(c.error(
            "Mermaid's style or classDef rewrite drops the ; in this text; end the line with ;",
        ));
    }
    super::split_breaks(c.number, text)?
        .into_iter()
        .map(|line| super::decode(c.number, line.trim()))
        .collect()
}

/// The entries of a flow mapping's text, split at each `,` outside quotes.
fn entries(body: &str) -> Vec<&str> {
    let (mut parts, mut from, mut quote) = (Vec::new(), 0, None);
    for (at, b) in body.bytes().enumerate() {
        match (quote, b) {
            (None, b'"' | b'\'') => quote = Some(b),
            (Some(q), _) if q == b => quote = None,
            (None, b',') => {
                parts.push(&body[from..at]);
                from = at + 1;
            }
            _ => {}
        }
    }
    parts.push(&body[from..]);
    parts
}

/// A metadata value as YAML reads it, when it is text: quoted with no quote of either kind or
/// `\` inside (and no `^` in single quotes, which Mermaid's lexer refuses), or plain, starting
/// with an ASCII letter, with no `: `, `:` at its end, ` #` other than an entity code such as
/// ` #59;`, or any of `[]{}^'"`.
fn scalar(value: &str) -> std::result::Result<&str, String> {
    let outside = || "has a value outside plain or quoted text".to_string();
    if value.is_empty() {
        return Ok(value);
    }
    if let Some(quote) = value.chars().next().filter(|q| matches!(q, '"' | '\'')) {
        return value[1..]
            .strip_suffix(quote)
            .filter(|inner| {
                !inner.contains(['"', '\'', '\\']) && (quote == '"' || !inner.contains('^'))
            })
            .ok_or_else(outside);
    }
    let lower = value.to_ascii_lowercase();
    let unsigned = value.trim_start_matches(['+', '-']).trim_start_matches('.');
    if matches!(lower.as_str(), "null" | "true" | "false" | "~")
        || unsigned.starts_with(|c: char| c.is_ascii_digit())
    {
        return Err(format!(
            "has a value YAML reads as other than text: {value}"
        ));
    }
    let comment = value.match_indices(" #").any(|(at, _)| {
        let code = &value[at + 2..];
        let word = code
            .bytes()
            .take_while(|b| b.is_ascii_alphanumeric() || *b == b'_')
            .count();
        word == 0 || code.as_bytes().get(word) != Some(&b';')
    });
    if !value.starts_with(|c: char| c.is_ascii_alphabetic())
        || value.contains(": ")
        || value.ends_with(':')
        || comment
        || value.contains(['[', ']', '{', '}', '^', '\'', '"'])
    {
        return Err(outside());
    }
    Ok(value)
}

/// Reads a double-quoted string at `c` (after optional spaces) followed by one of `closes`,
/// consuming the closing mark when `consume` is true.
fn read_quoted(
    c: &mut Cursor,
    closes: &[&str],
    consume: bool,
    unclosed: impl Fn(&Cursor) -> String,
) -> Result<Option<String>> {
    c.skip_spaces();
    if !c.eat("\"") {
        return Ok(None);
    }
    let end = c.rest().find('"').ok_or_else(|| unclosed(c))?;
    let inner = c.rest()[..end].to_string();
    c.at += end + 1;
    c.skip_spaces();
    let close = closes
        .iter()
        .find(|close| c.rest().starts_with(**close))
        .ok_or_else(|| unclosed(c))?;
    if consume {
        c.at += close.len();
    }
    if inner.starts_with('`') {
        return Err(c.error("Markdown strings are not supported"));
    }
    Ok(Some(inner))
}

/// Text up to the first of `closes`, which is consumed; quotes around it are dropped.
fn text(c: &mut Cursor, closes: &[&str], column: usize) -> Result<Vec<String>> {
    let unclosed = |c: &Cursor| c.error(&format!("the shape at column {column} is not closed"));
    let from = c.at;
    let found = match read_quoted(c, closes, true, unclosed)? {
        Some(quoted) => quoted,
        None => {
            let (end, close) = closes
                .iter()
                .filter_map(|close| c.rest().find(close).map(|end| (end, close)))
                .min()
                .ok_or_else(|| unclosed(c))?;
            let plain = c.rest()[..end].trim().to_string();
            c.at += end + close.len();
            if plain.starts_with('`') {
                return Err(c.error("Markdown strings are not supported"));
            }
            plain
        }
    };
    if found.contains('\t') {
        return Err(c.error("text holds a tab"));
    }
    drawn(c, &found, from)
}

/// A link at the cursor: its text, arrowheads at its end and start, and length in ranks.
fn link(c: &mut Cursor) -> Result<(Vec<String>, bool, bool, usize)> {
    let column = c.at + 1;
    let not_a_link =
        |c: &Cursor| c.error(&format!("expected a link such as --> at column {column}"));
    let start_only = |c: &Cursor| {
        c.error(&format!(
            "the link at column {column} has an arrowhead at its start only"
        ))
    };
    let tail = c.eat("<");
    let start = c.at;
    let line = c
        .rest()
        .bytes()
        .take_while(|b| matches!(b, b'-' | b'.' | b'='))
        .count();
    c.at += line;
    let body = &c.line[start..c.at];
    let head = c.eat(">");
    let after_end = c.line.as_bytes().get(c.at + 1);
    if !head
        && matches!(c.peek(), Some(b'o' | b'x'))
        && !after_end.is_some_and(|b| b.is_ascii_alphanumeric() || *b == b'_')
    {
        return Err(c.error("circle and cross link ends are not drawn"));
    }
    let dashes = body.bytes().all(|b| b == b'-');
    let equals = body.bytes().all(|b| b == b'=');
    let dots = body.len().saturating_sub(2);
    let (mut text, head, length) = match body.len() {
        0 | 1 => return Err(not_a_link(c)),
        2 if !head && (dashes || equals || body == "-.") => {
            let found = text_link(c, body.as_bytes()[1], column);
            // Without a closing mark, `A <-- B` is a link with a start arrowhead only.
            if tail && found.is_err() {
                return Err(start_only(c));
            }
            found?
        }
        // The arm above takes 2 marks without a head, so an open link here has at least 3.
        n if dashes || equals => (None, head, if head { n - 1 } else { n - 2 }),
        _ if body.starts_with('-')
            && body.ends_with('-')
            && body[1..body.len() - 1].bytes().all(|b| b == b'.') =>
        {
            (None, head, dots)
        }
        _ => return Err(not_a_link(c)),
    };
    let after = c.at;
    c.skip_spaces();
    if c.eat("|") {
        let pipe = c.at;
        let unclosed =
            |c: &Cursor| c.error(&format!("the link text at column {pipe} is not closed"));
        let found = match read_quoted(c, &["|"], true, unclosed)? {
            Some(quoted) => quoted,
            None => {
                let end = c.rest().find('|').ok_or_else(|| unclosed(c))?;
                let plain = c.rest()[..end].trim().to_string();
                c.at += end + 1;
                plain
            }
        };
        if text.is_some() {
            return Err(c.error("a link has text twice"));
        }
        text = Some(found);
    } else {
        c.at = after;
    }
    if tail && !head {
        return Err(start_only(c));
    }
    let text = match text {
        Some(t) => (!t.contains('\t'))
            .then(|| drawn(c, &t, column - 1))
            .transpose()?
            .filter(|lines| !lines.iter().all(String::is_empty))
            .ok_or_else(|| c.error("link text must hold printable characters and no tab"))?,
        None => Vec::new(),
    };
    Ok((text, head, tail, length))
}

/// The text and closing mark of `-- text -->`, `-. text .->` or `== text ==>`, whose
/// opening (2 characters, the second `kind`) the cursor has passed.
fn text_link(c: &mut Cursor, kind: u8, column: usize) -> Result<(Option<String>, bool, usize)> {
    let mark = if kind == b'.' {
        ".-"
    } else if kind == b'=' {
        "=="
    } else {
        "--"
    };
    let unclosed = |c: &Cursor| c.error(&format!("the link text at column {column} is not closed"));
    let text = match read_quoted(c, &[mark], false, unclosed)? {
        Some(quoted) => quoted,
        None => {
            let mut end = c.rest().find(mark).ok_or_else(|| unclosed(c))?;
            if kind == b'.' {
                // `..->` is a longer link, not text ending in a dot.
                end = c.rest()[..end].trim_end_matches('.').len();
            }
            let plain = c.rest()[..end].trim().to_string();
            c.at += end;
            plain
        }
    };
    let (head, length) = if kind == b'.' {
        let dots = c.run(b'.');
        c.at += 1;
        (c.eat(">"), dots)
    } else {
        let run = c.run(kind);
        let head = c.eat(">");
        if !head && run < 3 {
            return Err(unclosed(c));
        }
        (head, if head { run - 1 } else { run - 2 })
    };
    Ok((Some(text), head, length))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    thread_local! {
        pub(super) static DROPPED_CALLS: Cell<usize> = const { Cell::new(0) };
        pub(super) static SCAN_STEPS: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn finding_dropped_semicolons_is_linear_in_the_line() {
        // A `#` with no `:` before it and no white space between makes every rewrite pattern
        // try the whole run back to the start, once a `#`.
        let line = format!("style {};", "#".repeat(4000));
        SCAN_STEPS.set(0);
        assert!(dropped(&line).is_empty());
        let (steps, bytes) = (SCAN_STEPS.get(), line.len());
        assert!(steps <= 4 * bytes, "{steps} steps for {bytes} bytes");
    }

    #[test]
    fn a_line_of_many_texts_reads_its_dropped_semicolons_once() {
        DROPPED_CALLS.set(0);
        parse(&format!("graph TD\n{}", "A[x];".repeat(1000))).unwrap();
        // Once for the header line's rest and once for the long line, not once a text.
        assert_eq!(DROPPED_CALLS.get(), 2);
    }
}
