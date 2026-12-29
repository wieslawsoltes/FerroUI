//! Apple Advanced Typography (AAT) `morx` (Extended Glyph Metamorphosis, v2/v3) shaper.
//!
//! Fonts such as macOS/iOS `Apple Color Emoji` store their ZWJ emoji ligatures, skin-tone
//! modifiers, regional-indicator flag pairs, keycap sequences, and variation-selector rules in
//! an AAT `morx` table rather than an OpenType `GSUB` table. This module executes active
//! horizontal `morx` chains (Type 1 Contextual, Type 2 Ligature, and Type 4 Non-contextual
//! subtables, plus AAT Lookup Table formats 0, 2, 4, 6, 8, and 10) with strict bounds checking,
//! bounded state-machine step budgets, and monotone UTF-16 cluster preservation.

use ferroui_rendering_contracts::media::text_formatting::{GlyphInfo, ShapedBuffer, TextShaperOptions};
use ferroui_rendering_contracts::media::text_formatting::unicode::Codepoint;
use ferroui_rendering_contracts::utilities::ReadOnlyMemory;
use ferroui_rendering_contracts::Vector;
use std::rc::Rc;

const DELETED_GLYPH: u16 = 0xFFFF;
const CLASS_EOT: u16 = 0;
const CLASS_OOB: u16 = 1;
const CLASS_DELETED: u16 = 2;

const COV_VERTICAL_ONLY: u32 = 0x8000_0000;
const COV_DESCENDING: u32 = 0x4000_0000;
const COV_BOTH_ORIENTATIONS: u32 = 0x2000_0000;
const COV_LOGICAL: u32 = 0x1000_0000;
const COV_TYPE_MASK: u32 = 0x0000_00FF;

const SUBTABLE_CONTEXTUAL: u32 = 1;
const SUBTABLE_LIGATURE: u32 = 2;
const SUBTABLE_NON_CONTEXTUAL: u32 = 4;

const CONTEXTUAL_SET_MARK: u16 = 0x8000;
const CONTEXTUAL_DONT_ADVANCE: u16 = 0x4000;

const LIGATURE_SET_COMPONENT: u16 = 0x8000;
const LIGATURE_DONT_ADVANCE: u16 = 0x4000;
const LIGATURE_PERFORM_ACTION: u16 = 0x2000;

const LIG_ACTION_LAST: u32 = 0x8000_0000;
const LIG_ACTION_STORE: u32 = 0x4000_0000;
const LIG_ACTION_OFFSET_MASK: u32 = 0x3FFF_FFFF;

const MAX_COMPONENT_STACK: usize = 64;
const MAX_ACTIONS_PER_TRANSITION: usize = 64;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MorxGlyph {
    pub(crate) gid: u16,
    pub(crate) cluster: i32,
    pub(crate) is_tab: bool,
    pub(crate) is_break: bool,
}

#[inline]
fn read_u16(data: &[u8], off: usize) -> Option<u16> {
    let bytes = data.get(off..off.checked_add(2)?)?;
    Some(u16::from_be_bytes([bytes[0], bytes[1]]))
}

