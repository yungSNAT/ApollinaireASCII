// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid railroad syntax diagrams with explicit constructors or grammar rules.
//! Draw choices, optional tracks and repetition loops in printable ASCII.

mod render;

use super::{handle_block_or_acc, parse_title};
use crate::{Frame, MAX_INPUT_BYTES, Result};

const HEADERS: &[&str] = &[
    "railroad-beta",
    "railroad-ebnf-beta",
    "railroad-abnf-beta",
    "railroad-peg-beta",
    "railroad",
    "railroad-ebnf",
    "railroad-abnf",
    "railroad-peg",
];
const MAX_RULES: usize = 64;
const MAX_DEPTH: usize = 32;
const MAX_NODES: usize = 512;

/// Draw a Mermaid railroad diagram from explicit constructors, EBNF, ABNF or PEG.
///
/// ```
/// use apollinaire_ascii::diagram::railroad;
/// let chart = railroad(r#"railroad-beta sign = sequence(terminal("+"), nonterminal("digit")) ;"#)?;
/// assert!(chart.text().contains("sign:"));
/// assert!(chart.text().contains("\"+\""));
/// # Ok::<(), String>(())
/// ```
pub fn railroad(source: &str) -> Result<Frame> {
    super::with_front_title(source, railroad_fitted)
}

pub(super) fn railroad_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    if source.len() > MAX_INPUT_BYTES {
        return Err("The railroad diagram exceeds the 16 MiB input limit".into());
    }
    let mut numbers = Vec::new();
    let (dialect, title, body) = collect_body(source, &mut numbers)?;
    let mut at = 0;
    let rules = parse_rules(dialect, &body, &mut at).map_err(|error| {
        let number = numbers.get(at).or(numbers.last()).unwrap_or(&1);
        format!("Line {number}: {error}")
    })?;
    if rules.is_empty() {
        return Err("A railroad diagram needs at least one grammar rule".into());
    }
    render::draw(title.as_deref(), &rules, max_width)
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Dialect {
    Ir,
    Ebnf,
    Abnf,
    Peg,
}

fn header_dialect(word: &str) -> Option<Dialect> {
    match word {
        "railroad-beta" | "railroad" => Some(Dialect::Ir),
        "railroad-ebnf-beta" | "railroad-ebnf" => Some(Dialect::Ebnf),
        "railroad-abnf-beta" | "railroad-abnf" => Some(Dialect::Abnf),
        "railroad-peg-beta" | "railroad-peg" => Some(Dialect::Peg),
        _ => None,
    }
}

// Leave comments between a rule name and its assignment to the lexer.
fn title_value(text: &str, dialect: Option<Dialect>) -> Option<&str> {
    let value = super::strip_inline_comment(text.strip_prefix("title ")?);
    (!value.is_empty()
        && !value.starts_with(['=', ':'])
        && !value.starts_with("/*")
        && (dialect != Some(Dialect::Ebnf) || !value.starts_with("(*"))
        && (dialect != Some(Dialect::Peg) || (!value.starts_with('#') && !value.starts_with("<-"))))
    .then_some(value)
}

/// The dialect, title and grammar, with the source line of each line of the grammar.
fn collect_body(
    source: &str,
    numbers: &mut Vec<usize>,
) -> Result<(Dialect, Option<String>, String)> {
    let (mut dialect, mut title, mut body) = (None, None, String::new());
    let (mut in_acc, mut acc_line) = (false, 0);
    super::mermaid_lines(source, |number, raw| {
        let line = raw.trim().replace('\t', " ");
        // A rule called accTitle or accDescr can start with a ::= assignment.
        let metadata = dialect.is_some()
            && !line
                .split_once(':')
                .is_some_and(|(_, tail)| tail.starts_with(":="));
        if body.is_empty()
            && handle_block_or_acc(&line, number, metadata, &mut in_acc, &mut acc_line)
        {
            return Ok(());
        }
        let mut text = line.as_str();
        if dialect.is_none() {
            let head = super::strip_inline_comment(text);
            let keyword = head.split_once(' ').map_or(head, |(word, _)| word);
            dialect = header_dialect(keyword);
            if dialect.is_none() {
                return Err(format!("Line {number}: expected {}", HEADERS.join(" or ")));
            }
            text = text[keyword.len()..].trim_start();
            if text.is_empty() || text.starts_with("%%") {
                return Ok(());
            }
        }
        // Once the grammar starts a line may belong to a multiline comment or literal.
        if body.is_empty()
            && let Some(value) = title_value(text, dialect)
        {
            title = Some(parse_title(number, "railroad", value)?);
            return Ok(());
        }
        body.push_str(text);
        body.push('\n');
        numbers.push(number);
        Ok(())
    })?;
    let kind = dialect.ok_or_else(|| format!("Expected {}", HEADERS.join(" or ")))?;
    if in_acc {
        return Err(format!(
            "The accDescr block opened on line {acc_line} is not closed"
        ));
    }
    Ok((kind, title, body))
}

