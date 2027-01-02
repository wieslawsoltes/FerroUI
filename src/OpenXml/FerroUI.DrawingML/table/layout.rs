//! The layout of tables: how high their rows are, where the cells and their texts are, and which
//! line is between two cells.

use super::{CellProperties, CellRange, Table, TableCell, TablePart, TableProperties, TableStyle, Themed};
use crate::drawing::{fill_brush, rectangle_path, stroke_path, EffectInput, PaintArea, Painter, Scene, ShapeInput};
use crate::effect::Effects;
use crate::fill::Fill;
use crate::geometry::{PathCommand, PathFill, ShapeGeometry, ShapePath};
use crate::line::Line;
use crate::properties::{Appearance, Styled, ThemeContext};
use crate::text::{Field, ListStyle, ParagraphProperties, TextBody, TextInput, TextLayout, TextObjects, VerticalText};
use crate::three_d::{Scene3D, Shape3D};
use ferroui_document_text::TextContext;
use ferroui_geometry::{Matrix, Point, Rect, Size};
use ferroui_openxml::units::emu_to_pixels;
use ferroui_openxml::Element;
use std::cell::OnceCell;
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

/// A table to lay out.
#[derive(Clone, Copy)]
pub struct TableInput<'a> {
    pub table: &'a Table,
    pub style: Option<&'a TableStyle>,
    /// What the text inherits beside the style of the table.
    pub styles: &'a ListStyle,
    pub context: ThemeContext<'a>,
    pub field: &'a dyn Fn(&Field) -> Option<String>,
    /// Lays out what is no text in the cells, such as equations.
    pub objects: Option<&'a dyn TextObjects>,
    /// The layout before a change of the table, whose texts are taken over where they are the same.
    /// Only when nothing else than the table was changed.
    pub previous: Option<&'a TableLayout>,
}

/// The text of a cell, in coordinates whose origin is the top left corner of the cell.
pub struct CellText {
    pub layout: TextLayout,
    /// The height of the cell it was laid out for.
    height: f64,
    scene: OnceCell<Rc<Scene>>,
}

/// A cell with its place. One that covers others has the room of all of them, which are not here.
pub struct LaidCell {
    pub range: CellRange,
    pub bounds: Rect,
    pub text: Rc<CellText>,
    pub fill: Option<Styled<Fill>>,
    three_d: Option<Arc<Element>>,
    /// What the text was laid out from, for the next layout.
    key: TextKey,
    source: (Arc<TextBody>, Option<Arc<CellProperties>>),
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct TextKey {
    body: usize,
    properties: usize,
    width: u64,
    parts: u16,
}

/// A line along the edges of cells, or across one.
#[derive(Clone, Debug, PartialEq)]
pub struct LaidBorder {
    pub from: Point,
    pub to: Point,
    pub line: Styled<Line>,
}

/// A table with the places of everything in it. The origin is its top left corner.
pub struct TableLayout {
    /// The places of the lines of the grid. The columns of a table from right to left start at the
    /// right.
    pub columns: Vec<f64>,
    pub rows: Vec<f64>,
    pub cells: Vec<LaidCell>,
    pub borders: Vec<LaidBorder>,
    pub background: Option<Styled<Fill>>,
    pub effects: Option<Styled<Arc<Effects>>>,
    /// The cell in `cells` of every place of the grid, row by row.
    places: Vec<u32>,
}

/// A side of a cell.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Side {
    Left,
    Right,
    Top,
    Bottom,
}

/// How much a line counts that a cell has itself; the ones of a style count less.
const OWN: usize = usize::MAX;

/// Looks up what a table gives to its cells.
struct Cells<'a> {
    input: TableInput<'a>,
    size: (usize, usize),
}

