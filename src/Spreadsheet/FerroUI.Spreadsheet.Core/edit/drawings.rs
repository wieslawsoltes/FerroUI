//! Pictures, shapes and charts: adding, changing and removing them, and which lies above which.

use super::{EditError, Result};
use crate::drawing::{Drawing, DrawingContent};
use crate::workbook::Workbook;
use crate::worksheet::{SheetId, Worksheet};
use std::sync::Arc;

/// Where drawings go among the others.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Arrange {
    /// Above the next one.
    Forward,
    /// Below the next one.
    Backward,
    ToFront,
    ToBack,
}

impl Workbook {
    /// The worksheet, for a change of drawings; an error if its protection forbids that.
    fn drawings_mut(&mut self, sheet: SheetId, ids: &[u32]) -> Result<&mut Worksheet> {
        let worksheet = self.sheet(sheet).ok_or(crate::workbook::WorkbookError::UnknownSheet)?;
        let protection = &worksheet.protection;
        if protection.is_enabled && !protection.edit_objects {
            let is_free = |id: &u32| worksheet.drawings.iter().any(|drawing| drawing.id == *id && !drawing.is_locked);
            if ids.is_empty() || !ids.iter().all(is_free) {
                return Err(EditError::Protected);
            }
        }
        self.sheet_mut(sheet).ok_or(EditError::NoData)
    }

    /// Adds a drawing in front of the others and returns its number. Its name gets a number as well,
    /// so a new `Picture` is called `Picture 1`.
    pub fn add_drawing(&mut self, sheet: SheetId, mut drawing: Drawing) -> Result<u32> {
        let worksheet = self.drawings_mut(sheet, &[])?;
        let id = worksheet.drawings.iter().map(|drawing| drawing.id).max().unwrap_or(0).max(1) + 1;
        drawing.id = id;
        // The names of slicers are free in the whole workbook, see `tidy_slicers`.
        if !matches!(drawing.content, DrawingContent::Slicer(_)) {
            drawing.name = free_name(worksheet, &drawing.name);
        }
        Arc::make_mut(&mut worksheet.drawings).push(drawing);
        Ok(id)
    }

    /// Changes drawings: their place, their name or what they show.
    pub fn change_drawings(&mut self, sheet: SheetId, ids: &[u32], mut change: impl FnMut(&mut Drawing)) -> Result {
        let worksheet = self.drawings_mut(sheet, ids)?;
        if !worksheet.drawings.iter().any(|drawing| ids.contains(&drawing.id)) {
            return Err(EditError::NoData);
        }
        for drawing in Arc::make_mut(&mut worksheet.drawings).iter_mut().filter(|drawing| ids.contains(&drawing.id)) {
            let id = drawing.id;
            change(drawing);
            drawing.id = id;
        }
        Ok(())
    }

    pub fn remove_drawings(&mut self, sheet: SheetId, ids: &[u32]) -> Result {
        let worksheet = self.drawings_mut(sheet, ids)?;
        Arc::make_mut(&mut worksheet.drawings).retain(|drawing| !ids.contains(&drawing.id));
        Ok(())
    }

    /// Puts other drawings in the place of some, the first of them in front of what was there: for
    /// shapes that become a group or come out of one. Returns their numbers.
    pub fn replace_drawings(&mut self, sheet: SheetId, ids: &[u32], with: Vec<Drawing>) -> Result<Vec<u32>> {
        let worksheet = self.drawings_mut(sheet, ids)?;
        let last = worksheet.drawings.iter().rposition(|drawing| ids.contains(&drawing.id)).ok_or(EditError::NoData)?;
        let above = worksheet.drawings[..last].iter().filter(|drawing| !ids.contains(&drawing.id)).count();
        let mut next = worksheet.drawings.iter().map(|drawing| drawing.id).max().unwrap_or(0).max(1);
        let mut with = with;
        for drawing in &mut with {
            next += 1;
            drawing.id = next;
        }
        let new = with.iter().map(|drawing| drawing.id).collect();
        let drawings = Arc::make_mut(&mut worksheet.drawings);
        drawings.retain(|drawing| !ids.contains(&drawing.id));
        drawings.splice(above..above, with);
        Ok(new)
    }

