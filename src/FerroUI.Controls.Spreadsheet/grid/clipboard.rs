//! Copying and pasting cells, drawings, texts and pictures.

use super::keyboard::rows_of;
use super::SpreadsheetGrid;
use crate::charts::free_drawing_name;
use crate::pictures::{png, FoundPicture};
use crate::session::{CopiedCells, SpreadsheetSession};
use crate::snapshots::{PictureFormat, Snapshot};
use ferroui_base::input::platform::{ClipboardExtensions, IClipboard};
use ferroui_base::input::{DataFormat, DataFormatOf, DataTransfer, DataTransferItem};
use ferroui_base::media::imaging::Bitmap;
use ferroui_base::threading::Dispatcher;
use ferroui_base::Point;
use ferroui_controls::TopLevel;
use ferroui_spreadsheet_core::address::RangeRef;
use ferroui_spreadsheet_core::drawing::{Anchor, Drawing, DrawingContent, Marker};
use ferroui_spreadsheet_core::edit::{Clip, CopiedSlicer, PasteOptions, PasteWhat};
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

ferroui_base::ferro_thread_local! {
    /// The drawings that were copied last, with a number that is also on the clipboard.
    static DRAWINGS: RefCell<(u64, Vec<CopiedDrawing>)> = const { RefCell::new((0, Vec::new())) };
}

/// A drawing on the clipboard, and the filter of a slicer.
type CopiedDrawing = (Drawing, Option<CopiedSlicer>);

/// Marks what this program put on the clipboard: the number of the copy.
fn own_format() -> DataFormatOf<Rc<[u8]>> {
    DataFormat::create_bytes_application_format("FerroUI.Spreadsheet.Copy")
}

impl SpreadsheetGrid {
    pub(super) fn clipboard(&self) -> Option<Rc<dyn IClipboard>> {
        TopLevel::get_top_level(Some(self)).and_then(|top_level| top_level.clipboard())
    }

    /// Copies the selected cells, drawings or text of a shape.
    pub fn copy(&self) -> bool {
        if self.is_typing_in_shape() {
            return self.copy_shape_text(false);
        }
        self.keep(false)
    }

    /// Copies what is selected, and takes it away where it is pasted.
    pub fn cut(&self) -> bool {
        if self.is_typing_in_shape() {
            return self.copy_shape_text(true);
        }
        !self.is_read_only() && self.keep(true)
    }

