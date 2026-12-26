// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Line scanner, directive/comment stripping, cursor and entity decoding shared by grid diagrams.

use super::super::{case_sensitive_accessibility, decode, decode_span};
use crate::Result;

#[derive(Default)]
pub(in super::super) struct MermaidScanner {
    directive_line: Option<usize>,
    acc_descr_line: Option<usize>,
}

impl MermaidScanner {
    pub(in super::super) fn next_line<'a>(
        &mut self,
        number: usize,
        raw: &'a str,
        started: bool,
    ) -> Result<Option<&'a str>> {
        let mut line = raw.trim();
        if self.acc_descr_line.is_some() {
            let trimmed = decode(number, line)?;
            if trimmed.contains('}') {
                self.acc_descr_line = None;
            }
            return Ok(None);
        }
        loop {
            if self.directive_line.is_some() {
                if let Some(end) = line.find("}%%") {
                    line = line[end + 3..].trim();
                    self.directive_line = None;
                    continue;
                }
                return Ok(None);
            }
            if line.starts_with("%%{") {
                if let Some(end) = line[3..].find("}%%") {
                    line = line[end + 6..].trim();
                    continue;
                }
                self.directive_line = Some(number);
                return Ok(None);
            }
            break;
        }
        if line.is_empty() {
            return Ok(None);
        }
        line = strip_line_comment(line);
        if line.is_empty() {
            return Ok(None);
        }
        if started && let Some(multiline) = case_sensitive_accessibility(line) {
            if multiline {
                let open = line.find('{').expect("multiline brace");
                if !decode(number, &line[open + 1..])?.contains('}') {
                    self.acc_descr_line = Some(number);
                }
            } else {
                let colon = line.find(':').expect("accessibility colon");
                let _ = decode(number, line[colon + 1..].trim())?;
            }
            return Ok(None);
        }
        Ok(Some(line))
    }

    pub(in super::super) fn finish(&self) -> Result<()> {
        if let Some(open) = self.directive_line {
            return Err(format!("Line {open}: unclosed directive `%%{{`"));
        }
        if let Some(open) = self.acc_descr_line {
            return Err(format!("Line {open}: unclosed `accDescr {{` block"));
        }
        Ok(())
    }
}

pub(in super::super) fn decode_text(number: usize, raw: &str) -> Result<String> {
    decode_text_span(number, raw, raw)
}

pub(in super::super) fn decode_text_span(number: usize, raw: &str, source: &str) -> Result<String> {
    let text = decode_span(number, raw, source)?;
    if text.contains('\t') {
        return Err(format!("Line {number}: text holds a tab"));
    }
    Ok(text)
}

fn strip_line_comment(line: &str) -> &str {
    let bytes = line.as_bytes();
    let mut quote = 0u8;
    let mut i = 0;
    while i < bytes.len() {
        let b = bytes[i];
        if quote != 0 {
            if b == b'\\' {
                i += 2;
                continue;
            }
            if b == quote {
                quote = 0;
            }
        } else if b == b'"'
            || (b == b'\''
                && (i == 0 || (!bytes[i - 1].is_ascii_alphanumeric() && bytes[i - 1] != b'_')))
        {
            quote = b;
        } else if b == b'%' && bytes.get(i + 1) == Some(&b'%') {
            return line[..i].trim_end();
        }
        i += 1;
    }
    line
}

pub(in super::super) struct Cursor<'a> {
    pub(in super::super) src: &'a str,
    pub(in super::super) at: usize,
    pub(in super::super) number: usize,
}

impl<'a> Cursor<'a> {
    pub(in super::super) fn rest(&self) -> &'a str {
        &self.src[self.at..]
    }

    pub(in super::super) fn skip_ws(&mut self) {
        while let Some(&b) = self.rest().as_bytes().first() {
            if matches!(b, b' ' | b'\t') {
                self.at += 1;
            } else {
                break;
            }
        }
    }

    pub(in super::super) fn eof(&self) -> bool {
        self.at >= self.src.len()
    }

    pub(in super::super) fn take_word(&mut self) -> &'a str {
        let start = self.at;
        while let Some(&b) = self.rest().as_bytes().first() {
            if matches!(b, b' ' | b'\t') {
                break;
            }
            self.at += 1;
        }
        &self.src[start..self.at]
    }

    pub(in super::super) fn take_keyword(&mut self, kw: &str) -> bool {
        if let Some(after) = self.rest().strip_prefix(kw)
            && (after.is_empty() || after.starts_with([' ', '\t']))
        {
            self.at += kw.len();
            true
        } else {
            false
        }
    }
}
