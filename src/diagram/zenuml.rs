// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Mermaid ZenUML sequence diagrams (`zenuml`) translated into participant lifelines, messages,
//! nested sync calls and control blocks; see [`zenuml`].

use super::{parse_kind_lines, parse_title, prepend_title};
use crate::{Frame, Result};

/// Draw a Mermaid ZenUML sequence diagram (`zenuml`) in printable ASCII.
///
/// ```
/// use apollinaire_ascii::diagram::zenuml;
/// let chart = zenuml("zenuml\n  title Demo\n  Alice->Bob: Hi\n  Bob->Alice: Hello")?;
/// assert!(chart.text().contains("Demo"));
/// assert!(chart.text().contains("Alice"));
/// # Ok::<(), String>(())
/// ```
pub fn zenuml(source: &str) -> Result<Frame> {
    super::with_front_title(source, zenuml_fitted)
}

pub(super) fn zenuml_fitted(source: &str, max_width: Option<usize>) -> Result<Frame> {
    let mut tr = Translator {
        caller: "Client".into(),
        ..Translator::default()
    };
    parse_kind_lines(
        source,
        "zenuml diagram",
        &["zenuml"],
        true,
        |number, _, line| tr.line(number, line),
    )?;
    if !tr.blocks.is_empty() {
        return Err("Unclosed `{` block in zenuml diagram".into());
    }
    if tr.reply {
        return Err("A zenuml reply needs a following message".into());
    }
    let frame = super::sequence::translated(&tr.statements, max_width)?;
    prepend_title(frame, tr.title.as_deref(), max_width, "zenuml diagram")
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Branch {
    If,
    Try,
    Catch,
}

enum Block {
    Call {
        caller: String,
        assign: Option<String>,
        return_to: Option<String>,
    },
    Control(Option<Branch>),
    Par {
        started: bool,
    },
}

#[derive(Default)]
struct Translator {
    title: Option<String>,
    statements: Vec<(usize, String)>,
    caller: String,
    blocks: Vec<Block>,
    closed: Option<Branch>,
    reply: bool,
    count: usize,
}

/// Skip quoted strings and contractions. Return an unmatched opening quote for the line
/// parser to report before it can swallow another message.
fn unquoted(text: &str) -> impl Iterator<Item = (usize, char)> {
    let mut chars = text.char_indices();
    std::iter::from_fn(move || {
        loop {
            let (at, ch) = chars.next()?;
            if ch == '\'' && super::characters::ends_in_word(&text[..at]) {
                continue;
            }
            if !matches!(ch, '"' | '\'') {
                return Some((at, ch));
            }
            loop {
                match chars.next() {
                    Some((_, '\\')) => {
                        chars.next();
                    }
                    Some((_, end)) if end == ch => break,
                    Some(_) => {}
                    None => return Some((at, ch)),
                }
            }
        }
    })
}

fn unquote(raw: &str) -> &str {
    let text = raw.trim();
    match text.as_bytes() {
        [b'"', .., b'"'] | [b'\'', .., b'\''] => &text[1..text.len() - 1],
        _ => text,
    }
}

fn clean_ident(number: usize, raw: &str) -> Result<String> {
    let name = unquote(raw);
    if name.len() > crate::MAX_WIDTH {
        return Err(format!(
            "Line {number}: participant name exceeds the canvas width"
        ));
    }
    if !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_') {
        return Err(format!(
            "Line {number}: use an alias for a participant name containing punctuation or spaces"
        ));
    }
    Ok(name.to_owned())
}

fn condition<'a>(body: &'a str, name: &str) -> Option<&'a str> {
    let rest = body.strip_prefix(name)?.trim();
    if rest.is_empty() {
        return Some("");
    }
    let inner = rest.strip_prefix('(')?.strip_suffix(')')?;
    let mut depth = 0usize;
    for (_, ch) in unquoted(inner) {
        match ch {
            '(' => depth += 1,
            ')' => depth = depth.checked_sub(1)?,
            _ => {}
        }
    }
    (depth == 0).then_some(inner.trim())
}

fn message_operator(body: &str) -> Option<(usize, char)> {
    unquoted(body).find(|&(i, c)| {
        matches!(c, '(' | '.' | '=') || body[i..].starts_with("->") || body[i..].starts_with(" as ")
    })
}

fn check_method(number: usize, call: &str) -> Result<()> {
    let name = call.split(['(', ')']).next().unwrap_or_default().trim();
    if name.is_empty() || condition(call, name).is_none() {
        return Err(format!("Line {number}: invalid zenuml method call"));
    }
    Ok(())
}

