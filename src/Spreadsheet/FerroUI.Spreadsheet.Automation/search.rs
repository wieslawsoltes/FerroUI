//! Looking for texts: `Find`, `FindNext`, `Replace`.

use crate::format::{add_formats, Formatted, HasFormat};
use crate::range::{range_argument, Range};
use crate::Excel;
use ferroui_spreadsheet_core::edit::{EditError, FindOptions, LookIn};
use ferroui_spreadsheet_core::style::{CellStyle, Palette, StyleChange};
use ferroui_spreadsheet_core::{CellRef, RangeRef};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// What was looked for last. What a macro does not say is as it was.
#[derive(Clone, Debug, Default)]
pub(crate) struct Search {
    pub options: FindOptions,
    pub is_backwards: bool,
    /// What `FindFormat` and `ReplaceFormat` have.
    pub formats: [StyleChange; 2],
}

/// `CellFormat`: `Application.FindFormat` and `Application.ReplaceFormat`.
#[derive(Clone)]
pub(crate) struct CellFormat {
    pub excel: Excel,
    pub is_new: bool,
}

impl HostObject for CellFormat {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "CellFormat")
    }
}

impl CellFormat {
    fn read<T>(&self, read: impl FnOnce(&StyleChange) -> T) -> T {
        read(&self.excel.0.search.borrow().formats[usize::from(self.is_new)])
    }

    pub fn write(&self, change: impl FnOnce(&mut StyleChange)) {
        change(&mut self.excel.0.search.borrow_mut().formats[usize::from(self.is_new)]);
    }
}

impl Formatted for CellFormat {
    fn excel(&self) -> &Excel {
        &self.excel
    }

    fn parent(&self) -> Object {
        Object::new(self.clone())
    }

    fn styles(&self) -> Outcome<Vec<Arc<CellStyle>>> {
        let mut style = CellStyle::default();
        self.read(|own| own.apply(&mut style));
        Ok(vec![Arc::new(style)])
    }

    fn palette(&self) -> Outcome<Arc<Palette>> {
        match self.excel.0.host.active_book() {
            Some(book) => self.excel.read(&book, |workbook| workbook.palette.clone()),
            None => Ok(Arc::default()),
        }
    }

    fn change(&self, change: &StyleChange) -> Outcome<()> {
        self.write(|own| *own = change.clone().or(own));
        Ok(())
    }
}

impl HasFormat for CellFormat {
    fn formatted(&self) -> Rc<dyn Formatted> {
        Rc::new(self.clone())
    }
}

pub(crate) fn add_classes(library: &mut Library) {
    library.class::<CellFormat>("CellFormat", |class| {
        crate::common(class, |this| &this.excel, |this| crate::application::object(&this.excel));
        add_formats(class);
        class
            .method("Clear", |_, this| {
                this.write(|own| *own = StyleChange::default());
                Ok(())
            })
            .get("MergeCells As Variant", |_, _| Ok(Value::Null))
            .set("MergeCells(Value)", |_, _| Ok(()));
    });
}

impl Search {
    fn change(&mut self, call: &mut Call<'_>, [look_in, look_at, order, case]: [Option<usize>; 4]) -> Outcome<()> {
        let given = |at: Option<usize>, call: &Call<'_>| at.filter(|at| call.has(*at));
        if let Some(at) = given(look_in, call) {
            self.options.look_in = match call.long(at)? {
                -4163 => LookIn::Values,
                -4144 | -4184 => LookIn::Comments,
                _ => LookIn::Formulas,
            };
        }
        if let Some(at) = given(look_at, call) {
            self.options.whole_cell = call.long(at)? == 1;
        }
        if let Some(at) = given(order, call) {
            self.options.by_columns = call.long(at)? == 2;
        }
        // Without it the case does not count, whatever it was before.
        self.options.match_case = match given(case, call) {
            Some(at) => call.flag(at)?,
            None => false,
        };
        Ok(())
    }
}

impl Range {
    /// The areas to look in. A single cell stands for the whole worksheet, as in the dialog.
    fn searched(&self, is_replaced: bool) -> Outcome<Vec<RangeRef>> {
        let areas = self.areas()?;
        Ok(if is_replaced && matches!(&*areas, [only] if only.is_single_cell()) { vec![RangeRef::ALL] } else { areas })
    }

