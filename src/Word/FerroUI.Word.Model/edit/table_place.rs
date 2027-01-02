//! What the handles of a table do: moving it to another place and making it larger.

use super::{Action, Editor};
use crate::props::{LineRule, TablePosition};
use crate::{Path, Position, StoryId, TextRange};
use std::sync::Arc;

impl Editor {
    /// Lets a table stand at a place with the text around it. With `before` it goes in front of
    /// that block of its story, which the place may count from. Returns where the table is then.
    pub fn place_table(
        &mut self,
        story: StoryId,
        table: &Path,
        position: TablePosition,
        before: Option<usize>,
    ) -> Option<Path> {
        if !self.can_edit_table(story, table) {
            return None;
        }
        let from = table.index();
        let moves = before.filter(|to| table.steps.is_empty() && *to != from && *to != from + 1);
        self.change(Action::Table, |editor| {
            let mut table = table.clone();
            if let Some(to) = moves {
                if editor.move_blocks(story, from..from + 1, to) {
                    table = Path::top(if to > from { to - 1 } else { to });
                }
            }
            editor.update_table(story, &table, |table| {
                Arc::make_mut(&mut table.props).position = Some(Arc::new(position));
            });
            Some(table)
        })
    }

    /// Makes a table wider or narrower by a factor, with all its columns. `grid` has the widths
    /// that the layout found for them. Rows with a height of their own here become as high.
    pub fn scale_table(
        &mut self,
        story: StoryId,
        table: &Path,
        grid: &[i32],
        by: f64,
        heights: &[(usize, i32)],
    ) -> bool {
        if !self.can_edit_table(story, table) || !by.is_finite() || by <= 0.0 {
            return false;
        }
        self.change(Action::Table, |editor| {
            editor.set_grid(story, table, grid);
            editor.update_table(story, table, |table| {
                if (by - 1.0).abs() > 1e-4 {
                    table.scale_columns(by);
                }
                for (row, height) in heights {
                    let Some(row) = table.rows.get_mut(*row) else {
                        continue;
                    };
                    let props = Arc::make_mut(&mut Arc::make_mut(row).props);
                    props.height = Some(*height);
                    if props.height_rule.is_none_or(|rule| rule == LineRule::Auto) {
                        props.height_rule = Some(LineRule::AtLeast);
                    }
                }
            });
        });
        true
    }

    /// Puts a copy of an object behind it, and leaves the selection as it is.
    pub fn duplicate_object(&mut self, at: &Position) -> bool {
        let end = at.with_offset(at.offset as usize + 1);
        if self.document.drawing_at(at).is_none() || !self.can_edit(&TextRange::at(end.clone())) {
            return false;
        }
        let fragment = self.copy_range(&TextRange::new(at.clone(), end.clone()));
        self.change(Action::Object, |editor| {
            let selection = editor.selection.clone();
            editor.put_fragment(&fragment, &end);
            editor.selection = selection;
        });
        true
    }
}
