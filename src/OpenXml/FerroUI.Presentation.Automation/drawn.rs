//! What shapes, cells of tables and backgrounds look like, for the objects that all applications
//! share, such as `FillFormat`.

use crate::place::SheetPlace;
use crate::powerpoint::{failed, only_for};
use crate::shapes::{Shape, ShapeOf};
use crate::{application, charts, range, LIBRARY};
use ferroui_drawingml::color::{ColorMap, SchemeColor};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::{Outline, PathNode};
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::properties::{Geometry, ShapeProperties, ShapeStyle};
use ferroui_drawingml::table::{Table, TableCell};
use ferroui_drawingml::text::{CharacterProperties, TextBody};
use ferroui_drawingml::theme::Theme;
use ferroui_geometry::Point;
use ferroui_presentation::model::{Background, ShapeContent, SheetContext};
use ferroui_visualbasic_host::drawing::DrawnObject;
use ferroui_visualbasic_runtime::{Object, Outcome};
use std::rc::Rc;
use std::sync::Arc;

/// What a shape says of its look, with what it takes from its layout and its master.
fn with_bases(
    context: &SheetContext,
    shape: &ferroui_presentation::model::Shape,
) -> (ShapeProperties, Option<ShapeStyle>) {
    let mut own = ShapeProperties::clone(&shape.properties);
    let mut style = shape.style.as_deref().cloned();
    for base in context.bases(shape).into_iter().flatten() {
        let base_properties = &base.properties;
        own.geometry = own.geometry.or_else(|| base_properties.geometry.clone());
        own.fill = own.fill.or_else(|| base_properties.fill.clone());
        own.effects = own.effects.or_else(|| base_properties.effects.clone());
        own.line = match (own.line.take(), &base_properties.line) {
            (Some(line), Some(base)) => {
                let mut line = ferroui_drawingml::line::Line::clone(&line);
                line.inherit(base);
                Some(Arc::new(line))
            }
            (line, base) => line.or_else(|| base.clone()),
        };
        style = style.or_else(|| base.style.as_deref().cloned());
    }
    (own, style)
}

fn cell_of(table: &Table, row: usize, column: usize) -> Outcome<&TableCell> {
    table
        .rows
        .get(row)
        .and_then(|row| row.cells.get(column))
        .map(|cell| &**cell)
        .ok_or_else(|| failed("The cell does not exist."))
}

impl Shape {
    fn background(&self, context: &SheetContext) -> ShapeProperties {
        let fill = context.background().map(|background| background.value);
        ShapeProperties { fill: Some(fill.unwrap_or(Fill::None)), ..ShapeProperties::default() }
    }

    /// Changes the cell of a table that it is.
    fn change_cell<T>(&self, row: usize, column: usize, change: impl FnOnce(&mut TableCell) -> T) -> Outcome<T> {
        let found = self.change_shape(|shape| match &mut shape.content {
            ShapeContent::Table(table) => Arc::make_mut(table).cell_mut(row, column).map(change),
            _ => None,
        })?;
        found.ok_or_else(|| failed("The cell does not exist."))
    }

    /// Changes the shape itself, or every shape of a group.
    fn change_leaves(&self, change: &mut dyn FnMut(&mut ferroui_presentation::model::Shape)) -> Outcome<()> {
        let shape = self.get()?;
        if !shape.is_group() {
            return self.change_shape(change);
        }
        let mut ids = Vec::new();
        shape.visit(&mut |own| {
            if !own.is_group() {
                ids.push(own.id);
            }
        });
        self.place.change(|sheet| {
            for id in ids {
                sheet.change_shape(id, &mut *change);
            }
        })
    }
}

/// An outline in another unit.
fn scaled(mut outline: Outline, scale: f64) -> Outline {
    let scaled = |point: Point| Point::new(point.x * scale, point.y * scale);
    let nodes = outline.paths.iter_mut().flat_map(|path| &mut path.figures).flat_map(|figure| &mut figure.nodes);
    for node in nodes {
        *node = PathNode { at: scaled(node.at), before: node.before.map(scaled), after: node.after.map(scaled) };
    }
    outline
}

