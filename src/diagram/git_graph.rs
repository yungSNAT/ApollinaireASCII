// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid Git graphs (`gitGraph`) drawn as branch lanes with one row per commit; see
//! [`git_graph`].

use super::{decode, decode_name};
mod draw;
use crate::{Frame, MAX_HEIGHT, MAX_INPUT_BYTES, MAX_WIDTH, Result};
use draw::draw;
use serde_json::Value;
use std::collections::HashMap;

/// Columns from one lane to the next.
const LANE: usize = 3;
/// Each lane takes 3 columns, so no more fit the widest drawing.
const MAX_BRANCHES: usize = MAX_WIDTH / LANE;

/// Draw a Mermaid Git graph (`gitGraph`) in printable ASCII.
///
/// Each branch is a lane, named at its head and ordered as Mermaid orders them: the main
/// branch, then branches in the order made, then those with `order: N` by that number. Each
/// commit takes a row, in the order written, so time runs down the page (`gitGraph BT:` runs up
/// it; `LR:` and `TB:` run down). A commit is drawn `o`, `x` with `type: REVERSE`, `#` with
/// `type: HIGHLIGHT`, `@` for a merge and `%` for a cherry-pick, with a legend for the kinds
/// used. A line from another lane joins a commit to a parent there: `+->o` or `o<-+` where the
/// parent is the last commit above on that lane, else `o->+` from the parent's row down the
/// lane to the child, so every `+` on a row joins the commit on that row. A parent neither
/// line can reach without passing another commit is joined at the child's row by a line ending
/// in `*` on the parent's lane (none when it is on the child's own lane), and the child's label
/// names it, `(from <id>)`, unless a `cherry-pick:<id>` tag already does.
///
/// The source starts with `gitGraph` and may sit inside one Markdown code block fenced with
/// ```` ``` ```` or `~~~`. Lines starting `%%` are comments, apart from a `%%{init: ...}%%`
/// directive's `mainBranchName`, drawn as written: Mermaid decodes no entity code there.
///
/// - `commit` with `id: "..."`, `tag: "..."` (any number), `type: NORMAL`, `REVERSE` or
///   `HIGHLIGHT` and a message (`msg: "..."`, not drawn).
/// - `branch name` (with `order: N`), `checkout name` or `switch name`, `merge name` (with `id`,
///   `tag` and `type`) and `cherry-pick id: "..."` (with `parent` and `tag`), refused where
///   Mermaid refuses them.
/// - `title` names the graph; `accTitle` and `accDescr` are skipped.
///
/// Mermaid labels a commit without an `id` with a random one; those are not drawn. A merge
/// shows its `id` only when one is given, and a cherry-pick shows `cherry-pick:<id>` unless it
/// has tags. A commit `id` given twice is refused.
///
/// ```
/// use apollinaire_ascii::diagram::git_graph;
/// let graph = git_graph(
///     "gitGraph\n  commit id: \"A\"\n  branch dev\n  commit id: \"B\"\n  checkout main\n  merge dev",
/// )?;
/// assert_eq!(
///     graph.text(),
///     "main             \n|  dev           \no  |  A          \n+->o  B          \n@<-+             \no commit  @ merge"
/// );
/// # Ok::<(), String>(())
/// ```
pub fn git_graph(source: &str) -> Result<Frame> {
    super::with_front_title(source, git_graph_fitted)
}

pub(super) fn git_graph_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    super::characters::named_by_text(false);
    draw(&parse(source)?, max_width)
}

