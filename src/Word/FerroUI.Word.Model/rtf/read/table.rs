//! The definitions of the rows of tables.

use super::build::{CellDef, RowDef};
use super::paragraph::{frame_align, BorderPlace, Side};
use super::Reader;
use crate::props::*;
use crate::rtf::words::{self, value_of};
use std::sync::Arc;

/// A width with its unit, which are two words in any order.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(super) struct Width {
    unit: i32,
    size: i32,
}

impl Width {
    fn set(&mut self, is_unit: bool, number: i32) -> Option<Measure> {
        if is_unit {
            self.unit = number;
        } else {
            self.size = number.clamp(-1_000_000, 1_000_000);
        }
        match self.unit {
            1 => Some(Measure::Auto),
            2 => Some(Measure::Percent(self.size)),
            3 => Some(Measure::Twips(self.size)),
            _ => None,
        }
    }
}

impl Reader {
    fn row(&mut self) -> &mut RowDef {
        Arc::make_mut(&mut self.row)
    }

    fn cell(&mut self) -> &mut CellDef {
        &mut Arc::make_mut(&mut self.row).next
    }

    pub(super) fn table_word(&mut self, word: &str, value: Option<i32>) -> bool {
        let on = value != Some(0);
        let number = value.unwrap_or(0);
        let twips = number.clamp(-31_680, 31_680);
        if let Some(cell) = word.strip_prefix("cl") {
            if self.cell_word(cell, number) {
                return true;
            }
        }
        match word {
            "trowd" => {
                self.row = Arc::default();
                self.border = BorderPlace::None;
            }
            "cellx" => {
                let row = self.row();
                if row.cells.len() < 1000 {
                    let mut cell = std::mem::take(&mut row.next);
                    cell.edge = number.clamp(-100_000, 1_000_000);
                    row.cells.push(cell);
                }
            }
            "trleft" => self.row().left = number.clamp(-100_000, 1_000_000),
            "trgaph" => self.row().gap = Some(twips.max(0)),
            "irow" => self.row().index = Some(number),
            "ts" => {
                let style = self.style_id(super::header::TABLE, number);
                self.row().table.style = style;
            }
            "trrh" => {
                let row = &mut self.row().row;
                row.height = (number != 0).then_some(twips.abs());
                row.height_rule = match number {
                    0 => None,
                    ..0 => Some(LineRule::Exact),
                    _ => Some(LineRule::AtLeast),
                };
            }
            "trkeep" => self.row().row.cant_split = Some(on),
            "trhdr" => self.row().row.header = Some(on),
            "trql" => self.row().table.justification = None,
            "trqc" => self.row().table.justification = Some(Justification::Center),
            "trqr" => self.row().table.justification = Some(Justification::End),
            "ltrrow" => self.row().table.right_to_left = None,
            "rtlrow" | "taprtl" => self.row().table.right_to_left = Some(true),
            "trautofit" => {
                self.row().fits = number == 1;
            }
            "trftsWidth" | "trwWidth" => {
                let row = self.row();
                row.table.width = row.widths[0].set(word == "trftsWidth", number);
            }
            "trftsWidthB" | "trwWidthB" => {
                let row = self.row();
                row.row.width_before = row.widths[1].set(word == "trftsWidthB", number);
            }
            "trftsWidthA" | "trwWidthA" => {
                let row = self.row();
                row.row.width_after = row.widths[2].set(word == "trftsWidthA", number);
            }
            "trpaddl" => self.row().table.cell_margins.get_or_insert_default().left = Some(twips),
            "trpaddt" => self.row().table.cell_margins.get_or_insert_default().top = Some(twips),
            "trpaddr" => self.row().table.cell_margins.get_or_insert_default().right = Some(twips),
            "trpaddb" => self.row().table.cell_margins.get_or_insert_default().bottom = Some(twips),
            "trspdl" | "trspdt" | "trspdr" | "trspdb" => {
                if twips > 0 {
                    self.row().table.cell_spacing = Some(Measure::Twips(twips));
                }
            }
            "trbrdrt" => self.row_side(Side::Top),
            "trbrdrl" => self.row_side(Side::Left),
            "trbrdrb" => self.row_side(Side::Bottom),
            "trbrdrr" => self.row_side(Side::Right),
            "trbrdrh" => self.row_side(Side::InsideH),
            "trbrdrv" => self.row_side(Side::InsideV),
            "trcbpat" => {
                let color = self.color(number).unwrap_or_default();
                shading(&mut self.row().table.shading).fill = color;
            }
            "trcfpat" => {
                let color = self.color(number).unwrap_or_default();
                shading(&mut self.row().table.shading).color = color;
            }
            "trshdng" => {
                shading(&mut self.row().table.shading).pattern = words::pattern_of(number);
            }
            "tbllkhdrrows" => self.row().look().first_row = true,
            "tbllklastrow" => self.row().look().last_row = true,
            "tbllkhdrcols" => self.row().look().first_column = true,
            "tbllklastcol" => self.row().look().last_column = true,
            "tbllknorowband" => self.row().look().no_row_bands = true,
            "tbllknocolband" => self.row().look().no_column_bands = true,
            "tbllkborder" | "tbllkshading" | "tbllkfont" | "tbllkcolor" | "tbllkbestfit" => {
                self.row().look();
            }
            "tabsnoovrlp" => self.row().table.overlap = Some(!on),
            "trauth" | "trdate" => {}
            _ => {
                if let Some(pattern) = word
                    .strip_prefix("trbg")
                    .and_then(|name| value_of(words::PATTERNS, name))
                {
                    shading(&mut self.row().table.shading).pattern = pattern;
                } else {
                    return word
                        .strip_prefix('t')
                        .is_some_and(|word| self.table_place(word, twips));
                }
            }
        }
        true
    }