#[inline]
fn read_u32(data: &[u8], off: usize) -> Option<u32> {
    let bytes = data.get(off..off.checked_add(4)?)?;
    Some(u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
}

/// Evaluates an AAT Lookup Table (formats 0, 2, 4, 6, 8, and 10) for `gid`.
pub(crate) fn aat_lookup(data: &[u8], off: usize, gid: u16) -> Option<u16> {
    let format = read_u16(data, off)?;
    match format {
        0 => read_u16(data, off.checked_add(2)?.checked_add(usize::from(gid) * 2)?),
        2 => {
            let unit_size = usize::from(read_u16(data, off.checked_add(2)?)?);
            let n_units = usize::from(read_u16(data, off.checked_add(4)?)?);
            if unit_size < 6 || n_units == 0 {
                return None;
            }
            let base = off.checked_add(12)?;
            let total = n_units.checked_mul(unit_size)?;
            if data.len() < base.checked_add(total)? {
                return None;
            }
            let mut lo = 0usize;
            let mut hi = n_units;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let rec = base + mid * unit_size;
                let last = read_u16(data, rec)?;
                let first = read_u16(data, rec + 2)?;
                if last == 0xFFFF && first == 0xFFFF {
                    hi = mid;
                } else if gid > last {
                    lo = mid + 1;
                } else if gid < first {
                    hi = mid;
                } else {
                    return read_u16(data, rec + 4);
                }
            }
            None
        }
        4 => {
            let unit_size = usize::from(read_u16(data, off.checked_add(2)?)?);
            let n_units = usize::from(read_u16(data, off.checked_add(4)?)?);
            if unit_size < 6 || n_units == 0 {
                return None;
            }
            let base = off.checked_add(12)?;
            let total = n_units.checked_mul(unit_size)?;
            if data.len() < base.checked_add(total)? {
                return None;
            }
            let mut lo = 0usize;
            let mut hi = n_units;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let rec = base + mid * unit_size;
                let last = read_u16(data, rec)?;
                let first = read_u16(data, rec + 2)?;
                if last == 0xFFFF && first == 0xFFFF {
                    hi = mid;
                } else if gid > last {
                    lo = mid + 1;
                } else if gid < first {
                    hi = mid;
                } else {
                    let val_off = usize::from(read_u16(data, rec + 4)?);
                    let idx = usize::from(gid - first);
                    return read_u16(data, off.checked_add(val_off)?.checked_add(idx * 2)?);
                }
            }
            None
        }
        6 => {
            let unit_size = usize::from(read_u16(data, off.checked_add(2)?)?);
            let n_units = usize::from(read_u16(data, off.checked_add(4)?)?);
            if unit_size < 4 || n_units == 0 {
                return None;
            }
            let base = off.checked_add(12)?;
            let total = n_units.checked_mul(unit_size)?;
            if data.len() < base.checked_add(total)? {
                return None;
            }
            let mut lo = 0usize;
            let mut hi = n_units;
            while lo < hi {
                let mid = lo + (hi - lo) / 2;
                let rec = base + mid * unit_size;
                let entry_gid = read_u16(data, rec)?;
                if entry_gid == 0xFFFF {
                    hi = mid;
                } else if gid > entry_gid {
                    lo = mid + 1;
                } else if gid < entry_gid {
                    hi = mid;
                } else {
                    return read_u16(data, rec + 2);
                }
            }
            None
        }
        8 => {
            let first = read_u16(data, off.checked_add(2)?)?;
            let count = read_u16(data, off.checked_add(4)?)?;
            if gid < first {
                return None;
            }
            let delta = gid - first;
            if delta >= count {
                return None;
            }
            read_u16(data, off.checked_add(6)?.checked_add(usize::from(delta) * 2)?)
        }
        10 => {
            let unit_size = usize::from(read_u16(data, off.checked_add(2)?)?);
            let first = read_u16(data, off.checked_add(4)?)?;
            let count = read_u16(data, off.checked_add(6)?)?;
            if gid < first {
                return None;
            }
            let delta = gid - first;
            if delta >= count {
                return None;
            }
            let val_off = off.checked_add(8)?.checked_add(usize::from(delta).checked_mul(unit_size)?)?;
            match unit_size {
                1 => data.get(val_off).map(|&b| u16::from(b)),
                2 => read_u16(data, val_off),
                4 => read_u32(data, val_off).map(|v| v as u16),
                _ => None,
            }
        }
        _ => None,
    }
}

struct StxHeader {
    n_classes: usize,
    class_table: usize,
    state_array: usize,
    entry_table: usize,
}

fn parse_stx_header(data: &[u8], stx_off: usize) -> Option<StxHeader> {
    let n_classes = read_u32(data, stx_off)? as usize;
    if n_classes == 0 || n_classes > 65_536 {
        return None;
    }
    let class_table = stx_off.checked_add(read_u32(data, stx_off + 4)? as usize)?;
    let state_array = stx_off.checked_add(read_u32(data, stx_off + 8)? as usize)?;
    let entry_table = stx_off.checked_add(read_u32(data, stx_off + 12)? as usize)?;
    Some(StxHeader { n_classes, class_table, state_array, entry_table })
}

#[inline]
fn glyph_class(data: &[u8], stx: &StxHeader, glyph: Option<MorxGlyph>) -> u16 {
    let Some(g) = glyph else {
        return CLASS_EOT;
    };
    if g.gid == DELETED_GLYPH {
        return CLASS_DELETED;
    }
    match aat_lookup(data, stx.class_table, g.gid) {
        Some(c) if usize::from(c) < stx.n_classes => c,
        _ => CLASS_OOB,
    }
}

fn apply_non_contextual(data: &[u8], sub_data: usize, glyphs: &mut Vec<MorxGlyph>) {
    for g in glyphs.iter_mut() {
        if g.gid == DELETED_GLYPH || g.is_tab || g.is_break {
            continue;
        }
        if let Some(new_gid) = aat_lookup(data, sub_data, g.gid) {
            g.gid = new_gid;
        }
    }
    glyphs.retain(|g| g.gid != DELETED_GLYPH);
}

