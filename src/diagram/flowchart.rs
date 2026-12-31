// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid flowcharts laid out in ranks of boxes joined by arrows; see [`flowchart`].

use super::characters;
use super::graph::{
    BoxNode, Edge, EndMark, Flow, Graph, Groups, MAX_DEPTH, MAX_LINKS, MAX_NODES, Nesting,
    direction_statement, layout_grouped, parse_direction,
};
use crate::{Frame, Result};
use std::collections::{HashMap, HashSet};

/// Lay out a Mermaid flowchart as boxes and arrows in printable ASCII.
///
/// The source starts with `flowchart` or `graph` and an optional direction: `TD` or `TB`
/// (top down, the default), `BT`, `LR` or `RL`. It may sit inside one Markdown code block
/// fenced with ```` ``` ```` or `~~~`. Statements end at a line end or `;`; lines starting `%%`
/// are comments.
///
/// - A node is a name of ASCII letters, digits and `_'+!?#`, which a `-`, `.`, `/` or `&` may
///   join (`load-balancer`), optionally with its text in a shape:
///   `[..]`, `(..)`, `{..}`, `((..))`, `(((..)))`, `([..])`, `[[..]]`, `[(..)]`, `{{..}}`,
///   `>..]`, `[/../]` and the like. Text may be double-quoted and breaks at `<br>`, `<br/>`
///   or `<br />`. Every shape is drawn as the same box, a decision included; a node's
///   text defaults to its name, and a later shape replaces it. A written `\n` breaks a line
///   too, as in Mermaid, and so does a new line inside any text, a link's or a subgraph's
///   title's too. Unquoted text that goes on over lines may hold no bracket, `|` or `"`. A
///   Markdown string, ``"`text`"``, is drawn as Mermaid 13.0.0 draws it: without the marks round
///   bold and italic words, a list with a `*` before each item, or a `-` in a list inside it. One
///   holding a link is refused. Text may go on
///   after its closing quote, past any empty `""`, so `["say \"hi\""]` is `say \hi\`.
/// - Links: `-->`, `--o`, `--x`, `---`, `<-->`, `o--o`, `x--x`, dotted `-.->` and `-.-`, thick
///   `==>` and `===`, drawn alike; each extra `-`, `.` or `=` asks for one more rank. A dotted
///   link may leave out its first `-` (`.->`, `<.->`), and one that then starts with a `.` needs
///   a space after a name. Text on a
///   link, written `-->|text|` or `-- text -->` (optionally double-quoted, with `<br>` line
///   breaks), takes a rank of its own between its ends. A link `-->` from a node to itself loops
///   back beside its box. `~~~` places a node as a link would and draws nothing. A link may start
///   on the line after its node, and the node it goes to may be on the line after it.
/// - Entity codes in text: `#59;` for `;`, `#quot;` for `"`, and any decimal code or HTML name
///   for a printable ASCII character, or a decimal code for one [`mermaid`](super::mermaid)
///   writes in ASCII. Text Mermaid 12.3.0 draws as something else is refused: maths between 2
///   `$$`, a hexadecimal code such as `#x3B;` (shown as `&x3B;`), a decimal code naming no
///   character (shown as U+FFFD), and the `;` a `style` or `classDef` rewrite drops (the line's
///   last, on a line holding `style` or `classDef`, then a `:` with no space before a `#` that has
///   a `;` after it).
/// - Chains (`A --> B --> C`) and groups (`A & B --> C`, linking every pair), with a space on
///   each side of each `&`, as Mermaid requires.
/// - `classDef`, `class`, `style` and `linkStyle` statements and `:::class` suffixes are
///   skipped: the output has no colour. So are `accTitle` and `accDescr`.
///
/// - Node metadata straight after a node's name or shape, `A@{ shape: cyl, label: Text }`, as
///   Mermaid 12.3.0 reads it: keys `shape` (any shape name or alias Mermaid documents, or
///   `doublecircle`, drawn as the same box, which is empty for a shape Mermaid gives no text),
///   `label` (the node's text) and `icon` or `img` (the text where there is no label, with how it
///   is set out in `form`, `pos`, `h`, `w` and `constraint`), each at most once, with values plain
///   (starting with an ASCII letter, with no `: `, `:` at the end, ` #` other than an entity code,
///   or any of `[]{}^'"`) or quoted with no quote of either kind or `\` inside, and no `^` in
///   single quotes. A label holding any of ``*_`~\<>&@``, `://`, `www.` or 2 `$$`, which Mermaid
///   draws as Markdown or maths, `#x` in any case, which may start a hexadecimal entity code, or a
///   decimal code naming no character, which Mermaid draws as U+FFFD, is refused, as are other
///   keys, a value
///   YAML reads as a number, null or boolean, metadata after a `:::class`, metadata not closed
///   on its line and metadata on a line holding `style` or `classDef`, then a `:` with no
///   space before a `#` that has a `;` after it, where Mermaid may leave an entity code as
///   written.
/// - A node named twice in one `&` group, and a node name of the form `L_<from>_<to>_<n>`,
///   which Mermaid reads as a link's name, are refused.
///
/// `subgraph` to `end` draws a titled frame round the nodes named between them, up to 11 deep, as
/// Mermaid 12.4.0 reads it:
///
/// - `subgraph id [Title]` names the group for links, which then meet its frame. `subgraph id`
///   takes its id as its title, and a title with a space in it (`subgraph Two words`) gives no
///   id. A title may be double-quoted, and must be if it holds anything but ASCII letters,
///   digits, spaces and most of ``!#$%&'*+./:?_-\``, ends in the word `end`, or has in it a word
///   Mermaid keeps for itself: `click`, `call`, `href`, `default`, `interpolate`, `_self`,
///   `_blank`, `_parent` or `_top`.
/// - A node is in the first group to end that names it, and naming a group inside another nests
///   it. A group with no nodes is drawn as a box.
/// - `direction` in a group lays that group out its own way, unless a link joins a node in it to
///   something outside: then it runs the way the chart around it does. Without `direction`, a
///   group no such link reaches runs `LR` in a `TD` chart or group and `TB` in any other.
///
/// `click`, `direction` outside a subgraph and a link's id (`A e1@--> B`) and settings change
/// nothing drawn. A link with an arrowhead at its start only (`A <-- B`) and any other syntax
/// are refused with their line number. Where links cross, the vertical line is kept,
/// so `+` marks only a link's own bends and where it meets a box or a subgraph's frame. At most
/// 1,024 nodes and 4,096 links, and the drawing must fit 512 columns by 256 rows.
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
    super::with_literal_link_front_title(source, flowchart_fitted)
}

