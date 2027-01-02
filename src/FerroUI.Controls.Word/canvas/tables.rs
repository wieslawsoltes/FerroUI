//! Tables under the pointer: the handle that selects one, the selection of rows, columns and
//! cells, and the edges that move.

use super::pointer::Keys;
use super::WordCanvas;
use crate::commands::WordCommand;
use ferroui_base::{Point, Rect};
use ferroui_word_layout::TableEdge;
use ferroui_word_model::edit::{Action, Editor, Selection};
use ferroui_word_model::{LineRule, Path, StoryId};

/// How far beside a table its handles are.
pub(super) const HANDLE: f64 = 18.0;
/// The size of the handle at the corner.
const CORNER: f64 = 12.0;
const TWIPS: f64 = 15.0;

/// The table under the pointer.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Hovered {
    pub page: usize,
    pub story: StoryId,
    pub table: Path,
    /// On the page.
    pub place: Rect,
    /// The last row is on the page.
    pub is_end: bool,
}

/// An edge of a table that is dragged.
pub(super) struct EdgeDrag {
    page: usize,
    edge: TableEdge,
    start: Point,
    /// The widths of the columns, in twips.
    grid: Vec<i32>,
    /// The height of the row.
    height: f64,
    /// Selected rows, when only their edge moves.
    rows: Option<(usize, usize)>,
    pub is_moving: bool,
}

impl EdgeDrag {
    pub fn is_far(&self, at: Point) -> bool {
        super::pointer::far(self.start, at)
    }
}

impl WordCanvas {
    /// Finds the table under the pointer, whose handle is shown.
    pub(super) fn update_hovered(&self, at: Point) {
        let hovered = self.hovered_at(at);
        let mark = hovered
            .as_ref()
            .and_then(|table| self.find_add_mark(table, at));
        if *self.hovered.borrow() != hovered || *self.add_mark.borrow() != mark {
            *self.hovered.borrow_mut() = hovered;
            *self.add_mark.borrow_mut() = mark;
            self.overlay.invalidate_visual();
        }
    }

    fn hovered_at(&self, at: Point) -> Option<Hovered> {
        if self.is_read_only() {
            return None;
        }
        let page = self.page_at(at)?;
        let reach = (HANDLE + 8.0) / self.zoom.get();
        self.table_near(page, self.to_page(page, at), reach)
    }

    /// The innermost table at a point of a page, or not farther from it than `reach`.
    pub(super) fn table_near(&self, page: usize, point: Point, reach: f64) -> Option<Hovered> {
        self.session()?.locate(|editor, locator| {
            let story = match self.edge_story() {
                Some(story) => story,
                None => StoryId::BODY,
            };
            let mut stories = vec![story, editor.selection().focus.story];
            stories.dedup();
            let tables = stories.into_iter().flat_map(|story| {
                let tables = locator.tables(page, story).into_iter();
                tables.map(move |(table, place)| (story, table, place.bounds()))
            });
            let near = tables.filter(|(.., place)| place.inflate(reach).contains(point));
            let (story, table, place) = near.max_by_key(|(_, table, _)| table.steps.len())?;
            let rows = locator.rows(page, story, &table);
            let last = rows.iter().map(|(row, _)| row + 1).max();
            let all = editor.document().story(story)?.table(&table)?.rows.len();
            Some(Hovered {
                page,
                story,
                table,
                place,
                is_end: last == Some(all),
            })
        })
    }

    /// The handle at the corner of the table under the pointer.
    pub(super) fn table_handle(&self) -> Option<(StoryId, Path, Rect)> {
        let hovered = self.hovered.borrow().clone()?;
        let corner = self.to_canvas(hovered.page, hovered.place.position());
        let place = Rect::new(
            corner.x - CORNER - 3.0,
            corner.y - CORNER - 3.0,
            CORNER,
            CORNER,
        );
        Some((hovered.story, hovered.table, place))
    }

    pub(super) fn select_table(&self, story: StoryId, table: &Path) -> bool {
        self.edit(|editor| {
            let selection = Selection::of_table(editor.document(), story, table);
            selection.is_some_and(|selection| {
                editor.select(selection);
                true
            })
        })
        .unwrap_or(false)
    }