    fn cell_word(&mut self, word: &str, number: i32) -> bool {
        let twips = number.clamp(0, 31_680);
        match word {
            "mgf" => {}
            "mrg" => self.cell().merges_left = true,
            "vmgf" => self.cell().props.vertical_merge = Some(CellMerge::Restart),
            "vmrg" => self.cell().props.vertical_merge = Some(CellMerge::Continue),
            "vertalt" => self.cell().props.vertical_align = None,
            "vertalc" => self.cell().props.vertical_align = Some(VerticalAlign::Center),
            "vertalb" => self.cell().props.vertical_align = Some(VerticalAlign::Bottom),
            "txlrtb" => self.cell().props.text_direction = None,
            "txtbrl" => self.cell().props.text_direction = Some(TextDirection::TbRl),
            "txbtlr" => self.cell().props.text_direction = Some(TextDirection::BtLr),
            "txlrtbv" => self.cell().props.text_direction = Some(TextDirection::LrTbV),
            "txtbrlv" => self.cell().props.text_direction = Some(TextDirection::TbRlV),
            "brdrt" => self.cell_side(Side::Top),
            "brdrl" => self.cell_side(Side::Left),
            "brdrb" => self.cell_side(Side::Bottom),
            "brdrr" => self.cell_side(Side::Right),
            "dglu" => self.cell_side(Side::Down),
            "dgll" => self.cell_side(Side::Up),
            "cbpat" => {
                let color = self.color(number).unwrap_or_default();
                shading(&mut self.cell().props.shading).fill = color;
            }
            "cfpat" => {
                let color = self.color(number).unwrap_or_default();
                shading(&mut self.cell().props.shading).color = color;
            }
            "shdng" => {
                shading(&mut self.cell().props.shading).pattern = words::pattern_of(number);
            }
            // The word processor has always taken these two for each other.
            "padl" => self.cell().props.margins.get_or_insert_default().top = Some(twips),
            "padt" => self.cell().props.margins.get_or_insert_default().left = Some(twips),
            "padr" => self.cell().props.margins.get_or_insert_default().right = Some(twips),
            "padb" => self.cell().props.margins.get_or_insert_default().bottom = Some(twips),
            "ftsWidth" | "wWidth" => {
                let cell = self.cell();
                cell.props.width = cell.width.set(word == "ftsWidth", number);
            }
            "NoWrap" => self.cell().props.no_wrap = Some(true),
            "FitText" => self.cell().props.fit_text = Some(true),
            "hidemark" => self.cell().props.hide_mark = Some(true),
            "ins" => {
                let author = self.cell().revision;
                let author = self.author(author);
                self.cell().props.inserted = Some(author);
            }
            "del" => {
                let author = self.cell().revision;
                let author = self.author(author);
                self.cell().props.deleted = Some(author);
            }
            "insauth" | "delauth" | "insdttm" | "deldttm" => {
                let cell = self.cell();
                if word.ends_with("auth") {
                    cell.revision.author = number;
                } else {
                    cell.revision.date = number;
                }
                let revision = self.cell().revision;
                let author = self.author(revision);
                let props = &mut self.cell().props;
                let slot = if word.starts_with("ins") {
                    &mut props.inserted
                } else {
                    &mut props.deleted
                };
                if slot.is_some() {
                    *slot = Some(author);
                }
            }
            _ => {
                let pattern = word
                    .strip_prefix("bg")
                    .and_then(|name| value_of(words::PATTERNS, name));
                let Some(pattern) = pattern else {
                    return false;
                };
                shading(&mut self.cell().props.shading).pattern = pattern;
            }
        }
        true
    }

