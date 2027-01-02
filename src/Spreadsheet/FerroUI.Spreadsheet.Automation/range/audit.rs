//! Members of `Range` for auditing, for texts in columns, and for what a cell does as a whole.

use super::{range_argument, Range};
use crate::excel::failed;
use crate::printing;
use crate::Mark;
use ferroui_spreadsheet_core::edit::{Clear, Entry, TextColumns};
use ferroui_spreadsheet_core::{CellRef, CellValue, RangeRef};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, Outcome, Value};
use std::sync::Arc;

impl Range {
    fn mark(&self, call: &mut Call<'_>, mark: impl Fn(CellRef, bool) -> Mark) -> Outcome {
        let (cell, is_removed) = (self.corner()?, call.flag_or(0, false)?);
        self.excel.settled(call.machine, &self.book, |_| ())?;
        self.book.mark(self.sheet, mark(cell, is_removed));
        Ok(Value::TRUE)
    }

    /// The cells of a command that takes the whole worksheet where only one is selected.
    fn or_all(&self) -> Outcome<Vec<RangeRef>> {
        let areas = self.areas()?;
        Ok(if matches!(&*areas, [only] if only.is_single_cell()) { vec![RangeRef::ALL] } else { areas })
    }

    fn apply_names(&self, call: &mut Call<'_>) -> Outcome {
        let names: Vec<Arc<str>> = if call.has(0) {
            match call.plain(0)? {
                Value::Array(list) => list.to_vec().iter().map(|name| Ok(name.to_str()?.into())).collect::<Outcome<_>>()?,
                name => vec![name.to_str()?.into()],
            }
        } else {
            Vec::new()
        };
        let (areas, sheet) = (self.or_all()?, self.sheet);
        self.excel.write(&self.book, |workbook| workbook.apply_names(sheet, &areas, &names).map(drop))?;
        Ok(Value::TRUE)
    }

    /// Fills the width of the range with the texts of its first column, line by line.
    fn justify(&self, call: &mut Call<'_>) -> Outcome {
        let (range, sheet) = (self.only()?, self.sheet);
        let first = RangeRef::new(range.start, CellRef::new(range.end.row, range.start.column));
        let (texts, width) = self.read_sheet(|_, sheet| {
            let mut texts = Vec::new();
            sheet.cells.for_each_by_row(first, |cell, view| texts.push((cell.row, view.value.to_value().to_string())));
            let width: f64 = (range.start.column..=range.end.column).map(|column| sheet.columns.size(column)).sum();
            (texts, width.max(1.0) as usize)
        })?;
        let mut lines: Vec<String> = Vec::new();
        let mut last = None;
        for (row, text) in texts {
            // An empty cell ends a paragraph.
            if last.is_some_and(|last: u32| last + 1 < row) {
                lines.push(String::new());
                lines.push(String::new());
            }
            last = Some(row);
            for word in text.split_whitespace() {
                match lines.last_mut() {
                    Some(line) if line.is_empty() => line.push_str(word),
                    Some(line) if line.chars().count() + 1 + word.chars().count() <= width => {
                        line.push(' ');
                        line.push_str(word);
                    }
                    _ => lines.push(word.to_owned()),
                }
            }
        }
        let now = self.excel.now();
        self.excel.change(&self.book, |workbook| {
            workbook.clear(sheet, &[first], Clear::CONTENTS)?;
            for (row, line) in (range.start.row..).zip(&lines).filter(|(_, line)| !line.is_empty()) {
                let cell = CellRef::new(row, range.start.column);
                let text = if line.starts_with(['=', '+', '-', '@', '\'']) { format!("'{line}") } else { line.clone() };
                workbook.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text: &text, now })?;
            }
            Ok(())
        })?;
        self.note_change(call.machine)?;
        Ok(Value::TRUE)
    }

    /// `Parse("[xxx][xxx]")`: splits texts where the brackets do.
    fn parse_columns(&self, call: &mut Call<'_>) -> Outcome {
        let (range, sheet, now) = (self.only()?, self.sheet, self.excel.now());
        let mut options = TextColumns::default();
        if call.has(0) {
            let (line, mut length) = (call.string(0)?, 0);
            for sign in line.chars() {
                match sign {
                    '[' if length > 0 => options.breaks.push(length),
                    '[' | ']' => {}
                    _ => length += 1,
                }
            }
        } else {
            options.delimiters.push(' ');
            options.merge_delimiters = true;
        }
        let target = if call.has(1) { range_argument(call, 1, &self.excel)?.corner()? } else { range.start };
        self.excel.change(&self.book, |workbook| workbook.text_to_columns(sheet, range, target, &options, now))?;
        self.note_change(call.machine)?;
        Ok(Value::TRUE)
    }

    fn texts(&self) -> Outcome<Vec<String>> {
        let areas = self.areas()?;
        self.read_sheet(|_, sheet| {
            let mut texts = Vec::new();
            for area in areas {
                sheet.cells.for_each_by_row(area, |_, view| match view.value.to_value() {
                    CellValue::Empty => {}
                    value => texts.push(value.to_string()),
                });
            }
            texts
        })
    }

    /// `NavigateArrow`: goes to the other end of an arrow.
    fn navigate(&self, call: &mut Call<'_>) -> Outcome {
        let (is_back, number, link) = (call.flag_or(0, true)?, call.long_or(1, 1)?, call.long_or(2, 1)?);
        let cell = self.corner()?;
        self.excel.settled(call.machine, &self.book, |_| ())?;
        let sheet = self.sheet;
        let ends = self.excel.with(&self.book, |document| {
            if is_back {
                let areas = document.calculator().precedents(sheet, cell).into_iter();
                areas.map(|area| (area.sheet, area.range)).collect::<Vec<_>>()
            } else {
                let cells = document.calculator().dependents(sheet, cell, 2_000).into_iter();
                cells.map(|(sheet, cell)| (sheet, RangeRef::cell(cell))).collect()
            }
        })?;
        // The cells of other worksheets share one arrow.
        let (own, others): (Vec<_>, Vec<_>) = ends.into_iter().partition(|(at, _)| *at == sheet);
        let place = |number: i32| usize::try_from(number - 1).map_err(|_| Fault::argument());
        let at = place(number)?;
        let end = own.get(at).or_else(|| others.get(place(link).unwrap_or(0)).filter(|_| at == own.len()));
        let (at, range) = *end.ok_or_else(|| failed("There is no such arrow."))?;
        let target = Self::new(&self.excel, &self.book, at, vec![range]);
        target.go_to(call.machine, false)?;
        Ok(ferroui_visualbasic_runtime::Object::new(target).into())
    }
}

