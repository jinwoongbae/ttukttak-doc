//! Making a font small enough to put inside a document.
//!
//! Only the outlines of the characters the document uses are kept: every
//! other glyph is emptied, but keeps its number, so the character map,
//! widths and layout tables stay as they were and need no rewriting. A
//! face of a collection (.ttc) comes out as a font file of its own.
//!
//! Only TrueType outlines (`glyf`) are handled, which is also all Word
//! embeds; a font whose maker forbids embedding (OS/2 `fsType`) is refused.

use std::collections::BTreeSet;

#[derive(Debug, PartialEq, Eq)]
pub enum EmbedError {
    /// The font's licence bits say it may not be embedded.
    Restricted,
    /// PostScript (CFF) outlines, which Word cannot embed.
    NotTrueType,
    Malformed,
}

fn be16(b: &[u8], o: usize) -> Option<u16> {
    b.get(o..o + 2).map(|s| u16::from_be_bytes([s[0], s[1]]))
}
fn be32(b: &[u8], o: usize) -> Option<u32> {
    b.get(o..o + 4).map(|s| u32::from_be_bytes([s[0], s[1], s[2], s[3]]))
}

/// The tables of face `index`: (tag, bytes).
fn tables(data: &[u8], index: u32) -> Option<Vec<([u8; 4], &[u8])>> {
    let base = if data.get(0..4)? == b"ttcf" {
        if index >= be32(data, 8)? {
            return None;
        }
        be32(data, 12 + 4 * index as usize)? as usize
    } else {
        0
    };
    let n = be16(data, base + 4)? as usize;
    let mut out = Vec::with_capacity(n);
    for i in 0..n {
        let r = base + 12 + i * 16;
        let tag: [u8; 4] = data.get(r..r + 4)?.try_into().ok()?;
        let (off, len) = (be32(data, r + 8)? as usize, be32(data, r + 12)? as usize);
        out.push((tag, data.get(off..off.checked_add(len)?)?));
    }
    Some(out)
}

/// Whether the face may be embedded in a document others can edit or at
/// least view. Bits of OS/2 `fsType`: 0x2 restricted (and nothing looser
/// set), 0x200 bitmaps only.
pub fn embeddable(data: &[u8], index: u32) -> Result<(), EmbedError> {
    let t = tables(data, index).ok_or(EmbedError::Malformed)?;
    if !t.iter().any(|(tag, _)| tag == b"glyf") {
        return Err(EmbedError::NotTrueType);
    }
    if let Some((_, os2)) = t.iter().find(|(tag, _)| tag == b"OS/2") {
        let fs = be16(os2, 8).unwrap_or(0);
        if fs & 0x000F == 0x0002 || fs & 0x0200 != 0 {
            return Err(EmbedError::Restricted);
        }
    }
    Ok(())
}

/// Glyphs a composite glyph is built from.
fn components(g: &[u8], out: &mut Vec<u16>) {
    if g.len() < 10 || (be16(g, 0).unwrap_or(0) as i16) >= 0 {
        return;
    }
    let mut o = 10;
    loop {
        let (Some(flags), Some(gid)) = (be16(g, o), be16(g, o + 2)) else { return };
        out.push(gid);
        o += 4 + if flags & 0x0001 != 0 { 4 } else { 2 };
        o += if flags & 0x0008 != 0 {
            2
        } else if flags & 0x0040 != 0 {
            4
        } else if flags & 0x0080 != 0 {
            8
        } else {
            0
        };
        if flags & 0x0020 == 0 {
            return;
        }
    }
}