fn parse(source: &str) -> Result<Reader> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The Git graph exceeds the 16 MiB input limit".into());
    }
    let mut reader = Reader {
        branches: vec![Branch {
            name: "main".into(),
            order: Some(0.0),
            head: None,
            last: None,
        }],
        ..Reader::default()
    };
    // Front matter's `config.gitGraph.mainBranchName` names the main branch, as a directive's
    // does; it comes before every statement, so a directive still overrides it, as in Mermaid.
    let main = std::cell::Cell::new(None);
    super::mermaid_lines_with(
        source,
        |number, path, value| {
            if path == ["config", "gitGraph", "mainBranchName"] {
                main.set(Some((number, value)));
            }
            Ok(())
        },
        |number, line| {
            if let Some((at, name)) = main.take() {
                // Front matter holds no tab, and only its spaces are trimmed.
                let name = name.trim_matches(' ').to_owned();
                if name.is_empty() {
                    return Err(format!("Line {at}: mainBranchName names a branch"));
                }
                reader.branches[0].name = name;
            }
            reader.line(number, line)
        },
    )?;
    if let Some((line, _)) = reader.directive {
        return Err(super::unclosed_directive(line));
    }
    if !reader.started {
        return Err("A Git graph starts with gitGraph".into());
    }
    if reader.in_block {
        return Err(format!(
            "The accDescr block opened on line {} is not closed",
            reader.block_line
        ));
    }
    Ok(reader)
}

#[derive(Clone, Copy, PartialEq)]
enum Kind {
    Normal,
    Reverse,
    Highlight,
    Merge,
    CherryPick,
}

struct Commit {
    branch: usize,
    parents: Vec<usize>,
    /// How it is drawn; `type:` can draw a merge as another kind.
    kind: Kind,
    /// Whether it is a merge, whatever its `type:`, as Mermaid checks a cherry-pick by this.
    merge: bool,
    label: String,
    /// Parents no lane line can reach; each is joined by a marked line at this row.
    marked: Vec<usize>,
    /// Fallback name for an unnamed marked parent when merging a branch.
    merged_branch: Option<usize>,
}

struct Branch {
    name: String,
    /// `None` takes Mermaid's default, made from the branch's place in the list.
    order: Option<f64>,
    head: Option<usize>,
    /// The last commit drawn on this branch's lane.
    last: Option<usize>,
}

#[derive(Default)]
struct Reader {
    started: bool,
    upward: bool,
    in_block: bool,
    /// A directive still open: its line and the text so far.
    directive: Option<(usize, String)>,
    block_line: usize,
    title: Option<String>,
    branches: Vec<Branch>,
    current: usize,
    commits: Vec<Commit>,
    ids: HashMap<String, usize>,
}

/// A statement's words after its keyword: `key:` names, quoted strings and bare words.
#[derive(PartialEq)]
enum Token {
    Key(String),
    Text(String),
    Word(String),
}

fn tokens(number: usize, text: &str) -> Result<Vec<Token>> {
    let mut tokens = Vec::new();
    let mut rest = text.trim_start();
    while !rest.is_empty() {
        if rest.starts_with("%%") {
            break;
        }
        if rest.starts_with(['"', '\'']) {
            let quote = &rest[..1];
            // A \ keeps the quote after it in the text.
            let mut escaped = false;
            let end = rest[1..].bytes().position(|b| {
                let ends = !escaped && b == quote.as_bytes()[0];
                escaped = !escaped && b == b'\\';
                ends
            });
            let Some(end) = end else {
                return Err(format!("Line {number}: the text's {quote} is not closed"));
            };
            let text = rest[1..=end].replace(&format!("\\{quote}"), quote);
            tokens.push(Token::Text(decode_name(number, &text)?.replace('\t', " ")));
            rest = &rest[end + 2..];
        } else {
            let end = rest
                .find([' ', '\t', '"', '\'', ':'])
                .map_or(rest.len(), |at| {
                    at + usize::from(rest.as_bytes()[at] == b':')
                });
            let word = &rest[..end];
            tokens.push(match word.strip_suffix(':') {
                Some(key) => Token::Key(key.to_owned()),
                None => Token::Word(word.to_owned()),
            });
            rest = &rest[end..];
        }
        rest = rest.trim_start();
    }
    Ok(tokens)
}