fn apply_contextual(data: &[u8], sub_data: usize, glyphs: &mut Vec<MorxGlyph>) {
    let Some(stx) = parse_stx_header(data, sub_data) else { return };
    let Some(subst_rel) = read_u32(data, sub_data + 16) else { return };
    let Some(subst_table) = sub_data.checked_add(subst_rel as usize) else { return };

    let mut state: usize = 0;
    let mut mark_idx: Option<usize> = None;
    let mut idx: usize = 0;
    let max_steps = glyphs.len().saturating_mul(64).saturating_add(256);

    for _ in 0..max_steps {
        let is_eot = idx >= glyphs.len();
        let class = glyph_class(data, &stx, if is_eot { None } else { Some(glyphs[idx]) });
        let Some(state_off) = stx
            .state_array
            .checked_add(state.checked_mul(stx.n_classes).and_then(|n| n.checked_mul(2)).unwrap_or(usize::MAX))
            .and_then(|o| o.checked_add(usize::from(class) * 2))
        else {
            break;
        };
        let Some(entry_idx) = read_u16(data, state_off) else { break };
        let Some(entry_off) = stx.entry_table.checked_add(usize::from(entry_idx) * 8) else { break };
        let Some(new_state) = read_u16(data, entry_off) else { break };
        let Some(flags) = read_u16(data, entry_off + 2) else { break };
        let Some(mark_subst_idx) = read_u16(data, entry_off + 4) else { break };
        let Some(curr_subst_idx) = read_u16(data, entry_off + 6) else { break };

        if mark_subst_idx != 0xFFFF {
            if let Some(m) = mark_idx {
                if m < glyphs.len()
                    && glyphs[m].gid != DELETED_GLYPH
                    && !glyphs[m].is_tab
                    && !glyphs[m].is_break
                {
                    let new_gid = read_u32(data, subst_table + usize::from(mark_subst_idx) * 4)
                        .and_then(|lu_rel| subst_table.checked_add(lu_rel as usize))
                        .and_then(|lu_off| aat_lookup(data, lu_off, glyphs[m].gid));
                    if let Some(gid) = new_gid {
                        glyphs[m].gid = gid;
                    }
                }
            }
        }

        if curr_subst_idx != 0xFFFF
            && !is_eot
            && glyphs[idx].gid != DELETED_GLYPH
            && !glyphs[idx].is_tab
            && !glyphs[idx].is_break
        {
            let new_gid = read_u32(data, subst_table + usize::from(curr_subst_idx) * 4)
                .and_then(|lu_rel| subst_table.checked_add(lu_rel as usize))
                .and_then(|lu_off| aat_lookup(data, lu_off, glyphs[idx].gid));
            if let Some(gid) = new_gid {
                glyphs[idx].gid = gid;
            }
        }

        if (flags & CONTEXTUAL_SET_MARK) != 0 && !is_eot {
            mark_idx = Some(idx);
        }

        state = usize::from(new_state);
        if is_eot {
            break;
        }
        if (flags & CONTEXTUAL_DONT_ADVANCE) == 0 {
            idx += 1;
        }
    }

    glyphs.retain(|g| g.gid != DELETED_GLYPH);
}

fn apply_ligature(data: &[u8], sub_data: usize, glyphs: &mut Vec<MorxGlyph>) {
    let Some(stx) = parse_stx_header(data, sub_data) else { return };
    let Some(lig_action_rel) = read_u32(data, sub_data + 16) else { return };
    let Some(component_rel) = read_u32(data, sub_data + 20) else { return };
    let Some(ligature_rel) = read_u32(data, sub_data + 24) else { return };
    let Some(lig_action_table) = sub_data.checked_add(lig_action_rel as usize) else { return };
    let Some(component_table) = sub_data.checked_add(component_rel as usize) else { return };
    let Some(ligature_table) = sub_data.checked_add(ligature_rel as usize) else { return };

    let mut state: usize = 0;
    let mut idx: usize = 0;
    let mut stack: Vec<usize> = Vec::with_capacity(16);
    let max_steps = glyphs.len().saturating_mul(64).saturating_add(256);

    for _ in 0..max_steps {
        let is_eot = idx >= glyphs.len();
        let class = glyph_class(data, &stx, if is_eot { None } else { Some(glyphs[idx]) });
        let Some(state_off) = stx
            .state_array
            .checked_add(state.checked_mul(stx.n_classes).and_then(|n| n.checked_mul(2)).unwrap_or(usize::MAX))
            .and_then(|o| o.checked_add(usize::from(class) * 2))
        else {
            break;
        };
        let Some(entry_idx) = read_u16(data, state_off) else { break };
        let Some(entry_off) = stx.entry_table.checked_add(usize::from(entry_idx) * 6) else { break };
        let Some(new_state) = read_u16(data, entry_off) else { break };
        let Some(flags) = read_u16(data, entry_off + 2) else { break };
        let Some(lig_action_idx) = read_u16(data, entry_off + 4) else { break };

        if (flags & LIGATURE_SET_COMPONENT) != 0 && !is_eot {
            if stack.len() >= MAX_COMPONENT_STACK {
                stack.remove(0);
            }
            stack.push(idx);
        }

        if (flags & LIGATURE_PERFORM_ACTION) != 0 {
            let mut action_idx = usize::from(lig_action_idx);
            let mut lig_idx: u32 = 0;
            let mut min_cluster = i32::MAX;
            let mut min_pos = usize::MAX;
            let mut max_pos = 0usize;

            for _ in 0..MAX_ACTIONS_PER_TRANSITION {
                let Some(comp_pos) = stack.pop() else { break };
                let Some(action) = read_u32(data, lig_action_table + action_idx * 4) else { break };
                action_idx += 1;

                let is_last = (action & LIG_ACTION_LAST) != 0;
                let store = (action & LIG_ACTION_STORE) != 0;
                let raw_off = action & LIG_ACTION_OFFSET_MASK;
                // Sign-extend 30-bit offset to i32.
                let signed_off = ((raw_off << 2) as i32) >> 2;

                let comp_gid = i32::from(glyphs[comp_pos].gid);
                let comp_entry = signed_off.wrapping_add(comp_gid);
                if comp_entry < 0 {
                    break;
                }
                let Some(comp_val) = read_u16(data, component_table + (comp_entry as usize) * 2) else {
                    break;
                };
                lig_idx = lig_idx.wrapping_add(u32::from(comp_val));

                min_cluster = min_cluster.min(glyphs[comp_pos].cluster);
                min_pos = min_pos.min(comp_pos);
                max_pos = max_pos.max(comp_pos);

                if is_last || store {
                    if let Some(lig_gid) = read_u16(data, ligature_table + (lig_idx as usize) * 2) {
                        glyphs[comp_pos].gid = lig_gid;
                        glyphs[comp_pos].cluster = min_cluster;
                        // Maintain monotone clusters across any surviving interleaved glyphs.
                        if min_pos <= max_pos && max_pos < glyphs.len() {
                            for g in &mut glyphs[min_pos..=max_pos] {
                                if g.gid != DELETED_GLYPH && g.cluster > min_cluster {
                                    g.cluster = min_cluster;
                                }
                            }
                        }
                    }
                    if is_last {
                        break;
                    }
                    // Intermediate store: push resulting ligature position back onto component stack.
                    if stack.len() < MAX_COMPONENT_STACK {
                        stack.push(comp_pos);
                    }
                } else {
                    glyphs[comp_pos].gid = DELETED_GLYPH;
                }
            }
        }

        state = usize::from(new_state);
        if is_eot {
            break;
        }
        if (flags & LIGATURE_DONT_ADVANCE) == 0 {
            idx += 1;
        }
    }

    glyphs.retain(|g| g.gid != DELETED_GLYPH);
}