pub(super) fn flowchart_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    fitted(source, max_width, "flowchart")
}

/// Draw a flowchart, or a swimlane diagram, which is one whose subgraphs are its lanes.
pub(super) fn fitted(source: &str, max_width: Option<usize>, kind: &'static str) -> Result<Frame> {
    super::check_input_size(source, kind)?;
    let (mut graph, groups) = parse(source)?;
    graph.kind = kind;
    layout_grouped(&graph, &groups, max_width)
}

// ---- Parsing ----

type Lines<'a, 'l> = &'l mut dyn Iterator<Item = Result<super::Line<'a>>>;

struct Cursor<'a, 'l> {
    line: &'a str,
    at: usize,
    number: usize,
    /// The line's `;`s that [`dropped`] finds, found once a line.
    dropped: Vec<usize>,
    /// Next delimiter ending a link id, cached so [`Self::link_id`] scans each line once.
    link_delim: Option<usize>,
    /// The lines after this one, for text that goes on over them.
    lines: Lines<'a, 'l>,
}

/// Where something starts, for errors found on a later line.
#[derive(Clone, Copy)]
struct Spot<'a> {
    line: &'a str,
    at: usize,
    number: usize,
}
impl Spot<'_> {
    fn error(self, message: &str) -> String {
        format!("Line {}: {message}", self.number)
    }
    /// An error about `what`, which starts here.
    fn fault(self, what: &str, why: &str) -> String {
        self.error(&format!("{what} at column {} {why}", self.column()))
    }
    /// The column in the line as it was given.
    fn column(self) -> usize {
        characters::restored(&self.line[..self.at]).chars().count() + 1
    }
}