impl Cells<'_> {
    fn properties(&self) -> &TableProperties {
        &self.input.table.properties
    }

    /// The parts of the style a cell is in, a bit for each place in their order.
    fn parts(&self, row: usize, column: usize) -> u16 {
        let Some(style) = self.input.style else { return 0 };
        TablePart::ORDER.iter().enumerate().fold(0, |parts, (index, part)| {
            let is_in =
                style.part(*part).is_some() && part.region(self.properties(), self.size, (row, column)).is_some();
            parts | (u16::from(is_in) << index)
        })
    }

    /// The first of the parts, from the one that counts most, that has something.
    fn find<T>(&self, parts: u16, look: impl Fn(TablePart, &super::PartStyle) -> Option<T>) -> Option<(usize, T)> {
        let style = self.input.style?;
        (0..TablePart::COUNT).rev().filter(|index| parts & (1 << index) != 0).find_map(|index| {
            let part = TablePart::ORDER[index];
            Some((index, look(part, style.part(part)?)?))
        })
    }

    /// What the text of a cell inherits.
    fn list_style(&self, parts: u16) -> ListStyle {
        let mut characters = crate::text::CharacterProperties::default();
        let style = self.input.style;
        for index in (0..TablePart::COUNT).rev().filter(|index| parts & (1 << index) != 0) {
            if let Some(text) = style.and_then(|style| style.part(TablePart::ORDER[index])?.text.as_ref()) {
                characters.inherit(&text.characters());
            }
        }
        let characters = Some(Arc::new(characters));
        let mut list = ListStyle::uniform(ParagraphProperties { characters, ..ParagraphProperties::default() });
        list.inherit(self.input.styles);
        list
    }

    /// The line a cell has on a side, and how much it counts.
    fn line(&self, row: usize, column: usize, anchor: (usize, usize), side: Side) -> Option<(usize, Styled<Line>)> {
        let own = |cell: &TableCell| {
            let borders = &cell.properties.as_ref()?.borders;
            let line = match side {
                Side::Left => &borders.left,
                Side::Right => &borders.right,
                Side::Top => &borders.top,
                Side::Bottom => &borders.bottom,
            };
            // A line that says nothing at all is not one.
            line.clone().filter(|line| line.fill.is_some() || line.width.is_some())
        };
        let table = self.input.table;
        let cell = table.cell(row, column).and_then(|cell| own(cell));
        if let Some(mut line) = cell.or_else(|| own(table.cell(anchor.0, anchor.1)?)) {
            if line.fill.is_none() {
                line.fill = self.style_line(row, column, side).and_then(|(_, line)| line.value.fill);
            }
            return Some((OWN, Styled { value: line, placeholder: None }));
        }
        self.style_line(row, column, side)
    }

    fn style_line(&self, row: usize, column: usize, side: Side) -> Option<(usize, Styled<Line>)> {
        let (index, line) = self.find(self.parts(row, column), |part, style| {
            let borders = style.borders.as_ref()?;
            let [rows, columns] = part.region(self.properties(), self.size, (row, column))?;
            match side {
                Side::Left if column == columns.0 => &borders.left,
                Side::Right if column + 1 == columns.1 => &borders.right,
                Side::Top if row == rows.0 => &borders.top,
                Side::Bottom if row + 1 == rows.1 => &borders.bottom,
                Side::Left | Side::Right => &borders.inside_vertical,
                Side::Top | Side::Bottom => &borders.inside_horizontal,
            }
            .as_ref()
            .and_then(|line| line.resolve(self.input.context))
        })?;
        Some((index, line))
    }
}

/// The line between two cells out of the ones both have.
fn stronger(a: Option<(usize, Styled<Line>)>, b: Option<(usize, Styled<Line>)>) -> Option<Styled<Line>> {
    let (a, b) = match (a, b) {
        (Some(a), Some(b)) => (a, b),
        (line, None) | (None, line) => return line.map(|(_, line)| line),
    };
    let weight = |line: &(usize, Styled<Line>)| {
        let line = (line.0, &line.1.value);
        (line.0, line.1.is_visible(), line.1.width.unwrap_or(Line::DEFAULT_WIDTH))
    };
    Some(if weight(&b) > weight(&a) { b.1 } else { a.1 })
}

