//! Drawing a table: its frame, the lines that divide its cells, and the eraser for lines.

use super::tables::Hovered;
use super::WordCanvas;
use ferroui_base::{Point, Rect};
use ferroui_word_layout::CellPlace;
use ferroui_word_model::edit::{Action, DrawnLine, Selection, Side};
use ferroui_word_model::{Border, Color, StoryId};

const TWIPS: f64 = 15.0;
/// How far a line can lean, in the control.
const LEANING: f64 = 8.0;
/// The shortest line, and the smallest frame of a table.
const SHORT: f64 = 8.0;

/// What is drawn with the pencil for tables.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Stroke {
    Vertical,
    Horizontal,
    /// From one corner of a cell to another.
    Diagonal,
    /// The frame of a new table.
    Frame,
}

/// How much of two ranges is in both.
fn overlap((from, to): (f64, f64), (start, end): (f64, f64)) -> f64 {
    (to.min(end) - from.max(start)).max(0.0)
}

fn across(area: Rect) -> (f64, f64) {
    (area.x, area.right())
}

fn down(area: Rect) -> (f64, f64) {
    (area.y, area.bottom())
}

impl WordCanvas {
    /// The innermost table that a drawn line touches.
    fn table_under(&self, page: usize, from: Point, to: Point) -> Option<Hovered> {
        let middle = Point::new((from.x + to.x) / 2.0, (from.y + to.y) / 2.0);
        let reach = 3.0 / self.zoom.get();
        [middle, from, to]
            .into_iter()
            .find_map(|point| self.table_near(page, point, reach))
    }

    pub(super) fn stroke(&self, start: Point, end: Point) -> Stroke {
        let (x, y) = ((end.x - start.x).abs(), (end.y - start.y).abs());
        let is_straight = |along: f64, aside: f64| aside <= LEANING.max(along * 0.15);
        let page = self.page_at(start);
        let point = |page| self.to_page(page, start);
        let in_table = page.is_some_and(|page| self.table_near(page, point(page), 3.0).is_some());
        match () {
            _ if y > x && is_straight(y, x) => Stroke::Vertical,
            _ if is_straight(x, y) => Stroke::Horizontal,
            _ if in_table => Stroke::Diagonal,
            _ => Stroke::Frame,
        }
    }

    /// Ends a line or a frame that was drawn with the pencil.
    pub(super) fn draw_in_table(&self, start: Point, end: Point) {
        let Some(page) = self.page_at(start) else {
            return;
        };
        if (end.x - start.x).abs().max((end.y - start.y).abs()) < SHORT {
            return;
        }
        let stroke = self.stroke(start, end);
        let (from, to) = (self.to_page(page, start), self.to_page(page, end));
        if stroke == Stroke::Frame {
            self.draw_frame(page, Rect::from_points(from, to).normalize());
            return;
        }
        let (Some(session), Some(table)) = (self.session(), self.table_under(page, from, to))
        else {
            return;
        };
        let cells = session.locate(|_, locator| locator.cells(page, table.story, &table.table));
        let area = Rect::from_points(from, to).normalize();
        if stroke == Stroke::Diagonal {
            let has_both = |cell: &&CellPlace| {
                let bounds = cell.place.bounds().inflate(3.0);
                bounds.contains(from) && bounds.contains(to)
            };
            if let Some(cell) = cells.iter().find(has_both) {
                let is_down = (to.x - from.x) * (to.y - from.y) > 0.0;
                let side = if is_down { Side::Down } else { Side::Up };
                self.change_cell_line(&table, cell, side, Some(Border::single(4, Color::Auto)));
            }
            return;
        }
        let is_vertical = stroke == Stroke::Vertical;
        // The line goes through the cells that it covers at least the half of.
        let covered = cells.iter().filter(|cell| {
            let bounds = cell.place.bounds();
            let (inside, along, side) = match is_vertical {
                true => (across(bounds), down(area), down(bounds)),
                false => (down(bounds), across(area), across(bounds)),
            };
            let at = if is_vertical { from.x } else { from.y };
            let length = side.1 - side.0;
            inside.0 < at && at < inside.1 && overlap(along, side) >= length * 0.5
        });
        let covered: Vec<(usize, usize)> = covered.map(|cell| (cell.row, cell.cell)).collect();
        if covered.is_empty() {
            return;
        }
        let twips = |length: f64| (length * TWIPS).round() as i32;
        let line = if is_vertical {
            let is_mirrored = session.read(|editor| {
                let story = editor.document().story(table.story);
                let table = story.and_then(|story| story.table(&table.table));
                table.is_some_and(|table| table.props.right_to_left == Some(true))
            });
            DrawnLine::Vertical {
                at: twips(match is_mirrored {
                    true => table.place.right() - from.x,
                    false => from.x - table.place.x,
                }),
            }
        } else {
            let rows = session.locate(|_, locator| locator.rows(page, table.story, &table.table));
            let found = rows.iter().find_map(|(row, place)| {
                let (top, bottom) = down(place.bounds());
                (top <= from.y && from.y <= bottom).then_some((*row, top, bottom))
            });
            let Some((row, top, bottom)) = found else {
                return;
            };
            DrawnLine::Horizontal {
                row,
                at: twips(from.y - top),
                height: twips(bottom - top),
            }
        };
        let grid = session.locate(|_, locator| locator.grid(page, table.story, &table.table));
        session.edit(|editor| {
            editor.change(Action::Table, |editor| {
                if let Some(grid) = grid {
                    editor.set_grid(table.story, &table.table, &grid);
                }
                editor.divide_cells(table.story, &table.table, &covered, line);
            });
        });
    }