/// Face `index` of `data` as a font file of its own, keeping the outlines of
/// `chars` (and of the glyph for missing characters). A font that forbids
/// subsetting (`fsType` 0x100) is kept whole.
pub fn subset(data: &[u8], index: u32, chars: impl IntoIterator<Item = char>) -> Result<Vec<u8>, EmbedError> {
    embeddable(data, index)?;
    let t = tables(data, index).ok_or(EmbedError::Malformed)?;
    let get = |tag: &[u8; 4]| t.iter().find(|(x, _)| x == tag).map(|(_, b)| *b);
    let (head, maxp, loca, glyf) = match (get(b"head"), get(b"maxp"), get(b"loca"), get(b"glyf")) {
        (Some(h), Some(m), Some(l), Some(g)) => (h, m, l, g),
        _ => return Err(EmbedError::Malformed),
    };
    let n = be16(maxp, 4).ok_or(EmbedError::Malformed)? as usize;
    let long = be16(head, 50).ok_or(EmbedError::Malformed)? == 1;
    let at = |i: usize| -> Option<usize> { if long { be32(loca, i * 4).map(|v| v as usize) } else { be16(loca, i * 2).map(|v| v as usize * 2) } };
    let glyph = |i: usize| -> &[u8] {
        match (at(i), at(i + 1)) {
            (Some(a), Some(b)) if a <= b => glyf.get(a..b).unwrap_or(&[]),
            _ => &[],
        }
    };

    let no_subset = get(b"OS/2").and_then(|o| be16(o, 8)).is_some_and(|fs| fs & 0x0100 != 0);
    let mut keep: BTreeSet<u16> = BTreeSet::new();
    keep.insert(0);
    if no_subset {
        keep.extend(0..n as u16);
    } else {
        let face = ttf_parser::Face::parse(data, index).map_err(|_| EmbedError::Malformed)?;
        for c in chars {
            if let Some(g) = face.glyph_index(c) {
                keep.insert(g.0);
            }
        }
        // Composite glyphs need their parts, which may be composites too.
        let mut todo: Vec<u16> = keep.iter().copied().collect();
        while let Some(g) = todo.pop() {
            let mut parts = Vec::new();
            components(glyph(g as usize), &mut parts);
            for p in parts {
                if (p as usize) < n && keep.insert(p) {
                    todo.push(p);
                }
            }
        }
    }

    // New glyf and loca, in the font's own loca format: offsets only shrink,
    // so a short one still fits.
    let align = if long { 4 } else { 2 };
    let mut new_glyf: Vec<u8> = Vec::new();
    let mut new_loca: Vec<u8> = Vec::with_capacity((n + 1) * if long { 4 } else { 2 });
    let mut put = |loca: &mut Vec<u8>, off: usize| {
        if long {
            loca.extend_from_slice(&(off as u32).to_be_bytes());
        } else {
            loca.extend_from_slice(&((off / 2) as u16).to_be_bytes());
        }
    };
    for i in 0..n {
        put(&mut new_loca, new_glyf.len());
        if keep.contains(&(i as u16)) {
            new_glyf.extend_from_slice(glyph(i));
            while new_glyf.len() % align != 0 {
                new_glyf.push(0);
            }
        }
    }
    put(&mut new_loca, new_glyf.len());

    let mut out_tables: Vec<([u8; 4], Vec<u8>)> = Vec::new();
    for (tag, bytes) in &t {
        match tag {
            b"glyf" => out_tables.push((*tag, new_glyf.clone())),
            b"loca" => out_tables.push((*tag, new_loca.clone())),
            // Signatures no longer match; bitmap strikes and hinting
            // metrics per size may name emptied glyphs, and are optional.
            b"DSIG" | b"hdmx" | b"LTSH" | b"VDMX" => {}
            _ => out_tables.push((*tag, bytes.to_vec())),
        }
    }
    Ok(build_sfnt(&out_tables))
}

fn checksum(b: &[u8]) -> u32 {
    let mut s: u32 = 0;
    for c in b.chunks(4) {
        let mut w = [0u8; 4];
        w[..c.len()].copy_from_slice(c);
        s = s.wrapping_add(u32::from_be_bytes(w));
    }
    s
}

/// A TrueType font file from its tables.
fn build_sfnt(tables: &[([u8; 4], Vec<u8>)]) -> Vec<u8> {
    let mut tables: Vec<&([u8; 4], Vec<u8>)> = tables.iter().collect();
    tables.sort_by_key(|(tag, _)| *tag);
    let n = tables.len() as u16;
    let mut pow = 1u16;
    let mut log = 0u16;
    while pow * 2 <= n {
        pow *= 2;
        log += 1;
    }
    let mut out = Vec::new();
    out.extend_from_slice(&0x0001_0000u32.to_be_bytes());
    out.extend_from_slice(&n.to_be_bytes());
    out.extend_from_slice(&(pow * 16).to_be_bytes());
    out.extend_from_slice(&log.to_be_bytes());
    out.extend_from_slice(&(n * 16 - pow * 16).to_be_bytes());
    let mut off = 12 + 16 * n as usize;
    let mut head_at = None;
    let mut body = Vec::new();
    for (tag, bytes) in &tables {
        let mut data = bytes.clone();
        if tag == b"head" && data.len() >= 12 {
            data[8..12].copy_from_slice(&[0; 4]);
            head_at = Some(off);
        }
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(&data).to_be_bytes());
        out.extend_from_slice(&(off as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        let len = data.len();
        body.extend_from_slice(&data);
        while body.len() % 4 != 0 {
            body.push(0);
        }
        off += len.div_ceil(4) * 4;
    }
    out.extend_from_slice(&body);
    if let Some(h) = head_at {
        let adj = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
        out[h + 8..h + 12].copy_from_slice(&adj.to_be_bytes());
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn font(name: &str) -> Option<Vec<u8>> {
        let p = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("third_party").join("fonts").join(name);
        std::fs::read(p).ok()
    }

    #[test]
    fn keeps_only_used_outlines_and_stays_a_font() {
        let Some(data) = font("NanumGothic-Regular.ttf") else { return };
        let small = subset(&data, 0, "뚝딱문서 ABC".chars()).unwrap();
        assert!(small.len() * 2 < data.len(), "{} vs {}", small.len(), data.len());
        let face = ttf_parser::Face::parse(&small, 0).unwrap();
        let orig = ttf_parser::Face::parse(&data, 0).unwrap();
        assert_eq!(face.number_of_glyphs(), orig.number_of_glyphs());
        let kept = face.glyph_index('뚝').unwrap();
        assert!(face.glyph_bounding_box(kept).is_some());
        let dropped = face.glyph_index('펭').unwrap();
        assert!(face.glyph_bounding_box(dropped).is_none());
        // The whole-file checksum comes out to the magic number.
        assert_eq!(checksum(&small), 0xB1B0_AFBA);
    }

    #[test]
    fn refuses_postscript_outlines() {
        let Some(data) = font("NotoSansKR-Regular.otf") else { return };
        assert_eq!(subset(&data, 0, "가".chars()), Err(EmbedError::NotTrueType));
    }
}