pub(super) fn add(class: &mut ClassBuilder<'_, Range>) {
    printing::add_to(class, |this| Ok((this.excel.clone(), this.book.clone(), vec![this.sheet], this.areas()?)));
    printing::add_export(class, |this| Ok((this.excel.clone(), this.book.clone(), vec![this.sheet], this.areas()?)));
    class
        .function("ShowPrecedents([Remove]) As Variant", |call, this| {
            this.mark(call, |cell, is_removed| Mark::Precedents { cell, is_removed })
        })
        .function("ShowDependents([Remove]) As Variant", |call, this| {
            this.mark(call, |cell, is_removed| Mark::Dependents { cell, is_removed })
        })
        .function("ShowErrors As Variant", |call, this| {
            let cell = this.corner()?;
            this.excel.settled(call.machine, &this.book, |_| ())?;
            this.book.mark(this.sheet, Mark::Error(cell));
            Ok(Value::TRUE)
        })
        .function("NavigateArrow([TowardPrecedent], [ArrowNumber], [LinkNumber]) As Variant", |call, this| this.navigate(call))
        .function("AutoOutline As Variant", |_, this| {
            let (areas, sheet) = (this.or_all()?, this.sheet);
            this.excel.change(&this.book, |workbook| workbook.auto_outline(sheet, areas[0]))?;
            Ok(Value::TRUE)
        })
        .function(
            "ApplyNames([Names], [IgnoreRelativeAbsolute], [UseRowColumnNames], [OmitColumn], [OmitRow], \
             [Order As XlApplyNamesOrder], [AppendLast]) As Variant",
            |call, this| this.apply_names(call),
        )
        .function("Justify As Variant", |call, this| this.justify(call))
        .function("Parse([ParseLine], [Destination As Any]) As Variant", |call, this| this.parse_columns(call))
        .function("CopyPicture([Appearance As XlPictureAppearance], [Format As XlCopyPictureFormat]) As Variant", |call, this| {
            let range = this.only()?;
            this.excel.settled(call.machine, &this.book, |_| ())?;
            this.book.copy_picture(this.sheet, range).map_err(failed)?;
            Ok(Value::TRUE)
        })
        .method("Speak([SpeakDirection], [SpeakFormulas])", |_, this| {
            this.excel.0.host.speak(&this.texts()?.join(" "));
            Ok(())
        })
        .function("CheckSpelling([CustomDictionary], [IgnoreUppercase], [AlwaysSuggest], [SpellLang]) As Variant", |_, this| {
            let host = &this.excel.0.host;
            let is_word = |word: &&str| !word.is_empty() && word.chars().all(|sign| sign.is_alphabetic() || sign == '\'');
            let texts = this.texts()?;
            let words = texts.iter().flat_map(|text| text.split(|sign: char| !sign.is_alphanumeric() && sign != '\''));
            Ok(Value::Boolean(words.filter(is_word).all(|word| host.is_spelled(word))))
        });
}