    /// Puts drawings above or below others. They keep their order among each other.
    pub fn arrange_drawings(&mut self, sheet: SheetId, ids: &[u32], arrange: Arrange) -> Result {
        let worksheet = self.drawings_mut(sheet, ids)?;
        let drawings = Arc::make_mut(&mut worksheet.drawings);
        let is_moved = |drawing: &Drawing| ids.contains(&drawing.id);
        match arrange {
            Arrange::ToFront => drawings.sort_by_key(|drawing| is_moved(drawing)),
            Arrange::ToBack => drawings.sort_by_key(|drawing| !is_moved(drawing)),
            Arrange::Forward => {
                for index in (1..drawings.len()).rev() {
                    if is_moved(&drawings[index - 1]) && !is_moved(&drawings[index]) {
                        drawings.swap(index - 1, index);
                    }
                }
            }
            Arrange::Backward => {
                for index in 1..drawings.len() {
                    if is_moved(&drawings[index]) && !is_moved(&drawings[index - 1]) {
                        drawings.swap(index - 1, index);
                    }
                }
            }
        }
        Ok(())
    }
}

/// A name with the next number that no drawing has.
fn free_name(sheet: &Worksheet, name: &str) -> Arc<str> {
    let stem = name.trim_end_matches(|character: char| character.is_ascii_digit()).trim_end();
    let is_free = |name: &String| !sheet.drawings.iter().any(|drawing| *drawing.name == **name);
    (1..).map(|number| format!("{stem} {number}")).find(is_free).unwrap_or_default().into()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::{Anchor, DrawingContent, Picture};

    fn picture() -> Drawing {
        let data = Picture { data: Arc::from([1_u8]), content_type: "image/png".into(), crop: [0; 4] };
        Drawing {
            id: 0,
            name: "Picture".into(),
            description: "".into(),
            anchor: Anchor::Absolute { x: 0, y: 0, width: 9525, height: 9525 },
            rotation: 0,
            flip_horizontal: false,
            flip_vertical: false,
            is_hidden: false,
            is_locked: true,
            is_printed: true,
            content: DrawingContent::Picture(data),
        }
    }

    #[test]
    fn drawings_get_numbers_and_an_order() {
        let mut book = Workbook::default();
        let sheet = book.active_sheet;
        let ids: Vec<u32> = (0..4).map(|_| book.add_drawing(sheet, picture()).expect("a free worksheet")).collect();
        let order = |book: &Workbook| -> Vec<usize> {
            let place = |id: u32| ids.iter().position(|known| *known == id).expect("a known drawing");
            book.active().expect("a worksheet").drawings.iter().map(|drawing| place(drawing.id)).collect()
        };
        assert_eq!(&*book.active().expect("a worksheet").drawings[3].name, "Picture 4");
        for (arrange, moved, expected) in [
            (Arrange::ToFront, vec![0, 1], vec![2, 3, 0, 1]),
            (Arrange::Backward, vec![0, 1], vec![2, 0, 1, 3]),
            (Arrange::Forward, vec![2], vec![0, 2, 1, 3]),
            (Arrange::ToBack, vec![3], vec![3, 0, 2, 1]),
            (Arrange::Forward, vec![1], vec![3, 0, 2, 1]),
        ] {
            let moved: Vec<u32> = moved.into_iter().map(|index: usize| ids[index]).collect();
            book.arrange_drawings(sheet, &moved, arrange).expect("a free worksheet");
            assert_eq!(order(&book), expected);
        }
        let new = book.replace_drawings(sheet, &[ids[3], ids[2]], vec![picture()]).expect("drawings");
        let now: Vec<u32> = book.active().expect("a worksheet").drawings.iter().map(|drawing| drawing.id).collect();
        assert_eq!(now, [ids[0], new[0], ids[1]]);
    }

    #[test]
    fn a_protected_worksheet_keeps_its_locked_drawings() {
        let mut book = Workbook::default();
        let sheet = book.active_sheet;
        let locked = book.add_drawing(sheet, picture()).expect("a free worksheet");
        let free = book.add_drawing(sheet, Drawing { is_locked: false, ..picture() }).expect("a free worksheet");
        Arc::make_mut(&mut book.sheet_mut(sheet).expect("a worksheet").protection).is_enabled = true;
        assert_eq!(book.add_drawing(sheet, picture()), Err(EditError::Protected));
        assert_eq!(book.remove_drawings(sheet, &[locked, free]), Err(EditError::Protected));
        book.change_drawings(sheet, &[free], |drawing| drawing.rotation = 60_000).expect("a free drawing");
        book.remove_drawings(sheet, &[free]).expect("a free drawing");
        assert_eq!(book.active().expect("a worksheet").drawings.len(), 1);
    }
}
