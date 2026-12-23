// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid railroad syntax diagrams (`railroad-beta` and `railroad`).
//! Draw sequences, optional tracks and repetition loops in printable ASCII.

mod render;

use super::{handle_block_or_acc, parse_title};
use crate::{Frame, MAX_INPUT_BYTES, Result};

const HEADERS: &[&str] = &["railroad-beta", "railroad"];
const MAX_RULES: usize = 64;
const MAX_DEPTH: usize = 32;
const MAX_NODES: usize = 512;

/// Draw a Mermaid railroad diagram from explicit grammar constructors.
///
/// ```
/// use apollinaire_ascii::diagram::railroad;
/// let chart = railroad(r#"railroad-beta sign = sequence(terminal("+"), nonterminal("digit")) ;"#)?;
/// assert!(chart.text().contains("sign:"));
/// assert!(chart.text().contains("\"+\""));
/// # Ok::<(), String>(())
/// ```
pub fn railroad(source: &str) -> Result<Frame> {
    railroad_fitted(source, None)
}

pub(super) fn railroad_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The railroad diagram exceeds the 16 MiB input limit".into());
    }
    let (title, body) = collect_body(source)?;
    let rules = parse_rules(&body)?;
    if rules.is_empty() {
        return Err("A railroad diagram needs at least one grammar rule".into());
    }
    render::draw(title.as_deref(), &rules, max_width)
}

// Leave comments between a rule name and its assignment to the lexer.
fn title_value(text: &str) -> Option<&str> {
    let value = super::strip_inline_comment(text.strip_prefix("title ")?);
    (!value.is_empty() && !value.starts_with(['=', ':']) && !value.starts_with("/*"))
        .then_some(value)
}

fn collect_body(source: &str) -> Result<(Option<String>, String)> {
    let (mut started, mut title, mut body) = (false, None, String::new());
    let (mut in_acc, mut acc_line) = (false, 0);
    super::mermaid_lines(source, |number, raw| {
        let line = raw.trim().replace('\t', " ");
        // A rule called accTitle or accDescr can start with a ::= assignment.
        let metadata = started
            && !line
                .split_once(':')
                .is_some_and(|(_, tail)| tail.starts_with(":="));
        if body.is_empty()
            && handle_block_or_acc(&line, number, metadata, &mut in_acc, &mut acc_line)
        {
            return Ok(());
        }
        let mut text = line.as_str();
        if !started {
            let head = super::strip_inline_comment(text);
            let keyword = head.split_once(' ').map_or(head, |(word, _)| word);
            if !HEADERS.contains(&keyword) {
                return Err(format!("Line {number}: expected {}", HEADERS.join(" or ")));
            }
            started = true;
            text = text[keyword.len()..].trim_start();
            if text.is_empty() || text.starts_with("%%") {
                return Ok(());
            }
        }
        // Once the grammar starts a line may belong to a multiline comment or literal.
        if body.is_empty()
            && let Some(value) = title_value(text)
        {
            title = Some(parse_title(number, "railroad", value)?);
            return Ok(());
        }
        body.push_str(text);
        body.push('\n');
        Ok(())
    })?;
    if !started {
        return Err(format!("Expected {}", HEADERS.join(" or ")));
    }
    if in_acc {
        return Err(format!(
            "The accDescr block opened on line {acc_line} is not closed"
        ));
    }
    Ok((title, body))
}

pub(super) enum Expr {
    Terminal(String),
    NonTerminal(String),
    Special(String),
    Seq(Vec<Expr>),
    Optional(Box<Expr>),
    ZeroOrMore(Box<Expr>),
    OneOrMore(Box<Expr>),
}

#[derive(Clone, PartialEq, Eq)]
enum Tok {
    Ident(String),
    Str(String),
    Sym(char),
    Assign,
}

fn scan_token(rest: &str) -> Result<(Tok, &str)> {
    let b = rest.as_bytes()[0];
    if matches!(b, b'"' | b'\'') {
        return read_quoted(rest);
    }
    if let Some(tail) = rest.strip_prefix("::=").or_else(|| rest.strip_prefix('=')) {
        return Ok((Tok::Assign, tail));
    }
    if b.is_ascii_alphanumeric() || b == b'_' {
        let tail = rest[1..].trim_start_matches(|ch: char| ch.is_ascii_alphanumeric() || ch == '_');
        return Ok((Tok::Ident(rest[..rest.len() - tail.len()].into()), tail));
    }
    Ok((Tok::Sym(char::from(b)), &rest[1..]))
}

// Bound the token buffer even for malformed input made entirely of punctuation.
const MAX_TOKENS: usize = MAX_NODES * 8;