impl TableLayout {
    pub fn new(context: &TextContext, input: TableInput<'_>) -> Self {
        let table = input.table;
        let (row_count, column_count) = (table.rows.len(), table.columns.len());
        let mut layout = Self {
            columns: vec![0.0],
            rows: vec![0.0],
            cells: Vec::new(),
            borders: Vec::new(),
            background: None,
            effects: None,
            places: vec![0; row_count * column_count],
        };
        if row_count == 0 || column_count == 0 {
            return layout;
        }
        let cells = Cells { input, size: (row_count, column_count) };
        let mut x = 0.0;
        for column in &table.columns {
            x += emu_to_pixels(column.width);
            layout.columns.push(x);
        }

        let mut known: HashMap<TextKey, Rc<CellText>> = HashMap::new();
        for cell in input.previous.into_iter().flat_map(|previous| &previous.cells) {
            known.insert(cell.key, Rc::clone(&cell.text));
        }
        let mut styles: HashMap<u16, ListStyle> = HashMap::new();
        let empty = Arc::new(TextBody::new(""));
        let mut text_of = |cell: &LaidCell, height: f64| -> Rc<CellText> {
            let (body, properties) = &cell.source;
            if let Some(text) = known.get(&cell.key) {
                if (text.height - height).abs() < 0.01 {
                    return Rc::clone(text);
                }
            }
            let properties = properties.as_ref().map(|properties| properties.body()).unwrap_or_default();
            let layout = TextLayout::with_objects(
                context,
                TextInput {
                    body,
                    properties: &properties,
                    styles: styles.entry(cell.key.parts).or_insert_with(|| cells.list_style(cell.key.parts)),
                    fonts: &input.context.theme.fonts,
                    area: Rect::new(0.0, 0.0, f64::from_bits(cell.key.width), height),
                    field: input.field,
                },
                input.objects,
            );
            let text = Rc::new(CellText { layout, height, scene: OnceCell::new() });
            known.insert(cell.key, Rc::clone(&text));
            text
        };

        // The height of a row is known after its texts; most have the height that was saved.
        let mut heights: Vec<f64> = table.rows.iter().map(|row| emu_to_pixels(row.height)).collect();
        let nothing = Rc::new(CellText { layout: TextLayout::default(), height: 0.0, scene: OnceCell::new() });
        for (row, line) in table.rows.iter().enumerate() {
            for (column, cell) in line.cells.iter().enumerate() {
                if cell.is_merged() {
                    continue;
                }
                let range = table.region(row, column);
                let parts = cells.parts(row, column);
                let body = cell.text.as_ref().unwrap_or(&empty);
                let width = layout.columns[column + range.columns] - layout.columns[column];
                let mut laid = LaidCell {
                    range,
                    bounds: Rect::new(0.0, 0.0, width, 0.0),
                    text: Rc::clone(&nothing),
                    fill: match cell.properties.as_ref().and_then(|properties| properties.fill.as_ref()) {
                        Some(Fill::Group) => None,
                        Some(fill) => Some(Styled { value: fill.clone(), placeholder: None }),
                        None => cells
                            .find(parts, |_, style| style.fill.as_ref()?.resolve(input.context))
                            .map(|(_, fill)| fill),
                    },
                    three_d: cell
                        .properties
                        .as_ref()
                        .and_then(|properties| properties.three_d.clone())
                        .or_else(|| cells.find(parts, |_, style| style.three_d.clone()).map(|(_, look)| look)),
                    key: TextKey {
                        body: Arc::as_ptr(body) as usize,
                        properties: cell.properties.as_ref().map_or(0, |properties| Arc::as_ptr(properties) as usize),
                        width: width.to_bits(),
                        parts,
                    },
                    source: (Arc::clone(body), cell.properties.clone()),
                };
                laid.text = text_of(&laid, heights[row..row + range.rows].iter().sum());
                let index = layout.cells.len() as u32;
                for place in row..row + range.rows {
                    let start = place * column_count + column;
                    layout.places[start..start + range.columns].fill(index);
                }
                layout.cells.push(laid);
            }
        }
        // Cells over several rows come last, because the others can have made room for them.
        let mut order: Vec<&LaidCell> = layout.cells.iter().collect();
        order.sort_by_key(|cell| cell.range.rows);
        for cell in order {
            let text = &cell.text.layout;
            let is_turned = !matches!(
                text.vertical,
                VerticalText::Horizontal | VerticalText::Stacked | VerticalText::StackedRightToLeft
            );
            if is_turned {
                continue;
            }
            let properties = cell.source.1.as_ref().map(|properties| properties.body()).unwrap_or_default();
            let rows = cell.range.row..cell.range.row + cell.range.rows;
            let missing = text.needed(&properties) - heights[rows.clone()].iter().sum::<f64>();
            if missing > 0.01 {
                heights[rows.end - 1] += missing;
            }
        }
        let mut y = 0.0;
        for height in &heights {
            y += height;
            layout.rows.push(y);
        }
        for index in 0..layout.cells.len() {
            let range = layout.cells[index].range;
            let bounds = layout.range_bounds(range);
            let text = text_of(&layout.cells[index], bounds.height);
            let cell = &mut layout.cells[index];
            (cell.bounds, cell.text) = (bounds, text);
        }
        layout.place_borders(&cells);
        if table.properties.right_to_left {
            layout.mirror();
        }

        let properties = &table.properties;
        layout.background = match &properties.fill {
            Some(fill) => Some(Styled { value: fill.clone(), placeholder: None }),
            None => input.style.and_then(|style| style.background.as_ref()?.resolve(input.context)),
        };
        layout.effects = match (&properties.effects, input.style.and_then(|style| style.effects.as_ref())) {
            (Some(effects), _) | (None, Some(Themed::Own(effects))) => {
                Some(Styled { value: Arc::clone(effects), placeholder: None })
            }
            (None, Some(Themed::Theme(reference))) => {
                input.context.theme.formats.effect(reference.index).map(|effect| Styled {
                    value: Arc::new(effect.effects.clone()),
                    placeholder: reference.color.as_ref().map(|color| input.context.resolve(color)),
                })
            }
            (None, None) => None,
        };
        layout.effects = layout.effects.filter(|effects| !effects.value.is_empty());
        layout
    }