pub(super) enum Expr {
    Terminal(String),
    NonTerminal(String),
    Special(String),
    Seq(Vec<Expr>),
    Choice(Vec<Expr>),
    Optional(Box<Expr>),
    ZeroOrMore(Box<Expr>),
    OneOrMore(Box<Expr>),
}

impl Expr {
    fn check_nesting(&self, remaining: usize) -> Result<()> {
        let left = remaining
            .checked_sub(1)
            .ok_or_else(|| format!("the railroad expression exceeds {MAX_DEPTH} nesting levels"))?;
        match self {
            Self::Seq(items) | Self::Choice(items) => {
                items.iter().try_for_each(|item| item.check_nesting(left))
            }
            Self::Optional(item) | Self::ZeroOrMore(item) | Self::OneOrMore(item) => {
                item.check_nesting(left)
            }
            _ => Ok(()),
        }
    }
}

#[derive(Clone, PartialEq, Eq)]
enum Tok {
    Ident(String),
    Str(String),
    Special(String),
    Repeat(String),
    Sym(char),
    Assign,
}

fn scan_token(dialect: Dialect, rest: &str, attached: bool) -> Result<(Tok, &str)> {
    let b = rest.as_bytes()[0];
    if matches!(b, b'"' | b'\'') {
        return read_quoted(rest);
    }
    if b == b'?' && dialect == Dialect::Ebnf && !attached {
        let (label, tail) = rest[1..]
            .split_once('?')
            .ok_or("unclosed special sequence in railroad diagram")?;
        return Ok((
            Tok::Special(super::decode_entities(&label.trim().replace('\n', " "))?),
            tail,
        ));
    }
    if let Some(tail) = rest.strip_prefix("::=").or_else(|| rest.strip_prefix('=')) {
        return Ok((Tok::Assign, tail));
    }
    if dialect == Dialect::Peg
        && let Some(tail) = rest.strip_prefix("<-")
    {
        return Ok((Tok::Assign, tail));
    }
    if dialect == Dialect::Ebnf && b.is_ascii_digit() {
        return Err("quote numeric terminals. Counted EBNF repetition is not supported".into());
    }
    if dialect == Dialect::Abnf && (b.is_ascii_digit() || b == b'*') {
        let digits = |c: char| c.is_ascii_digit();
        let min = rest.trim_start_matches(digits);
        let tail = min
            .strip_prefix('*')
            .map_or(min, |s| s.trim_start_matches(digits));
        return Ok((Tok::Repeat(rest[..rest.len() - tail.len()].into()), tail));
    }
    if dialect == Dialect::Abnf && b == b'%' {
        return abnf_code(rest);
    }
    if b.is_ascii_alphanumeric() || b == b'_' {
        let tail = rest[1..].trim_start_matches(|ch: char| {
            ch.is_ascii_alphanumeric() || ch == '_' || (ch == '-' && dialect == Dialect::Abnf)
        });
        return Ok((Tok::Ident(rest[..rest.len() - tail.len()].into()), tail));
    }
    Ok((Tok::Sym(char::from(b)), &rest[1..]))
}

fn abnf_code(rest: &str) -> Result<(Tok, &str)> {
    let radix = match rest.as_bytes().get(1) {
        Some(b'b' | b'B') => 2,
        Some(b'd' | b'D') => 10,
        Some(b'x' | b'X') => 16,
        _ => return Err("only numeric ABNF % values are supported".into()),
    };
    let tail =
        rest[2..].trim_start_matches(|c: char| c.is_ascii_alphanumeric() || matches!(c, '.' | '-'));
    let code = &rest[..rest.len() - tail.len()];
    let digits = |s: &str| !s.is_empty() && s.chars().all(|c| c.is_digit(radix));
    let valid = match code[2..].split_once('-') {
        Some((a, b)) => digits(a) && digits(b),
        None => code[2..].split('.').all(digits),
    };
    if !valid {
        return Err("invalid numeric ABNF value".into());
    }
    Ok((Tok::Str(code.into()), tail))
}

// Bound the token buffer even for malformed input made entirely of punctuation.
const MAX_TOKENS: usize = MAX_NODES * 8;