    fn keep(&self, is_cut: bool) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let sheet = session.active_sheet();
        let drawings = self.selected_drawings();
        if !drawings.is_empty() {
            let copied = self.read(|workbook, sheet| {
                let chosen = sheet.drawings.iter().filter(|drawing| drawings.contains(&drawing.id));
                let copy = |drawing: &Drawing| {
                    let slicer = match &drawing.content {
                        DrawingContent::Slicer(slicer) => workbook.copy_slicer(&slicer.cache),
                        _ => None,
                    };
                    (drawing.clone(), slicer)
                };
                chosen.map(copy).collect::<Vec<_>>()
            });
            let number = DRAWINGS.with_borrow_mut(|(number, known)| {
                *number += 1;
                *known = copied.unwrap_or_default();
                *number
            });
            session.set_copied_cells(None);
            self.put(number, None);
            if is_cut {
                self.remove_drawings();
            }
            return true;
        }
        let ranges = session.selection();
        let clip = session.read_workbook(|workbook| Clip::new(workbook, sheet, &ranges, is_cut));
        match clip {
            Ok(clip) => {
                let text = clip.text();
                let number = DRAWINGS.with_borrow_mut(|(number, known)| {
                    *number += 1;
                    known.clear();
                    *number
                });
                self.copied_number.set(number);
                session.set_copied_cells(Some(Rc::new(CopiedCells { clip, sheet, ranges, is_cut })));
                #[cfg(feature = "macros")]
                session.note(crate::session::Noted::Copy(Some(is_cut)));
                self.update_overlay();
                self.put(number, Some(text));
                true
            }
            Err(error) => {
                session.report(&error);
                false
            }
        }
    }

    /// Puts only a text on the clipboard.
    pub(super) fn put_text(&self, text: String) {
        let number = DRAWINGS.with_borrow_mut(|(number, known)| {
            *number += 1;
            known.clear();
            *number
        });
        self.put(number, Some(text));
    }

    /// Puts a copy on the clipboard, for other programs and for other windows of this one.
    fn put(&self, number: u64, text: Option<String>) {
        let Some(clipboard) = self.clipboard() else {
            return;
        };
        let data = DataTransfer::new();
        let item = DataTransferItem::new();
        if let Some(text) = text.filter(|text| !text.is_empty()) {
            item.set_text(Some(&text));
        }
        item.set_with(&own_format(), move || Some(Rc::from(number.to_le_bytes().as_slice())));
        data.add(item);
        Dispatcher::ui_thread().spawn_local(async move {
            // A clipboard that another program holds is not an error of this one: the copy is kept
            // in the session and can be pasted here.
            let _ = clipboard.set_data_async(Some(data)).await;
        });
    }

    /// Puts a picture on the clipboard. Says whether there is a clipboard.
    pub(crate) fn put_picture(&self, picture: &Snapshot) -> bool {
        let Some(clipboard) = self.clipboard() else { return false };
        let data = picture.encoded(PictureFormat::Png, 2.0);
        let Some(bitmap) = data.and_then(|data| Bitmap::from_stream(&mut &*data).ok()) else { return false };
        DRAWINGS.with_borrow_mut(|(number, known)| {
            *number += 1;
            known.clear();
        });
        let (data, item) = (DataTransfer::new(), DataTransferItem::new());
        item.set_bitmap(Some(Rc::new(bitmap)));
        data.add(item);
        Dispatcher::ui_thread().spawn_local(async move {
            let _ = clipboard.set_data_async(Some(data)).await;
        });
        true
    }

    /// Keeps cells that a macro copied, for the next paste.
    #[cfg(feature = "macros")]
    pub(crate) fn keep_clip(&self, clip: &Clip) {
        let Some(session) = self.session() else { return };
        let number = DRAWINGS.with_borrow_mut(|(number, known)| {
            *number += 1;
            known.clear();
            *number
        });
        self.copied_number.set(number);
        let (sheet, ranges, is_cut, text) = (clip.sheet, clip.ranges.clone(), clip.is_cut, clip.text());
        session.set_copied_cells(Some(Rc::new(CopiedCells { clip: clip.clone(), sheet, ranges, is_cut })));
        self.update_overlay();
        self.put(number, Some(text));
    }

    /// Lets go of cells that a macro copied before.
    #[cfg(feature = "macros")]
    pub(crate) fn forget_clip(&self) {
        if let Some(session) = self.session() {
            session.set_copied_cells(None);
            self.update_overlay();
        }
    }

    /// Pastes what was copied last, here or in another program.
    pub fn paste(&self, options: PasteOptions) {
        if self.is_read_only() {
            return;
        }
        if self.is_typing_in_shape() {
            self.paste_in_shape();
            return;
        }
        let Some(clipboard) = self.clipboard() else {
            self.paste_own(options);
            return;
        };
        let weak = self.to_ref().downgrade();
        Dispatcher::ui_thread().spawn_local(async move {
            let number = clipboard.try_get_value_async(&own_format()).await.ok().flatten();
            let number = number.and_then(|bytes| Some(u64::from_le_bytes(bytes.get(..8)?.try_into().ok()?)));
            let is_own = number.is_some_and(|number| DRAWINGS.with_borrow(|(last, _)| *last == number));
            if is_own {
                if let Some(this) = weak.upgrade() {
                    if this.paste_own(options) {
                        return;
                    }
                }
            }
            let text = clipboard.try_get_text_async().await.ok().flatten().filter(|text| !text.is_empty());
            let bitmap = if text.is_none() { clipboard.try_get_bitmap_async().await.ok().flatten() } else { None };
            let Some(this) = weak.upgrade() else { return };
            if let Some(text) = text {
                this.paste_text(&text);
            } else if let Some(data) = bitmap.and_then(|bitmap| png(&bitmap)) {
                this.insert_picture(&data, "", None);
            }
        });
    }

    /// Pastes the copied cells where Enter is pressed while the frame is around them.
    pub(super) fn paste_on_enter(&self) -> bool {
        let has_copied = self.session().is_some_and(|session| session.copied_cells().is_some());
        if !has_copied || self.is_read_only() || !self.paste_own(PasteOptions::default()) {
            return false;
        }
        if let Some(session) = self.session() {
            session.set_copied_cells(None);
            self.update_overlay();
        }
        true
    }

    /// Pastes what was copied in this program. Says whether there was something.
    fn paste_own(&self, options: PasteOptions) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let drawings = DRAWINGS.with_borrow(|(_, drawings)| drawings.clone());
        if !drawings.is_empty() {
            self.paste_drawings(&session, drawings);
            return true;
        }
        let Some(copied) = session.copied_cells() else {
            return false;
        };
        let sheet = session.active_sheet();
        let selection = session.selection();
        let size = copied.clip.size();
        let rows: Vec<RangeRef> = selection
            .iter()
            .map(|range| {
                let end = range.end.row.max(range.start.row.saturating_add(size.0.saturating_sub(1)));
                RangeRef::rows(range.start.row, end.min(ferroui_spreadsheet_core::MAX_ROWS - 1))
            })
            .collect();
        #[cfg(feature = "macros")]
        session.note(crate::session::Noted::Step(ferroui_spreadsheet_automation::StepDetails::Paste(options)));
        let pasted = session.edit("Paste", Some(rows_of(&rows)), |workbook| {
            let mut paste = |sheet| {
                selection.iter().map(|range| workbook.paste(sheet, *range, &copied.clip, options)).collect::<Result<Vec<_>, _>>()
            };
            if copied.is_cut {
                return paste(sheet);
            }
            let pasted = paste(sheet)?;
            // And into the others that are selected with it.
            workbook.grouped_sheets().into_iter().filter(|other| *other != sheet).try_for_each(|other| {
                selection.iter().try_for_each(|range| workbook.paste(other, *range, &copied.clip, options).map(drop))
            })?;
            Ok(pasted)
        });
        if let Some(pasted) = pasted {
            if let Some(first) = pasted.first().copied() {
                let active = session.active_cell();
                self.set_selection(pasted, if first.contains(active) { active } else { first.start }, None);
            }
            self.last_paste.set(options.what == PasteWhat::All && options == PasteOptions::default());
            if copied.is_cut {
                // Cells that were cut are pasted once.
                session.set_copied_cells(None);
                self.update_overlay();
            }
            self.raise_state();
        }
        true
    }

    /// Whether the last edit pasted cells, which can be pasted in another way then.
    pub fn can_repaste(&self) -> bool {
        self.last_paste.get()
            && self.session().is_some_and(|session| {
                session.copied_cells().is_some() && session.read(|document| document.undo_names().next() == Some("Paste"))
            })
    }

    /// Takes the last paste back, and pastes the same cells in another way.
    pub fn repaste(&self, options: PasteOptions) {
        if self.can_repaste() {
            if let Some(session) = self.session() {
                session.undo();
                self.paste_own(options);
            }
        }
    }

    /// Pastes a text with lines and tabs into the cells from the active one on.
    pub fn paste_text(&self, text: &str) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let selection = session.selection();
        let Some(target) = selection.last().copied() else {
            return false;
        };
        let lines = u32::try_from(text.lines().count()).unwrap_or(1);
        let rows = target.start.row
            ..=target.end.row.max(target.start.row.saturating_add(lines)).min(ferroui_spreadsheet_core::MAX_ROWS - 1);
        let pasted = session.edit("Paste", Some(rows), |workbook| {
            let mut range = target;
            workbook.for_group(|workbook, sheet| {
                range = workbook.paste_text(sheet, target, text, crate::session::now())?;
                Ok(())
            })?;
            Ok(range)
        });
        self.last_paste.set(false);
        if let Some(range) = pasted {
            self.set_selection(vec![range], range.start, None);
        }
        pasted.is_some()
    }

    fn paste_drawings(&self, session: &SpreadsheetSession, drawings: Vec<CopiedDrawing>) {
        let sheet = session.active_sheet();
        let Some(layout) = self.sheet_layout() else {
            return;
        };
        let added = session.edit("Paste", None, |workbook| {
            let add = |(drawing, slicer): CopiedDrawing| {
                if let Some(slicer) = &slicer {
                    workbook.paste_slicer(slicer)?;
                }
                // A little beside the one it was copied from.
                let step = 16.0 * layout.scale.pixels();
                let [left, top, right, bottom] = ferroui_spreadsheet_rendering::anchor_area(&layout, &drawing.anchor);
                let area = [left + step, top + step, right + step, bottom + step];
                let anchor = ferroui_spreadsheet_rendering::anchor_at(&layout, &drawing.anchor, area);
                workbook.add_drawing(sheet, Drawing { anchor, ..drawing })
            };
            drawings.into_iter().map(add).collect::<Result<Vec<u32>, _>>()
        });
        if let Some(added) = added {
            self.select_drawings(&added);
        }
    }

    /// Puts a picture on the worksheet: at a point of the grid, or at the active cell.
    pub fn insert_picture(&self, data: &Arc<[u8]>, name: &str, at: Option<Point>) -> bool {
        let Some(picture) = FoundPicture::read(data) else {
            return false;
        };
        let Some(session) = self.session() else {
            return false;
        };
        let cell = match at.and_then(|at| self.hit(at)) {
            Some(ferroui_spreadsheet_rendering::Hit::Cell { cell, .. }) => cell,
            _ => session.active_cell(),
        };
        // 96 pixels are an inch.
        let emu = |pixels: f64| (pixels * 9525.0).round() as i64;
        let from = Marker { cell, column_offset: 0, row_offset: 0 };
        let anchor = Anchor::OneCell { from, width: emu(picture.size.width), height: emu(picture.size.height) };
        let own = if name.is_empty() {
            session.read_sheet(|_, sheet| free_drawing_name(sheet, "Picture")).unwrap_or_default()
        } else {
            name.into()
        };
        let drawing = Drawing::new(own, anchor, picture.content());
        self.insert_drawing("Insert Picture", drawing).is_some()
    }

    /// Puts a drawing on the worksheet and selects it.
    pub(crate) fn insert_drawing(&self, name: &'static str, drawing: Drawing) -> Option<u32> {
        let session = self.session()?;
        let sheet = session.active_sheet();
        let id = session.edit(name, None, |workbook| workbook.add_drawing(sheet, drawing))?;
        self.select_drawings(&[id]);
        Some(id)
    }
}