/// Mermaid's branch names: a letter, digit or `_`, then those, `-`, `.` and `/`, not ending in
/// `.` or `/`; or any quoted text.
fn branch_name(number: usize, token: Option<&Token>) -> Result<String> {
    match token {
        Some(Token::Text(name)) if !name.is_empty() => Ok(name.clone()),
        Some(Token::Word(name))
            if name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"_-./".contains(&b))
                && !name.starts_with(['-', '.', '/'])
                && !name.ends_with(['.', '/']) =>
        {
            Ok(name.clone())
        }
        _ => Err(format!("Line {number}: a branch name is expected")),
    }
}

impl Reader {
    fn line(&mut self, number: usize, line: &str) -> Result<()> {
        let mut stmt = line.trim();
        loop {
            // An accDescr block's text runs to its '}', comments included; the line goes on
            // after it.
            if self.in_block {
                let Some(at) = stmt.find('}') else {
                    return Ok(());
                };
                self.in_block = false;
                stmt = stmt[at + 1..].trim();
            }
            let begun = || stmt.starts_with("%%{").then(|| (number, String::new()));
            if let Some((opened, mut text)) = self.directive.take().or_else(begun) {
                let Some((inside, after)) = stmt.split_once("}%%") else {
                    text.push_str(stmt);
                    text.push(' ');
                    self.directive = Some((opened, text));
                    return Ok(());
                };
                text.push_str(inside);
                self.settings(opened, &text)?;
                stmt = after.trim();
                continue;
            }
            if stmt.is_empty() || stmt.starts_with("%%") {
                return Ok(());
            }
            match super::case_sensitive_accessibility(stmt) {
                Some(true) if self.started => {
                    self.in_block = true;
                    self.block_line = number;
                    stmt = &stmt[stmt.find('{').map_or(stmt.len(), |at| at + 1)..];
                }
                Some(false) if self.started => return Ok(()),
                _ => break,
            }
        }
        if !self.started {
            let stmt = stmt.split("%%").next().unwrap_or_default();
            let rest = stmt.strip_prefix("gitGraph").map(str::trim_start);
            let read = rest.map(|rest| {
                let way = ["LR", "TB", "BT"].into_iter().find_map(|way| {
                    let after = rest.strip_prefix(way)?.trim_start().strip_prefix(':')?;
                    Some((way == "BT", after))
                });
                way.unwrap_or((false, rest.strip_prefix(':').unwrap_or(rest)))
            });
            // A statement may follow on the header's line.
            let Some((upward, after)) = read.filter(|(_, after)| {
                !["LR", "TB", "BT"].contains(&after.trim())
                    && !stmt["gitGraph".len()..].starts_with(|c: char| c.is_alphanumeric())
            }) else {
                return Err(format!(
                    "Line {number}: a Git graph starts with gitGraph, gitGraph LR:, gitGraph TB: or gitGraph BT:"
                ));
            };
            self.upward = upward;
            self.started = true;
            return self.line(number, after);
        }
        let (word, rest) = stmt
            .split_once([' ', '\t'])
            .map_or((stmt, ""), |(w, r)| (w, r.trim()));
        match word {
            "title" => {
                let title = rest.split("%%").next().unwrap_or("").trim();
                let title = decode(number, title)?.replace('\t', " ");
                self.title = (!title.is_empty()).then_some(title);
                Ok(())
            }
            "commit" => self.commit(number, &tokens(number, rest)?),
            "branch" => self.branch(number, &tokens(number, rest)?),
            "checkout" | "switch" => {
                let tokens = tokens(number, rest)?;
                let name = branch_name(number, tokens.first())?;
                if tokens.len() > 1 {
                    return Err(format!("Line {number}: {word} takes only a branch name"));
                }
                self.current = self.find(&name).ok_or_else(|| {
                    format!("Line {number}: there is no branch {name} to check out; make it with branch {name}")
                })?;
                Ok(())
            }
            "merge" => self.merge(number, &tokens(number, rest)?),
            "cherry-pick" => self.cherry_pick(number, &tokens(number, rest)?),
            _ => Err(format!(
                "Line {number}: '{stmt}' is not a Git graph statement; use commit, branch, checkout, merge or cherry-pick"
            )),
        }
    }