/// The tokens of `input`, each with its line; `line` is left where reading stopped.
fn tokenize(dialect: Dialect, mut input: &str, line: &mut usize) -> Result<Vec<(usize, Tok)>> {
    let breaks = |text: &str| text.bytes().filter(|b| *b == b'\n').count();
    let mut out = Vec::new();
    let mut after_comment = false;
    while !input.is_empty() {
        let rest = input.trim_start();
        if rest.is_empty() {
            break;
        }
        *line += breaks(&input[..input.len() - rest.len()]);
        if rest.starts_with("%%") || (dialect == Dialect::Peg && rest.starts_with('#')) {
            input = rest.find('\n').map_or("", |end| &rest[end..]);
            after_comment = true;
        } else if rest.starts_with("/*") || (dialect == Dialect::Ebnf && rest.starts_with("(*")) {
            let end = if rest.starts_with("/*") { "*/" } else { "*)" };
            input = rest[2..]
                .split_once(end)
                .ok_or("unclosed railroad comment")?
                .1;
            *line += breaks(&rest[..rest.len() - input.len()]);
            after_comment = true;
        } else {
            if out.len() == MAX_TOKENS {
                return Err(format!("the railroad diagram exceeds {MAX_TOKENS} tokens"));
            }
            let attached = matches!(
                out.last().map(|(_, token)| token),
                Some(
                    Tok::Str(_)
                        | Tok::Ident(_)
                        | Tok::Special(_)
                        | Tok::Sym(')' | ']' | '}' | '?' | '*' | '+')
                )
            ) && !after_comment
                && input.len() == rest.len();
            let (tok, tail) = scan_token(dialect, rest, attached)?;
            out.push((*line, tok));
            *line += breaks(&rest[..rest.len() - tail.len()]);
            input = tail;
            after_comment = false;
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
    Err("unterminated string literal in railroad diagram".into())
}

struct Parser<'a> {
    dialect: Dialect,
    toks: std::vec::IntoIter<(usize, Tok)>,
    /// The line of the last token taken.
    line: &'a mut usize,
    nodes: usize,
}

/// The rules of `body`; `line` is left at the line of the last token read.
fn parse_rules(dialect: Dialect, body: &str, line: &mut usize) -> Result<Vec<(String, Expr)>> {
    let toks = tokenize(dialect, body, line)?.into_iter();
    let mut p = Parser {
        dialect,
        toks,
        line,
        nodes: 0,
    };
    let mut rules = Vec::new();
    while p.peek().is_some() {
        if rules.len() == MAX_RULES {
            return Err(format!("a railroad diagram has at most {MAX_RULES} rules"));
        }
        let Some(Tok::Ident(name)) = p.next_tok() else {
            return Err("expected a rule name in railroad diagram".into());
        };
        if !p.take(&Tok::Assign) {
            return Err(format!("expected assignment after rule `{name}`"));
        }
        let expr = match p.dialect {
            Dialect::Ir => p.parse_ir(0)?,
            _ => p.parse_choice(0)?,
        };
        if !p.take(&Tok::Sym(';')) {
            return Err(format!("expected `;` after rule `{name}`"));
        }
        expr.check_nesting(MAX_DEPTH)?;
        rules.push((name, expr));
    }
    Ok(rules)
}

impl Parser<'_> {
    fn peek(&self) -> Option<&Tok> {
        self.toks.as_slice().first().map(|(_, token)| token)
    }

    fn next_tok(&mut self) -> Option<Tok> {
        let (line, token) = self.toks.next()?;
        *self.line = line;
        Some(token)
    }

    /// Take `token` if it is next.
    fn take(&mut self, token: &Tok) -> bool {
        let next = self.peek() == Some(token);
        if next {
            self.next_tok();
        }
        next
    }

    fn bump_node(&mut self, depth: usize) -> Result<()> {
        if depth >= MAX_DEPTH {
            return Err(format!(
                "the railroad expression exceeds {MAX_DEPTH} nesting levels"
            ));
        }
        if self.nodes == MAX_NODES {
            return Err(format!("the railroad diagram exceeds {MAX_NODES} elements"));
        }
        self.nodes += 1;
        Ok(())
    }

    fn parse_ir(&mut self, depth: usize) -> Result<Expr> {
        self.bump_node(depth)?;
        let Some(Tok::Ident(name)) = self.next_tok() else {
            return Err("expected railroad IR constructor".into());
        };
        if !self.take(&Tok::Sym('(')) {
            return Err(format!("expected `(` after `{name}`"));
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
            "choice" => Expr::Choice(self.parse_ir_list(child_depth)?),
            _ => return Err(format!("unknown railroad IR constructor `{name}`")),
        };
        if !self.take(&Tok::Sym(')')) {
            return Err(format!("expected `)` to close `{name}`"));
        }
        Ok(expr)
    }

    fn expect_str(&mut self, name: &str) -> Result<String> {
        match self.next_tok() {
            Some(Tok::Str(s)) => Ok(s),
            _ => Err(format!("expected string argument to `{name}`")),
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

    fn parse_choice(&mut self, depth: usize) -> Result<Expr> {
        let sep = if self.dialect == Dialect::Ebnf {
            '|'
        } else {
            '/'
        };
        let mut alts = vec![self.parse_seq(depth)?];
        while self.peek() == Some(&Tok::Sym(sep)) {
            self.next_tok();
            alts.push(self.parse_seq(depth)?);
        }
        Ok(if alts.len() == 1 {
            alts.remove(0)
        } else {
            Expr::Choice(alts)
        })
    }

    fn parse_seq(&mut self, depth: usize) -> Result<Expr> {
        let mut items = Vec::new();
        while !matches!(
            self.peek(),
            None | Some(Tok::Sym(';' | '|' | '/' | ')' | ']' | '}'))
        ) {
            if self.dialect == Dialect::Ebnf
                && let Some(&Tok::Sym(op @ (',' | '-'))) = self.peek()
            {
                self.next_tok();
                if op == '-' {
                    let left = items
                        .pop()
                        .ok_or("missing left operand in railroad exception")?;
                    let right = self.parse_atom(depth)?;
                    items.push(Expr::Seq(vec![
                        Expr::Special("match".into()),
                        left,
                        Expr::Special("except".into()),
                        right,
                        Expr::Special("end".into()),
                    ]));
                    continue;
                }
                if items.is_empty() {
                    return Err("expected an expression before a railroad comma".into());
                }
            }
            items.push(self.parse_atom(depth)?);
        }
        if items.is_empty() {
            return Err("empty expression in railroad rule".into());
        }
        Ok(if items.len() == 1 {
            items.remove(0)
        } else {
            Expr::Seq(items)
        })
    }

    fn parse_atom(&mut self, depth: usize) -> Result<Expr> {
        self.bump_node(depth)?;
        if self.dialect == Dialect::Peg
            && let Some(&Tok::Sym(op @ ('&' | '!'))) = self.peek()
        {
            self.next_tok();
            let inner = self.parse_atom(depth + 1)?;
            return Ok(Expr::Seq(vec![
                Expr::Special(op.to_string()),
                inner,
                Expr::Special("end".into()),
            ]));
        }
        if let Some(Tok::Repeat(spec)) = self.peek() {
            let spec = spec.clone();
            self.next_tok();
            let inner = self.parse_primary(depth)?;
            return Ok(match spec.as_str() {
                "*" | "0*" => Expr::ZeroOrMore(Box::new(inner)),
                "1*" => Expr::OneOrMore(Box::new(inner)),
                _ => Expr::Seq(vec![
                    Expr::Special(format!("repeat {spec}")),
                    inner,
                    Expr::Special("end".into()),
                ]),
            });
        }
        let mut node = self.parse_primary(depth)?;
        while let Some(&Tok::Sym(op @ ('?' | '*' | '+'))) = self.peek() {
            self.bump_node(depth)?;
            self.next_tok();
            node = match op {
                '?' => Expr::Optional(Box::new(node)),
                '*' => Expr::ZeroOrMore(Box::new(node)),
                _ => Expr::OneOrMore(Box::new(node)),
            };
        }
        Ok(node)
    }

    fn parse_primary(&mut self, depth: usize) -> Result<Expr> {
        match self.next_tok() {
            Some(Tok::Str(s)) => Ok(Expr::Terminal(s)),
            Some(Tok::Ident(s)) => Ok(Expr::NonTerminal(s)),
            Some(Tok::Special(s)) => Ok(Expr::Special(s)),
            Some(Tok::Sym('.')) if self.dialect == Dialect::Peg => Ok(Expr::Special("any".into())),
            Some(Tok::Sym('(')) => {
                let inner = self.parse_choice(depth + 1)?;
                self.close_group(')', inner)
            }
            Some(Tok::Sym('[')) if self.dialect != Dialect::Peg => {
                let inner = self.parse_choice(depth + 1)?;
                self.close_group(']', inner)
                    .map(|e| Expr::Optional(Box::new(e)))
            }
            Some(Tok::Sym('{')) if self.dialect == Dialect::Ebnf => {
                let inner = self.parse_choice(depth + 1)?;
                self.close_group('}', inner)
                    .map(|e| Expr::ZeroOrMore(Box::new(e)))
            }
            _ => Err("unexpected token in railroad rule".into()),
        }
    }

    fn close_group(&mut self, close: char, inner: Expr) -> Result<Expr> {
        if !self.take(&Tok::Sym(close)) {
            return Err(format!("unclosed group before `{close}` in railroad rule"));
        }
        Ok(inner)
    }
}

#[cfg(test)]
mod dialect_tests;
#[cfg(test)]
mod tests;
