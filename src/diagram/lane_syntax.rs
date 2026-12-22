// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Count braces outside quoted text in diagram data blocks.

#[derive(Default)]
struct QuoteState {
    in_quote: bool,
    escaped: bool,
}

impl QuoteState {
    fn step(&mut self, b: u8) -> bool {
        if self.escaped {
            self.escaped = false;
            return true;
        }
        if self.in_quote {
            match b {
                b'\\' => self.escaped = true,
                b'"' => self.in_quote = false,
                _ => {}
            }
            return true;
        }
        if b == b'"' {
            self.in_quote = true;
            return true;
        }
        false
    }
}

/// Scan from inside a data block, keeping the depth across lines.
pub(super) fn find_data_end(text: &str, depth: &mut usize) -> Option<usize> {
    let mut q = QuoteState::default();
    for (i, b) in text.bytes().enumerate() {
        if q.step(b) {
            continue;
        }
        match b {
            b'{' => *depth += 1,
            b'}' => {
                *depth -= 1;
                if *depth == 0 {
                    return Some(i);
                }
            }
            _ => {}
        }
    }
    None
}
