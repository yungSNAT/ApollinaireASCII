// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Wardley maps (`wardley-beta` / `wardley`) rendered as a 2D ASCII visibility-vs-evolution
//! plot with value-chain dependencies and evolution targets; see [`wardley`].

use std::collections::HashMap;

use super::{clean_quoted, parse_title, strip_inline_comment};
use crate::{Frame, MAX_WIDTH, Result};

const PLOT_W: usize = 48;
const PLOT_H: usize = 13;
const MAX_NODES: usize = 64;
const MAX_LINKS: usize = 256;
const MARKERS: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789";

/// Draw a Mermaid Wardley map (`wardley-beta` or `wardley`) in printable ASCII.
///
/// Plots `anchor` and `component` items by `[visibility, evolution]` (each `0.0..=1.0`) across the
/// 4 evolution stages (`Genesis`, `Custom`, `Product`, `Commodity` or custom `evolution` labels),
/// along with value-chain links (`->`, `+>`, `+<`, `+<>`, `-.->`) and `evolve` movements.
///
/// ```
/// use apollinaire_ascii::diagram::wardley;
/// let chart = wardley(
///     "wardley-beta\n  title Tea Shop\n  anchor Customer [0.95, 0.65]\n  component Kettle [0.45, 0.35]\n  Customer -> Kettle\n  evolve Kettle 0.62",
/// )?;
/// assert!(chart.text().contains("Tea Shop"));
/// assert!(chart.text().contains("Kettle"));
/// # Ok::<(), String>(())
/// ```
pub fn wardley(source: &str) -> Result<Frame> {
    wardley_fitted(source, None)
}

pub(super) fn wardley_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut reader = Reader::new();
    super::parse_kind_lines(
        source,
        "wardley map",
        &["wardley-beta", "wardley"],
        true,
        |number, _, trimmed| reader.statement(number, trimmed),
    )?;
    if !reader.pipelines.is_empty() {
        return Err("Unclosed pipeline block in wardley map".into());
    }
    if reader.nodes.is_empty() {
        return Err("A wardley map needs at least one anchor or component".into());
    }
    draw(&reader, max_width)
}

struct Node {
    name: String,
    visibility: f64,
    evolution: f64,
    anchor: bool,
    evolve_to: Option<f64>,
}

struct Link {
    from: String,
    arrow: &'static str,
    to: String,
    label: Option<String>,
}

struct Reader {
    title: Option<String>,
    stages: [String; 4],
    nodes: Vec<Node>,
    index: HashMap<String, usize>,
    links: Vec<Link>,
    pipelines: Vec<f64>,
}

fn is_ignored_directive(word: &str) -> bool {
    matches!(
        word,
        "size"
            | "note"
            | "annotation"
            | "annotations"
            | "accelerator"
            | "deaccelerator"
            | "market"
            | "ecosystem"
            | "style"
    )
}

impl Reader {
    fn new() -> Self {
        Self {
            title: None,
            stages: [
                "Genesis".into(),
                "Custom".into(),
                "Product".into(),
                "Commodity".into(),
            ],
            nodes: Vec::new(),
            index: HashMap::new(),
            links: Vec::new(),
            pipelines: Vec::new(),
        }
    }

    fn statement(&mut self, number: usize, raw: &str) -> Result<()> {
        let stmt = strip_inline_comment(raw);
        if stmt == "}" {
            return self
                .pipelines
                .pop()
                .map(|_| ())
                .ok_or_else(|| format!("Line {number}: `}}` closes no pipeline block"));
        }
        if let Some(rest) = stmt.strip_prefix("title ") {
            self.title = Some(parse_title(number, "wardley", rest)?);
            return Ok(());
        }
        if let Some(rest) = stmt.strip_prefix("evolution ") {
            return self.set_stages(number, rest);
        }
        if let Some(rest) = stmt.strip_prefix("anchor ") {
            return self.add_node(number, rest, true);
        }
        if let Some(rest) = stmt.strip_prefix("component ") {
            return self.add_node(number, rest, false);
        }
        if let Some(rest) = stmt.strip_prefix("evolve ") {
            return self.add_evolve(number, rest);
        }
        if let Some(rest) = stmt.strip_prefix("pipeline ") {
            return self.open_pipe(number, rest);
        }
        if is_ignored_directive(stmt.split_whitespace().next().unwrap_or("")) {
            return Ok(());
        }
        if let Some(link) = parse_link(number, stmt)? {
            if self.links.len() == MAX_LINKS {
                return Err(format!(
                    "Line {number}: wardley map exceeds {MAX_LINKS} links"
                ));
            }
            self.links.push(link);
            return Ok(());
        }
        Err(format!(
            "Line {number}: `{stmt}` is not a wardley map statement this reads"
        ))
    }

