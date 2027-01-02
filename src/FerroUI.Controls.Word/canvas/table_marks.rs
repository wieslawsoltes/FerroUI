//! What a table has around it while the pointer is there: the handle that moves it, the corner
//! that sizes it, and the marks that add rows and columns.

use super::pointer::Keys;
use super::tables::Hovered;
use super::WordCanvas;
use ferroui_base::{Point, Rect};
use ferroui_word_model::edit::{Action, Selection};
use ferroui_word_model::{HorizontalAnchor, Path, StoryId, TablePosition, VerticalAnchor};

const TWIPS: f64 = 15.0;
/// How far from a table the marks are that add something, and how large they are.
const AWAY: f64 = 17.0;
pub(super) const MARK: f64 = 6.5;
/// How near an edge the pointer has to be for its mark.
const BESIDE: f64 = 9.0;
/// The size of the corner that sizes a table.
const CORNER: f64 = 8.0;
/// The narrowest column and the smallest part of its height that a table is sized to.
const NARROW: f64 = 8.0;
const LOW: f64 = 0.1;

/// A mark between two rows or two columns.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct AddMark {
    story: StoryId,
    table: Path,
    /// The cell before the edge, by its row and its place there.
    cell: (usize, usize),
    pub is_row: bool,
    /// The middle of the mark and the other end of the line over the table, in the control.
    pub at: Point,
    pub end: Point,
    /// The pointer is on the mark itself.
    pub is_over: bool,
}

/// A table that is moved or sized with the pointer. All of it is as when the button went down.
pub(super) struct TableDrag {
    start: Point,
    page: usize,
    story: StoryId,
    table: Path,
    place: Rect,
    /// The corner is dragged, and not the handle.
    sizes: bool,
    grid: Vec<i32>,
    /// The heights of the rows on the page.
    heights: Vec<(usize, f64)>,
    position: TablePosition,
    pub is_moving: bool,
}

impl TableDrag {
    pub fn is_far(&self, at: Point) -> bool {
        super::pointer::far(self.start, at)
    }
}

impl WordCanvas {
    /// The corner of the table under the pointer, when the table ends on the page.
    pub(super) fn table_corner(&self) -> Option<(Hovered, Rect)> {
        let hovered = self.hovered.borrow().clone().filter(|table| table.is_end)?;
        let corner = self.to_canvas(hovered.page, hovered.place.bottom_right());
        let place = Rect::new(corner.x + 1.0, corner.y + 1.0, CORNER, CORNER);
        Some((hovered, place))
    }

    /// The mark of the edge beside the pointer.
    pub(super) fn find_add_mark(&self, hovered: &Hovered, at: Point) -> Option<AddMark> {
        let (page, story, table) = (hovered.page, hovered.story, &hovered.table);
        let corner = self.to_canvas(page, hovered.place.position());
        let end = self.to_canvas(page, hovered.place.bottom_right());
        let session = self.session()?;
        let room = AWAY + BESIDE;
        let is_beside = (corner.x - room..corner.x).contains(&at.x);
        let is_above = (corner.y - room..corner.y).contains(&at.y);
        if is_beside == is_above {
            return None;
        }
        // The edges by the cells before them.
        let edges: Vec<((usize, usize), f64)> = session.locate(|_, locator| {
            if is_beside {
                let rows = locator.rows(page, story, table).into_iter();
                let bottom = |bounds: Rect| self.to_canvas(page, bounds.bottom_left()).y;
                rows.map(|(row, place)| ((row, 0), bottom(place.bounds())))
                    .collect()
            } else {
                let cells = locator.cells(page, story, table);
                let first = cells.iter().map(|cell| cell.row).min();
                let cells = cells.iter().filter(|cell| Some(cell.row) == first);
                let right = |bounds: Rect| self.to_canvas(page, bounds.top_right()).x;
                cells
                    .map(|cell| ((cell.row, cell.cell), right(cell.place.bounds())))
                    .collect()
            }
        });
        let along = if is_beside { at.y } else { at.x };
        let edges = edges.into_iter();
        let (cell, edge) = edges.min_by(|one, other| {
            (one.1 - along)
                .abs()
                .total_cmp(&(other.1 - along).abs())
                .then(other.0.cmp(&one.0))
        })?;
        if (edge - along).abs() > BESIDE {
            return None;
        }
        let (middle, end) = if is_beside {
            (Point::new(corner.x - AWAY, edge), Point::new(end.x, edge))
        } else {
            (Point::new(edge, corner.y - AWAY), Point::new(edge, end.y))
        };
        Some(AddMark {
            story,
            table: table.clone(),
            cell,
            is_row: is_beside,
            at: middle,
            end,
            is_over: Point::distance(middle, at) <= MARK + 1.5,
        })
    }

