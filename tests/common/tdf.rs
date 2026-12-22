// Copyright 2026 Ryan Duguid
// SPDX-License-Identifier: MIT

//! Shared TheDraw `.tdf` test fixture builders for native and browser tests.

pub(crate) const MAGIC: &[u8] = b"\x13TheDraw FONTS file\x1a";

/// One font: its header, glyph offsets and glyph data. `glyphs` pairs a letter with its bytes
/// after the width and height.
pub(crate) fn font(kind: u8, spacing: u8, name: &str, glyphs: &[(u8, u8, u8, &[u8])]) -> Vec<u8> {
    let mut offsets = [0xffffu16; 94];
    let mut data = Vec::new();
    for &(letter, width, height, cells) in glyphs {
        offsets[usize::from(letter - b'!')] = data.len() as u16;
        data.extend([width, height]);
        data.extend(cells);
        data.push(0);
    }
    let mut bytes = vec![0x55, 0xaa, 0x00, 0xff, name.len() as u8];
    let mut padded = name.as_bytes().to_vec();
    padded.resize(12, 0);
    bytes.extend(padded);
    bytes.extend([0; 4]);
    bytes.extend([kind, spacing]);
    bytes.extend((data.len() as u16).to_le_bytes());
    bytes.extend(offsets.iter().flat_map(|offset| offset.to_le_bytes()));
    bytes.extend(data);
    bytes
}

pub(crate) fn file(fonts: &[Vec<u8>]) -> Vec<u8> {
    let mut bytes = MAGIC.to_vec();
    for font in fonts {
        bytes.extend(font);
    }
    bytes.push(0);
    bytes
}