    fn set_stages(&mut self, number: usize, rest: &str) -> Result<()> {
        let parts: Vec<String> = rest
            .split("->")
            .map(|s| clean_quoted(number, s.trim()))
            .collect::<Result<_>>()?;
        if parts.len() != 4 || parts.iter().any(String::is_empty) {
            return Err(format!(
                "Line {number}: evolution requires 4 stage names separated by `->`"
            ));
        }
        self.stages = [
            parts[0].clone(),
            parts[1].clone(),
            parts[2].clone(),
            parts[3].clone(),
        ];
        Ok(())
    }

    fn open_pipe(&mut self, number: usize, rest: &str) -> Result<()> {
        if let Some(head) = rest.strip_suffix('{') {
            let parent = clean_quoted(number, head.trim())?;
            let vis = self
                .index
                .get(&parent)
                .map(|&i| self.nodes[i].visibility)
                .unwrap_or(0.5);
            self.pipelines.push(vis);
        }
        Ok(())
    }

    fn add_node(&mut self, number: usize, rest: &str, anchor: bool) -> Result<()> {
        if self.nodes.len() == MAX_NODES {
            return Err(format!(
                "Line {number}: wardley map exceeds {MAX_NODES} components"
            ));
        }
        let (name_raw, bracket_rest) = rest
            .split_once('[')
            .ok_or_else(|| format!("Line {number}: expected `[visibility, evolution]`"))?;
        let (coords, _) = bracket_rest
            .split_once(']')
            .ok_or_else(|| format!("Line {number}: unclosed coordinate bracket"))?;
        let name = clean_quoted(number, name_raw.trim())?;
        if name.is_empty() {
            return Err(format!("Line {number}: component name cannot be empty"));
        }
        let (visibility, evolution) = match coords.split_once(',') {
            Some((v, e)) => (parse_unit(number, v)?, parse_unit(number, e)?),
            None => {
                let vis = self.pipelines.last().copied().ok_or_else(|| {
                    format!("Line {number}: single coordinate requires an open pipeline")
                })?;
                (vis, parse_unit(number, coords)?)
            }
        };
        let idx = self.nodes.len();
        self.index.insert(name.clone(), idx);
        self.nodes.push(Node {
            name,
            visibility,
            evolution,
            anchor,
            evolve_to: None,
        });
        Ok(())
    }

    fn add_evolve(&mut self, number: usize, rest: &str) -> Result<()> {
        let head = match rest.rsplit_once("label") {
            Some((before, after)) if after.trim_start().starts_with('[') => before.trim(),
            _ => rest.trim(),
        };
        let (left, right) = head
            .rsplit_once(char::is_whitespace)
            .ok_or_else(|| format!("Line {number}: expected `evolve <name> <evolution>`"))?;
        let target = parse_unit(number, right)?;
        let name_part = left.split("->").next().unwrap_or(left).trim();
        let name = clean_quoted(number, name_part)?;
        let Some(&idx) = self.index.get(&name) else {
            return Err(format!(
                "Line {number}: evolve references unknown component `{name}`"
            ));
        };
        self.nodes[idx].evolve_to = Some(target);
        Ok(())
    }
}

fn parse_unit(number: usize, text: &str) -> Result<f64> {
    let val: f64 = text.trim().parse().map_err(|_| {
        format!(
            "Line {number}: invalid wardley coordinate `{}`",
            text.trim()
        )
    })?;
    if !(0.0..=1.0).contains(&val) {
        return Err(format!(
            "Line {number}: wardley coordinates must be in 0.0..=1.0"
        ));
    }
    Ok(val)
}

