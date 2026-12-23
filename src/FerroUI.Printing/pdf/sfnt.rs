//! The OpenType (sfnt) tables the PDF writer embeds: reading a font's tables and metrics, and
//! subsetting TrueType outlines.
//!
//! A subset keeps the glyph ids of the font (the PDF fonts are CID-keyed with an identity map)
//! and empties the outlines of the glyphs a document does not use.

use std::collections::BTreeSet;

/// A table tag.
pub(crate) type Tag = [u8; 4];

fn u16_at(data: &[u8], offset: usize) -> Option<u16> {
    Some(u16::from_be_bytes(data.get(offset..offset + 2)?.try_into().ok()?))
}

fn i16_at(data: &[u8], offset: usize) -> Option<i16> {
    Some(i16::from_be_bytes(data.get(offset..offset + 2)?.try_into().ok()?))
}

fn u32_at(data: &[u8], offset: usize) -> Option<u32> {
    Some(u32::from_be_bytes(data.get(offset..offset + 4)?.try_into().ok()?))
}

/// The tables of one font face, owned.
#[derive(Clone, Debug, Default)]
pub(crate) struct FontTables {
    tables: Vec<(Tag, Vec<u8>)>,
}

impl FontTables {
    /// Tables given one by one (from a font backend's table access).
    pub(crate) fn from_tables(tables: Vec<(Tag, Vec<u8>)>) -> Self {
        Self { tables }
    }

    /// The tables of the face at `face_offset` of an sfnt file (0 for a single font; the offset of
    /// a face of a collection).
    fn from_face(data: &[u8], face_offset: usize) -> Option<Self> {
        let count = u16_at(data, face_offset + 4)? as usize;
        let mut tables = Vec::with_capacity(count);
        for index in 0..count {
            let record = face_offset + 12 + index * 16;
            let tag: Tag = data.get(record..record + 4)?.try_into().ok()?;
            let offset = u32_at(data, record + 8)? as usize;
            let length = u32_at(data, record + 12)? as usize;
            tables.push((tag, data.get(offset..offset.checked_add(length)?)?.to_vec()));
        }
        Some(Self { tables })
    }

    /// The faces of an sfnt file: one for a font, every face of a collection (`ttcf`).
    pub(crate) fn faces(data: &[u8]) -> Vec<FontTables> {
        if data.get(0..4) == Some(b"ttcf") {
            let count = u32_at(data, 8).unwrap_or(0) as usize;
            (0..count.min(256))
                .filter_map(|index| u32_at(data, 12 + index * 4))
                .filter_map(|offset| Self::from_face(data, offset as usize))
                .collect()
        } else {
            Self::from_face(data, 0).into_iter().collect()
        }
    }

    /// A table.
    pub(crate) fn get(&self, tag: &Tag) -> Option<&[u8]> {
        self.tables.iter().find(|(t, _)| t == tag).map(|(_, data)| data.as_slice())
    }

    /// Whether the font has TrueType outlines (`glyf` and `loca`).
    pub(crate) fn has_truetype_outlines(&self) -> bool {
        self.get(b"glyf").is_some() && self.get(b"loca").is_some() && self.get(b"head").is_some()
    }

    /// Whether the font has CFF outlines (version 1; CFF2 cannot be embedded in PDF).
    pub(crate) fn has_cff_outlines(&self) -> bool {
        self.get(b"CFF ").is_some()
    }

    /// The number of glyphs (`maxp`).
    pub(crate) fn glyph_count(&self) -> Option<u16> {
        u16_at(self.get(b"maxp")?, 4)
    }

    /// The family name (`name`: the typographic family, else the family).
    pub(crate) fn family_name(&self) -> Option<String> {
        let name = self.get(b"name")?;
        let count = u16_at(name, 2)? as usize;
        let storage = u16_at(name, 4)? as usize;
        let mut best: Option<(u8, String)> = None;
        for index in 0..count {
            let record = 6 + index * 12;
            let platform = u16_at(name, record)?;
            let name_id = u16_at(name, record + 6)?;
            let length = u16_at(name, record + 8)? as usize;
            let offset = u16_at(name, record + 10)? as usize;
            let rank = match name_id {
                16 => 2,
                1 => 1,
                _ => continue,
            };
            let Some(bytes) = name.get(storage + offset..storage + offset + length) else { continue };
            let text = match platform {
                0 | 3 => {
                    let units: Vec<u16> = bytes.chunks_exact(2).map(|pair| u16::from_be_bytes([pair[0], pair[1]])).collect();
                    String::from_utf16_lossy(&units)
                }
                1 => bytes.iter().map(|&byte| byte as char).collect(),
                _ => continue,
            };
            if best.as_ref().is_none_or(|(current, _)| rank > *current) {
                best = Some((rank, text));
            }
        }
        best.map(|(_, text)| text)
    }