impl Translator {
    fn line(&mut self, number: usize, text: &str) -> Result<()> {
        let mut start = 0;
        for (at, ch) in unquoted(text) {
            match ch {
                '"' | '\'' => return Err(format!("Line {number}: unclosed zenuml quote")),
                '/' if text[at..].starts_with("//") => {
                    return self.statement(number, text[start..at].trim());
                }
                '{' => self.statement(number, text[start..=at].trim())?,
                '}' | ';' => {
                    self.statement(number, text[start..at].trim())?;
                    if ch == '}' {
                        self.close(number)?;
                    }
                }
                _ => continue,
            }
            start = at + 1;
        }
        self.statement(number, text[start..].trim())
    }

    fn statement(&mut self, number: usize, stmt: &str) -> Result<()> {
        if stmt.is_empty() {
            return Ok(());
        }
        self.count += 1;
        if self.count > super::Budget::STRICT.max_statements {
            return Err(format!("Line {number}: too many zenuml statements"));
        }
        let closed = self.closed.take();
        if self.reply && !matches!(message_operator(stmt), Some((_, '-'))) {
            return Err(format!("Line {number}: expected an asynchronous reply"));
        }
        if matches!(stmt, "@return" | "@reply") {
            self.reply = true;
            return Ok(());
        }
        if let Some(rest) = stmt.strip_prefix("title ") {
            if !self.blocks.is_empty() || stmt.ends_with('{') || self.reply {
                return Err(format!("Line {number}: expected a top-level zenuml title"));
            }
            self.title = Some(parse_title(number, "zenuml", rest)?);
            return Ok(());
        }
        let opens = stmt.ends_with('{');
        let body = stmt.strip_suffix('{').unwrap_or(stmt).trim();
        if opens && self.branch(number, body, closed)? {
            return Ok(());
        }
        if let Some(Block::Par { started }) = self.blocks.last_mut() {
            if *started {
                self.statements.push((number, "and".into()));
            }
            *started = true;
        }
        if opens && self.control(number, body) {
            return Ok(());
        }
        self.message(number, body, opens)
    }

    fn close(&mut self, number: usize) -> Result<()> {
        if self.reply {
            return Err(format!("Line {number}: missing reply before closing brace"));
        }
        self.closed = None;
        match self.blocks.pop() {
            Some(Block::Call { caller, assign, .. }) => {
                if let Some(var) = assign {
                    self.statements
                        .push((number, format!("{}-->>{caller}: {var}", self.caller)));
                }
                self.caller = caller;
            }
            Some(kind) => {
                if let Block::Control(next) = kind {
                    self.closed = next;
                }
                self.statements.push((number, "end".into()));
            }
            None => return Err(format!("Line {number}: unmatched zenuml closing brace")),
        }
        Ok(())
    }

    fn control(&mut self, number: usize, body: &str) -> bool {
        let (text, block) = if let Some(cond) = ["while", "forEach", "foreach", "for", "loop"]
            .iter()
            .find_map(|name| condition(body, name))
        {
            let label = if cond.is_empty() { "loop" } else { cond };
            (format!("loop {label}"), Block::Control(None))
        } else if let Some(cond) = condition(body, "if") {
            let label = if cond.is_empty() { "if" } else { cond };
            (format!("alt {label}"), Block::Control(Some(Branch::If)))
        } else {
            match body {
                "opt" => ("opt".into(), Block::Control(None)),
                "par" => ("par".into(), Block::Par { started: false }),
                "try" => ("alt try".into(), Block::Control(Some(Branch::Try))),
                _ => return false,
            }
        };
        self.statements.push((number, text));
        self.blocks.push(block);
        true
    }

    fn branch(&mut self, number: usize, body: &str, closed: Option<Branch>) -> Result<bool> {
        let (text, next, allowed) = if let Some(cond) = condition(body, "else if") {
            (
                format!("else {cond}"),
                Some(Branch::If),
                closed == Some(Branch::If),
            )
        } else if body == "else" {
            ("else".into(), None, closed == Some(Branch::If))
        } else if condition(body, "catch").is_some() {
            (
                format!("else {body}"),
                Some(Branch::Catch),
                closed == Some(Branch::Try),
            )
        } else if body == "finally" {
            (
                "finally".into(),
                None,
                matches!(closed, Some(Branch::Try | Branch::Catch)),
            )
        } else {
            return Ok(false);
        };
        if !allowed {
            return Err(format!("Line {number}: unmatched zenuml branch {body}"));
        }
        // Cleanup follows the whole alternative, even when no exception was raised.
        if body != "finally" {
            self.statements.pop();
        }
        self.statements.push((number, text));
        self.blocks.push(Block::Control(next));
        Ok(true)
    }

