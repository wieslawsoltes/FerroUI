//! What is under the pointer.

use super::tables::HANDLE;
use super::WordCanvas;
use ferroui_base::input::StandardCursorType;
use ferroui_base::{Point, Rect};
use ferroui_word_layout::{HeadingPlace, Locator, ObjectPlace, Reach, TableEdge, TextHit};
use ferroui_word_model::{Hyperlink, Path, Position, StoryId, TextRange};

/// How near a handle has to be.
pub(super) const NEAR: f64 = 7.0;
pub(super) const NEAR_FINGER: f64 = 16.0;
/// How far above an object the handle is that turns it.
const TURN: f64 = 24.0;
/// How near the edge of a table or the border of a text box has to be.
const EDGE: f64 = 4.0;

/// A handle of the selected object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Handle {
    /// The side that moves: -1 for left or top, 1 for right or bottom, 0 for neither.
    Resize(i8, i8),
    Rotate,
}

#[derive(Clone, Debug)]
pub(super) enum Target {
    Handle(Handle),
    /// The sides that a handle of a part of a chart moves.
    ChartHandle(i8, i8),
    /// The corner that selects a table.
    Table(StoryId, Path),
    /// The corner that sizes the table under the pointer.
    TableCorner,
    /// The mark that adds a row or a column to it.
    Add,
    /// An edge between columns or rows.
    TableEdge(usize, TableEdge),
    /// In front of the first cell of a row.
    Row(StoryId, Path, usize),
    /// Above a column of the grid.
    Column(StoryId, Path, usize),
    /// The left edge of a cell.
    Cell(StoryId, Path, usize, usize),
    Object(Box<ObjectPlace>),
    Text(usize, TextHit),
    /// In front of a line.
    Margin(TextHit),
    /// A header or a footer that is not edited now.
    Edge(usize, bool),
    /// The text, while a header is edited.
    Body,
    /// The button of a content control.
    Control,
    /// The triangle beside a heading, or the mark in front of a paragraph of an outline.
    Mark(Box<HeadingPlace>),
    Nothing,
}

impl WordCanvas {
    /// The selected object, where it is on the pages.
    pub fn selected_object(&self) -> Option<ObjectPlace> {
        let near = self.focus_page.get();
        self.session()?
            .locate(|editor, locator| locator.object(&editor.selected_object()?, near))
    }

    /// The handles of the selected object in the control.
    pub(super) fn handles(&self) -> Vec<(Handle, Point)> {
        if self.is_read_only() {
            return Vec::new();
        }
        let Some(object) = self.selected_place() else {
            return Vec::new();
        };
        self.handles_of(&object)
    }

    fn handles_of(&self, object: &ObjectPlace) -> Vec<(Handle, Point)> {
        let (rect, matrix) = (object.place.rect, object.place.matrix);
        let at = |x: f64, y: f64| self.to_canvas(object.page, matrix.transform(Point::new(x, y)));
        let middle = rect.center();
        let mut handles = Vec::with_capacity(9);
        if !self.is_cropping.get() {
            let top = at(middle.x, rect.y);
            let below = at(middle.x, rect.bottom());
            let length = ((below.x - top.x).powi(2) + (below.y - top.y).powi(2))
                .sqrt()
                .max(0.01);
            let (x, y) = ((top.x - below.x) / length, (top.y - below.y) / length);
            handles.push((
                Handle::Rotate,
                Point::new(top.x + x * TURN, top.y + y * TURN),
            ));
        }
        let small = rect.width.min(rect.height) * self.zoom.get() < 24.0;
        for (x, y) in [
            (-1, -1),
            (1, -1),
            (1, 1),
            (-1, 1),
            (0, -1),
            (1, 0),
            (0, 1),
            (-1, 0),
        ] {
            // The handles of a small object would be over each other.
            if small && x == 0 && rect.width * self.zoom.get() < 24.0
                || small && y == 0 && rect.height * self.zoom.get() < 24.0
            {
                continue;
            }
            let along =
                |from: f64, length: f64, side: i8| from + length * f64::from(side + 1) / 2.0;
            let place = at(along(rect.x, rect.width, x), along(rect.y, rect.height, y));
            handles.push((Handle::Resize(x, y), place));
        }
        handles
    }

    /// Which texts a click reaches now.
    pub(super) fn reach(&self) -> Reach {
        if self.is_in_edge() {
            Reach::Edges
        } else {
            Reach::Body
        }
    }