    /// Read `mainBranchName` from the `gitGraph` object of a `%%{init: ...}%%` directive, before
    /// the first commit.
    fn settings(&mut self, number: usize, text: &str) -> Result<()> {
        let text = text.trim_start_matches("%%{");
        let value = directive_value(text, "gitGraph", "mainBranchName");
        let Some(name) = value.as_ref().and_then(Value::as_str) else {
            return Ok(());
        };
        // Mermaid decodes no entity code in a directive, so the name is drawn as written.
        let mut held = String::new();
        let typed = name
            .trim()
            .chars()
            .all(|c| super::characters::hold(&mut held, c));
        if held.is_empty() || !typed || self.started {
            return Err(format!(
                "Line {number}: mainBranchName is read from a directive before gitGraph, as a quoted name"
            ));
        }
        self.branches[0].name = super::characters::name(number, &held.replace('\t', " "))?;
        Ok(())
    }

    fn find(&self, name: &str) -> Option<usize> {
        self.branches.iter().position(|b| b.name == name)
    }

    /// The attributes after a statement's keyword: each `key: value` once read, in any order.
    fn attributes<'a>(
        number: usize,
        tokens: &'a [Token],
        keys: &[&str],
    ) -> Result<Vec<(&'a str, &'a Token)>> {
        let mut pairs = Vec::new();
        let mut at = 0;
        while at < tokens.len() {
            match (&tokens[at], tokens.get(at + 1)) {
                (Token::Key(key), Some(value)) if keys.contains(&key.as_str()) => {
                    pairs.push((key.as_str(), value));
                    at += 2;
                }
                // A commit's message, which is not drawn.
                (Token::Text(_), _) if keys.contains(&"msg") => {
                    at += 1;
                }
                (Token::Key(key), _) | (Token::Word(key), _) | (Token::Text(key), _) => {
                    return Err(format!(
                        "Line {number}: '{key}' is not read here; this statement takes {}",
                        keys.iter()
                            .map(|k| format!("{k}:"))
                            .collect::<Vec<_>>()
                            .join(", ")
                    ));
                }
            }
        }
        Ok(pairs)
    }

    fn text(number: usize, key: &str, value: &Token) -> Result<String> {
        match value {
            Token::Text(text) => Ok(text.clone()),
            _ => Err(format!("Line {number}: {key}: takes quoted text")),
        }
    }

    fn kind(number: usize, value: &Token) -> Result<Kind> {
        match value {
            Token::Word(word) if word == "NORMAL" => Ok(Kind::Normal),
            Token::Word(word) if word == "REVERSE" => Ok(Kind::Reverse),
            Token::Word(word) if word == "HIGHLIGHT" => Ok(Kind::Highlight),
            _ => Err(format!(
                "Line {number}: type: is NORMAL, REVERSE or HIGHLIGHT"
            )),
        }
    }

    /// Id, tags and type from `pairs`; the id is refused if a commit has it already.
    fn details(
        &self,
        number: usize,
        pairs: &[(&str, &Token)],
    ) -> Result<(Option<String>, Vec<String>, Option<Kind>)> {
        let (mut id, mut tags, mut kind) = (None, Vec::new(), None);
        for &(key, value) in pairs {
            match key {
                // As in Mermaid, an empty id is no id.
                "id" => id = Some(Self::text(number, key, value)?).filter(|id| !id.is_empty()),
                "tag" => tags.push(Self::text(number, key, value)?),
                "type" => kind = Some(Self::kind(number, value)?),
                _ => {}
            }
        }
        if let Some(id) = &id
            && self.ids.contains_key(id)
        {
            return Err(format!(
                "Line {number}: a commit with id \"{id}\" already exists; use another id"
            ));
        }
        Ok((id, tags, kind))
    }

    /// Add a commit and remember the parents that need a labelled connection.
    fn push(&mut self, number: usize, id: Option<String>, mut commit: Commit) -> Result<()> {
        if self.commits.len() == MAX_HEIGHT {
            return Err(format!(
                "Line {number}: a Git graph has at most {MAX_HEIGHT} commits"
            ));
        }
        // A parent on this lane is joined by the lane from the commit above it. One on another
        // lane is joined at this row when it is the last on its lane, else from its own row
        // down this lane when that reaches this commit first. Any other parent is marked and
        // named, as Mermaid draws these histories too.
        let lane = &self.branches[self.current];
        for &parent in &commit.parents {
            let on = &self.branches[self.commits[parent].branch];
            let joined = on.last == Some(parent)
                || (commit.branch != self.commits[parent].branch
                    && lane.last.is_none_or(|last| last < parent));
            if joined {
                continue;
            }
            commit.marked.push(parent);
        }
        let index = self.commits.len();
        if let Some(id) = id {
            self.ids.insert(id, index);
        }
        self.branches[self.current].head = Some(index);
        self.branches[self.current].last = Some(index);
        self.commits.push(commit);
        Ok(())
    }

    fn label(id: Option<&str>, tags: &[String]) -> String {
        id.into_iter()
            .map(str::to_owned)
            .chain(tags.iter().map(|tag| format!("[{tag}]")))
            .collect::<Vec<_>>()
            .join(" ")
    }

    fn commit(&mut self, number: usize, tokens: &[Token]) -> Result<()> {
        let pairs = Self::attributes(number, tokens, &["id", "msg", "tag", "type"])?;
        let (id, tags, kind) = self.details(number, &pairs)?;
        let commit = Commit {
            branch: self.current,
            parents: self.branches[self.current].head.into_iter().collect(),
            kind: kind.unwrap_or(Kind::Normal),
            merge: false,
            label: Self::label(id.as_deref(), &tags),
            marked: Vec::new(),
            merged_branch: None,
        };
        self.push(number, id, commit)
    }

    fn branch(&mut self, number: usize, tokens: &[Token]) -> Result<()> {
        let name = branch_name(number, tokens.first())?;
        let order = match &tokens[1..] {
            [] => None,
            [Token::Key(key), Token::Word(order)]
                if key == "order" && order.bytes().all(|b| b.is_ascii_digit()) =>
            {
                Some(
                    order
                        .parse::<f64>()
                        .map_err(|e| format!("Line {number}: {e}"))?,
                )
            }
            _ => {
                return Err(format!(
                    "Line {number}: a branch is written branch name, with an optional order: N"
                ));
            }
        };
        if self.find(&name).is_some() {
            return Err(format!(
                "Line {number}: branch {name} already exists; use checkout {name} to work on it"
            ));
        }
        if self.branches.len() == MAX_BRANCHES {
            return Err(format!(
                "Line {number}: a Git graph has at most {MAX_BRANCHES} branches"
            ));
        }
        let head = self.branches[self.current].head;
        self.branches.push(Branch {
            name,
            order,
            head,
            last: None,
        });
        self.current = self.branches.len() - 1;
        Ok(())
    }

    fn merge(&mut self, number: usize, tokens: &[Token]) -> Result<()> {
        let name = branch_name(number, tokens.first())?;
        let pairs = Self::attributes(number, &tokens[1..], &["id", "tag", "type"])?;
        let current = &self.branches[self.current];
        let other = self.find(&name);
        let other_head = other.and_then(|b| self.branches[b].head);
        let error = |text: String| Err(format!("Line {number}: {text}"));
        if let (Some(head), Some(_)) = (current.head, other_head)
            && self.commits[head].branch == other.unwrap_or(usize::MAX)
        {
            return error(format!("cannot merge branch {name} into itself"));
        }
        if other == Some(self.current) {
            return error(format!("cannot merge branch {name} into itself"));
        }
        let Some(head) = current.head else {
            return error(format!(
                "branch {} has no commits to merge into",
                current.name
            ));
        };
        if other.is_none() {
            return error(format!("there is no branch {name} to merge"));
        }
        let Some(other_head) = other_head else {
            return error(format!("branch {name} has no commits to merge"));
        };
        if head == other_head {
            return error(format!(
                "branch {name} has no commits that {} lacks",
                current.name
            ));
        }
        let (id, tags, kind) = self.details(number, &pairs)?;
        let commit = Commit {
            branch: self.current,
            parents: vec![head, other_head],
            kind: kind.unwrap_or(Kind::Merge),
            merge: true,
            label: Self::label(id.as_deref(), &tags),
            marked: Vec::new(),
            merged_branch: other,
        };
        self.push(number, id, commit)
    }

    fn cherry_pick(&mut self, number: usize, tokens: &[Token]) -> Result<()> {
        let pairs = Self::attributes(number, tokens, &["id", "parent", "tag"])?;
        let (mut source, mut parent, mut tags) = (None, None, None::<Vec<String>>);
        for &(key, value) in &pairs {
            let text = Self::text(number, key, value)?;
            match key {
                "id" => source = Some(text),
                "parent" => parent = Some(text),
                _ => tags.get_or_insert_default().push(text),
            }
        }
        let error = |text: &str| Err(format!("Line {number}: {text}"));
        let Some(source_index) = source.as_ref().and_then(|id| self.ids.get(id).copied()) else {
            return error("cherry-pick needs the id: of a commit already drawn");
        };
        let picked = &self.commits[source_index];
        let parent_index = parent.as_ref().and_then(|id| self.ids.get(id).copied());
        if parent.is_some() && !parent_index.is_some_and(|p| picked.parents.contains(&p)) {
            return error("the parent: given is not an immediate parent of the commit picked");
        }
        if picked.merge && parent.is_none() {
            return error("cherry-picking a merge needs the parent: it is picked against");
        }
        if picked.branch == self.current {
            return error("the commit picked is already on this branch");
        }
        let Some(head) = self.branches[self.current].head else {
            return error("cherry-pick needs a commit on this branch first");
        };
        let source = source.unwrap_or_default();
        // Given tags replace the default one, and empty ones are dropped, as in Mermaid.
        let tags = tags.map_or_else(
            || match (&parent, picked.merge) {
                (Some(parent), true) => {
                    vec![format!("cherry-pick:{source}|parent:{parent}")]
                }
                _ => vec![format!("cherry-pick:{source}")],
            },
            |mut tags| {
                tags.retain(|tag| !tag.is_empty());
                tags
            },
        );
        let commit = Commit {
            branch: self.current,
            parents: vec![head, source_index],
            kind: Kind::CherryPick,
            merge: false,
            label: Self::label(None, &tags),
            marked: Vec::new(),
            merged_branch: None,
        };
        self.push(number, None, commit)
    }
}