    fn message(&mut self, number: usize, body: &str, opens: bool) -> Result<()> {
        if !self.reply
            && let Some(remaining) = body.strip_prefix("return")
            && (remaining.is_empty() || remaining.starts_with(char::is_whitespace))
        {
            if opens {
                return Err(format!("Line {number}: return cannot open a block"));
            }
            return self.return_message(number, remaining.trim());
        }
        if let Some(name) = condition(body, "@Starter") {
            if opens || !self.blocks.is_empty() {
                return Err(format!(
                    "Line {number}: expected a top-level zenuml starter"
                ));
            }
            self.caller = clean_ident(number, name)?;
            return self.participant(number, name);
        }
        let first = message_operator(body);
        if let Some((i, '-')) = first {
            let from = clean_ident(number, &body[..i])?;
            let rhs = &body[i + 2..];
            let Some((end, _)) = unquoted(rhs).find(|&(_, ch)| matches!(ch, ':' | '.')) else {
                return Err(format!("Line {number}: missing zenuml message"));
            };
            let callee = clean_ident(number, &rhs[..end])?;
            let msg = rhs[end + 1..].trim();
            if from.is_empty() || callee.is_empty() || msg.is_empty() {
                return Err(format!("Line {number}: incomplete zenuml message"));
            }
            if rhs.as_bytes()[end] == b'.' {
                check_method(number, msg)?;
            }
            let arrow = if std::mem::take(&mut self.reply) {
                if from == self.caller {
                    let _ = Self::reply_target(&mut self.blocks, Some(&callee));
                }
                "-->>"
            } else {
                "->>"
            };
            self.statements
                .push((number, format!("{from}{arrow}{callee}: {msg}")));
            if opens {
                self.call(callee, None, Some(from));
            }
            return Ok(());
        }
        self.sync(number, body, first, opens)
    }

    fn reply_target<'a>(blocks: &'a mut [Block], explicit: Option<&str>) -> Option<&'a str> {
        for block in blocks.iter_mut().rev() {
            if let Block::Call {
                caller,
                assign,
                return_to,
            } = block
            {
                let to = return_to.as_deref().unwrap_or(caller);
                if explicit.is_none_or(|target| target == to) {
                    *assign = None;
                }
                return Some(to);
            }
        }
        None
    }

    fn return_message(&mut self, number: usize, value: &str) -> Result<()> {
        let to = Self::reply_target(&mut self.blocks, None)
            .ok_or_else(|| format!("Line {number}: return outside a zenuml call"))?;
        let text = if value.is_empty() { "return" } else { value };
        self.statements
            .push((number, format!("{}-->>{to}: {text}", self.caller)));
        Ok(())
    }

    fn call(&mut self, callee: String, assign: Option<String>, return_to: Option<String>) {
        let caller = std::mem::replace(&mut self.caller, callee);
        self.blocks.push(Block::Call {
            caller,
            assign,
            return_to,
        });
    }

    fn sync(
        &mut self,
        number: usize,
        body: &str,
        first: Option<(usize, char)>,
        opens: bool,
    ) -> Result<()> {
        let (assign, call) = match first {
            Some((i, '=')) => (
                body[..i].split_whitespace().next_back().map(str::to_owned),
                body[i + 1..].trim(),
            ),
            Some((_, ' ')) if opens => {
                return Err(format!("Line {number}: participant cannot open a block"));
            }
            Some((_, ' ')) => return self.participant(number, body),
            _ => (None, body),
        };
        let name = call.split_once('(').map_or(call, |(name, _)| name.trim());
        if matches!(name, "if" | "while" | "catch" | "else if" | "for" | "loop") {
            return Err(format!("Line {number}: invalid zenuml control block"));
        }
        let (callee, msg) = if let Some(target) = name.strip_prefix("new ") {
            (clean_ident(number, target)?, call)
        } else if let Some((i, '.')) = unquoted(call).find(|&(_, ch)| matches!(ch, '.' | '(')) {
            (clean_ident(number, &call[..i])?, call[i + 1..].trim())
        } else if call.contains('(') {
            (self.caller.clone(), call)
        } else if opens {
            return Err(format!(
                "Line {number}: expected a zenuml call or control block"
            ));
        } else {
            return self.participant(number, body);
        };
        if callee.is_empty() || msg.is_empty() {
            return Err(format!("Line {number}: empty zenuml method or participant"));
        }
        check_method(number, msg)?;
        self.statements
            .push((number, format!("{}->>{callee}: {msg}", self.caller)));
        if opens {
            self.call(callee, assign, None);
        } else if let Some(var) = assign {
            self.statements
                .push((number, format!("{callee}-->>{}: {var}", self.caller)));
        }
        Ok(())
    }

    fn participant(&mut self, number: usize, body: &str) -> Result<()> {
        let clean = body
            .strip_prefix('@')
            .and_then(|s| s.split_once(char::is_whitespace).map(|(_, r)| r.trim()))
            .unwrap_or(body);
        let (name, alias) = clean.split_once(" as ").unwrap_or((clean, ""));
        let id = clean_ident(number, name)?;
        if id.is_empty() {
            return Err(format!("Line {number}: invalid zenuml participant {name}"));
        }
        let text = if alias.is_empty() {
            format!("participant {id}")
        } else {
            format!("participant {id} as {}", unquote(alias))
        };
        self.statements.push((number, text));
        Ok(())
    }
}

#[cfg(test)]
mod tests;