fn tokenize(mut input: &str) -> Result<Vec<Tok>> {
    let mut out = Vec::new();
    while !input.is_empty() {
        let rest = input.trim_start();
        if rest.is_empty() {
            break;
        }
        if rest.starts_with("%%") {
            input = rest.split_once('\n').map_or("", |(_, tail)| tail);
        } else if let Some(comment) = rest.strip_prefix("/*") {
            input = comment
                .split_once("*/")
                .ok_or("Unclosed railroad comment")?
                .1;
        } else {
            if out.len() == MAX_TOKENS {
                return Err(format!("Railroad diagram exceeds {MAX_TOKENS} tokens"));
            }
            let (tok, tail) = scan_token(rest)?;
            out.push(tok);
            input = tail;
        }
    }
    Ok(out)
}

fn read_quoted(input: &str) -> Result<(Tok, &str)> {
    let mut chars = input.chars();
    let quote = chars.next().expect("opening quote");
    let mut value = String::new();
    while let Some(ch) = chars.next() {
        if ch == quote {
            return Ok((
                Tok::Str(super::decode_entities(&value.replace('\n', " "))?),
                chars.as_str(),
            ));
        }
        if ch == '\\' {
            let Some(next) = chars.next() else { break };
            value.push(next);
        } else {
            value.push(ch);
        }
    }
    Err("Unterminated string literal in railroad diagram".into())
}

struct Parser {
    toks: std::vec::IntoIter<Tok>,
    nodes: usize,
}

fn parse_rules(body: &str) -> Result<Vec<(String, Expr)>> {
    let mut p = Parser {
        toks: tokenize(body)?.into_iter(),
        nodes: 0,
    };
    let mut rules = Vec::new();
    while p.peek().is_some() {
        if rules.len() == MAX_RULES {
            return Err(format!("A railroad diagram has at most {MAX_RULES} rules"));
        }
        let Some(Tok::Ident(name)) = p.next_tok() else {
            return Err("Expected a rule name in railroad diagram".into());
        };
        if !matches!(p.next_tok(), Some(Tok::Assign)) {
            return Err(format!("Expected assignment after rule `{name}`"));
        }
        let expr = p.parse_ir(0)?;
        if !matches!(p.next_tok(), Some(Tok::Sym(';'))) {
            return Err(format!("Expected `;` after rule `{name}`"));
        }
        rules.push((name, expr));
    }
    Ok(rules)
}

impl Parser {
    fn peek(&self) -> Option<&Tok> {
        self.toks.as_slice().first()
    }

    fn next_tok(&mut self) -> Option<Tok> {
        self.toks.next()
    }

    fn bump_node(&mut self, depth: usize) -> Result<()> {
        if depth >= MAX_DEPTH {
            return Err(format!(
                "Railroad expression exceeds {MAX_DEPTH} nesting levels"
            ));
        }
        if self.nodes == MAX_NODES {
            return Err(format!("Railroad diagram exceeds {MAX_NODES} elements"));
        }
        self.nodes += 1;
        Ok(())
    }

    fn parse_ir(&mut self, depth: usize) -> Result<Expr> {
        self.bump_node(depth)?;
        let Some(Tok::Ident(name)) = self.next_tok() else {
            return Err("Expected railroad IR constructor".into());
        };
        if !matches!(self.next_tok(), Some(Tok::Sym('('))) {
            return Err(format!("Expected `(` after `{name}`"));
        }
        let child_depth = depth + 1;
        let expr = match name.as_str() {
            "terminal" => Expr::Terminal(self.expect_str(&name)?),
            "nonterminal" => Expr::NonTerminal(self.expect_str(&name)?),
            "special" => Expr::Special(self.expect_str(&name)?),
            "optional" => Expr::Optional(Box::new(self.parse_ir(child_depth)?)),
            "zeroOrMore" => Expr::ZeroOrMore(Box::new(self.parse_ir(child_depth)?)),
            "oneOrMore" => Expr::OneOrMore(Box::new(self.parse_ir(child_depth)?)),
            "sequence" => Expr::Seq(self.parse_ir_list(child_depth)?),
            _ => return Err(format!("Unknown railroad IR constructor `{name}`")),
        };
        if !matches!(self.next_tok(), Some(Tok::Sym(')'))) {
            return Err(format!("Expected `)` to close `{name}`"));
        }
        Ok(expr)
    }

    fn expect_str(&mut self, name: &str) -> Result<String> {
        match self.next_tok() {
            Some(Tok::Str(s)) => Ok(s),
            _ => Err(format!("Expected string argument to `{name}`")),
        }
    }

    fn parse_ir_list(&mut self, depth: usize) -> Result<Vec<Expr>> {
        let mut items = vec![self.parse_ir(depth)?];
        while matches!(self.peek(), Some(Tok::Sym(','))) {
            self.next_tok();
            items.push(self.parse_ir(depth)?);
        }
        Ok(items)
    }
}

#[cfg(test)]
mod tests;