fn parse_link(number: usize, stmt: &str) -> Result<Option<Link>> {
    let (body, note) = match stmt.split_once(';') {
        Some((b, n)) => (b.trim(), Some(clean_quoted(number, n.trim())?)),
        None => (stmt, None),
    };
    for (op, arrow) in [
        ("-.->", "-.->"),
        ("-->", "->"),
        ("+<>", "<->"),
        ("+>", "->"),
        ("+<", "<-"),
        ("->", "->"),
    ] {
        if let Some((a, b)) = body.split_once(op) {
            let from = clean_quoted(number, a.trim())?;
            let to = clean_quoted(number, b.trim())?;
            if !from.is_empty() && !to.is_empty() {
                return Ok(Some(Link {
                    from,
                    arrow,
                    to,
                    label: note.filter(|s| !s.is_empty()),
                }));
            }
        }
    }
    if let Some((a, rest)) = body.split_once("+'")
        && let Some((lbl, b)) = rest.split_once("'>")
    {
        let from = clean_quoted(number, a.trim())?;
        let to = clean_quoted(number, b.trim())?;
        let label = clean_quoted(number, lbl.trim())?;
        if !from.is_empty() && !to.is_empty() {
            return Ok(Some(Link {
                from,
                arrow: "->",
                to,
                label: if label.is_empty() { None } else { Some(label) },
            }));
        }
    }
    Ok(None)
}

fn marker_for(idx: usize) -> char {
    MARKERS.get(idx).copied().map_or('*', char::from)
}

fn build_plot(r: &Reader, inner_w: usize) -> (Vec<Vec<char>>, Vec<String>) {
    let mut grid = vec![vec![' '; inner_w]; PLOT_H];
    for q in 1..4 {
        let col = (q * inner_w) / 4;
        for row in &mut grid {
            row[col] = ':';
        }
    }
    let mut legend = Vec::with_capacity(r.nodes.len());
    for (idx, node) in r.nodes.iter().enumerate() {
        let mark = marker_for(idx);
        // Coordinates have already been checked to lie in 0..=1.
        let col = (node.evolution * (inner_w - 1) as f64).round() as usize;
        let row = ((1.0 - node.visibility) * (PLOT_H - 1) as f64).round() as usize;
        grid[row][col] = mark;
        if let Some(target) = node.evolve_to {
            let tcol = (target * (inner_w - 1) as f64).round() as usize;
            if tcol > col {
                for cell in &mut grid[row][col..tcol] {
                    if *cell == ' ' || *cell == ':' {
                        *cell = '-';
                    }
                }
                if matches!(grid[row][tcol], ' ' | ':' | '-') {
                    grid[row][tcol] = '>';
                }
            }
        }
        let tag = if node.anchor { " [anchor]" } else { "" };
        let evo = match node.evolve_to {
            Some(t) => format!(" -> {t:.2}"),
            None => String::new(),
        };
        legend.push(format!(
            "{mark}: {}{tag} ({:.2}, {:.2}){evo}",
            node.name, node.visibility, node.evolution
        ));
    }
    (grid, legend)
}