    /// The nearest place in the text to a point of the control.
    pub(super) fn text_at(&self, at: Point) -> Option<(usize, TextHit)> {
        let page = self.page_at(at)?;
        let session = self.session()?;
        session.layout(|layout, _| layout.ensure_page(page));
        let point = self.to_page(page, at);
        let hit =
            session.locate(|_, locator| locator.hit(page, (point.x, point.y), self.reach()))?;
        Some((page, hit))
    }

    pub(super) fn target_at(&self, at: Point) -> Target {
        let reach = if self.is_touched.get() {
            NEAR_FINGER
        } else {
            NEAR
        };
        let near =
            |place: &Point| (place.x - at.x).abs() <= reach && (place.y - at.y).abs() <= reach;
        let mut of_part = self.chart_handles().into_iter();
        if let Some(((x, y), _)) = of_part.find(|(_, place)| near(place)) {
            return Target::ChartHandle(x, y);
        }
        let distance = |place: &Point| Point::distance(*place, at);
        let handles = self.handles().into_iter().filter(|(_, place)| near(place));
        let nearest = handles.min_by(|one, other| distance(&one.1).total_cmp(&distance(&other.1)));
        if let Some((handle, _)) = nearest {
            return Target::Handle(handle);
        }
        if let Some((story, table, _)) = self
            .table_handle()
            .filter(|(.., place)| place.inflate(2.0).contains(at))
        {
            return Target::Table(story, table);
        }
        let corner = self.table_corner();
        if corner.is_some_and(|(_, place)| place.inflate(2.0).contains(at)) {
            return Target::TableCorner;
        }
        let mark = self.add_mark.borrow();
        if mark.as_ref().is_some_and(|mark| mark.is_over) {
            return Target::Add;
        }
        drop(mark);
        if self
            .control_button()
            .is_some_and(|place| place.contains(at))
        {
            return Target::Control;
        }
        let Some(page) = self.page_at(at) else {
            return Target::Nothing;
        };
        let Some(session) = self.session() else {
            return Target::Nothing;
        };
        if let Some(target) = self.mark_target(page, at) {
            return target;
        }
        let point = self.to_page(page, at);
        let zoom = self.zoom.get();
        let in_edge = self.is_in_edge();
        // The other part of the page can only be entered.
        for footer in [false, true] {
            let edge = session.layout(|layout, _| layout.page_edge(page, footer));
            let Some(edge) = edge else { continue };
            if edge.area.contains(point) && !in_edge {
                return Target::Edge(page, footer);
            }
        }
        if in_edge {
            let is_in_body = session.layout(|layout, _| {
                let edges = [false, true].map(|footer| layout.page_edge(page, footer));
                edges
                    .iter()
                    .flatten()
                    .all(|edge| !edge.area.contains(point))
            });
            if is_in_body {
                return Target::Body;
            }
        }
        let reach = self.reach();
        let can_edit = !self.is_read_only();
        session.locate(|_, locator| {
            let Some(hit) = locator.hit(page, (point.x, point.y), reach) else {
                return Target::Nothing;
            };
            if let Some(object) = &hit.object {
                let in_text = hit.position.story != object.position.story;
                let patch = &object.place;
                let inside = patch.matrix.try_invert().is_some_and(|inverse| {
                    let margin = EDGE / zoom;
                    patch
                        .rect
                        .deflate(margin)
                        .contains(inverse.transform(point))
                });
                if !in_text || !inside {
                    return Target::Object(Box::new(object.clone()));
                }
            }
            if can_edit {
                if let Some(target) = table_target(locator, page, point, zoom, &hit) {
                    return target;
                }
            }
            if is_in_margin(locator, page, point, &hit) {
                return Target::Margin(hit);
            }
            Target::Text(page, hit)
        })
    }