/// Runs all active horizontal chains in an AAT `morx` (v2/v3) table on `glyphs` (supplied in
/// logical order). `is_rtl` indicates whether the run's bidi level is right-to-left so visual-order
/// subtables (where `COV_LOGICAL` is clear) match Apple CoreText and HarfBuzz direction semantics.
/// Returns `true` if `morx` had a valid v2/v3 header and was processed.
pub(crate) fn apply_morx(morx: &[u8], glyphs: &mut Vec<MorxGlyph>, is_rtl: bool) -> bool {
    let Some(version) = read_u16(morx, 0) else { return false };
    if version != 2 && version != 3 {
        return false;
    }
    let Some(n_chains) = read_u32(morx, 4) else { return false };
    let mut chain_off = 8usize;

    for _ in 0..n_chains {
        let Some(default_flags) = read_u32(morx, chain_off) else { break };
        let Some(chain_len) = read_u32(morx, chain_off + 4) else { break };
        let Some(n_features) = read_u32(morx, chain_off + 8) else { break };
        let Some(n_subtables) = read_u32(morx, chain_off + 12) else { break };
        let chain_len = chain_len as usize;
        if chain_len < 16 {
            break;
        }
        let Some(chain_end) = chain_off.checked_add(chain_len) else { break };
        if chain_end > morx.len() {
            break;
        }

        let Some(mut sub_off) = chain_off
            .checked_add(16)
            .and_then(|o| o.checked_add((n_features as usize).checked_mul(12)?))
        else {
            break;
        };

        for _ in 0..n_subtables {
            if sub_off.checked_add(12).is_none_or(|e| e > chain_end) {
                break;
            }
            let Some(sub_len) = read_u32(morx, sub_off) else { break };
            let Some(coverage) = read_u32(morx, sub_off + 4) else { break };
            let Some(sub_flags) = read_u32(morx, sub_off + 8) else { break };
            let sub_len = sub_len as usize;
            if sub_len < 12 {
                break;
            }
            let Some(sub_end) = sub_off.checked_add(sub_len) else { break };
            if sub_end > chain_end {
                break;
            }

            let active = (sub_flags & default_flags) != 0;
            let vertical_only = (coverage & COV_VERTICAL_ONLY) != 0 && (coverage & COV_BOTH_ORIENTATIONS) == 0;
            if active && !vertical_only {
                let descending = (coverage & COV_DESCENDING) != 0;
                let logical = (coverage & COV_LOGICAL) != 0;
                // `glyphs` is in logical order: logical subtables follow `descending` directly,
                // while visual-order subtables flip direction on RTL runs (matching HarfBuzz).
                let reverse = if logical { descending } else { descending ^ is_rtl };
                if reverse {
                    glyphs.reverse();
                }
                let sub_slice = &morx[sub_off..sub_end];
                match coverage & COV_TYPE_MASK {
                    SUBTABLE_CONTEXTUAL => apply_contextual(sub_slice, 12, glyphs),
                    SUBTABLE_LIGATURE => apply_ligature(sub_slice, 12, glyphs),
                    SUBTABLE_NON_CONTEXTUAL => apply_non_contextual(sub_slice, 12, glyphs),
                    _ => {}
                }
                if reverse {
                    glyphs.reverse();
                }
            }

            sub_off = sub_end;
        }

        chain_off = chain_end;
    }

    true
}