    /// Selects cells from one to another.
    pub(super) fn select_cells(
        &self,
        story: StoryId,
        table: &Path,
        from: (usize, usize),
        to: (usize, usize),
    ) {
        self.column.set(None);
        self.edit(|editor| {
            if let Some(selection) = Selection::of_cells(editor.document(), story, table, from, to)
            {
                editor.select(selection);
            }
        });
    }

    /// Selects whole rows.
    pub(super) fn select_rows(&self, story: StoryId, table: &Path, from: usize, to: usize) {
        let last = |row: usize| {
            self.read(|editor| {
                let table = editor.document().story(story)?.table(table)?;
                table.rows.get(row)?.cells.len().checked_sub(1)
            })
            .flatten()
            .unwrap_or(0)
        };
        if from <= to {
            self.select_cells(story, table, (from, 0), (to, last(to)));
        } else {
            self.select_cells(story, table, (from, last(from)), (to, 0));
        }
    }

    /// Selects whole columns, given by cells of the first row.
    pub(super) fn select_columns(&self, story: StoryId, table: &Path, from: usize, to: usize) {
        let last = self
            .read(|editor| {
                let table = editor.document().story(story)?.table(table)?;
                let row = table.rows.len().checked_sub(1)?;
                let column = table.column_of(0, to);
                let cells = 0..table.rows[row].cells.len();
                // The cell of the last row that begins at the column or before it.
                let cell = cells
                    .rev()
                    .find(|cell| table.column_of(row, *cell) <= column)?;
                Some((row, cell))
            })
            .flatten();
        if let Some(last) = last {
            self.select_cells(story, table, (0, from), last);
        }
    }

    pub(crate) fn select_table_part(&self, command: WordCommand) -> bool {
        let Some(cells) = self.read(Editor::selected_cells).flatten() else {
            return false;
        };
        let (story, table) = (cells.story, &cells.table);
        match command {
            WordCommand::SelectTable => return self.select_table(story, table),
            WordCommand::SelectRow => self.select_rows(story, table, cells.rows.0, cells.rows.1),
            _ => {
                let found = self.read(|editor| {
                    let table = editor.document().story(story)?.table(table)?;
                    let all = cells.cells(table);
                    let (first, last) = (*all.first()?, *all.last()?);
                    if command == WordCommand::SelectCell {
                        return Some((first, last));
                    }
                    let columns = cells.whole_columns(table).cells(table);
                    Some((*columns.first()?, *columns.last()?))
                });
                let Some((first, last)) = found.flatten() else {
                    return false;
                };
                self.select_cells(story, table, first, last);
            }
        }
        true
    }

    /// Makes the selected rows, or all with only a caret, as high as they are on average.
    pub(crate) fn distribute_rows(&self) -> bool {
        let (Some(session), Some(cells)) =
            (self.session(), self.read(Editor::selected_cells).flatten())
        else {
            return false;
        };
        let count = self.read(|editor| {
            let table = editor.document().story(cells.story)?.table(&cells.table)?;
            Some(table.rows.len())
        });
        let Some(count) = count.flatten() else {
            return false;
        };
        let whole = cells.rows.0 == cells.rows.1;
        let (first, last) = if whole { (0, count - 1) } else { cells.rows };
        let mut heights = vec![0.0; last - first + 1];
        for page in self.shown_pages() {
            let rows = session.locate(|_, locator| locator.rows(page, cells.story, &cells.table));
            for (row, place) in rows {
                if let Some(height) = row.checked_sub(first).and_then(|row| heights.get_mut(row)) {
                    *height += place.rect.height;
                }
            }
        }
        // Rows on pages that are not shown have a height nobody knows yet.
        let known: Vec<f64> = heights.into_iter().filter(|height| *height > 0.0).collect();
        if known.is_empty() {
            return false;
        }
        let height = known.iter().sum::<f64>() / known.len() as f64;
        let height = (height * TWIPS).round() as i32;
        self.edit(|editor| {
            editor.change(Action::Table, |editor| {
                let selection = editor.selection().clone();
                if whole {
                    let all = Selection::of_table(editor.document(), cells.story, &cells.table);
                    editor.select(all.unwrap_or_else(|| selection.clone()));
                }
                let is_done = editor.change_rows(|row| {
                    row.height = Some(height);
                    row.height_rule = Some(LineRule::AtLeast);
                });
                editor.select(selection);
                is_done
            })
        })
        .unwrap_or(false)
    }