impl<'a> Cursor<'a, '_> {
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
    fn set_line(&mut self, number: usize, line: &'a str, at: usize) {
        (self.number, self.line, self.at) = (number, line, at);
        self.dropped = dropped(line);
        self.link_delim = None;
    }
    /// The id at the cursor if it gives a link, as in `e1@-->`, scanning each line once.
    fn link_id(&mut self) -> Option<&str> {
        let delim = match self.link_delim {
            Some(delim) if delim >= self.at => delim,
            _ => {
                let rest = self.rest();
                let offset = rest
                    .find(|c: char| {
                        #[cfg(test)]
                        tests::LINK_ID_STEPS.set(tests::LINK_ID_STEPS.get() + 1);
                        c.is_whitespace() || "@\"[](){}|;".contains(c)
                    })
                    .unwrap_or(rest.len());
                let delim = self.at + offset;
                self.link_delim = Some(delim);
                delim
            }
        };
        (delim > self.at && self.line[delim..].starts_with('@')).then(|| &self.line[self.at..delim])
    }
    /// Move to the next text, on this line or a later one. With none left, stay on this line.
    fn skip_breaks(&mut self) -> Result<()> {
        self.skip_spaces();
        while self.peek().is_none()
            && let Some(next) = self.lines.next()
        {
            let (number, line) = next?;
            let text = line.trim_start();
            if !text.is_empty() && !text.starts_with("%%") {
                self.set_line(number, line, line.len() - text.len());
            }
        }
        Ok(())
    }
    /// The run of `byte` at the cursor, consumed.
    fn run(&mut self, byte: u8) -> usize {
        let count = self.rest().bytes().take_while(|b| *b == byte).count();
        self.at += count;
        count
    }
    /// The name at the cursor: words of letters, digits and `_'+!?#`, joined by a `-`, `.`, `/` or
    /// `&`. A `#` that starts an entity code such as `#35;` is not in it.
    fn name(&self) -> &str {
        let rest = self.rest();
        let word = |b: &u8| b.is_ascii_alphanumeric() || b"_'+!?#".contains(b);
        let end = rest.bytes().enumerate().position(|(at, b)| {
            let joins = at > 0 && matches!(b, b'-' | b'.' | b'/' | b'&');
            let after = &rest.as_bytes()[at + 1..];
            let entity = || {
                let code = |b: &&u8| b.is_ascii_alphanumeric() || **b == b'_';
                let code = after.iter().take_while(code).count();
                code > 0 && after.get(code) == Some(&b';')
            };
            !word(&b) && !(joins && after.first().is_some_and(word)) || b == b'#' && entity()
        });
        &rest[..end.unwrap_or(rest.len())]
    }
    fn error(&self, message: &str) -> String {
        self.spot(self.at).error(message)
    }
    fn spot(&self, at: usize) -> Spot<'a> {
        Spot {
            line: self.line,
            at,
            number: self.number,
        }
    }
    /// The text up to where `end` finds the end of it, where the cursor is left. It goes on over
    /// lines until one has an end; `what` it is and its `start` are for the errors.
    fn until(
        &mut self,
        end: impl Fn(&str) -> Option<usize>,
        what: &str,
        start: Spot,
    ) -> Result<String> {
        self.until_with(end, what, start, false)
    }
    fn until_with(
        &mut self,
        end: impl Fn(&str) -> Option<usize>,
        what: &str,
        start: Spot,
        marks: bool,
    ) -> Result<String> {
        let mut text = String::new();
        let mut rewritten = None;
        let mut link = false;
        loop {
            let rest = self.rest();
            let found = end(rest);
            text.push_str(&rest[..found.unwrap_or(rest.len())]);
            let from = self.at;
            self.at = found.map_or(self.line.len(), |end| from + end);
            let seg = &self.line[from..self.at];
            if self.dropped.iter().any(|&at| {
                (from..self.at).contains(&at) && !super::in_dropped_tag(seg, at - from, marks, link)
            }) {
                rewritten = rewritten.or(Some(self.number));
            }
            if found.is_some() {
                break;
            }
            super::advance_link(seg, marks, &mut link);
            let Some(next) = self.lines.next() else {
                return Err(start.fault(what, "is not closed"));
            };
            let (number, line) = next?;
            if line.trim_start().starts_with("%%") {
                return Err(format!(
                    "Line {number}: a comment is inside {what} opened on line {}",
                    start.number
                ));
            }
            text.push('\n');
            self.set_line(number, line, 0);
        }
        match rewritten {
            Some(number) => Err(format!(
                "Line {number}: Mermaid's style or classDef rewrite drops the ; in this text; end the line with ;"
            )),
            None => Ok(text),
        }
    }
    fn column(&self, at: usize) -> usize {
        self.spot(at).column()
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

/// Words that Mermaid reads on their own where a node's name starts with one.
const WORDS: [&str; 13] = [
    "_blank",
    "_parent",
    "_self",
    "_top",
    "class",
    "classDef",
    "end",
    "flowchart",
    "graph",
    "interpolate",
    "linkStyle",
    "style",
    "subgraph",
];

#[derive(Default)]
struct Parser {
    ids: HashMap<String, usize>,
    labels: Vec<Vec<String>>,
    /// The nodes with a text of their own, and those whose shape shows none.
    texts: HashSet<usize>,
    textless: HashSet<usize>,
    links: Vec<Edge>,
    /// The links from a node to itself: the node, the text and the line.
    loops: Vec<(usize, String, usize)>,
    /// Subgraphs read to their `end`.
    groups: Nesting,
    /// Subgraphs not yet ended, the outermost first.
    open: Vec<Open>,
    ended: usize,
    /// The nodes that ended the last line, which a link at the start of the next goes on from.
    last: Vec<usize>,
    /// The ids given to links, as in `A e1@--> B`.
    link_ids: HashSet<String>,
}

/// A `subgraph` before its `end`.
struct Open {
    /// What links name it by; none for a title with a space in it.
    id: Option<String>,
    title: Vec<String>,
    flow: Option<Flow>,
    /// Every node named inside so far.
    named: Vec<usize>,
    line: usize,
}

fn parse(source: &str) -> Result<(Graph, Groups)> {
    let mut reader = Reader::default();
    let mut lines = super::statement_lines(source)?;
    while let Some(line) = lines.next() {
        let (number, text) = line?;
        reader.statement(number, text, &mut lines)?;
    }
    reader.finish()
}

/// Statements in order: the header, then the nodes and links.
#[derive(Default)]
struct Reader {
    flow: Option<Flow>,
    parser: Parser,
    accessibility: super::Accessibility,
}

impl Reader {
    fn statement<'a>(&mut self, number: usize, line: &'a str, lines: Lines<'a, '_>) -> Result<()> {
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
        let mut cursor = Cursor {
            line,
            at: 0,
            number,
            dropped: dropped(line),
            link_delim: None,
            lines,
        };
        self.parser.line(&mut cursor, &mut self.accessibility)
    }
    fn finish(mut self) -> Result<(Graph, Groups)> {
        let flow = self
            .flow
            .ok_or("A flowchart starts with flowchart or graph")?;
        self.accessibility.finish()?;
        for node in &self.parser.textless {
            self.parser.labels[*node] = vec![String::new()];
        }
        let groups = self.parser.groups()?;
        if self.parser.labels.is_empty() {
            return Err("A flowchart needs at least one node".into());
        }
        let mut graph = Graph {
            kind: "flowchart",
            flow,
            nodes: self.parser.labels.into_iter().map(BoxNode::new).collect(),
            links: self.parser.links,
        };
        for (node, text, line) in self.parser.loops {
            let node = &mut graph.nodes[node];
            if node
                .self_loop
                .as_ref()
                .is_some_and(|first| first.is_empty() || text.is_empty())
            {
                return Err(format!(
                    "Line {line}: links from a node to itself are drawn as 1, so each needs text"
                ));
            }
            node.add_self_loop(&text);
        }
        Ok((graph, groups))
    }
}

/// The direction in a header line such as `flowchart LR`.
fn direction(number: usize, header: &str) -> Result<Flow> {
    const HEADERS: [&str; 5] = [
        "flowchart",
        "graph",
        "flowchart-elk",
        "swimlane",
        "swimlane-beta",
    ];
    match header.split_whitespace().take(3).collect::<Vec<_>>()[..] {
        [kind] if HEADERS.contains(&kind) => Ok(Flow::Down),
        [kind, dir] if HEADERS.contains(&kind) => parse_direction(number, dir),
        _ => Err(format!(
            "Line {number}: a flowchart starts with flowchart or graph and a direction"
        )),
    }
}

