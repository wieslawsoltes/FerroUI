//! The formula in a cell of a table.

use super::update::Around;
use super::{Action, Editor, Field};
use crate::{FieldCode, Position, TextRange};

impl Editor {
    /// The cell with the selection, from its start to its end.
    fn cell_range(&self) -> Option<TextRange> {
        let at = &self.selection.focus;
        let (table, row, cell) = at.path.table()?;
        let story = self.document.story(at.story)?;
        let blocks = &story.table(&table)?.rows.get(row)?.cells.get(cell)?.blocks;
        let last = table.inside(row, cell, blocks.len().checked_sub(1)?);
        let length = story.paragraph(&last)?.len();
        Some(TextRange {
            start: Position::new(at.story, table.inside(row, cell, 0), 0),
            end: Position::new(at.story, last, length),
        })
    }

    /// The formula at the caret, or the first in the cell with it.
    pub fn formula(&self) -> Option<(Field, FieldCode)> {
        let caret = &self.selection.focus;
        let story = self.document.story(caret.story)?;
        let formula = |field: Field| {
            let code = story.parsed_code(&field);
            (code.name == "=").then_some((field, code))
        };
        let around = story.fields_at(caret).into_iter().find_map(formula);
        around.or_else(|| {
            let cell = self.cell_range()?;
            let fields = story.fields(caret.story).into_iter();
            let mut inside =
                fields.filter(|field| field.begin >= cell.start && field.end <= cell.end);
            inside.find_map(formula)
        })
    }

    /// The formula that is most likely for the cell with the caret: the sum of the numbers above
    /// it, or else of those before it.
    pub fn guessed_formula(&self) -> String {
        let around = Around {
            document: &self.document,
            place: &self.selection.focus,
        };
        let has_numbers = |side: &str| {
            let cells = crate::formula::Names::cells(&around, None, side);
            cells.is_some_and(|numbers| !numbers.is_empty())
        };
        let side = ["ABOVE", "LEFT"].into_iter().find(|side| has_numbers(side));
        side.map_or_else(String::new, |side| format!("SUM({side})"))
    }

    /// Puts a formula at the caret, or in the place of the one that is there. Returns where it is;
    /// its value is not computed yet.
    pub fn set_formula(&mut self, code: &str) -> Option<TextRange> {
        let known = self.formula().map(|(field, _)| field.range());
        if let Some(range) = &known {
            if !self.can_edit(range) {
                return None;
            }
        }
        self.change(Action::InsertField, |editor| {
            if let Some(range) = known {
                editor.select_range(range);
            }
            let start = editor.selection.range().start;
            let is_done = editor.insert_field(code, "");
            is_done.then(|| TextRange {
                start,
                end: editor.selection.focus.clone(),
            })
        })
    }
}