impl DrawnObject for Shape {
    fn library(&self) -> &'static str {
        LIBRARY
    }

    fn application(&self) -> Object {
        application::object(self.place.app())
    }

    fn parent(&self) -> Object {
        Object::new(self.clone())
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        let context = self.place.context()?;
        Ok((Rc::new(Theme::clone(&context.theme)), context.colors))
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        let context = self.place.context()?;
        match self.of {
            ShapeOf::Background => Ok((self.background(&context), None)),
            ShapeOf::Cell(_, row, column) => {
                let shape = self.get()?;
                let ShapeContent::Table(table) = &shape.content else { return Err(only_for("a table")) };
                let cell = cell_of(table, row, column)?;
                let fill = cell.properties.as_ref().and_then(|own| own.fill.clone()).or_else(|| {
                    let of_style = context.table_styles.of(&table.properties)?;
                    crate::tables::fill_of_style(&of_style, table, (row, column), &context)
                });
                Ok((ShapeProperties { fill, ..ShapeProperties::default() }, None))
            }
            ShapeOf::Shape(_) => {
                let shape = self.get()?;
                if matches!(shape.content, ShapeContent::Chart { .. }) {
                    return charts::area_properties(self);
                }
                // A group looks like its first member.
                let mut first = &shape;
                while let Some(member) = first.children().first() {
                    first = member;
                }
                Ok(with_bases(&context, first))
            }
        }
    }

    fn change(&self, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        match self.of {
            ShapeOf::Background => {
                let mut own = self.background(&self.place.context()?);
                change(&mut own);
                let fill = own.fill.unwrap_or(Fill::None);
                self.place.change(|sheet| {
                    sheet.background =
                        Some(Background::Own { fill, effects: Some(Arc::default()), shades_to_title: false });
                })
            }
            ShapeOf::Cell(_, row, column) => {
                let (mut own, _) = self.properties()?;
                change(&mut own);
                self.change_cell(row, column, |cell| {
                    Arc::make_mut(cell.properties.get_or_insert_default()).fill = own.fill
                })
            }
            ShapeOf::Shape(_) => {
                let shape = self.get()?;
                if matches!(shape.content, ShapeContent::Chart { .. }) {
                    return charts::change_area(self, change);
                }
                let context = self.place.context()?;
                self.change_leaves(&mut |shape| {
                    // What the layout says is there first, so that a part of a line can be changed.
                    let (mut own, _) = with_bases(&context, shape);
                    let before = own.clone();
                    change(&mut own);
                    let properties = shape.properties_mut();
                    if own.fill != before.fill {
                        properties.fill = own.fill;
                    }
                    if own.line != before.line {
                        properties.line = own.line;
                    }
                    if own.effects != before.effects {
                        properties.effects = own.effects;
                    }
                    if own.geometry != before.geometry {
                        properties.geometry = own.geometry;
                    }
                    if own.scene != before.scene {
                        properties.scene = own.scene;
                    }
                    if own.shape != before.shape {
                        properties.shape = own.shape;
                    }
                })
            }
        }
    }

    fn text(&self) -> Outcome<TextBody> {
        let shape = self.get()?;
        let body = match (self.of, &shape.content) {
            (ShapeOf::Cell(_, row, column), ShapeContent::Table(table)) => cell_of(table, row, column)?.text.clone(),
            _ if shape.can_have_text() => shape.text.clone(),
            _ => return Err(only_for("a shape that can have a text")),
        };
        Ok(body.map_or_else(|| TextBody::new(""), |body| TextBody::clone(&body)))
    }

    fn change_text(&self, change: &mut dyn FnMut(&mut TextBody)) -> Outcome<()> {
        // Groups and the like have none.
        self.text()?;
        let place = self.text_place()?;
        let is_done = self.place.with_selected(&[place.shape], |editor| editor.change_text_of(place, change))?;
        is_done.then_some(()).ok_or_else(|| failed("The text could not be changed."))
    }

    fn usual_characters(&self) -> Outcome<CharacterProperties> {
        let (shape, context) = (self.get()?, self.place.context()?);
        let styles = match self.of {
            ShapeOf::Shape(_) => context.text_styles(&shape),
            _ => context.plain_styles(),
        };
        let level = styles.level(0).and_then(|level| level.characters.clone());
        Ok(level.map(|own| CharacterProperties::clone(&own)).unwrap_or_default())
    }

    fn outline(&self) -> Outcome<Outline> {
        if !matches!(self.form()?, Some(Geometry::Custom(_))) {
            return Err(only_for("a freeform"));
        }
        let id = self.id()?;
        let outline = self.place.look(|editor| editor.shape_outline(id))?;
        Ok(scaled(outline.ok_or_else(|| only_for("a freeform"))?, 0.75))
    }

    fn set_outline(&self, outline: &Outline) -> Outcome<()> {
        let (id, outline) = (self.id()?, scaled(outline.clone(), 1.0 / 0.75));
        let is_done =
            self.place.with_selected(&[id], |editor| editor.set_shape_outline("Edit Points", id, &outline))?;
        is_done.then_some(()).ok_or_else(|| failed("The points could not be changed."))
    }

    /// The colors of the schemes that presentations had before themes.
    fn numbered_color(&self, index: i32) -> Option<SchemeColor> {
        crate::masters::old_color(index)
    }

    fn add_picture(&self, data: &[u8]) -> Outcome<Blip> {
        let data: Arc<[u8]> = data.into();
        let blip = self.place.with_selected(&[], |editor| editor.picture_blip(&data))?;
        blip.ok_or_else(|| failed("The specified file wasn't a picture."))
    }

    fn fill_with_picture(&self, data: &[u8], _content_type: &str) -> Outcome<()> {
        let data: Arc<[u8]> = data.into();
        let is_done = match self.of {
            ShapeOf::Background => {
                self.place.with_selected(&[], |editor| editor.set_background_picture(&data, false))?
            }
            ShapeOf::Shape(id) => self.place.with_selected(&[id], |editor| editor.fill_with_picture(&data))?,
            ShapeOf::Cell(..) => false,
        };
        is_done.then_some(()).ok_or_else(|| failed("The specified file wasn't a picture."))
    }
}