    /// The place of a table with text around it. The words are those of frames with a `t`.
    fn table_place(&mut self, word: &str, twips: i32) -> bool {
        fn place(reader: &mut Reader) -> &mut TablePosition {
            Arc::make_mut(reader.row().table.position.get_or_insert_default())
        }
        if let Some((is_vertical, align)) = frame_align(word) {
            let place = place(self);
            if is_vertical {
                place.y_align = Some(align);
            } else {
                place.x_align = Some(align);
            }
            return true;
        }
        match word {
            "posx" | "posnegx" => place(self).x = Some(twips),
            "posy" | "posnegy" => place(self).y = Some(twips),
            "phmrg" => place(self).horizontal_anchor = Some(HorizontalAnchor::Margin),
            "phpg" => place(self).horizontal_anchor = Some(HorizontalAnchor::Page),
            "phcol" => place(self).horizontal_anchor = Some(HorizontalAnchor::Text),
            "pvmrg" => place(self).vertical_anchor = Some(VerticalAnchor::Margin),
            "pvpg" => place(self).vertical_anchor = Some(VerticalAnchor::Page),
            "pvpara" => place(self).vertical_anchor = Some(VerticalAnchor::Text),
            "dfrmtxtLeft" => place(self).left_space = twips,
            "dfrmtxtRight" => place(self).right_space = twips,
            "dfrmtxtTop" => place(self).top_space = twips,
            "dfrmtxtBottom" => place(self).bottom_space = twips,
            _ => return false,
        }
        true
    }

    fn row_side(&mut self, side: Side) {
        self.border = BorderPlace::Row(side);
        self.edit_border(|border| *border = Border::NONE);
    }

    fn cell_side(&mut self, side: Side) {
        self.border = BorderPlace::Cell(side);
        self.edit_border(|border| *border = Border::NONE);
    }
}

impl RowDef {
    fn look(&mut self) -> &mut TableLook {
        self.table.look.get_or_insert(TableLook {
            first_row: false,
            last_row: false,
            first_column: false,
            last_column: false,
            no_row_bands: false,
            no_column_bands: false,
        })
    }

    /// The properties of the table as this row states them.
    pub(super) fn table_props(&self) -> TableProps {
        let mut props = self.table.clone();
        let margins = props.cell_margins.get_or_insert_default();
        let gap = self.gap.unwrap_or(0);
        margins.left = margins.left.or(Some(gap));
        margins.right = margins.right.or(Some(gap));
        props.layout = (!self.fits).then_some(TableLayout::Fixed);
        props
    }
}

fn shading(slot: &mut Option<Shading>) -> &mut Shading {
    slot.get_or_insert_with(|| Shading::fill(Color::Auto))
}