#[inline]
fn decode_utf16_scalar(units: &[u16], index: usize) -> (u32, usize) {
    let first = units[index];
    if (0xD800..0xDC00).contains(&first) && index + 1 < units.len() {
        let second = units[index + 1];
        if (0xDC00..0xE000).contains(&second) {
            let scalar = 0x10000 + ((u32::from(first - 0xD800)) << 10) + u32::from(second - 0xDC00);
            return (scalar, 2);
        }
    }
    (u32::from(first), 1)
}

/// Shapes a UTF-16 run using an AAT `morx` table and builds a [`ShapedBuffer`].
pub(crate) fn shape_morx_run(
    morx: &[u8],
    text: &ReadOnlyMemory<u16>,
    containing_text: &[u16],
    start: usize,
    end: usize,
    options: &TextShaperOptions,
    units_per_em: f64,
) -> Option<Rc<ShapedBuffer>> {
    let glyph_typeface = options.glyph_typeface();
    let font_rendering_em_size = options.font_rendering_em_size();
    let bidi_level = options.bidi_level();
    if units_per_em <= 0.0 || start >= end {
        return Some(ShapedBuffer::new(
            text.clone(),
            0,
            glyph_typeface.clone(),
            font_rendering_em_size,
            bidi_level,
        ));
    }

    let cmap = glyph_typeface.character_to_glyph_map();
    let mut stream = Vec::with_capacity(end - start);
    let mut index = start;
    while index < end {
        let (cp, len) = decode_utf16_scalar(&containing_text[..end], index);
        let cluster = (index - start) as i32;
        if cp == '\t' as u32 {
            let space_glyph = cmap.get_glyph(' ' as i32);
            stream.push(MorxGlyph { gid: space_glyph, cluster, is_tab: true, is_break: false });
        } else if Codepoint::new(cp).is_break_char() {
            if cp == '\r' as u32 && index + len < end && containing_text[index + len] == '\n' as u16 {
                index += len + 1;
                stream.push(MorxGlyph { gid: 0, cluster, is_tab: false, is_break: true });
                continue;
            }
            stream.push(MorxGlyph { gid: 0, cluster, is_tab: false, is_break: true });
        } else {
            let gid = cmap.get_glyph(cp as i32);
            stream.push(MorxGlyph { gid, cluster, is_tab: false, is_break: false });
        }
        index += len;
    }

    let is_rtl = (bidi_level & 1) != 0;
    if !apply_morx(morx, &mut stream, is_rtl) {
        return None;
    }

    if is_rtl {
        stream.reverse();
    }

    let text_scale = font_rendering_em_size / units_per_em;
    let shaped_buffer = ShapedBuffer::new(
        text.clone(),
        stream.len(),
        glyph_typeface.clone(),
        font_rendering_em_size,
        bidi_level,
    );
    for (i, g) in stream.iter().enumerate() {
        let advance = if g.is_tab {
            if options.incremental_tab_width() > 0.0 {
                options.incremental_tab_width()
            } else {
                let space_adv = glyph_typeface.try_get_horizontal_glyph_advance(g.gid).unwrap_or(0);
                4.0 * f64::from(space_adv) * text_scale
            }
        } else if g.is_break {
            0.0
        } else {
            let raw_adv = glyph_typeface.try_get_horizontal_glyph_advance(g.gid).unwrap_or(0);
            f64::from(raw_adv) * text_scale + options.letter_spacing()
        };
        shaped_buffer.set(i, GlyphInfo::with_offset(g.gid, g.cluster, advance, Vector::ZERO));
    }

    if options.produce_concat_flags() {
        shaped_buffer.set_concat_flags(
            vec![ShapedBuffer::UNSAFE_TO_BREAK | ShapedBuffer::UNSAFE_TO_CONCAT; stream.len()].into(),
        );
    }

    Some(shaped_buffer)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_u16(out: &mut Vec<u8>, v: u16) {
        out.extend_from_slice(&v.to_be_bytes());
    }

    fn push_u32(out: &mut Vec<u8>, v: u32) {
        out.extend_from_slice(&v.to_be_bytes());
    }

    fn wrap_morx_single_subtable(coverage: u32, sub_flags: u32, default_flags: u32, payload: &[u8]) -> Vec<u8> {
        let sub_len = (12 + payload.len()) as u32;
        let chain_len = 16 + sub_len;
        let mut table = Vec::new();
        push_u16(&mut table, 3); // version 3
        push_u16(&mut table, 0);
        push_u32(&mut table, 1); // nChains
        push_u32(&mut table, default_flags);
        push_u32(&mut table, chain_len);
        push_u32(&mut table, 0); // nFeatureEntries
        push_u32(&mut table, 1); // nSubtables
        push_u32(&mut table, sub_len);
        push_u32(&mut table, coverage);
        push_u32(&mut table, sub_flags);
        table.extend_from_slice(payload);
        table
    }

    #[test]
    fn aat_lookup_supports_all_six_formats() {
        // Format 0: simple array
        let mut f0 = Vec::new();
        push_u16(&mut f0, 0);
        push_u16(&mut f0, 10);
        push_u16(&mut f0, 20);
        assert_eq!(aat_lookup(&f0, 0, 1), Some(20));
        assert_eq!(aat_lookup(&f0, 0, 2), None);

        // Format 2: segment single
        let mut f2 = Vec::new();
        push_u16(&mut f2, 2);
        push_u16(&mut f2, 6); // unitSize
        push_u16(&mut f2, 2); // nUnits
        push_u16(&mut f2, 6);
        push_u16(&mut f2, 0);
        push_u16(&mut f2, 6);
        push_u16(&mut f2, 15);
        push_u16(&mut f2, 10);
        push_u16(&mut f2, 42);
        push_u16(&mut f2, 0xFFFF);
        push_u16(&mut f2, 0xFFFF);
        push_u16(&mut f2, 0);
        assert_eq!(aat_lookup(&f2, 0, 9), None);
        assert_eq!(aat_lookup(&f2, 0, 10), Some(42));
        assert_eq!(aat_lookup(&f2, 0, 15), Some(42));
        assert_eq!(aat_lookup(&f2, 0, 16), None);

        // Format 4: segment array
        let mut f4 = Vec::new();
        push_u16(&mut f4, 4);
        push_u16(&mut f4, 6);
        push_u16(&mut f4, 2);
        push_u16(&mut f4, 6);
        push_u16(&mut f4, 0);
        push_u16(&mut f4, 6);
        let values_off = (12 + 12) as u16;
        push_u16(&mut f4, 22);
        push_u16(&mut f4, 20);
        push_u16(&mut f4, values_off);
        push_u16(&mut f4, 0xFFFF);
        push_u16(&mut f4, 0xFFFF);
        push_u16(&mut f4, 0);
        push_u16(&mut f4, 100);
        push_u16(&mut f4, 101);
        push_u16(&mut f4, 102);
        assert_eq!(aat_lookup(&f4, 0, 20), Some(100));
        assert_eq!(aat_lookup(&f4, 0, 22), Some(102));
        assert_eq!(aat_lookup(&f4, 0, 23), None);

        // Format 6: single table
        let mut f6 = Vec::new();
        push_u16(&mut f6, 6);
        push_u16(&mut f6, 4);
        push_u16(&mut f6, 3);
        push_u16(&mut f6, 8);
        push_u16(&mut f6, 1);
        push_u16(&mut f6, 4);
        push_u16(&mut f6, 5);
        push_u16(&mut f6, 55);
        push_u16(&mut f6, 9);
        push_u16(&mut f6, 99);
        push_u16(&mut f6, 0xFFFF);
        push_u16(&mut f6, 0);
        assert_eq!(aat_lookup(&f6, 0, 5), Some(55));
        assert_eq!(aat_lookup(&f6, 0, 9), Some(99));
        assert_eq!(aat_lookup(&f6, 0, 7), None);

        // Format 8: trimmed array
        let mut f8 = Vec::new();
        push_u16(&mut f8, 8);
        push_u16(&mut f8, 30);
        push_u16(&mut f8, 2);
        push_u16(&mut f8, 300);
        push_u16(&mut f8, 301);
        assert_eq!(aat_lookup(&f8, 0, 30), Some(300));
        assert_eq!(aat_lookup(&f8, 0, 31), Some(301));
        assert_eq!(aat_lookup(&f8, 0, 32), None);

        // Format 10: trimmed array with unitSize=1
        let mut f10 = Vec::new();
        push_u16(&mut f10, 10);
        push_u16(&mut f10, 1);
        push_u16(&mut f10, 40);
        push_u16(&mut f10, 2);
        f10.extend_from_slice(&[7, 8]);
        assert_eq!(aat_lookup(&f10, 0, 40), Some(7));
        assert_eq!(aat_lookup(&f10, 0, 41), Some(8));
        assert_eq!(aat_lookup(&f10, 0, 42), None);
    }

    #[test]
    fn morx_non_contextual_and_vertical_only_skip() {
        // Lookup format 8: map gid 10 -> 90, gid 11 -> 0xFFFF (delete).
        let mut payload = Vec::new();
        push_u16(&mut payload, 8);
        push_u16(&mut payload, 10);
        push_u16(&mut payload, 2);
        push_u16(&mut payload, 90);
        push_u16(&mut payload, DELETED_GLYPH);

        let morx = wrap_morx_single_subtable(0x2000_0004, 1, 1, &payload);
        let mut glyphs = vec![
            MorxGlyph { gid: 10, cluster: 0, is_tab: false, is_break: false },
            MorxGlyph { gid: 11, cluster: 1, is_tab: false, is_break: false },
            MorxGlyph { gid: 12, cluster: 2, is_tab: false, is_break: false },
        ];
        assert!(apply_morx(&morx, &mut glyphs, false));
        assert_eq!(glyphs.iter().map(|g| (g.gid, g.cluster)).collect::<Vec<_>>(), vec![(90, 0), (12, 2)]);

        // Vertical-only subtable (0x8000_0004 without 0x2000_0000) must be skipped.
        let morx_vert = wrap_morx_single_subtable(0x8000_0004, 1, 1, &payload);
        let mut glyphs_v = vec![MorxGlyph { gid: 10, cluster: 0, is_tab: false, is_break: false }];
        assert!(apply_morx(&morx_vert, &mut glyphs_v, false));
        assert_eq!(glyphs_v[0].gid, 10);
    }

    #[test]
    fn morx_ligature_collapses_zwj_sequence_and_preserves_cluster() {
        // Synthetic Type 2 Ligature subtable: [10, 11, 12] -> [999] with cluster 0.
        // Classes: 0=EOT, 1=OOB, 2=DEL, 3=EOL, 4=gid10, 5=gid11, 6=gid12 (nClasses = 7).
        let n_classes = 7u32;
        let class_table_off = 28u32;
        let mut class_table = Vec::new();
        push_u16(&mut class_table, 8); // format 8
        push_u16(&mut class_table, 10);
        push_u16(&mut class_table, 3);
        push_u16(&mut class_table, 4);
        push_u16(&mut class_table, 5);
        push_u16(&mut class_table, 6);

        // States:
        //   0 (start): class 4 -> entry 1 (setComponent, goto 2)
        //   1 (start-of-line): same as 0
        //   2 (after 10): class 5 -> entry 2 (setComponent, goto 3)
        //   3 (after 10,11): class 6 -> entry 3 (setComponent | performAction(0), goto 0)
        let state_array_off = class_table_off + class_table.len() as u32;
        let mut state_array = Vec::new();
        let rows: [[u16; 7]; 4] = [
            [0, 0, 0, 0, 1, 0, 0],
            [0, 0, 0, 0, 1, 0, 0],
            [0, 0, 0, 0, 1, 2, 0],
            [0, 0, 0, 0, 1, 0, 3],
        ];
        for row in rows {
            for entry in row {
                push_u16(&mut state_array, entry);
            }
        }

        let entry_table_off = state_array_off + state_array.len() as u32;
        let mut entry_table = Vec::new();
        // entry 0: noop -> state 0
        push_u16(&mut entry_table, 0);
        push_u16(&mut entry_table, 0);
        push_u16(&mut entry_table, 0);
        // entry 1: setComponent -> state 2
        push_u16(&mut entry_table, 2);
        push_u16(&mut entry_table, LIGATURE_SET_COMPONENT);
        push_u16(&mut entry_table, 0);
        // entry 2: setComponent -> state 3
        push_u16(&mut entry_table, 3);
        push_u16(&mut entry_table, LIGATURE_SET_COMPONENT);
        push_u16(&mut entry_table, 0);
        // entry 3: setComponent | performAction -> state 0, ligActionIndex = 0
        push_u16(&mut entry_table, 0);
        push_u16(&mut entry_table, LIGATURE_SET_COMPONENT | LIGATURE_PERFORM_ACTION);
        push_u16(&mut entry_table, 0);

        let lig_action_off = entry_table_off + entry_table.len() as u32;
        // Actions pop gid12, gid11, gid10 (in reverse stack order):
        //   action 0: offset = -12 (maps gid 12 -> component[0] = 0)
        //   action 1: offset = -10 (maps gid 11 -> component[1] = 0)
        //   action 2: LAST | STORE, offset = -8 (maps gid 10 -> component[2] = 0 -> ligature[0] = 999)
        let mut lig_actions = Vec::new();
        push_u32(&mut lig_actions, ((-12i32) as u32) & LIG_ACTION_OFFSET_MASK);
        push_u32(&mut lig_actions, ((-10i32) as u32) & LIG_ACTION_OFFSET_MASK);
        push_u32(&mut lig_actions, LIG_ACTION_LAST | LIG_ACTION_STORE | (((-8i32) as u32) & LIG_ACTION_OFFSET_MASK));

        let component_off = lig_action_off + lig_actions.len() as u32;
        let mut components = Vec::new();
        push_u16(&mut components, 0);
        push_u16(&mut components, 0);
        push_u16(&mut components, 0);

        let ligature_off = component_off + components.len() as u32;
        let mut ligatures = Vec::new();
        push_u16(&mut ligatures, 999);

        let mut payload = Vec::new();
        push_u32(&mut payload, n_classes);
        push_u32(&mut payload, class_table_off);
        push_u32(&mut payload, state_array_off);
        push_u32(&mut payload, entry_table_off);
        push_u32(&mut payload, lig_action_off);
        push_u32(&mut payload, component_off);
        push_u32(&mut payload, ligature_off);
        payload.extend_from_slice(&class_table);
        payload.extend_from_slice(&state_array);
        payload.extend_from_slice(&entry_table);
        payload.extend_from_slice(&lig_actions);
        payload.extend_from_slice(&components);
        payload.extend_from_slice(&ligatures);

        let morx = wrap_morx_single_subtable(0x3000_0002, 1, 1, &payload);
        let mut glyphs = vec![
            MorxGlyph { gid: 10, cluster: 0, is_tab: false, is_break: false },
            MorxGlyph { gid: 11, cluster: 2, is_tab: false, is_break: false },
            MorxGlyph { gid: 12, cluster: 3, is_tab: false, is_break: false },
        ];
        assert!(apply_morx(&morx, &mut glyphs, false));
        assert_eq!(glyphs.len(), 1);
        assert_eq!(glyphs[0].gid, 999);
        assert_eq!(glyphs[0].cluster, 0);

        // Visual-order descending subtable (0x4000_0002, COV_LOGICAL clear, like Geeza Pro Arabic):
        // on RTL runs (`is_rtl = true`), `descending ^ is_rtl == false`, so logical order [10,11,12]
        // triggers the ligature whereas reversed [12,11,10] does not.
        let morx_rtl_visual_desc = wrap_morx_single_subtable(0x4000_0002, 1, 1, &payload);
        let mut rtl_glyphs = vec![
            MorxGlyph { gid: 10, cluster: 0, is_tab: false, is_break: false },
            MorxGlyph { gid: 11, cluster: 1, is_tab: false, is_break: false },
            MorxGlyph { gid: 12, cluster: 2, is_tab: false, is_break: false },
        ];
        assert!(apply_morx(&morx_rtl_visual_desc, &mut rtl_glyphs, true));
        assert_eq!(rtl_glyphs.len(), 1);
        assert_eq!(rtl_glyphs[0].gid, 999);
        assert_eq!(rtl_glyphs[0].cluster, 0);
    }

    #[test]
    fn morx_contextual_substitutes_marked_and_current_glyphs() {
        // Synthetic Type 1 Contextual: when gid 20 is followed by gid 21, replace marked 20 -> 200 and current 21 -> 210.
        let n_classes = 6u32;
        let class_table_off = 20u32;
        let mut class_table = Vec::new();
        push_u16(&mut class_table, 8);
        push_u16(&mut class_table, 20);
        push_u16(&mut class_table, 2);
        push_u16(&mut class_table, 4);
        push_u16(&mut class_table, 5);

        let state_array_off = class_table_off + class_table.len() as u32;
        let mut state_array = Vec::new();
        let rows: [[u16; 6]; 3] = [
            [0, 0, 0, 0, 1, 0],
            [0, 0, 0, 0, 1, 0],
            [0, 0, 0, 0, 1, 2],
        ];
        for row in rows {
            for e in row {
                push_u16(&mut state_array, e);
            }
        }

        let entry_table_off = state_array_off + state_array.len() as u32;
        let mut entry_table = Vec::new();
        // entry 0: noop -> 0
        for v in [0u16, 0, 0xFFFF, 0xFFFF] {
            push_u16(&mut entry_table, v);
        }
        // entry 1: setMark -> 2
        for v in [2u16, CONTEXTUAL_SET_MARK, 0xFFFF, 0xFFFF] {
            push_u16(&mut entry_table, v);
        }
        // entry 2: markIndex=0, currentIndex=1 -> 0
        for v in [0u16, 0, 0, 1] {
            push_u16(&mut entry_table, v);
        }

        let subst_table_off = entry_table_off + entry_table.len() as u32;
        let mut subst_table = Vec::new();
        let lu0_off = 8u32;
        let lu1_off = 16u32;
        push_u32(&mut subst_table, lu0_off);
        push_u32(&mut subst_table, lu1_off);
        // lu0: format 8, 20 -> 200
        for v in [8u16, 20, 1, 200] {
            push_u16(&mut subst_table, v);
        }
        // lu1: format 8, 21 -> 210
        for v in [8u16, 21, 1, 210] {
            push_u16(&mut subst_table, v);
        }

        let mut payload = Vec::new();
        push_u32(&mut payload, n_classes);
        push_u32(&mut payload, class_table_off);
        push_u32(&mut payload, state_array_off);
        push_u32(&mut payload, entry_table_off);
        push_u32(&mut payload, subst_table_off);
        payload.extend_from_slice(&class_table);
        payload.extend_from_slice(&state_array);
        payload.extend_from_slice(&entry_table);
        payload.extend_from_slice(&subst_table);

        let morx = wrap_morx_single_subtable(0x3000_0001, 1, 1, &payload);
        let mut glyphs = vec![
            MorxGlyph { gid: 20, cluster: 0, is_tab: false, is_break: false },
            MorxGlyph { gid: 21, cluster: 1, is_tab: false, is_break: false },
        ];
        assert!(apply_morx(&morx, &mut glyphs, false));
        assert_eq!(glyphs.iter().map(|g| g.gid).collect::<Vec<_>>(), vec![200, 210]);
    }
}