    /// Puts a table with one cell where it was drawn, in front of the paragraph there.
    fn draw_frame(&self, page: usize, area: Rect) {
        let Some(session) = self.session() else {
            return;
        };
        let story = self.edge_story().unwrap_or(StoryId::BODY);
        let near = session.locate(|_, locator| locator.anchor_near(page, story, (area.x, area.y)));
        let Some((position, origin)) = near else {
            return;
        };
        let twips = |length: f64| (length * TWIPS).round() as i32;
        let indent = twips(area.x - origin.x);
        // A table that nearly begins at the edge of the text begins there.
        let indent = if indent.abs() < 120 { 0 } else { indent };
        let (width, height) = (twips(area.width), twips(area.height));
        session.edit(|editor| editor.draw_table(&position, indent, width, height));
    }

    fn change_cell_line(
        &self,
        table: &Hovered,
        cell: &CellPlace,
        side: Side,
        line: Option<Border>,
    ) {
        let at = (cell.row, cell.cell);
        self.edit(|editor| {
            editor.change(Action::Table, |editor| {
                let one = Selection::of_cells(editor.document(), table.story, &table.table, at, at);
                let Some(one) = one else { return };
                let caret = one.range().start;
                editor.select(one);
                editor.set_borders(&[side], line);
                editor.set_caret(caret);
            });
        });
    }

    /// Wipes away the lines that a rectangle covers, or the one at a point.
    pub(super) fn erase(&self, start: Point, end: Point) {
        let (Some(page), Some(session)) = (self.page_at(start), self.session()) else {
            return;
        };
        let (from, to) = (self.to_page(page, start), self.to_page(page, end));
        let Some(table) = self.table_under(page, from, to) else {
            return;
        };
        let cells = session.locate(|_, locator| locator.cells(page, table.story, &table.table));
        let area = Rect::from_points(from, to).normalize();
        let area = area.inflate(3.0 / self.zoom.get());
        // A line is wiped away when half of it is covered, or where nothing else can be meant.
        let covers = |at: f64, side: (f64, f64), aside: (f64, f64), along: (f64, f64)| {
            let wanted = ((side.1 - side.0) * 0.5).min(along.1 - along.0);
            aside.0 <= at && at <= aside.1 && overlap(side, along) >= wanted - 0.01
        };
        let bounds: Vec<Rect> = cells.iter().map(|cell| cell.place.bounds()).collect();
        let mut group: Vec<usize> = (0..cells.len()).collect();
        for (one, first) in bounds.iter().enumerate() {
            for (other, second) in bounds.iter().enumerate() {
                let (columns, rows) = (
                    overlap(across(*first), across(*second)),
                    overlap(down(*first), down(*second)),
                );
                let is_beside = (first.right() - second.x).abs() < 2.0 && rows > 1.0;
                let is_below = (first.bottom() - second.y).abs() < 2.0 && columns > 1.0;
                if one == other || !(is_beside || is_below) {
                    continue;
                }
                let is_covered = if is_beside {
                    let side = (first.y.max(second.y), first.bottom().min(second.bottom()));
                    covers(second.x, side, across(area), down(area))
                } else {
                    let side = (first.x.max(second.x), first.right().min(second.right()));
                    covers(second.y, side, down(area), across(area))
                };
                if is_covered {
                    let (old, new) = (group[other], group[one]);
                    group
                        .iter_mut()
                        .filter(|group| **group == old)
                        .for_each(|group| *group = new);
                }
            }
        }
        let groups: Vec<Vec<(usize, usize)>> = (0..cells.len())
            .map(|wanted| {
                let cells = cells.iter().zip(&group);
                let own = cells.filter(|(_, group)| **group == wanted);
                own.map(|(cell, _)| (cell.row, cell.cell)).collect()
            })
            .filter(|group: &Vec<_>| group.len() > 1)
            .collect();
        if !groups.is_empty() {
            session.edit(|editor| editor.join_cells(table.story, &table.table, &groups));
            return;
        }
        // The lines around the table are only not drawn any more.
        for (cell, bounds) in cells.iter().zip(&bounds) {
            let outside = |at: f64, edge: f64| (at - edge).abs() < 2.0;
            let sides = [
                (Side::Left, bounds.x, outside(bounds.x, table.place.x)),
                (
                    Side::Right,
                    bounds.right(),
                    outside(bounds.right(), table.place.right()),
                ),
                (Side::Top, bounds.y, outside(bounds.y, table.place.y)),
                (
                    Side::Bottom,
                    bounds.bottom(),
                    outside(bounds.bottom(), table.place.bottom()),
                ),
            ];
            for (side, at, is_outside) in sides {
                let is_covered = match side {
                    Side::Left | Side::Right => covers(at, down(*bounds), across(area), down(area)),
                    _ => covers(at, across(*bounds), down(area), across(area)),
                };
                if is_outside && is_covered {
                    self.change_cell_line(&table, cell, side, None);
                }
            }
        }
    }
}