    pub(super) fn cursor_of(&self, target: &Target, at: Point) -> StandardCursorType {
        use StandardCursorType as Is;
        match target {
            Target::Handle(Handle::Rotate) => Is::Hand,
            Target::Handle(Handle::Resize(x, y)) | Target::ChartHandle(x, y) => {
                let matrix = self
                    .selected_place()
                    .map(|object| object.place.matrix)
                    .unwrap_or_default();
                let to = matrix.transform(Point::new(f64::from(*x), f64::from(*y)));
                let from = matrix.transform(Point::default());
                // Screens have the same cursor for both ends of a line.
                let angle = (to.y - from.y)
                    .atan2(to.x - from.x)
                    .to_degrees()
                    .rem_euclid(180.0);
                match angle {
                    22.5..67.5 => Is::BottomRightCorner,
                    67.5..112.5 => Is::SizeNorthSouth,
                    112.5..157.5 => Is::BottomLeftCorner,
                    _ => Is::SizeWestEast,
                }
            }
            Target::Table(..) => Is::SizeAll,
            Target::TableCorner => Is::BottomRightCorner,
            Target::Add => Is::Arrow,
            Target::TableEdge(_, edge) if edge.is_row => Is::SizeNorthSouth,
            Target::TableEdge(..) => Is::SizeWestEast,
            Target::Column(..) => Is::Arrow,
            Target::Row(..) | Target::Cell(..) | Target::Margin(..) => Is::Arrow,
            Target::Object(object)
                if self.follows_links() && self.link_of(object, at).is_some() =>
            {
                Is::Hand
            }
            Target::Object(object) if self.is_on_chart_part(object, at) => Is::Arrow,
            Target::Object(object) if self.is_on_node(object, at) => Is::Arrow,
            Target::Object(object) if object.floating => Is::SizeAll,
            Target::Mark(_) if self.is_outline() => Is::SizeAll,
            Target::Object(_) | Target::Control | Target::Mark(_) => Is::Arrow,
            Target::Text(_, hit) if self.is_link(hit) => Is::Hand,
            Target::Text(..) => Is::Ibeam,
            Target::Edge(..) | Target::Body | Target::Nothing => Is::Arrow,
        }
    }

    fn follows_links(&self) -> bool {
        self.is_read_only() || self.follows_links.get()
    }

    /// Whether a click at a place follows a link: one with the key for it held, or any link in a
    /// document that is only read.
    fn is_link(&self, hit: &TextHit) -> bool {
        let character = hit.character.as_ref().filter(|_| self.follows_links());
        character.is_some_and(|at| self.link_of_text(at).is_some())
    }

    /// The link that a character belongs to.
    pub(super) fn link_of_text(&self, character: &Position) -> Option<(TextRange, Hyperlink)> {
        let link = self.read(|editor| editor.document().link_at(character))?;
        link.filter(|(range, _)| range.start <= *character && *character < range.end)
    }
}

/// The parts of a table that select or move something.
fn table_target(
    locator: &Locator<'_>,
    page: usize,
    point: Point,
    zoom: f64,
    hit: &TextHit,
) -> Option<Target> {
    let story = hit.position.story;
    let reach = HANDLE / zoom;
    let (path, place) = locator
        .tables(page, story)
        .into_iter()
        .filter(|(_, place)| place.bounds().inflate(reach).contains(point))
        // The inner one of tables in tables.
        .max_by_key(|(path, _)| path.steps.len())?;
    let bounds: Rect = place.bounds();
    let edge = EDGE / zoom;
    let found = locator
        .table_edge(page, (point.x, point.y), edge)
        .filter(|found| found.story == story);
    let is_above = point.y < bounds.y - edge * 0.5;
    if is_above {
        // Only over the top of the table itself, and not of a part on another page.
        let cells = locator.cells(page, story, &path);
        let first = cells.iter().map(|cell| cell.row).min()?;
        let cell = cells.iter().filter(|cell| cell.row == first).find(|cell| {
            let bounds = cell.place.bounds();
            (bounds.x..bounds.right()).contains(&point.x)
        })?;
        return Some(Target::Column(story, path, cell.cell));
    }
    if let Some(found) = found.filter(|found| found.table == path) {
        return Some(Target::TableEdge(page, found));
    }
    if point.x < bounds.x {
        let rows = locator.rows(page, story, &path);
        let row = rows.iter().find(|(_, place)| {
            let bounds = place.bounds();
            (bounds.y..bounds.bottom()).contains(&point.y)
        })?;
        return Some(Target::Row(story, path, row.0));
    }
    if !bounds.contains(point) {
        return None;
    }
    let cells = locator.cells(page, story, &path);
    let cell = cells.iter().find(|cell| cell.place.contains(point))?;
    let bounds = cell.place.bounds();
    (point.x < bounds.x + 3.0 * edge && hit.character.is_none() && point.x >= bounds.x + edge)
        .then_some(Target::Cell(story, path, cell.row, cell.cell))
}

/// The point is to the left of the text, where a click selects the line.
fn is_in_margin(locator: &Locator<'_>, page: usize, point: Point, hit: &TextHit) -> bool {
    if hit.object.is_some() || hit.character.is_some() || hit.position.path.table().is_some() {
        return false;
    }
    let column = locator.column(&hit.position, page);
    column.is_some_and(|(_, column)| point.x < column.bounds().x - 2.0)
}