impl Parser {
    fn line(&mut self, c: &mut Cursor, accessibility: &mut super::Accessibility) -> Result<()> {
        loop {
            let left = accessibility.strip(c.number, c.rest(), super::case_sensitive_accessibility);
            let Some(left) = left.map(str::len) else {
                return Ok(());
            };
            c.at = c.line.len() - left;
            if c.peek().is_none() {
                return Ok(());
            }
            let last = std::mem::take(&mut self.last);
            if c.eat(";") {
                let left = c
                    .rest()
                    .trim_matches(|b: char| b.is_whitespace() || b == ';');
                if c.dropped.contains(&(c.at - 1)) && !left.is_empty() {
                    return Err(c.error(
                        "Mermaid's style or classDef rewrite drops this ;, joining the statements either side; put the next statement on its own line",
                    ));
                }
                continue;
            }
            let word = c.name();
            let after = c.line.as_bytes().get(c.at + word.len());
            let keyword = matches!(after, None | Some(b' ' | b'\t'));
            let start = (c.number, c.at);
            match word {
                _ if !last.is_empty() && starts_link(c.rest()) => self.links_from(last, c)?,
                // Colour and styling have nothing to draw in ASCII: skip to the statement's end.
                "classDef" | "class" | "style" | "linkStyle" if keyword => {
                    c.at += c.rest().find(';').unwrap_or(c.rest().len());
                }
                "subgraph" if keyword || after == Some(&b';') => {
                    c.at += word.len();
                    self.open(c)?;
                }
                "end" if keyword || after == Some(&b';') => {
                    c.at += word.len();
                    self.end(c)?;
                }
                "direction" if keyword && !self.open.is_empty() => {
                    let rest = c.rest().trim_end_matches([' ', '\t', ';']);
                    let flow = direction_statement(c.number, rest)?;
                    c.at = c.line.len();
                    self.open.last_mut().expect("an open subgraph").flow = Some(flow);
                }
                // Mermaid lays the whole chart out the way its first line says.
                "direction" if keyword => {
                    let rest = c.rest().trim_end_matches([' ', '\t', ';']);
                    direction_statement(c.number, rest)?;
                    c.at = c.line.len();
                }
                "click" if keyword => {
                    let mut quoted = false;
                    let end = c.rest().bytes().position(|b| {
                        quoted ^= b == b'"';
                        b == b';' && !quoted
                    });
                    c.at += end.unwrap_or(c.rest().len());
                }
                // A link's settings change nothing drawn.
                _ if after == Some(&b'@') && self.link_ids.contains(word) => {
                    let open = c.spot(c.at);
                    c.until(|rest| rest.find('}'), "the link's metadata", open)?;
                    c.at += 1;
                }
                _ => self.chain(c)?,
            }
            debug_assert!(
                (c.number, c.at) > start,
                "a statement was read without moving on"
            );
        }
    }
    /// Read what follows `subgraph`: an id and its title in square brackets, or a title alone,
    /// which is the id too unless it holds a space.
    fn open(&mut self, c: &mut Cursor) -> Result<()> {
        if self.open.len() == MAX_DEPTH {
            return Err(c.error(&format!("subgraphs nest at most {MAX_DEPTH} deep")));
        }
        c.skip_spaces();
        let start = c.spot(c.at);
        let (id, name) = if c.eat("\"") {
            let marks = c.eat("`");
            let text = c.until_with(|rest| rest.find('"'), "the subgraph's title", start, marks)?;
            c.at += 1;
            // Mermaid's id for a title keeps the marks of its Markdown.
            let mut id = if marks {
                text.strip_suffix('`').unwrap_or(&text).to_string()
            } else {
                text.clone()
            };
            // Mermaid counts a space after the title as in it.
            if matches!(c.peek(), Some(b' ' | b'\t')) {
                id.push(' ');
                c.skip_spaces();
            }
            let name = if marks { markdown(start, &text)? } else { text };
            (id, name)
        } else {
            let end = c.rest().find(['[', ';']).unwrap_or(c.rest().len());
            let name = c.rest()[..end].to_string();
            c.at += end;
            if name.trim().is_empty() {
                return Err(c.error("a subgraph needs a title"));
            }
            let given = characters::restored(&name);
            if let Some(mark) = needs_quotes(&given, c.peek() == Some(b';')) {
                return Err(c.error(&format!(
                    "a subgraph's title holding {} needs double quotes",
                    mark.escape_debug()
                )));
            }
            (name.clone(), name)
        };
        let open = c.at;
        let (id, title) = if c.eat("[") {
            if matches!(c.peek(), Some(b'[' | b'(' | b'/' | b'\\' | b'|')) {
                return Err(c.error("a subgraph's title goes in one pair of square brackets"));
            }
            (Some(id.trim().to_string()), text(c, &["]"], open)?)
        } else {
            let title = drawn(start, name.trim())?;
            if name.trim().contains('\t') {
                return Err(start.error("text holds a tab"));
            }
            ((!id.contains(char::is_whitespace)).then_some(id), title)
        };
        c.skip_spaces();
        if !matches!(c.peek(), None | Some(b';')) {
            return Err(c.error(&format!("unexpected text at column {}", c.column(c.at))));
        }
        self.open.push(Open {
            id,
            title,
            flow: None,
            named: Vec::new(),
            line: start.number,
        });
        Ok(())
    }
    /// Close the last open subgraph.
    fn end(&mut self, c: &Cursor) -> Result<()> {
        let open = self
            .open
            .pop()
            .ok_or_else(|| c.error("end closes no subgraph"))?;
        let id = open.id.unwrap_or_else(|| format!("subGraph{}", self.ended));
        self.ended += 1;
        let group = self.named(id)?;
        self.groups.close(group, open.title, open.flow, open.named);
        if let Some(outer) = self.open.last_mut() {
            outer.named.push(group);
        }
        Ok(())
    }
    /// The subgraphs to draw frames for, once every line is read. An empty one stays a box.
    fn groups(&mut self) -> Result<Groups> {
        if let Some(open) = self.open.last() {
            return Err(format!("Line {}: the subgraph has no end", open.line));
        }
        let labels = &mut self.labels;
        std::mem::take(&mut self.groups).finish(|node, title| labels[node] = title)
    }
    fn chain(&mut self, c: &mut Cursor) -> Result<()> {
        let sources = self.group(c)?;
        self.links_from(sources, c)
    }
    /// Read links that go on from `sources`.
    fn links_from(&mut self, mut sources: Vec<usize>, c: &mut Cursor) -> Result<()> {
        loop {
            c.skip_spaces();
            match c.peek() {
                None => {
                    self.last = sources;
                    return Ok(());
                }
                Some(b';') => return Ok(()),
                _ => {}
            }
            if let Some(id) = c.link_id() {
                let len = id.len();
                self.link_ids.insert(id.to_owned());
                c.at += len + 1;
            }
            let start = c.spot(c.at);
            let link = link(c)?;
            let targets = self.group(c)?;
            for &from in &sources {
                for &to in &targets {
                    if self.links.len() + self.loops.len() == MAX_LINKS {
                        return Err(format!("A flowchart has at most {MAX_LINKS} links"));
                    }
                    if from != to {
                        self.links.push(Edge {
                            from,
                            to,
                            ..link.clone()
                        });
                    } else if link.head == Some(EndMark::Arrow) && link.tail.is_none() {
                        self.loops.push((from, link.text.join(" "), start.number));
                    } else if !link.hidden {
                        return Err(
                            start.error("a link from a node to itself is drawn only as -->")
                        );
                    }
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
    /// The node `name` names, made if it is new.
    fn named(&mut self, name: String) -> Result<usize> {
        if let Some(&index) = self.ids.get(&name) {
            return Ok(index);
        }
        if self.labels.len() == MAX_NODES {
            return Err(format!("A flowchart has at most {MAX_NODES} nodes"));
        }
        self.ids.insert(name.clone(), self.labels.len());
        self.labels.push(vec![name]);
        Ok(self.labels.len() - 1)
    }
    fn node(&mut self, c: &mut Cursor) -> Result<usize> {
        let name = c.name().to_string();
        if c.rest()[name.len()..].starts_with(characters::HELD) {
            return Err(c.error(
                "a node is named with ASCII letters, digits and _; other letters go in its text",
            ));
        }
        if name.is_empty() {
            return Err(c.error(&format!(
                "expected a node name at column {}",
                c.column(c.at)
            )));
        }
        // Digits before the word are a name of their own to Mermaid.
        let word = name.split(|c: char| !c.is_ascii_alphanumeric() && c != '_');
        let word = word.into_iter().next().unwrap_or_default();
        let word = word.trim_start_matches(|c: char| c.is_ascii_digit());
        if WORDS.contains(&word) {
            return Err(c.error(&format!(
                "Mermaid reads the {word} in {name} as a word of its own; name the node another way"
            )));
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
        if self.link_ids.contains(&name) {
            return Err(c.error(&format!(
                "{name} is the id of a link; name the node another way"
            )));
        }
        c.at += name.len();
        let index = self.named(name)?;
        if let Some(open) = self.open.last_mut() {
            open.named.push(index);
        }
        if let Some((open, closes)) = SHAPES.iter().find(|(open, _)| c.rest().starts_with(open)) {
            let start = c.at;
            c.at += open.len();
            self.labels[index] = text(c, closes, start)?;
            self.texts.insert(index);
            self.textless.remove(&index);
        }
        if c.rest().starts_with("@{") {
            let data = metadata(c)?;
            if let Some(label) = data.label {
                self.labels[index] = label;
                self.texts.insert(index);
            } else if let Some(picture) = data.picture
                && !self.texts.contains(&index)
            {
                self.labels[index] = vec![picture];
            }
            match data.textless {
                Some(true) => _ = self.textless.insert(index),
                Some(false) => _ = self.textless.remove(&index),
                None => {}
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
        let named = !c.line[..c.at].ends_with([']', ')', '}']);
        if named && c.peek() == Some(b'.') {
            return Err(c.error(
                "Mermaid reads a . straight after a name as part of it; a link starts after a space",
            ));
        }
        Ok(index)
    }
}

/// Words Mermaid 12.4.0 does not read as text in a subgraph's title without quotes.
const TITLE_KEYWORDS: [&str; 9] = [
    "click",
    "call",
    "href",
    "default",
    "interpolate",
    "_self",
    "_blank",
    "_parent",
    "_top",
];

/// What in a subgraph's title without quotes Mermaid 12.4.0 refuses, or reads as other than text:
/// `end`, `click` and the like take what follows them, even on the next line.
fn needs_quotes(title: &str, before_semicolon: bool) -> Option<&str> {
    let title = title.trim();
    // Mermaid reads letters of any script there.
    let plain = |c: char| c.is_alphanumeric() || " !#$%&'*+./:?_-\\".contains(c);
    // Mermaid reads a word on its own after a space, a digit or one of these marks.
    let words = || {
        title
            .split([' ', ':'])
            .map(|word| word.trim_start_matches(|c: char| c.is_ascii_digit() || "#&*".contains(c)))
    };
    title
        .char_indices()
        .find(|(_, c)| !plain(*c))
        .map(|(at, c)| &title[at..at + c.len_utf8()])
        .or_else(|| {
            ["--", "-.", ":::"]
                .into_iter()
                .find(|mark| title.contains(mark))
        })
        .or_else(|| words().next_back().filter(|word| *word == "end"))
        .or_else(|| words().find(|word| TITLE_KEYWORDS.contains(word)))
        .or_else(|| Some("#").filter(|mark| before_semicolon && title.contains(mark)))
}

/// Mermaid 12.3.0's shape names and aliases for a shape drawn with its text, each drawn here
/// as the same box.
const DRAWN_SHAPES: &[&str] = &[
    "note",
    "state",
    "composite",
    "icon",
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

/// The shapes Mermaid draws without their text.
const TEXTLESS_SHAPES: &[&str] = &[
    "choice",
    "anchor",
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

/// What the metadata of a node says.
#[derive(Default)]
struct Metadata {
    label: Option<Vec<String>>,
    /// The name of its icon or image.
    picture: Option<String>,
    /// Whether its shape shows no text, when it names a shape.
    textless: Option<bool>,
}

/// Node metadata such as `@{ shape: rect, label: Text }` at the cursor, consumed. Mermaid reads it as a YAML flow mapping, closed at the first `}` outside double quotes,
/// and draws its label as Markdown; only the forms below are proven to read the same here.
fn metadata(c: &mut Cursor) -> Result<Metadata> {
    let open = c.at;
    let fault = |c: &Cursor, what: &str| {
        c.error(&format!(
            "node metadata at column {} {what}",
            c.column(open)
        ))
    };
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
                "the node metadata at column {} is not closed",
                c.column(open)
            ))
        })?;
    let body = &line[start..start + end];
    if body.contains('\t') {
        return Err(c.error("text holds a tab"));
    }
    let mut seen: Vec<&str> = Vec::new();
    let (mut label, mut data) = (None, Metadata::default());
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
        if !matches!(
            key,
            "shape" | "label" | "icon" | "img" | "form" | "pos" | "h" | "w" | "constraint"
        ) {
            return Err(c.error(&format!("node metadata {key} is not drawn")));
        }
        if seen.contains(&key) {
            return Err(c.error(&format!("node metadata names {key} twice")));
        }
        seen.push(key);
        // How a picture is set out.
        if matches!(key, "form" | "pos" | "h" | "w" | "constraint") {
            continue;
        }
        let value = scalar(value.trim_matches(' ')).map_err(|what| fault(c, &what))?;
        if value.trim_matches(' ').is_empty() {
            return Err(fault(c, &format!("has an empty {key}")));
        }
        if key == "label" {
            label = Some(value.trim_matches(' '));
        } else if matches!(key, "icon" | "img") {
            data.picture = Some(characters::name(c.number, value.trim_matches(' '))?);
        } else {
            data.textless = Some(TEXTLESS_SHAPES.contains(&value));
            if data.textless == Some(false) && !DRAWN_SHAPES.contains(&value) {
                return Err(c.error(&format!("no such shape: {value}")));
            }
        }
    }
    c.at = start + end + 1;
    if c.dropped.iter().any(|&at| {
        !label.is_some_and(|lbl| {
            at.checked_sub(lbl.as_ptr().addr() - c.line.as_ptr().addr())
                .is_some_and(|off| super::in_dropped_tag(lbl, off, false, false))
        })
    }) {
        return Err(fault(
            c,
            "is on a line holding style or classDef before a #",
        ));
    }
    let Some(label) = label else {
        return Ok(data);
    };
    let lower = label.to_ascii_lowercase();
    if label.contains(['*', '_', '`', '~', '\\', '&', '@'])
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
    data.label = Some(super::text_lines(c.number, label)?);
    Ok(data)
}

#[cfg(test)]
pub(super) fn count_scan_step() {
    tests::SCAN_STEPS.set(tests::SCAN_STEPS.get() + 1);
}

/// The offsets of the `;`s Mermaid 12.3.0's `/style.*:\S*#.*;/g` and `/classDef.*:\S*#.*;/g`
/// drop from `line`, in turn: each that matches drops the last `;` left.
fn dropped(line: &str) -> Vec<usize> {
    #[cfg(test)]
    tests::DROPPED_CALLS.set(tests::DROPPED_CALLS.get() + 1);
    super::dropped_semicolons(line)
}

/// Why Mermaid draws `text` as other than it, if it does: `/\$\$(.*?)\$\$/g` is maths.
fn markup(text: &str) -> Option<&'static str> {
    text.find("$$")
        .is_some_and(|at| text[at + 2..].contains("$$"))
        .then_some(
            "text holding $$ twice is drawn by Mermaid as maths; put a space between 2 of the $",
        )
}

/// Node or link text split at `<br>` and written `\n` breaks and decoded, or refused where
/// Mermaid 12.3.0 draws other than it: maths ([`markup`]), a hexadecimal code such as `#x3B;`
/// (shown as `&x3B;`), and a decimal code naming no character (shown as U+FFFD).
fn drawn(start: Spot, text: &str) -> Result<Vec<String>> {
    if let Some(why) = markup(text) {
        return Err(start.error(why));
    }
    let text = with_breaks(start, text)?;
    super::split_breaks(start.number, &text, false)?
        .iter()
        .map(|line| super::decode_unchecked(start.number, line.trim()))
        .collect()
}

/// `text` with a `<br>` for each new line, or refused where a new line is within one.
fn with_breaks(start: Spot, text: &str) -> Result<String> {
    let splits_tag = |line: &str| {
        let tag = line.rsplit_once('<').map(|(_, tag)| tag);
        let tag = tag.map(|tag| tag.strip_prefix('/').unwrap_or(tag));
        tag.is_some_and(|tag| {
            tag.trim_end_matches(['/', ' ', '\t'])
                .eq_ignore_ascii_case("br")
        })
    };
    let mut lines = text.split('\n');
    lines.next_back();
    if lines.any(splits_tag) {
        return Err(start.error("a <br> in this text goes on over 2 lines"));
    }
    Ok(text.replace('\n', "<br>"))
}

/// The entries of a flow mapping's text, split at each `,` outside quotes.
pub(super) fn entries(body: &str) -> Vec<&str> {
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
pub(super) fn scalar(value: &str) -> std::result::Result<&str, String> {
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

/// Double-quoted text, read from after its opening quote to after its closing one. A Markdown
/// string is the text Mermaid draws for it.
fn quoted(c: &mut Cursor, what: &str, start: Spot) -> Result<String> {
    let marks = c.eat("`");
    let text = c.until_with(|rest| rest.find('"'), what, start, marks)?;
    c.at += 1;
    if marks {
        markdown(start, &text)
    } else {
        Ok(text)
    }
}

/// The text Mermaid 13 draws for a Markdown string, given from after its first backtick.
fn markdown(start: Spot, text: &str) -> Result<String> {
    let text = super::markdown_strip(start.number, text)?;
    let text = with_breaks(start, text)?;
    Ok(super::markdown_body(start.number, &text)?.join("\n"))
}

/// Reads a label at `c` (after optional spaces) up to one of `closes`, dropping surrounding double
/// quotes and consuming the closing mark when `consume` is true. It may go on over several lines,
/// each trimmed. The errors call the label `what`, and it starts at `start`.
fn read_text(
    c: &mut Cursor,
    closes: &[&str],
    consume: bool,
    what: &str,
    start: Spot,
) -> Result<String> {
    // Mermaid reads a quote after a space in a slanted shape as text.
    let slanted = closes.iter().any(|close| close.starts_with(['/', '\\']));
    let quotes = !(slanted && matches!(c.peek(), Some(b' ' | b'\t')));
    c.skip_spaces();
    // One pass, as a search for each mark would read past the first of them.
    let closed = |rest: &str, marks: &str| {
        rest.bytes().enumerate().position(|(at, b)| {
            let rest = &rest.as_bytes()[at..];
            marks.as_bytes().contains(&b)
                || closes
                    .iter()
                    .any(|close| rest.starts_with(close.as_bytes()))
        })
    };
    // Mermaid's lexer ends unquoted text at these; between marks, brackets and | as well.
    let marks = match consume {
        true if slanted => "[](){}",
        true => "\"[](){}|",
        false => "\"",
    };
    let inner = if quotes && c.eat("\"") {
        let mut more = !c.rest().starts_with('`');
        let mut inner = quoted(c, what, start)?;
        while c.eat("\"\"") {}
        more &= !c.rest().starts_with('"');
        // Mermaid reads on to the close, past any empty "", so "say \"hi\"" keeps each \ alone.
        while more {
            inner += &c.until(|rest| closed(rest, marks), what, start)?;
            more = c.eat("\"\"");
        }
        c.skip_breaks()?;
        inner
    } else {
        let plain = c.until(|rest| closed(rest, ""), what, start)?;
        if c.number > start.number && plain.contains(|c| marks.contains(c)) {
            return Err(start.fault(
                what,
                "is not closed, or its text needs double quotes around all of it",
            ));
        }
        let within = plain
            .trim()
            .strip_prefix('"')
            .and_then(|text| text.strip_suffix('"'));
        match within {
            Some(within) => within.to_string(),
            _ => plain,
        }
    };
    let close = closes.iter().find(|close| c.rest().starts_with(**close));
    let close = close.ok_or_else(|| start.fault(what, "is not closed"))?;
    if consume {
        c.at += close.len();
    }
    let lines: Vec<_> = inner.trim().split('\n').map(str::trim).collect();
    Ok(lines.join("\n"))
}

/// Text up to the first of `closes`, which is consumed; quotes around it are dropped.
fn text(c: &mut Cursor, closes: &[&str], open: usize) -> Result<Vec<String>> {
    let start = c.spot(open);
    let found = read_text(c, closes, /* consume = */ true, "the shape", start)?;
    if found.contains('\t') {
        return Err(start.error("text holds a tab"));
    }
    drawn(start, &found)
}

/// The mark at the end of a link, consumed.
fn head(c: &mut Cursor) -> Option<EndMark> {
    let mark = match c.peek()? {
        b'>' => EndMark::Arrow,
        b'o' => EndMark::Circle,
        b'x' => EndMark::Cross,
        _ => return None,
    };
    c.at += 1;
    Some(mark)
}

/// The mark at the start of a link, consumed.
fn tail(c: &mut Cursor) -> Option<EndMark> {
    let mark = match c.peek()? {
        b'<' => EndMark::Arrow,
        b'o' => EndMark::Circle,
        b'x' => EndMark::Cross,
        _ => return None,
    };
    c.rest()[1..].starts_with(['-', '=', '.']).then(|| {
        c.at += 1;
        mark
    })
}

/// Whether `text` starts a link.
fn starts_link(text: &str) -> bool {
    let line = text.strip_prefix(['x', 'o', '<']).unwrap_or(text);
    text.starts_with("~~~")
        || ["--", "==", "-.", ".-", ".."]
            .iter()
            .any(|mark| line.starts_with(mark))
}

/// The link at the cursor, its ends still to be set, and the space after it.
fn link(c: &mut Cursor) -> Result<Edge> {
    let from = c.at;
    let mut link = Edge {
        from: 0,
        to: 0,
        text: Vec::new(),
        head: None,
        tail: None,
        dotted: false,
        length: 1,
        hidden: true,
    };
    if let 3.. = c.rest().bytes().take_while(|b| *b == b'~').count() {
        link.length = c.run(b'~') - 2;
        c.skip_breaks()?;
        return Ok(link);
    }
    link.hidden = false;
    let not_a_link = |c: &Cursor| {
        c.error(&format!(
            "expected a link such as --> at column {}",
            c.column(from)
        ))
    };
    let spot = c.spot(from);
    let uneven = |tail, head: Option<EndMark>| {
        let why = match (tail, head) {
            (EndMark::Arrow, None) => "has an arrowhead at its start only",
            (_, None) => "has a mark at its start only",
            _ => "has different marks at its ends",
        };
        spot.fault("the link", why)
    };
    let tail = tail(c);
    let start = c.at;
    let line = c
        .rest()
        .bytes()
        .take_while(|b| matches!(b, b'-' | b'.' | b'='))
        .count();
    c.at += line;
    let body = &c.line[start..c.at];
    // `-.` opens link text, whatever letter is next.
    let letter = body == "-." && matches!(c.peek(), Some(b'o' | b'x'));
    let head = if letter { None } else { head(c) };
    let dashes = body.bytes().all(|b| b == b'-');
    let equals = body.bytes().all(|b| b == b'=');
    // The first `-` of a dotted link may be left out.
    let dots = body.strip_suffix('-').unwrap_or_default();
    let dots = dots.strip_prefix('-').unwrap_or(dots);
    let (mut text, head, length) = match body.len() {
        0 | 1 => return Err(not_a_link(c)),
        2 if head.is_none() && (dashes || equals || body == "-.") => {
            let found = text_link(c, body.as_bytes()[1], spot);
            // Without a closing mark, `A <-- B` is a link with a start arrowhead only.
            found.map_err(|why| match tail {
                Some(mark) if why.starts_with(&spot.fault("the link text", "is not closed")) => {
                    uneven(mark, None)
                }
                _ => why,
            })?
        }
        // The arm above takes 2 marks without a head, so an open link here has at least 3.
        n if dashes || equals => (None, head, if head.is_some() { n - 1 } else { n - 2 }),
        _ if !dots.is_empty() && dots.bytes().all(|b| b == b'.') => (None, head, dots.len()),
        _ => return Err(not_a_link(c)),
    };
    // Mermaid takes line breaks after the mark as part of it, though not after `|text|`.
    c.skip_breaks()?;
    if c.eat("|") {
        let pipe = c.spot(c.at - 1);
        let found = read_text(c, &["|"], /* consume = */ true, "the link text", pipe)?;
        if text.is_some() {
            return Err(c.error("a link has text twice"));
        }
        text = Some(found);
        c.skip_spaces();
    }
    if let Some(mark) = tail.filter(|_| tail != head) {
        return Err(uneven(mark, head));
    }
    link.text = match text {
        Some(t) if t.contains('\t') => return Err(spot.error("link text holds a tab")),
        Some(t) => drawn(spot, &t)?,
        None => Vec::new(),
    };
    if link.text.iter().all(String::is_empty) {
        link.text.clear();
    }
    (link.head, link.tail) = (head, tail);
    link.length = length;
    Ok(link)
}

/// The text and closing mark of `-- text -->`, `-. text .->` or `== text ==>`, whose
/// opening (2 characters, the second `kind`) the cursor has passed.
fn text_link(
    c: &mut Cursor,
    kind: u8,
    start: Spot,
) -> Result<(Option<String>, Option<EndMark>, usize)> {
    let mark = if kind == b'.' {
        ".-"
    } else if kind == b'=' {
        "=="
    } else {
        "--"
    };
    // Mermaid takes the space after the opening mark, line breaks too, as part of it.
    c.until(
        |rest| rest.find(|b| b != ' ' && b != '\t'),
        "the link text",
        start,
    )?;
    let text = read_text(
        c,
        &[mark],
        /* consume = */ false,
        "the link text",
        start,
    )?;
    let end = c.spot(c.at);
    let dotted = kind == b'.';
    let run = c.run(kind);
    c.at += usize::from(dotted);
    let head = head(c);
    if head.is_none() && !dotted && run < 3 {
        return Err(start.fault("the link text", "is not closed"));
    }
    // Mermaid's link takes in a letter x or o there as well, cutting the text short; it is kept here.
    let before = end.line[..end.at].chars().next_back();
    if let Some(mark) = before.filter(|b| *b == '<' || dotted && matches!(b, '-' | '.')) {
        return Err(end.fault(
            "the link's end",
            &format!(
                "takes in the {mark} before it; leave that out, or put the text in double quotes"
            ),
        ));
    }
    let length = match (dotted, head.is_some()) {
        (true, _) => run,
        (_, true) => run - 1,
        _ => run - 2,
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
        pub(super) static LINK_ID_STEPS: Cell<usize> = const { Cell::new(0) };
    }

    #[test]
    fn link_id_scans_each_line_once() {
        // Long chain with no spaces or link ids must scan the line once, not per link.
        let chain = format!("graph LR\nA{}", "-->B-->A".repeat(1_000));
        LINK_ID_STEPS.set(0);
        parse(&chain).unwrap();
        let steps = LINK_ID_STEPS.get();
        let len = chain.len();
        assert!(steps <= len, "{steps} steps for {len} bytes");

        // Continuation line starting at column 0 still detects a link id.
        let (cont, _) = parse("graph TD\nA\n--id@--> B").unwrap();
        assert_eq!(cont.links.len(), 1);
        assert!(cont.links[0].text.is_empty(), "{:?}", cont.links[0].text);

        // Cache hit when cursor reaches the cached delimiter (`delim == self.at`) scans once.
        LINK_ID_STEPS.set(0);
        assert!(parse("graph LR\nA-->B|x|").is_err());
        assert_eq!(LINK_ID_STEPS.get(), 5);
        assert!(parse("graph LR\nA @--> B").is_err());

        // A later link id on the same line rescans past an earlier cached delimiter.
        let (same_line, _) = parse("graph LR\nA --> B e2@--> C").unwrap();
        assert_eq!(same_line.links.len(), 2);

        // Link id on a line reached after `until` and `skip_breaks` resets the cached delimiter.
        let multi = "graph LR\nX --> A[\"aaaaaaaaaa\n\"] edge1@--> B -->\nC edge2@--> D;E-->F;G@{shape: rect}";
        let (graph, _) = parse(multi).unwrap();
        assert_eq!(graph.links.len(), 5);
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