    fn find(&self, call: &mut Call<'_>, after: Option<CellRef>, is_backwards: bool) -> Outcome {
        let options = self.excel.0.search.borrow().options.clone();
        let areas = self.searched(false)?;
        let sheet = self.sheet;
        let find = |workbook: &ferroui_spreadsheet_core::Workbook| {
            if let [only] = &*areas {
                return workbook.find_next(sheet, Some(*only), after.unwrap_or(only.start), is_backwards, &options);
            }
            // One area after another, and then around.
            let from = after.unwrap_or(areas[0].start);
            let begin = areas.iter().position(|area| area.contains(from)).unwrap_or(0);
            let all = areas.iter().flat_map(|area| workbook.find_all(sheet, Some(*area), &options));
            let mut all: Vec<(usize, CellRef)> =
                all.map(|found| (areas.iter().position(|area| area.contains(found.cell)).unwrap_or(0), found.cell)).collect();
            let key = |(area, cell): (usize, CellRef)| match options.by_columns {
                true => (area, cell.column, cell.row),
                false => (area, cell.row, cell.column),
            };
            if is_backwards {
                all.reverse();
            }
            let is_behind = |found: &&(usize, CellRef)| {
                if is_backwards {
                    key(**found) < key((begin, from))
                } else {
                    key(**found) > key((begin, from))
                }
            };
            all.iter().find(is_behind).or(all.first()).map(|(_, cell)| *cell)
        };
        let found = if options.look_in == LookIn::Values {
            self.excel.settled(call.machine, &self.book, find)?
        } else {
            self.read(find)?
        };
        Ok(found.map_or(Value::NOTHING, |cell| Object::new(self.with(vec![RangeRef::cell(cell)])).into()))
    }

    fn after(&self, call: &mut Call<'_>, at: usize) -> Outcome<Option<CellRef>> {
        if call.has(at) {
            Ok(Some(range_argument(call, at, &self.excel)?.corner()?))
        } else {
            Ok(None)
        }
    }
}

const FIND: &str = "Find(What, [After], [LookIn], [LookAt], [SearchOrder], [SearchDirection As XlSearchDirection], \
                    [MatchCase], [MatchByte], [SearchFormat]) As Range";
const REPLACE: &str = "Replace(What, Replacement, [LookAt], [SearchOrder], [MatchCase], [MatchByte], [SearchFormat], \
                       [ReplaceFormat], [FormulaVersion]) As Boolean";

pub(crate) fn add(class: &mut ClassBuilder<'_, Range>) {
    class
        .function(FIND, |call, this| {
            let text = call.string(0)?;
            let after = this.after(call, 1)?;
            let is_backwards = call.long_or(5, 1)? == 2;
            let mut search = this.excel.0.search.borrow().clone();
            search.change(call, [Some(2), Some(3), Some(4), Some(6)])?;
            (search.options.text, search.is_backwards) = (text.into(), is_backwards);
            search.options.format = call.flag_or(8, false)?.then(|| Arc::new(search.formats[0].clone()));
            *this.excel.0.search.borrow_mut() = search;
            this.find(call, after, is_backwards)
        })
        .function("FindNext([After]) As Range", |call, this| {
            let after = this.after(call, 0)?;
            let is_backwards = this.excel.0.search.borrow().is_backwards;
            this.find(call, after, is_backwards)
        })
        .function("FindPrevious([Before]) As Range", |call, this| {
            let after = this.after(call, 0)?;
            this.find(call, after, true)
        })
        .function(REPLACE, |call, this| {
            let (text, new) = (call.string(0)?, call.string(1)?);
            let mut search = this.excel.0.search.borrow().clone();
            search.change(call, [None, Some(2), Some(3), Some(4)])?;
            search.options.text = text.into();
            search.options.format = call.flag_or(6, false)?.then(|| Arc::new(search.formats[0].clone()));
            search.options.new_format = call.flag_or(7, false)?.then(|| Arc::new(search.formats[1].clone()));
            let options = search.options.clone();
            *this.excel.0.search.borrow_mut() = search;
            let (areas, sheet, now) = (this.searched(true)?, this.sheet, this.excel.now());
            let changed = this.excel.change(&this.book, |workbook| {
                let mut count = 0;
                for area in areas {
                    match workbook.replace_all(sheet, Some(area), &options, &new, now) {
                        Ok(found) => count += found,
                        // Nothing to replace is no mistake.
                        Err(EditError::NoData) => {}
                        Err(error) => return Err(error),
                    }
                }
                Ok(count)
            })?;
            if changed > 0 {
                this.note_change(call.machine)?;
            }
            Ok(Value::TRUE)
        });
}