    /// The metrics a PDF font descriptor needs.
    pub(crate) fn metrics(&self) -> Option<FontMetrics> {
        let head = self.get(b"head")?;
        let hhea = self.get(b"hhea")?;
        let units_per_em = u16_at(head, 18)?.max(16);
        let bbox = [i16_at(head, 36)?, i16_at(head, 38)?, i16_at(head, 40)?, i16_at(head, 42)?];
        let ascent = i16_at(hhea, 4)?;
        let descent = i16_at(hhea, 6)?;
        let metric_count = u16_at(hhea, 34)? as usize;
        let glyph_count = self.glyph_count().unwrap_or(metric_count as u16) as usize;
        let hmtx = self.get(b"hmtx").unwrap_or(&[]);
        let mut advances = Vec::with_capacity(glyph_count);
        let mut last = 0;
        for glyph in 0..glyph_count {
            if glyph < metric_count {
                last = u16_at(hmtx, glyph * 4).unwrap_or(last);
            }
            advances.push(last);
        }
        let cap_height = self
            .get(b"OS/2")
            .filter(|os2| u16_at(os2, 0).is_some_and(|version| version >= 2))
            .and_then(|os2| i16_at(os2, 88))
            .unwrap_or(ascent);
        let (italic_angle, is_fixed_pitch) = match self.get(b"post") {
            Some(post) => (
                u32_at(post, 4).map_or(0.0, |fixed| f64::from(fixed as i32) / 65536.0),
                u32_at(post, 12).is_some_and(|fixed| fixed != 0),
            ),
            None => (0.0, false),
        };
        Some(FontMetrics { units_per_em, bbox, ascent, descent, cap_height, italic_angle, is_fixed_pitch, advances })
    }

    /// A TrueType font with the outlines of `used` glyphs (and the glyphs they are composed of,
    /// and glyph 0) and every other glyph empty: the program PDF embeds as `FontFile2`.
    pub(crate) fn subset_truetype(&self, used: &BTreeSet<u16>) -> Option<Vec<u8>> {
        let head = self.get(b"head")?;
        let loca = self.get(b"loca")?;
        let glyf = self.get(b"glyf")?;
        let glyph_count = self.glyph_count()? as usize;
        let long_offsets = i16_at(head, 50)? != 0;
        let offset_of = |glyph: usize| -> Option<usize> {
            if long_offsets {
                u32_at(loca, glyph * 4).map(|offset| offset as usize)
            } else {
                u16_at(loca, glyph * 2).map(|offset| offset as usize * 2)
            }
        };
        let glyph_data = |glyph: usize| -> Option<&[u8]> {
            let start = offset_of(glyph)?;
            let end = offset_of(glyph + 1)?;
            if end < start {
                return None;
            }
            glyf.get(start..end)
        };

        // The glyphs to keep: the used ones, glyph 0 and the components of composite glyphs.
        let mut keep: BTreeSet<u16> = used.iter().copied().filter(|&glyph| (glyph as usize) < glyph_count).collect();
        keep.insert(0);
        let mut pending: Vec<u16> = keep.iter().copied().collect();
        while let Some(glyph) = pending.pop() {
            let Some(data) = glyph_data(glyph as usize) else { continue };
            if data.len() < 10 || i16_at(data, 0)? >= 0 {
                continue;
            }
            let mut offset = 10;
            loop {
                let Some(flags) = u16_at(data, offset) else { break };
                let Some(component) = u16_at(data, offset + 2) else { break };
                if (component as usize) < glyph_count && keep.insert(component) {
                    pending.push(component);
                }
                offset += 4;
                offset += if flags & 0x0001 != 0 { 4 } else { 2 };
                if flags & 0x0008 != 0 {
                    offset += 2;
                } else if flags & 0x0040 != 0 {
                    offset += 4;
                } else if flags & 0x0080 != 0 {
                    offset += 8;
                }
                if flags & 0x0020 == 0 {
                    break;
                }
            }
        }

        let mut new_glyf = Vec::new();
        let mut new_loca = Vec::with_capacity((glyph_count + 1) * 4);
        for glyph in 0..glyph_count {
            new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());
            if keep.contains(&(glyph as u16)) {
                if let Some(data) = glyph_data(glyph) {
                    new_glyf.extend_from_slice(data);
                    while new_glyf.len() % 4 != 0 {
                        new_glyf.push(0);
                    }
                }
            }
        }
        new_loca.extend_from_slice(&(new_glyf.len() as u32).to_be_bytes());