/// Several shapes with one look: what is read is that of the first one.
pub(crate) struct Several {
    pub place: SheetPlace,
    pub shapes: Vec<Shape>,
}

impl DrawnObject for Several {
    fn library(&self) -> &'static str {
        LIBRARY
    }

    fn application(&self) -> Object {
        application::object(self.place.app())
    }

    fn parent(&self) -> Object {
        range::of_shapes(&self.place, self.shapes.iter().map(|shape| shape.of).collect())
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        self.shapes[0].theme()
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        self.shapes[0].properties()
    }

    fn change(&self, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        self.shapes.iter().try_for_each(|shape| DrawnObject::change(shape, change))
    }

    fn text(&self) -> Outcome<TextBody> {
        self.shapes[0].text()
    }

    fn change_text(&self, change: &mut dyn FnMut(&mut TextBody)) -> Outcome<()> {
        self.shapes.iter().try_for_each(|shape| shape.change_text(change))
    }

    fn usual_characters(&self) -> Outcome<CharacterProperties> {
        self.shapes[0].usual_characters()
    }

    fn add_picture(&self, data: &[u8]) -> Outcome<Blip> {
        self.shapes[0].add_picture(data)
    }

    fn fill_with_picture(&self, data: &[u8], content_type: &str) -> Outcome<()> {
        self.shapes.iter().try_for_each(|shape| shape.fill_with_picture(data, content_type))
    }
}