    pub fn size(&self) -> Size {
        Size::new(self.columns.iter().copied().fold(0.0, f64::max), self.rows.last().copied().unwrap_or(0.0))
    }

    pub fn row_count(&self) -> usize {
        self.rows.len() - 1
    }

    /// The rectangle of a range of cells.
    pub fn range_bounds(&self, range: CellRange) -> Rect {
        let (left, right) = (self.columns[range.column], self.columns[range.column + range.columns]);
        let (top, bottom) = (self.rows[range.row], self.rows[range.row + range.rows]);
        Rect::new(left.min(right), top, (right - left).abs(), bottom - top)
    }

    /// The cell that is shown at a place of the grid.
    pub fn cell(&self, row: usize, column: usize) -> Option<&LaidCell> {
        let count = self.columns.len() - 1;
        if column >= count {
            return None;
        }
        self.cells.get(*self.places.get(row * count + column)? as usize)
    }

    /// The cell at a point.
    pub fn cell_at(&self, point: Point) -> Option<&LaidCell> {
        self.cells.iter().find(|cell| cell.bounds.contains(point))
    }

    /// The cell that is the nearest to a point.
    pub fn nearest(&self, point: Point) -> Option<&LaidCell> {
        let size = self.size();
        let inside = Point::new(
            point.x.clamp(0.0, (size.width - 0.01).max(0.0)),
            point.y.clamp(0.0, (size.height - 0.01).max(0.0)),
        );
        self.cell_at(inside)
    }

    /// The line behind a column that is not farther from a point than `tolerance`, to change the
    /// width of the column with.
    pub fn column_line_at(&self, point: Point, tolerance: f64) -> Option<usize> {
        let size = self.size();
        if point.y < 0.0 || point.y > size.height {
            return None;
        }
        // A merged cell has no line in it.
        let is_line = |index: usize, x: f64| {
            (point.x - x).abs() <= tolerance
                && self.cell_at(point).is_none_or(|cell| {
                    let range = cell.range;
                    index + 1 == range.column || index + 1 == range.column + range.columns
                })
        };
        self.columns.iter().skip(1).enumerate().find(|(index, x)| is_line(*index, **x)).map(|(index, _)| index)
    }