/// What `key` of a diagram's `section` is set to in the `init: ...` of a `%%{init: ...}%%`
/// directive. As in Mermaid it is JSON in either quote, `config` stands for any diagram's section,
/// and a directive that is not JSON sets nothing.
pub(super) fn directive_value(text: &str, section: &str, key: &str) -> Option<Value> {
    let text = text.trim_start().strip_prefix("init")?;
    let text = text.strip_prefix("ialize").unwrap_or(text).trim_start();
    let json = super::characters::given(text.strip_prefix(':').unwrap_or(text));
    let json: String = json.map(|c| if c == '\'' { '"' } else { c }).collect();
    let settings: Value = serde_json::from_str(&json).ok()?;
    let value = ["config", section]
        .iter()
        .find_map(|at| settings.get(at)?.get(key))?;
    (!value.is_null()).then(|| value.clone())
}

#[cfg(test)]
mod tests {
    #[test]
    fn parsing_keeps_marked_parent_references_until_a_label_is_drawn() {
        let source = "gitGraph\ncommit id: \"origin\"\nbranch saved\ncheckout main\ncommit\nmerge saved\nmerge saved";
        let reader = super::parse(source).unwrap();
        for commit in &reader.commits[2..] {
            assert_eq!(commit.marked, [0]);
            assert!(commit.label.is_empty());
        }
        assert!(super::git_graph_fitted(source, Some(5)).is_err());
    }
}