        let mut new_head = head.to_vec();
        new_head.get_mut(8..12)?.copy_from_slice(&[0, 0, 0, 0]);
        new_head.get_mut(50..52)?.copy_from_slice(&1i16.to_be_bytes());

        let mut tables: Vec<(Tag, Vec<u8>)> = vec![(*b"head", new_head), (*b"loca", new_loca), (*b"glyf", new_glyf)];
        for tag in [b"hhea", b"hmtx", b"maxp", b"cvt ", b"fpgm", b"prep"] {
            if let Some(data) = self.get(tag) {
                tables.push((*tag, data.to_vec()));
            }
        }
        Some(write_sfnt(0x0001_0000, tables))
    }

    /// The font as an OpenType font with CFF outlines: the program PDF embeds as `FontFile3`
    /// of subtype `OpenType`. CFF outlines are embedded whole.
    pub(crate) fn opentype_cff(&self) -> Option<Vec<u8>> {
        self.get(b"CFF ")?;
        let tables: Vec<(Tag, Vec<u8>)> = [b"CFF ", b"head", b"hhea", b"hmtx", b"maxp", b"cmap", b"OS/2", b"name", b"post"]
            .into_iter()
            .filter_map(|tag| self.get(tag).map(|data| (*tag, data.to_vec())))
            .collect();
        Some(write_sfnt(u32::from_be_bytes(*b"OTTO"), tables))
    }
}

/// The metrics of a font, in font units.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct FontMetrics {
    pub units_per_em: u16,
    pub bbox: [i16; 4],
    pub ascent: i16,
    pub descent: i16,
    pub cap_height: i16,
    pub italic_angle: f64,
    pub is_fixed_pitch: bool,
    /// The advance width of every glyph.
    pub advances: Vec<u16>,
}

impl FontMetrics {
    /// A length in font units in the thousandths of an em of PDF glyph space.
    pub(crate) fn to_glyph_space(&self, value: f64) -> f64 {
        value * 1000.0 / f64::from(self.units_per_em)
    }
}

fn checksum(data: &[u8]) -> u32 {
    let mut sum = 0u32;
    for chunk in data.chunks(4) {
        let mut word = [0u8; 4];
        word[..chunk.len()].copy_from_slice(chunk);
        sum = sum.wrapping_add(u32::from_be_bytes(word));
    }
    sum
}

/// Writes an sfnt file of `tables` (sorted by tag, 4-byte aligned, with checksums and the
/// checksum adjustment of `head`).
pub(crate) fn write_sfnt(version: u32, mut tables: Vec<(Tag, Vec<u8>)>) -> Vec<u8> {
    tables.sort_by(|a, b| a.0.cmp(&b.0));
    let count = tables.len() as u16;
    let mut power = 1u16;
    let mut selector = 0u16;
    while power * 2 <= count.max(1) {
        power *= 2;
        selector += 1;
    }
    let search_range = power * 16;
    let range_shift = count * 16 - search_range.min(count * 16);

    let mut out = Vec::new();
    out.extend_from_slice(&version.to_be_bytes());
    out.extend_from_slice(&count.to_be_bytes());
    out.extend_from_slice(&search_range.to_be_bytes());
    out.extend_from_slice(&selector.to_be_bytes());
    out.extend_from_slice(&range_shift.to_be_bytes());
    let mut offset = 12 + tables.len() * 16;
    let mut head_offset = None;
    for (tag, data) in &tables {
        if tag == b"head" {
            head_offset = Some(offset);
        }
        out.extend_from_slice(tag);
        out.extend_from_slice(&checksum(data).to_be_bytes());
        out.extend_from_slice(&(offset as u32).to_be_bytes());
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        offset += (data.len() + 3) & !3;
    }
    for (_, data) in &tables {
        out.extend_from_slice(data);
        while out.len() % 4 != 0 {
            out.push(0);
        }
    }
    if let Some(head) = head_offset {
        if out.len() >= head + 12 {
            let adjustment = 0xB1B0_AFBAu32.wrapping_sub(checksum(&out));
            out[head + 8..head + 12].copy_from_slice(&adjustment.to_be_bytes());
        }
    }
    out
}