    /// The line under a row that is not farther from a point than `tolerance`.
    pub fn row_line_at(&self, point: Point, tolerance: f64) -> Option<usize> {
        let size = self.size();
        if point.x < 0.0 || point.x > size.width {
            return None;
        }
        let is_line = |index: usize, y: f64| {
            (point.y - y).abs() <= tolerance
                && self.cell_at(point).is_none_or(|cell| {
                    let range = cell.range;
                    index + 1 == range.row || index + 1 == range.row + range.rows
                })
        };
        self.rows.iter().skip(1).enumerate().find(|(index, y)| is_line(*index, **y)).map(|(index, _)| index)
    }

    fn place_borders(&mut self, cells: &Cells<'_>) {
        let (rows, columns) = cells.size;
        let place = |row: usize, column: usize| self.places[row * columns + column];
        let anchor = |row, column| {
            let range = self.cells[place(row, column) as usize].range;
            (range.row, range.column)
        };
        let line = |row: usize, column: usize, side| cells.line(row, column, anchor(row, column), side);
        let mut borders: Vec<LaidBorder> = Vec::new();
        let mut add = |line: Option<Styled<Line>>, from: Point, to: Point, joins: bool| {
            let Some(line) = line.filter(|line| line.value.is_visible()) else { return };
            if let Some(last) = borders.last_mut().filter(|last| joins && last.to == from && last.line == line) {
                last.to = to;
                return;
            }
            borders.push(LaidBorder { from, to, line });
        };
        for row in 0..=rows {
            for column in 0..columns {
                let (above, below) = (row.checked_sub(1), Some(row).filter(|row| *row < rows));
                if let (Some(above), Some(below)) = (above, below) {
                    if place(above, column) == place(below, column) {
                        continue;
                    }
                }
                let line = stronger(
                    above.and_then(|row| line(row, column, Side::Bottom)),
                    below.and_then(|row| line(row, column, Side::Top)),
                );
                let y = self.rows[row];
                add(line, Point::new(self.columns[column], y), Point::new(self.columns[column + 1], y), column > 0);
            }
        }
        for column in 0..=columns {
            for row in 0..rows {
                let (before, after) = (column.checked_sub(1), Some(column).filter(|column| *column < columns));
                if let (Some(before), Some(after)) = (before, after) {
                    if place(row, before) == place(row, after) {
                        continue;
                    }
                }
                let line = stronger(
                    before.and_then(|column| line(row, column, Side::Right)),
                    after.and_then(|column| line(row, column, Side::Left)),
                );
                let x = self.columns[column];
                add(line, Point::new(x, self.rows[row]), Point::new(x, self.rows[row + 1]), row > 0);
            }
        }
        for cell in &self.cells {
            let own = cell.source.1.as_ref().map(|properties| &properties.borders);
            let bounds = cell.bounds;
            for falling in [true, false] {
                let line = match own.and_then(|own| if falling { own.falling.clone() } else { own.rising.clone() }) {
                    Some(line) => Some(Styled { value: line, placeholder: None }),
                    None => cells
                        .find(cell.key.parts, |_, style| {
                            let borders = style.borders.as_ref()?;
                            let line = if falling { &borders.falling } else { &borders.rising };
                            line.as_ref()?.resolve(cells.input.context)
                        })
                        .map(|(_, line)| line),
                };
                let (from, to) = if falling {
                    (bounds.top_left(), bounds.bottom_right())
                } else {
                    (bounds.bottom_left(), bounds.top_right())
                };
                add(line, from, to, false);
            }
        }
        self.borders = borders;
    }

    /// Puts the first column to the right.
    fn mirror(&mut self) {
        let width = self.size().width;
        self.columns.iter_mut().for_each(|x| *x = width - *x);
        for cell in &mut self.cells {
            cell.bounds.x = width - cell.bounds.x - cell.bounds.width;
        }
        for border in &mut self.borders {
            border.from.x = width - border.from.x;
            border.to.x = width - border.to.x;
        }
    }
}