    // ----- Edges -----

    pub(super) fn start_edge(
        &self,
        page: usize,
        edge: &TableEdge,
        start: Point,
    ) -> Option<EdgeDrag> {
        let session = self.session()?;
        let (grid, height) = session.locate(|_, locator| {
            let rows = locator.rows(page, edge.story, &edge.table);
            let height = rows.iter().find(|(row, _)| *row == edge.index);
            let height = height.map_or(0.0, |(_, place)| place.bounds().height);
            (locator.grid(page, edge.story, &edge.table), height)
        });
        let (grid, rows) = session.read(|editor| {
            let table = editor.document().story(edge.story)?.table(&edge.table)?;
            let selection = editor.selection().cell_range(editor.document());
            // The edge of selected cells moves in their rows alone.
            let rows = selection.filter(|cells| {
                cells.story == edge.story
                    && cells.table == edge.table
                    && cells.rows != cells.whole_columns(table).rows
                    && (cells.columns.0 == edge.index || cells.columns.1 == edge.index)
                    && (cells.rows.0..=cells.rows.1).contains(&edge.row)
            });
            Some((
                grid.unwrap_or_else(|| table.grid.clone()),
                rows.map(|cells| cells.rows),
            ))
        })?;
        session.edit(|editor| editor.begin_gesture());
        Some(EdgeDrag {
            page,
            edge: edge.clone(),
            start,
            grid,
            height,
            rows,
            is_moving: false,
        })
    }

    pub(super) fn drag_edge(&self, drag: &EdgeDrag, at: Point, keys: Keys) {
        let zoom = self.zoom.get();
        let edge = &drag.edge;
        if edge.is_row {
            let height = (drag.height + (at.y - drag.start.y) / zoom).max(2.0);
            let height = (height * TWIPS).round() as i32;
            self.edit(|editor| {
                editor.update_gesture(Action::Table, |editor| {
                    let selection = editor.selection().clone();
                    let row = (edge.index, edge.cell);
                    let one =
                        Selection::of_cells(editor.document(), edge.story, &edge.table, row, row);
                    let Some(one) = one else { return };
                    editor.select(one);
                    editor.change_rows(|row| {
                        row.height = Some(height);
                        // A height that was exact stays so.
                        if row.height_rule.is_none_or(|rule| rule == LineRule::Auto) {
                            row.height_rule = Some(LineRule::AtLeast);
                        }
                    });
                    editor.select(selection);
                })
            });
            return;
        }
        let from: i32 = drag.grid.iter().take(edge.index).sum();
        let is_mirrored = self
            .read(|editor| {
                let table = editor.document().story(edge.story)?.table(&edge.table)?;
                Some(table.props.right_to_left == Some(true))
            })
            .flatten()
            .unwrap_or(false);
        let by = (at.x - drag.start.x) / zoom * if is_mirrored { -1.0 } else { 1.0 };
        let to = from + (by * TWIPS).round() as i32;
        self.edit(|editor| {
            editor.update_gesture(Action::Table, |editor| {
                editor.set_grid(edge.story, &edge.table, &drag.grid);
                editor.move_edge(edge.story, &edge.table, from, to, drag.rows, keys.shift);
            })
        });
    }

    /// The line over the whole page where the dragged edge is.
    pub(super) fn edge_line(&self, drag: &EdgeDrag) -> Option<(Point, Point)> {
        let at = self.pointer.get()?;
        let place = self.page_rect(drag.page)?;
        Some(if drag.edge.is_row {
            (Point::new(place.x, at.y), Point::new(place.right(), at.y))
        } else {
            (Point::new(at.x, place.y), Point::new(at.x, place.bottom()))
        })
    }
}