    /// Adds a row or a column at a mark, or as many as are selected beside it.
    pub(super) fn add_at_mark(&self, mark: &AddMark) {
        self.edit(|editor| {
            let document = editor.document();
            let known = editor.selection().cell_range(document);
            let table = document
                .story(mark.story)
                .and_then(|story| story.table(&mark.table));
            let Some(table) = table else { return };
            let turned = table.props.right_to_left == Some(true);
            let (row, cell) = mark.cell;
            let column = table.column_of(row, cell);
            let is_beside = known.is_some_and(|cells| {
                let edge = if mark.is_row {
                    cells.rows.1 == row
                } else {
                    let end = table.column_of(row, cell + 1);
                    cells.columns.1 == end || (turned && cells.columns.0 == column)
                };
                cells.story == mark.story && cells.table == mark.table && edge
            });
            if !is_beside {
                let one =
                    Selection::of_cells(document, mark.story, &mark.table, mark.cell, mark.cell);
                let Some(one) = one else { return };
                editor.select(one);
            }
            if mark.is_row {
                editor.insert_rows(true);
            } else {
                editor.insert_columns(!turned);
            }
        });
    }

    // ----- Moving and sizing -----

    pub(super) fn start_table(
        &self,
        hovered: &Hovered,
        sizes: bool,
        at: Point,
    ) -> Option<TableDrag> {
        let (page, story, table) = (hovered.page, hovered.story, &hovered.table);
        let session = self.session()?;
        // One in a cell stays there.
        if self.is_read_only() || (!sizes && !table.steps.is_empty()) {
            return None;
        }
        let (grid, rows) = session.locate(|_, locator| {
            (
                locator.grid(page, story, table),
                locator.rows(page, story, table),
            )
        });
        let (grid, position) = session.read(|editor| {
            let table = editor.document().story(story)?.table(table)?;
            let position = table.props.position.as_deref().copied();
            let position = position.unwrap_or(TablePosition {
                left_space: 180,
                right_space: 180,
                ..TablePosition::default()
            });
            Some((grid.unwrap_or_else(|| table.grid.clone()), position))
        })?;
        let heights = rows.iter();
        Some(TableDrag {
            start: at,
            page,
            story,
            table: table.clone(),
            place: hovered.place,
            sizes,
            grid,
            heights: heights
                .map(|(row, place)| (*row, place.bounds().height))
                .collect(),
            position,
            is_moving: false,
        })
    }

    pub(super) fn drag_table(&self, drag: &TableDrag, at: Point, keys: Keys) {
        let zoom = self.zoom.get();
        let by = Point::new((at.x - drag.start.x) / zoom, (at.y - drag.start.y) / zoom);
        if drag.sizes {
            self.size_table(drag, by, keys);
        } else {
            self.move_table(drag, by);
        }
    }

    fn size_table(&self, drag: &TableDrag, by: Point, keys: Keys) {
        let (old, count) = (drag.place, drag.grid.len().max(1) as f64);
        let mut wider = ((old.width + by.x) / old.width).max(NARROW * count / old.width);
        let mut higher = ((old.height + by.y) / old.height).max(LOW);
        if keys.shift {
            wider = wider.max(higher);
            higher = wider;
        }
        let height = |height: f64| (height * higher * TWIPS).round() as i32;
        let heights: Vec<(usize, i32)> = if (higher - 1.0).abs() * old.height < 1.0 {
            Vec::new()
        } else {
            let rows = drag.heights.iter();
            rows.map(|(row, known)| (*row, height(*known))).collect()
        };
        self.edit(|editor| {
            editor.update_gesture(Action::Table, |editor| {
                editor.scale_table(drag.story, &drag.table, &drag.grid, wider, &heights)
            })
        });
    }

    fn move_table(&self, drag: &TableDrag, by: Point) {
        let Some(session) = self.session() else {
            return;
        };
        let corner = Point::new(drag.place.x + by.x, drag.place.y + by.y);
        let page = self
            .page_at(self.to_canvas(drag.page, corner))
            .unwrap_or(drag.page);
        let to = self.to_page(page, self.to_canvas(drag.page, corner));
        let before = (page != drag.page)
            .then(|| {
                session.locate(|_, locator| locator.anchor_near(page, drag.story, (to.x, to.y)))
            })
            .flatten()
            .map(|(near, _)| near.path.block as usize);
        let place = |x: f64, y: f64| {
            let position = TablePosition {
                horizontal_anchor: Some(HorizontalAnchor::Page),
                vertical_anchor: Some(VerticalAnchor::Page),
                x: Some((x * TWIPS).round() as i32),
                x_align: None,
                y: Some((y * TWIPS).round() as i32),
                y_align: None,
                ..drag.position
            };
            let placed = session.edit(|editor| {
                editor.update_gesture(Action::Table, |editor| {
                    editor.place_table(drag.story, &drag.table, position, before)
                })
            });
            placed.flatten()
        };
        let Some(table) = place(to.x, to.y) else {
            return;
        };
        // Its cells may begin beside the place that the position counts to.
        let now = session.locate(|_, locator| {
            let mut tables = locator.tables(page, drag.story).into_iter();
            let own = tables.find(|(path, _)| *path == table);
            own.map(|(_, place)| place.bounds())
        });
        let Some(now) = now else { return };
        let (x, y) = (to.x - now.x, to.y - now.y);
        if x.abs() >= 0.5 || y.abs() >= 0.5 {
            place(to.x + x, to.y + y);
        }
    }

    /// Selects a table whose handle was clicked, and begins to move it.
    pub(super) fn press_table(&self, story: StoryId, table: &Path, at: Point) -> Option<TableDrag> {
        let hovered = self.hovered.borrow().clone();
        self.select_table(story, table);
        self.start_table(&hovered?, false, at)
    }
}