impl Painter<'_> {
    /// Draws a table. `turn` is how far its frame is turned, in radians.
    pub fn table(&self, layout: &TableLayout, turn: f64) -> Scene {
        let bounds = Rect::from_size(layout.size());
        let mut scene = Scene::new();
        self.table_fill(&mut scene, layout.background.as_ref(), bounds);
        // Cells with the same color are one outline: there is no seam between them.
        let mut solid: Vec<(&Styled<Fill>, ShapePath)> = Vec::new();
        for cell in layout.cells.iter().filter(|cell| cell.three_d.is_none()) {
            let Some(fill) = cell.fill.as_ref().filter(|fill| matches!(fill.value, Fill::Solid(_))) else { continue };
            let path = rectangle_path(cell.bounds);
            match solid.iter_mut().find(|(known, _)| *known == fill) {
                Some((_, outline)) => outline.commands.extend(path.commands),
                None => solid.push((fill, path)),
            }
        }
        for (fill, outline) in &solid {
            let colors = self.context.colors(fill.placeholder);
            if let Some(brush) = fill_brush(self, &fill.value, &colors, &PaintArea::new(bounds)) {
                scene.geometry(&outline.to_geometry(self.render), Some(brush), None);
            }
        }
        for cell in &layout.cells {
            match &cell.three_d {
                Some(look) => {
                    let appearance = Appearance {
                        fill: cell.fill.clone(),
                        shape: Some(Arc::new(Shape3D::read(look))),
                        scene: look.child_local("lightRig").map(|_| Arc::new(Scene3D::read(look))),
                        ..Appearance::default()
                    };
                    let size = cell.bounds.size();
                    let paths = vec![rectangle_path(Rect::from_size(size))];
                    let shape = self.shape(&ShapeInput {
                        size,
                        geometry: &ShapeGeometry { paths, ..ShapeGeometry::default() },
                        appearance: &appearance,
                        content: None,
                        transform: Matrix::IDENTITY,
                    });
                    scene.transformed(&Rc::new(shape), Matrix::create_translation(cell.bounds.x, cell.bounds.y));
                }
                None => {
                    let fill = cell.fill.as_ref().filter(|fill| !matches!(fill.value, Fill::Solid(_)));
                    self.table_fill(&mut scene, fill, cell.bounds);
                }
            }
        }
        for border in &layout.borders {
            let commands = vec![PathCommand::MoveTo(border.from), PathCommand::LineTo(border.to)];
            let path = ShapePath { commands, fill: PathFill::None, is_stroked: true, is_extrusion_allowed: false };
            let colors = self.context.colors(border.line.placeholder);
            let area = PaintArea::new(Rect::from_points(border.from, border.to).inflate(1.0));
            let brush = border.line.value.fill.as_ref().and_then(|fill| fill_brush(self, fill, &colors, &area));
            if let Some(brush) = brush {
                stroke_path(&mut scene, self.render, &path, &border.line.value, &brush);
            }
        }
        for cell in &layout.cells {
            let text = cell.text.scene.get_or_init(|| Rc::new(self.text(&cell.text.layout, turn)));
            if !text.is_empty() {
                scene.transformed(text, Matrix::create_translation(cell.bounds.x, cell.bounds.y));
            }
        }
        match &layout.effects {
            Some(effects) => {
                self.apply_effects(scene, &EffectInput { bounds, outline: None, turn, is_solid: false, effects })
            }
            None => scene,
        }
    }

    fn table_fill(&self, scene: &mut Scene, fill: Option<&Styled<Fill>>, bounds: Rect) {
        let Some(fill) = fill.filter(|fill| fill.value != Fill::None) else { return };
        let colors = self.context.colors(fill.placeholder);
        if let Some(brush) = fill_brush(self, &fill.value, &colors, &PaintArea::new(bounds)) {
            scene.geometry(&rectangle_path(bounds).to_geometry(self.render), Some(brush), None);
        }
    }
}