fn draw(r: &Reader, max_width: Option<usize>) -> Result<Frame> {
    let cap = max_width.unwrap_or(MAX_WIDTH).min(MAX_WIDTH);
    let inner_w = PLOT_W.min(cap.saturating_sub(2)).max(1);
    let (grid, legend) = build_plot(r, inner_w);
    let mut lines = Vec::new();
    if let Some(title) = &r.title {
        lines.push(title.clone());
    }
    lines.push("^ Visible".into());
    let border = format!("+{}+", "-".repeat(inner_w));
    lines.push(border.clone());
    for row in grid {
        let text: String = row.into_iter().collect();
        lines.push(format!("|{text}|"));
    }
    lines.push(border);
    lines.push(format!("  {} ->", r.stages.join(" | ")));
    lines.extend(legend);
    if !r.links.is_empty() {
        lines.push("Dependencies:".into());
        for Link {
            from,
            arrow,
            to,
            label,
        } in &r.links
        {
            lines.push(match label {
                Some(text) => format!("  {from} {arrow} {to} ({text})"),
                None => format!("  {from} {arrow} {to}"),
            });
        }
    }
    super::lines_to_frame(lines, max_width, "wardley map")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::diagram::{mermaid, mermaid_with_max_width};

    #[test]
    fn renders_wardley_map_with_anchors_pipelines_and_links() {
        let src = "\
wardley-beta
  %% tea shop map
  title \"Tea's Shop %% 100%\" %% inline note
  size [1100, 800]
  evolution Unmodelled -> Divergent -> Convergent -> Modelled
  anchor Customer [0.95, 0.65]
  component Kettle [0.45, 0.35] label [-10, 4]
  component Power [0.10, 0.70]
  pipeline Kettle [0.15, 0.65]
  pipeline Kettle {
    component Electric Kettle [0.55]
    pipeline Missing {
      component Sub [0.60]
    }
  }
  Customer -> Kettle;
  Kettle +> Power; constraint 50% %% strip comment
  Electric Kettle +'backup %% 1'> Power
  Electric Kettle +''> Customer
  note \"Standard power\" [0.30, 0.49]
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert_eq!(
            text.lines().next().unwrap().trim_end(),
            "Tea's Shop %% 100%"
        );
        assert!(!text.contains("inline note") && !text.contains("strip comment"));
        assert!(text.contains("Unmodelled | Divergent | Convergent | Modelled ->"));
        assert!(text.contains("A: Customer [anchor] (0.95, 0.65)"));
        assert!(text.contains("D: Electric Kettle (0.45, 0.55)"));
        assert!(text.contains("E: Sub (0.50, 0.60)"));
        assert!(text.lines().any(|l| l.trim_end() == "  Customer -> Kettle"));
        assert!(!text.contains("Customer -> Kettle ()"));
        assert!(text.contains("  Kettle -> Power (constraint 50%)"));
        assert!(text.contains("  Electric Kettle -> Power (backup %% 1)"));
        assert!(
            text.lines()
                .any(|l| l.trim_end() == "  Electric Kettle -> Customer")
        );
    }

    #[test]
    fn links_keep_direction_and_dashes() {
        let map = wardley(
            "wardley\ncomponent A [0.2, 0.1]\ncomponent B [0.8, 0.7]\n\
             A --> B\nA +< B; refund\nA +<> B\nA -.-> B",
        )
        .unwrap();
        let text = map.text();
        let links: Vec<_> = text.lines().rev().take(4).map(str::trim).collect();
        assert_eq!(links, ["A -.-> B", "A <-> B", "A <- B (refund)", "A -> B"]);
    }

    #[test]
    fn plots_wardley_coordinates_dividers_and_evolution_arrows() {
        let src = "\
wardley-beta
  title a\\%% comment
  anchor Customer [0.95, 0.65]
  component Kettle [0.45, 0.35]
  component Power [0.10, 0.70]
  component Mid [0.45, 0.70]
  component Target [0.45, 0.80]
  component White label [0.45, 0.50]
  component OnDiv [0.75, 0.10]
  component OnDash [0.75, 0.15]
  component Stay [0.25, 0.40]
  evolve Kettle -> Electric 0.62 label [10, 5]
  evolve White label 0.80
  evolve Power 0.20
  evolve OnDiv 0.51
  evolve OnDash 0.30
  evolve Stay 0.40
";
        let frame = mermaid(src).unwrap();
        let text = frame.text();
        assert_eq!(text.lines().next().unwrap().trim_end(), "a\\");
        assert!(text.contains("B: Kettle (0.45, 0.35) -> 0.62"));
        assert!(text.contains("F: White label (0.45, 0.50) -> 0.80"));
        let plot: Vec<&str> = text.lines().skip(3).take(PLOT_H).collect();
        let top = plot[0].as_bytes();
        assert_eq!((top[13], top[25], top[37]), (b':', b':', b':'));
        assert_eq!(plot[1].as_bytes()[32], b'A');
        assert_eq!(plot[11].as_bytes()[34], b'C');
        assert!(!plot[11].contains('>'));
        // Stay (vis 0.25 -> row 9, evo 0.40 -> tcol == col): draws no `>`.
        assert!(!plot[9].contains('>'));
        // OnDiv evolves onto divider col 24 (idx 25), OnDash onto `-` at col 14 (idx 15).
        let hi = plot[3].as_bytes();
        assert_eq!((hi[25], hi[15]), (b'>', b'>'));
        // Row 7: Kettle B (idx 17) -> `>` (idx 30); White label F (idx 25) -> 0.80 (idx 39)
        // draws `-` over divider (idx 37) whilst preserving D (idx 34) and E (idx 39).
        let mid = plot[7].as_bytes();
        assert_eq!(
            (mid[17], mid[18], mid[25], mid[30]),
            (b'B', b'-', b'F', b'>')
        );
        assert_eq!((mid[34], mid[37], mid[39]), (b'D', b'-', b'E'));
    }

    #[test]
    fn supports_wardley_alias_default_stages_max_width_and_overflow_markers() {
        let frame =
            wardley("wardley\n  component Zero [0.0, 0.0]\n  component One [1.0, 1.0]").unwrap();
        let text = frame.text();
        assert!(text.contains("Genesis | Custom | Product | Commodity ->"));
        assert!(!text.contains("Dependencies:"));

        let narrow =
            mermaid_with_max_width("wardley-beta\n  component LongName [0.5, 0.5]", 20).unwrap();
        let narrow_text = narrow.text();
        assert_eq!(narrow.width(), 20);
        let narrow_lines: Vec<&str> = narrow_text.lines().collect();
        assert_eq!(narrow_lines[1], "+------------------+");
        assert!(narrow_lines[2].starts_with('|') && narrow_lines[2].ends_with('|'));

        let tiny = mermaid_with_max_width("wardley-beta\n  component X [0.5, 0.5]", 6).unwrap();
        assert_eq!(tiny.width(), 6);
        assert_eq!(tiny.text().lines().nth(1), Some("+----+"));

        let mut max_ok = String::from("wardley-beta\n");
        for i in 0..MAX_NODES {
            max_ok.push_str(&format!("  component C{i} [0.5, 0.5]\n"));
        }
        let full = wardley(&max_ok).unwrap();
        assert!(full.text().contains("*: C36"));
    }

    #[test]
    fn rejects_invalid_wardley_inputs_and_limits() {
        for bad in [
            "flowchart LR\n  A-->B",
            "wardley-beta\n",
            "wardley-beta\n  title \"\"",
            "wardley-beta\n  evolution A -> B",
            "wardley-beta\n  evolution A -> \"\" -> C -> D",
            "wardley-beta\n  component A",
            "wardley-beta\n  component A [0.5, 0.5",
            "wardley-beta\n  component \"\" [0.5, 0.5]",
            "wardley-beta\n  component A [0.5]",
            "wardley-beta\n  component A [-0.1, 0.5]",
            "wardley-beta\n  component A [0.5, 1.5]",
            "wardley-beta\n  component A [NaN, 0.5]",
            "wardley-beta\n  component A [inf, 0.5]",
            "wardley-beta\n  component A [abc, 0.5]",
            "wardley-beta\n  }",
            "wardley-beta\n  component A [0.5, 0.5]\n  pipeline A {",
            "wardley-beta\n  evolve Missing 0.5",
            "wardley-beta\n  evolve OnlyOne",
            "wardley-beta\n  component A [0,1]\n  -> B",
            "wardley-beta\n  component A [0,1]\n  A ->",
            "wardley-beta\n  component A [0,1]\n  +'x'> B",
            "wardley-beta\n  component A [0,1]\n  A +'x'>",
            "wardley-beta\n  bogus statement",
        ] {
            assert!(wardley(bad).is_err(), "{bad:?}");
        }
        let mut many = String::from("wardley-beta\n");
        for i in 0..=MAX_NODES {
            many.push_str(&format!("  component C{i} [0.5, 0.5]\n"));
        }
        assert!(wardley(&many).unwrap_err().contains("components"));

        let mut links = String::from("wardley-beta\n  component A [0.5, 0.5]\n");
        for _ in 0..=MAX_LINKS {
            links.push_str("  A -> A\n");
        }
        assert!(wardley(&links).unwrap_err().contains("links"));
    }
}
