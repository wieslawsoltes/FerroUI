//! The shapes, lines, pictures, charts and controls on a sheet.

mod build;
mod controls;
mod drawn;
pub(crate) mod insert;
mod old;
mod parts;
pub(crate) mod place;
mod text;

pub(crate) use drawn::Drawn;
pub(crate) use insert::{middle_of, put_new};
pub(crate) use old::{add_to_sheet, chart_objects, old_object, paste, selected, OldObject};
pub(crate) use place::{area_of, new_anchor, Area};

use crate::excel::failed;
use crate::range::Range;
use crate::sheets::SheetPlace;
use crate::{application, charts, listed, place_of, Book, Excel};
use ferroui_drawingml::color::{ColorMap, DrawingColor, SchemeColor};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::picture::{Blip, PictureFill};
use ferroui_drawingml::properties::{FontIndex, Geometry, ShapeProperties, ShapeStyle, StyleEffect};
use ferroui_drawingml::text::{CharacterProperties, TextBody, TextFont};
use ferroui_drawingml::theme::Theme;
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_openxml::{Element, Ns};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent, Marker};
use ferroui_spreadsheet_core::edit::Arrange;
use ferroui_spreadsheet_core::{CellRef, RangeRef, Worksheet};
use ferroui_spreadsheet_xlsx::{shapes as markup, DrawingObject};
use ferroui_visualbasic_host::drawing::{
    self, DrawnObject, FillFormat, GlowFormat, LineFormat, ReflectionFormat, ShadowFormat, SoftEdgeFormat, TextFrame2,
};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::any::Any;
use std::rc::Rc;
use std::sync::Arc;

/// `Shapes`
pub(crate) struct Shapes(pub SheetPlace);

impl HostObject for Shapes {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Shapes")
    }
}

/// What a shape is among the drawings of its sheet.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShapeOf {
    Drawing(u32),
    /// A member of a group: the place among all that are in it, also in groups in the group.
    Member(u32, usize),
    /// The box of the note of a cell.
    Note(CellRef),
}

/// `Shape`
#[derive(Clone)]
pub(crate) struct Shape {
    pub place: SheetPlace,
    pub of: ShapeOf,
}

impl HostObject for Shape {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Shape")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn Any).downcast_ref::<Self>().is_some_and(|other| {
            other.of == self.of && other.place.id == self.place.id && other.place.book.id() == self.place.book.id()
        })
    }
}

/// `ShapeRange`
#[derive(Clone)]
pub(crate) struct ShapeRange {
    place: SheetPlace,
    shapes: Vec<ShapeOf>,
}

impl HostObject for ShapeRange {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "ShapeRange")
    }
}

/// `GroupShapes`
struct GroupShapes {
    place: SheetPlace,
    group: u32,
}

impl HostObject for GroupShapes {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "GroupShapes")
    }
}

/// What stands for one shape or for several.
pub(crate) trait ShapeLike: HostObject {
    fn sheet(&self) -> &SheetPlace;
    fn members(&self) -> Vec<ShapeOf>;

    fn shapes(&self) -> Vec<Shape> {
        self.members().into_iter().map(|of| Shape { place: self.sheet().clone(), of }).collect()
    }

    fn first(&self) -> Outcome<Shape> {
        let of = self.members().into_iter().next().ok_or_else(|| failed("There is no shape."))?;
        Ok(Shape { place: self.sheet().clone(), of })
    }
}

impl ShapeLike for Shape {
    fn sheet(&self) -> &SheetPlace {
        &self.place
    }

    fn members(&self) -> Vec<ShapeOf> {
        vec![self.of]
    }
}

impl ShapeLike for ShapeRange {
    fn sheet(&self) -> &SheetPlace {
        &self.place
    }

    fn members(&self) -> Vec<ShapeOf> {
        self.shapes.clone()
    }
}

/// The box of the note of a cell.
pub(crate) fn note_shape(cell: &Range) -> Outcome<Shape> {
    let place = SheetPlace { excel: cell.excel.clone(), book: cell.book.clone(), id: cell.sheet };
    Ok(Shape { place, of: ShapeOf::Note(cell.corner()?) })
}

/// Whether the markup is something that is drawn in a group.
fn is_leaf(element: &Element) -> bool {
    matches!(&*element.local, "sp" | "cxnSp" | "pic" | "graphicFrame")
}

/// Changes the nth thing in a group. `nth` is counted down on the way.
fn visit_leaf(element: &mut Element, nth: &mut usize, change: &mut dyn FnMut(&mut Element)) -> bool {
    if is_leaf(element) {
        if *nth == 0 {
            change(element);
            return true;
        }
        *nth -= 1;
        return false;
    }
    match &*element.local {
        "AlternateContent" => element
            .elements_mut()
            .next()
            .and_then(|choice| choice.elements_mut().next())
            .is_some_and(|inner| visit_leaf(inner, nth, change)),
        "grpSp" => element.elements_mut().any(|member| visit_leaf(member, nth, change)),
        _ => false,
    }
}

/// What is in a group, also in the groups in it.
fn leaves(object: &DrawingObject, place: Transform2D, found: &mut Vec<(DrawingObject, Arc<str>, Transform2D)>) {
    for (member, name, place) in object.ungroup(place) {
        if member.content().local == "grpSp" {
            leaves(&member, place, found);
        } else {
            found.push((member, name, place));
        }
    }
}

/// The element with the name and the description.
fn about(element: &Element) -> Option<&Element> {
    element.elements().find_map(|child| child.child_local("cNvPr"))
}

fn about_mut(element: &mut Element) -> Option<&mut Element> {
    element.elements_mut().find(|child| child.child_local("cNvPr").is_some())?.child_mut(Ns::XDR, "cNvPr")
}

impl Shape {
    fn drawn(&self) -> Drawn {
        Drawn { place: self.place.clone(), of: Rc::new(self.clone()) }
    }

    pub fn excel(&self) -> &Excel {
        &self.place.excel
    }

    /// The number of the drawing that it is, or is in.
    pub fn id(&self) -> Outcome<u32> {
        match self.of {
            ShapeOf::Drawing(id) | ShapeOf::Member(id, _) => Ok(id),
            ShapeOf::Note(_) => Err(failed("A note has no number.")),
        }
    }

    fn read<T>(&self, read: impl FnOnce(&Worksheet, &Drawing) -> T) -> Outcome<T> {
        let id = self.id()?;
        let found = self.place.read(|_, sheet| sheet.drawings.iter().find(|own| own.id == id).map(|own| read(sheet, own)))?;
        found.ok_or_else(|| failed("The item with the specified name wasn't found."))
    }

    /// The shape as a drawing of its own.
    pub fn drawing(&self) -> Outcome<Drawing> {
        let digit = self.place.book.digit_width();
        match self.of {
            ShapeOf::Drawing(_) => self.read(|_, drawing| drawing.clone()),
            ShapeOf::Member(_, nth) => {
                let (group, area) = self.read(|sheet, own| (own.clone(), area_of(sheet, digit, &own.anchor)))?;
                let (mut members, around) = (Vec::new(), transform_of(&group, area));
                if let Some(object) = markup::object_of(&group) {
                    leaves(object, around, &mut members);
                }
                let (object, name, place) = members.into_iter().nth(nth).ok_or_else(|| Fault::error(9))?;
                let EmuRect { x, y, width, height } = place.bounds;
                Ok(Drawing {
                    name,
                    anchor: Anchor::Absolute { x, y, width, height },
                    rotation: place.rotation,
                    flip_horizontal: place.flips_horizontally,
                    flip_vertical: place.flips_vertically,
                    content: DrawingContent::Other(Arc::new(object)),
                    ..group
                })
            }
            ShapeOf::Note(cell) => self.place.read(|_, sheet| {
                let note = sheet.comments.get(&cell);
                let [x, y, width, height] = note.and_then(|note| note.bounds).unwrap_or([11.25, -7.5, 108.0, 59.25]);
                let corner = area_of(sheet, digit, &note_anchor(cell));
                let area = Area::new(corner.right() + x, (corner.top + y).max(0.0), width, height);
                let text = note.map(|note| note.text.text.to_string()).unwrap_or_default();
                let content = DrawingContent::Other(Arc::new(DrawingObject::text_box(&text)));
                let mut drawing = Drawing::new("Comment 1", new_anchor(sheet, digit, area), content);
                drawing.is_hidden = !note.is_some_and(|note| note.is_visible);
                drawing
            }),
        }
    }

    /// Changes what the workbook says of the drawing, not of its markup.
    pub(crate) fn change(&self, change: impl FnMut(&mut Drawing)) -> Outcome<()> {
        let (id, sheet) = (self.id()?, self.place.id);
        self.excel().write(&self.place.book, |workbook| workbook.change_drawings(sheet, &[id], change))
    }

    /// Changes the markup; of a group that of each member, if `is_each`.
    fn change_markup(&self, is_each: bool, change: &dyn Fn(&mut Element)) -> Outcome<()> {
        let change_object = |drawing: &mut Drawing, work: &dyn Fn(&mut Element)| {
            if let Some(object) = markup::markup_of(drawing) {
                drawing.content = DrawingContent::Other(Arc::new(object.with_changes(|element| work(element))));
            }
        };
        match self.of {
            ShapeOf::Drawing(_) if is_each => {
                self.change(|drawing| change_object(drawing, &|own| markup::each_shape(own, change)))
            }
            ShapeOf::Drawing(_) => self.change(|drawing| change_object(drawing, change)),
            ShapeOf::Member(_, nth) => self.change(|drawing| {
                change_object(drawing, &|own| {
                    visit_leaf(own, &mut { nth }, &mut |member| change(member));
                });
            }),
            // Notes have no look of their own here.
            ShapeOf::Note(_) => Ok(()),
        }
    }

    /// The markup of it; of a group that of its first member.
    fn markup(&self) -> Outcome<Option<DrawingObject>> {
        Ok(markup::markup_of(&self.drawing()?))
    }

    pub fn area(&self) -> Outcome<Area> {
        let (drawing, digit) = (self.drawing()?, self.place.book.digit_width());
        self.place.read(|_, sheet| area_of(sheet, digit, &drawing.anchor))
    }

    pub fn set_area(&self, area: Area) -> Outcome<()> {
        let area = Area { width: area.width.max(0.0), height: area.height.max(0.0), ..area };
        match self.of {
            ShapeOf::Drawing(_) => {
                let digit = self.place.book.digit_width();
                let anchor = self.read(|sheet, drawing| place::anchor_at(sheet, digit, &drawing.anchor, area))?;
                self.change(|drawing| drawing.anchor = anchor)
            }
            ShapeOf::Member(..) => {
                let (old, new) = (self.area()?.to_emu(), area.to_emu());
                self.change_markup(false, &|element| {
                    let Some(transform) = element.elements_mut().find(|own| matches!(&*own.local, "spPr" | "xfrm")) else {
                        return;
                    };
                    let transform = if transform.local == "spPr" { transform.child_mut(Ns::A, "xfrm") } else { Some(transform) };
                    let Some(transform) = transform else { return };
                    let own = Transform2D::read(transform).bounds;
                    // The group can show its members larger or smaller than they say.
                    let scale = |own: i64, shown: i64| if shown == 0 { 1.0 } else { own as f64 / shown as f64 };
                    let (across, down) = (scale(own.width, old.width), scale(own.height, old.height));
                    let moved = |own: i64, by: i64, scale: f64| own + (by as f64 * scale).round() as i64;
                    let (x, y) = (moved(own.x, new.x - old.x, across), moved(own.y, new.y - old.y, down));
                    for (local, names, values) in [
                        ("off", ["x", "y"], [x, y]),
                        ("ext", ["cx", "cy"], [moved(0, new.width, across), moved(0, new.height, down)]),
                    ] {
                        if let Some(child) = transform.child_mut(Ns::A, local) {
                            names
                                .iter()
                                .zip(values)
                                .for_each(|(name, value)| child.set_attr(Ns::NONE, name, value.to_string().as_str()));
                        }
                    }
                })
            }
            ShapeOf::Note(cell) => {
                let digit = self.place.book.digit_width();
                let corner = self.place.read(|_, sheet| area_of(sheet, digit, &note_anchor(cell)))?;
                let bounds = [area.left - corner.right(), area.top - corner.top, area.width, area.height];
                self.change_note(cell, |note| note.bounds = Some(bounds))
            }
        }
    }

    fn change_note(&self, cell: CellRef, change: impl FnOnce(&mut ferroui_spreadsheet_core::worksheet::Comment)) -> Outcome<()> {
        let sheet = self.place.id;
        let note = self.place.read(|_, sheet| sheet.comments.get(&cell).cloned())?;
        let mut note = note.ok_or_else(|| failed("The cell has no note."))?;
        change(&mut note);
        self.excel().write(&self.place.book, |workbook| workbook.set_comment(sheet, cell, Some(note)))
    }

    /// The preset form, where it has one.
    fn form(&self) -> Outcome<Option<Geometry>> {
        Ok(self.markup()?.and_then(|object| {
            markup::first_shape(object.content())?.child_local("spPr").and_then(|own| ShapeProperties::read(own).geometry)
        }))
    }

    /// `MsoShapeType`
    fn kind(&self) -> Outcome<i32> {
        const MIXED: i32 = -2;
        let drawing = self.drawing()?;
        Ok(match (&drawing.content, self.of) {
            (_, ShapeOf::Note(_)) => 4,
            (DrawingContent::Picture(_), _) => 13,
            (DrawingContent::Slicer(_), _) => 25,
            (DrawingContent::Control(_), _) => 8,
            (DrawingContent::Other(_), _) => {
                let Some(object) = markup::object_of(&drawing) else { return Ok(MIXED) };
                let content = object.content();
                let has_form = |name: &str| {
                    content.child_local("spPr").is_some_and(|own| match name {
                        "" => own.child_local("custGeom").is_some(),
                        _ => own.child_local("prstGeom").and_then(|form| form.attr("prst")) == Some(name),
                    })
                };
                let is_text = content.child_local("nvSpPr").and_then(|own| own.child_local("cNvSpPr"));
                let is_text = is_text.and_then(|own| own.attr("txBox")).is_some_and(|is| matches!(is, "1" | "true"));
                match &*content.local {
                    _ if object.embedded.is_some() => 7,
                    "graphicFrame" if object.chart().is_some() => 3,
                    "graphicFrame" if object.has_diagram() => 24,
                    "sp" if is_text => 17,
                    "sp" if has_form("") => 5,
                    "sp" => 1,
                    "cxnSp" if has_form("line") => 9,
                    "cxnSp" => 1,
                    "pic" => 13,
                    "grpSp" => 6,
                    _ => MIXED,
                }
            }
        })
    }

    pub fn has_chart(&self) -> Outcome<bool> {
        Ok(self.markup()?.is_some_and(|object| object.chart().is_some()))
    }

    /// The macro that a click runs, as the file has it.
    fn macro_name(&self) -> Outcome<String> {
        let drawing = self.drawing()?;
        if let DrawingContent::Control(control) = &drawing.content {
            return Ok(control.macro_name.to_string());
        }
        Ok(markup::markup_of(&drawing)
            .and_then(|object| markup::first_shape(object.content()).unwrap_or(object.content()).attr("macro").map(str::to_owned))
            .unwrap_or_default())
    }

    pub fn delete(&self) -> Outcome<()> {
        let (id, sheet) = (self.id()?, self.place.id);
        if let ShapeOf::Member(..) = self.of {
            return self.change_markup(false, &|element| element.local = "deleted".into()).and_then(|()| {
                self.change(|drawing| {
                    let Some(object) = markup::object_of(drawing) else { return };
                    fn sweep(element: &mut Element) {
                        element
                            .children
                            .retain(|node| !matches!(node, ferroui_openxml::xml::Node::Element(own) if own.local == "deleted"));
                        element.elements_mut().filter(|own| own.local == "grpSp").for_each(sweep);
                    }
                    drawing.content = DrawingContent::Other(Arc::new(object.with_changes(sweep)));
                })
            });
        }
        self.excel().write(&self.place.book, |workbook| {
            workbook.remove_drawings(sheet, &[id])?;
            // The filter of a slicer goes with its last one.
            workbook.tidy_slicers();
            Ok(())
        })
    }

    /// The drawing as it is, for the clipboard or a copy beside it.
    pub fn copied(&self) -> Outcome<(Drawing, Area)> {
        Ok((self.drawing()?, self.area()?))
    }

    fn duplicate(&self) -> Outcome<Shape> {
        let (drawing, area) = self.copied()?;
        insert::put(&self.place, drawing, Area { left: area.left + 12.0, top: area.top + 12.0, ..area })
    }

    /// The members of a group.
    fn group_members(&self) -> Outcome<usize> {
        let (ShapeOf::Drawing(_), Some(object)) = (self.of, self.markup()?) else { return Ok(0) };
        let mut found = Vec::new();
        leaves(&object, Transform2D::default(), &mut found);
        Ok(found.len())
    }

    /// The cells under its corners.
    fn corner(&self, is_last: bool) -> Outcome<Range> {
        let (area, digit) = (self.area()?, self.place.book.digit_width());
        let (x, y) = if is_last { (area.right(), area.bottom()) } else { (area.left, area.top) };
        let marker = self.place.read(|_, sheet| place::marker_at(sheet, digit, x, y))?;
        Ok(self.place.range(vec![RangeRef::cell(marker.cell)]))
    }
}

/// The place under the cell of a note: the cell itself.
fn note_anchor(cell: CellRef) -> Anchor {
    let at = |cell| Marker { cell, column_offset: 0, row_offset: 0 };
    Anchor::TwoCells { from: at(cell), to: at(CellRef::new(cell.row + 1, cell.column + 1)), behavior: AnchorBehavior::Move }
}

/// The place of a drawing with how it is turned.
fn transform_of(drawing: &Drawing, area: Area) -> Transform2D {
    Transform2D {
        bounds: area.to_emu(),
        rotation: drawing.rotation,
        flips_horizontally: drawing.flip_horizontal,
        flips_vertically: drawing.flip_vertical,
        ..Transform2D::default()
    }
}

impl DrawnObject for Shape {
    fn library(&self) -> &'static str {
        "Excel"
    }

    fn application(&self) -> Object {
        application::object(self.excel())
    }

    fn parent(&self) -> Object {
        Object::new(self.clone())
    }

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)> {
        Ok((self.place.theme()?, ColorMap::default()))
    }

    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)> {
        if self.has_chart()? {
            return charts::area_properties(self);
        }
        let Some(object) = self.markup()? else { return Ok(Default::default()) };
        let Some(shape) = markup::first_shape(object.content()) else { return Ok(Default::default()) };
        let own = shape.child_local("spPr").map(ShapeProperties::read).unwrap_or_default();
        Ok((own, shape.child_local("style").map(ShapeStyle::read)))
    }

    fn change(&self, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()> {
        if self.has_chart()? {
            return charts::change_area(self, change);
        }
        let change = std::cell::RefCell::new(change);
        self.change_markup(true, &|shape| markup::change_look(shape, |own| (change.borrow_mut())(own)))
    }

    fn text(&self) -> Outcome<TextBody> {
        let drawing = self.drawing()?;
        if let DrawingContent::Control(control) = &drawing.content {
            return Ok(TextBody::new(&control.text));
        }
        let object = markup::markup_of(&drawing).ok_or_else(|| failed("This shape has no text."))?;
        let shape = markup::first_shape(object.content()).filter(|shape| shape.local == "sp");
        let shape = shape.ok_or_else(|| failed("This shape has no text."))?;
        Ok(shape.child_local("txBody").map_or_else(|| TextBody::new(""), TextBody::read))
    }

    fn change_text(&self, change: &mut dyn FnMut(&mut TextBody)) -> Outcome<()> {
        let mut body = self.text()?;
        if let ShapeOf::Note(cell) = self.of {
            let old = body.text();
            change(&mut body);
            let text = body.text();
            return if text == old { Ok(()) } else { self.change_note(cell, |note| note.text = text.as_str().into()) };
        }
        if matches!(self.drawing()?.content, DrawingContent::Control(_)) {
            change(&mut body);
            let (id, text): (_, Arc<str>) = (self.id()?, body.text().into());
            let sheet = self.place.id;
            return self.excel().write(&self.place.book, |workbook| {
                workbook.change_controls(sheet, &[id], |control| control.text = text.clone())
            });
        }
        let change = std::cell::RefCell::new(change);
        self.change_markup(true, &|shape| {
            if shape.local == "sp" && shape.child_local("txBody").is_none() {
                shape.push(TextBody::new("").write(Ns::XDR, "txBody"));
            }
            markup::change_text(shape, &|body| (change.borrow_mut())(body));
        })
    }

    fn usual_characters(&self) -> Outcome<CharacterProperties> {
        let (_, style) = self.properties()?;
        let font = style.as_ref().map(|style| style.font);
        let fill = style.and_then(|style| style.font_color).unwrap_or_else(|| DrawingColor::scheme(SchemeColor::Text1));
        Ok(CharacterProperties {
            size: Some(markup::USUAL_TEXT_SIZE),
            latin: Some(TextFont::new(if font == Some(FontIndex::Major) { "+mj-lt" } else { "+mn-lt" })),
            fill: Some(Fill::Solid(fill)),
            ..CharacterProperties::default()
        })
    }

    fn indexed_color(&self, index: i32) -> Option<u32> {
        let index = usize::try_from(index).ok()?;
        self.place.read(|workbook, _| workbook.palette.indexed.get(index).copied()).ok().flatten()
    }

    fn fill_with_picture(&self, data: &[u8], content_type: &str) -> Outcome<()> {
        let data: Arc<[u8]> = data.into();
        self.change(|drawing| {
            let Some(object) = markup::markup_of(drawing).filter(|object| object.chart().is_none()) else { return };
            let (object, id) = object.with_image(&data, content_type);
            let fill = Fill::Picture(Box::new(PictureFill::stretched(Blip::embedded(id))));
            let object = object.with_changes(|element| {
                markup::each_shape(element, &|shape| {
                    markup::change_look(shape, |own| own.fill = Some(fill.clone()));
                });
            });
            drawing.content = DrawingContent::Other(Arc::new(object));
        })
    }
}

const MIXED: i32 = -2;

/// The value of a property of all shapes, or the sign that they differ.
fn common_number(values: Vec<i32>) -> Value {
    let first = values.first().copied().unwrap_or(MIXED);
    Value::Long(if values.iter().all(|value| *value == first) { first } else { MIXED })
}

fn all<T: ShapeLike>(this: &T, read: impl Fn(&Shape) -> Outcome<i32>) -> Outcome {
    Ok(common_number(this.shapes().iter().map(read).collect::<Outcome<_>>()?))
}

fn each<T: ShapeLike>(this: &T, work: impl FnMut(Shape) -> Outcome<()>) -> Outcome<()> {
    this.shapes().into_iter().try_for_each(work)
}

fn state(is_on: bool) -> i32 {
    if is_on {
        -1
    } else {
        0
    }
}

fn single(value: f64) -> Value {
    Value::Single(value as f32)
}

/// The object for a part of the look: of one shape, or the same change for several.
fn drawn<T: ShapeLike>(this: &T) -> Outcome<Rc<dyn DrawnObject>> {
    let mut shapes = this.shapes();
    Ok(match shapes.len() {
        0 => return Err(failed("There is no shape.")),
        1 => Rc::new(shapes.remove(0)),
        _ => Rc::new(Several { shapes }),
    })
}

/// Several shapes with one look: what is read is that of the first one.
struct Several {
    shapes: Vec<Shape>,
}

impl DrawnObject for Several {
    fn library(&self) -> &'static str {
        "Excel"
    }

    fn application(&self) -> Object {
        self.shapes[0].application()
    }

    fn parent(&self) -> Object {
        let place = self.shapes[0].place.clone();
        Object::new(ShapeRange { place, shapes: self.shapes.iter().map(|shape| shape.of).collect() })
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

    fn indexed_color(&self, index: i32) -> Option<u32> {
        self.shapes[0].indexed_color(index)
    }

    fn fill_with_picture(&self, data: &[u8], content_type: &str) -> Outcome<()> {
        self.shapes.iter().try_for_each(|shape| shape.fill_with_picture(data, content_type))
    }
}

/// The name of a macro with the name of its workbook, as `OnAction` gives it.
pub(crate) fn action_text(book: &Rc<dyn Book>, name: &str) -> String {
    let own = name.strip_prefix("[0]!").unwrap_or(name);
    if own.is_empty() || own.contains('!') {
        return own.to_owned();
    }
    let book = book.name();
    let is_plain = book.chars().all(|sign| sign.is_alphanumeric() || matches!(sign, '_' | '.'));
    if is_plain {
        format!("{book}!{own}")
    } else {
        format!("'{}'!{own}", book.replace('\'', "''"))
    }
}

/// The name of a macro as a file has it: `[0]` is the workbook itself.
pub(crate) fn action_of(book: &Rc<dyn Book>, text: &str) -> String {
    let (of, name) =
        text.rsplit_once('!').map_or((None, text), |(of, name)| (Some(of.trim_matches('\'').replace("''", "'")), name));
    match of {
        _ if name.is_empty() => String::new(),
        Some(of) if !of.eq_ignore_ascii_case(&book.name()) => text.to_owned(),
        _ => format!("[0]!{name}"),
    }
}

/// The members that one shape and several have.
fn add_common<T: ShapeLike>(class: &mut ClassBuilder<'_, T>) {
    /// Reads and sets a part of the place.
    fn resize<T: ShapeLike>(this: &T, change: impl Fn(&mut Area)) -> Outcome<()> {
        each(this, |shape| {
            let mut area = shape.area()?;
            let keeps = shape.keeps_ratio()?;
            let old = area;
            change(&mut area);
            if keeps && area.width != old.width && old.width > 0.0 {
                area.height = old.height * area.width / old.width;
            } else if keeps && area.height != old.height && old.height > 0.0 {
                area.width = old.width * area.height / old.height;
            }
            shape.set_area(area)
        })
    }
    fn scale<T: ShapeLike>(call: &mut Call<'_>, this: &T, is_width: bool) -> Outcome<()> {
        let (factor, is_original, from) = (call.number(0)?, call.flag(1)?, call.long_or(2, 0)?);
        each(this, |shape| {
            let mut area = shape.area()?;
            let size = match is_original {
                true => shape.original_size()?.ok_or_else(|| failed("Only a picture has an original size."))?,
                false => (area.width, area.height),
            };
            // msoScaleFromTopLeft 0, msoScaleFromMiddle 1, msoScaleFromBottomRight 2
            let share = f64::from(from.clamp(0, 2)) / 2.0;
            if is_width {
                let width = size.0 * factor;
                area.left += (area.width - width) * share;
                area.width = width;
            } else {
                let height = size.1 * factor;
                area.top += (area.height - height) * share;
                area.height = height;
            }
            shape.set_area(area)
        })
    }
    fn turn(shape: &Shape, degrees: impl Fn(f64) -> f64) -> Outcome<()> {
        let rotation = |old: i32| (degrees(f64::from(old) / 60_000.0).rem_euclid(360.0) * 60_000.0).round() as i32;
        match shape.of {
            ShapeOf::Drawing(_) => shape.change(|drawing| drawing.rotation = rotation(drawing.rotation)),
            _ => shape.change_transform(&|transform| {
                let old = transform.attr("rot").and_then(|old| old.parse().ok()).unwrap_or(0);
                transform.set_attr(Ns::NONE, "rot", rotation(old).to_string().as_str());
            }),
        }
    }
    class
        .get("Left As Single", |_, this| Ok(single(this.first()?.area()?.left)))
        .set("Left(Value As Single)", |call, this| {
            let value = call.number(0)?;
            resize(this, |area| area.left = value)
        })
        .get("Top As Single", |_, this| Ok(single(this.first()?.area()?.top)))
        .set("Top(Value As Single)", |call, this| {
            let value = call.number(0)?;
            resize(this, |area| area.top = value)
        })
        .get("Width As Single", |_, this| Ok(single(this.first()?.area()?.width)))
        .set("Width(Value As Single)", |call, this| {
            let value = call.number(0)?;
            resize(this, |area| area.width = value)
        })
        .get("Height As Single", |_, this| Ok(single(this.first()?.area()?.height)))
        .set("Height(Value As Single)", |call, this| {
            let value = call.number(0)?;
            resize(this, |area| area.height = value)
        })
        .method("IncrementLeft(Increment As Single)", |call, this| {
            let by = call.number(0)?;
            resize(this, |area| area.left += by)
        })
        .method("IncrementTop(Increment As Single)", |call, this| {
            let by = call.number(0)?;
            resize(this, |area| area.top += by)
        })
        .method("IncrementRotation(Increment As Single)", |call, this| {
            let by = call.number(0)?;
            each(this, |shape| turn(&shape, |old| old + by))
        })
        .method("ScaleWidth(Factor As Single, RelativeToOriginalSize As Long, [Scale])", |call, this| scale(call, this, true))
        .method("ScaleHeight(Factor As Single, RelativeToOriginalSize As Long, [Scale])", |call, this| scale(call, this, false))
        .get("Rotation As Single", |_, this| Ok(single(f64::from(this.first()?.drawing()?.rotation) / 60_000.0)))
        .set("Rotation(Value As Single)", |call, this| {
            let degrees = call.number(0)?;
            each(this, |shape| turn(&shape, |_| degrees))
        })
        .method("Flip(FlipCmd As Long)", |call, this| {
            let is_vertical = call.long(0)? == 1;
            each(this, |shape| match shape.of {
                ShapeOf::Drawing(_) => shape.change(|drawing| match is_vertical {
                    true => drawing.flip_vertical = !drawing.flip_vertical,
                    false => drawing.flip_horizontal = !drawing.flip_horizontal,
                }),
                _ => shape.change_transform(&|transform| {
                    let name = if is_vertical { "flipV" } else { "flipH" };
                    let was = matches!(transform.attr(name), Some("1" | "true"));
                    transform.set_attr(Ns::NONE, name, if was { "0" } else { "1" });
                }),
            })
        })
        .get("HorizontalFlip As Long", |_, this| all(this, |shape| Ok(state(shape.drawing()?.flip_horizontal))))
        .get("VerticalFlip As Long", |_, this| all(this, |shape| Ok(state(shape.drawing()?.flip_vertical))))
        .get("LockAspectRatio As Long", |_, this| all(this, |shape| Ok(state(shape.keeps_ratio()?))))
        .set("LockAspectRatio(Value As Long)", |call, this| {
            let keeps = call.flag(0)?;
            each(this, |shape| shape.keep_ratio(keeps))
        });
    class
        .get("Name As String", |_, this| Ok(Value::text(&*this.first()?.drawing()?.name)))
        .set("Name(Value As String)", |call, this| {
            let name = call.string(0)?;
            each(this, |shape| shape.rename(&name))
        })
        .get("ID As Long", |_, this| Ok(Value::Long(this.first()?.id().unwrap_or(1) as i32)))
        .get("Type As Long", |_, this| all(this, Shape::kind))
        .get("Visible As Long", |_, this| all(this, |shape| Ok(state(!shape.drawing()?.is_hidden))))
        .set("Visible(Value As Long)", |call, this| {
            let is_visible = call.flag(0)?;
            each(this, |shape| match shape.of {
                ShapeOf::Note(cell) => shape.change_note(cell, |note| note.is_visible = is_visible),
                _ => shape.change(|drawing| drawing.is_hidden = !is_visible),
            })
        })
        .get("AlternativeText As String", |_, this| {
            let shape = this.first()?;
            if let ShapeOf::Member(..) = shape.of {
                let object = shape.markup()?;
                let text = object.as_ref().and_then(|object| about(object.content())?.attr("descr").map(str::to_owned));
                return Ok(Value::text(text.unwrap_or_default()));
            }
            Ok(Value::text(&*shape.drawing()?.description))
        })
        .set("AlternativeText(Value As String)", |call, this| {
            let text = call.string(0)?;
            each(this, |shape| match shape.of {
                ShapeOf::Member(..) => shape.change_markup(false, &|element| {
                    if let Some(about) = about_mut(element) {
                        about.set_attr(Ns::NONE, "descr", text.as_str());
                    }
                }),
                _ => shape.change(|drawing| drawing.description = text.as_str().into()),
            })
        })
        .get("Title As String", |_, this| {
            let object = this.first()?.markup()?;
            let text = object.as_ref().and_then(|object| about(object.content())?.attr("title").map(str::to_owned));
            Ok(Value::text(text.unwrap_or_default()))
        })
        .set("Title(Value As String)", |call, this| {
            let text = call.string(0)?;
            each(this, |shape| {
                shape.change_markup(false, &|element| {
                    if let Some(about) = about_mut(element) {
                        about.set_attr(Ns::NONE, "title", text.as_str());
                    }
                })
            })
        })
        .get("AutoShapeType As Long", |_, this| {
            all(this, |shape| {
                Ok(match shape.form()? {
                    Some(Geometry::Preset(form)) => drawing::shape_of_preset(form.shape.name()),
                    // msoShapeNotPrimitive
                    Some(Geometry::Custom(_)) => 138,
                    None => MIXED,
                })
            })
        })
        .set("AutoShapeType(Value As Long)", |call, this| {
            let form = form_of(call.long(0)?)?;
            each(this, |shape| {
                shape.change_markup(true, &|element| {
                    markup::change_look(element, |own| own.geometry = Some(Geometry::preset(form)))
                })
            })
        })
        .get("ShapeStyle As Long", |_, this| all(this, |shape| Ok(shape.style_number()?.unwrap_or(MIXED))))
        .set("ShapeStyle(Value As Long)", |call, this| {
            let style = style_of(call.long(0)?)?;
            each(this, |shape| shape.set_style(&style))
        })
        .get("ZOrderPosition As Long", |_, this| {
            let shape = this.first()?;
            let id = shape.id()?;
            let at = shape.place.read(|_, sheet| sheet.drawings.iter().position(|own| own.id == id))?;
            Ok(Value::Long(at.map_or(1, |at| at as i32 + 1)))
        })
        .method("ZOrder(ZOrderCmd As Long)", |call, this| {
            let arrange = match call.long(0)? {
                0 => Arrange::ToFront,
                1 => Arrange::ToBack,
                2 => Arrange::Forward,
                3 => Arrange::Backward,
                _ => return Err(Fault::argument()),
            };
            let (place, ids) = (this.sheet().clone(), ids_of(this)?);
            place.excel.write(&place.book, |workbook| workbook.arrange_drawings(place.id, &ids, arrange))
        })
        .method("Delete", |_, this| {
            // From the last one on, so that the places of members stay right.
            let mut shapes = this.shapes();
            shapes.reverse();
            shapes.iter().try_for_each(Shape::delete)
        })
        .method("Select([Replace])", |call, this| {
            let (place, mut ids) = (this.sheet().clone(), ids_of(this)?);
            if !call.flag_or(0, true)? {
                for id in place.book.selected_drawings() {
                    if !ids.contains(&id) {
                        ids.push(id);
                    }
                }
            }
            if place.excel.read(&place.book, |workbook| workbook.active_sheet)? != place.id {
                return Err(failed("Select method of Shape class failed"));
            }
            place.book.select_drawings(&ids);
            Ok(())
        })
        .method("PickUp", |_, this| {
            let shape = this.first()?;
            let (properties, style) = shape.properties()?;
            *shape.excel().0.picked.borrow_mut() = Some((properties, style));
            Ok(())
        })
        .method("Apply", |_, this| {
            let known = this.sheet().excel.0.picked.borrow().clone();
            let (properties, style) = known.ok_or_else(|| failed("Apply method of Shape class failed"))?;
            each(this, |shape| {
                if let Some(style) = &style {
                    shape.set_style(style)?;
                }
                DrawnObject::change(&shape, &mut |own| {
                    (own.fill, own.line, own.effects) =
                        (properties.fill.clone(), properties.line.clone(), properties.effects.clone());
                })
            })
        });
    class
        .get("Fill As FillFormat", |_, this| Ok(Object::new(FillFormat(drawn(this)?)).into()))
        .get("Line As LineFormat", |_, this| Ok(Object::new(LineFormat(drawn(this)?)).into()))
        .get("Shadow As ShadowFormat", |_, this| Ok(Object::new(ShadowFormat(drawn(this)?)).into()))
        .get("Glow As Object", |_, this| Ok(Object::new(GlowFormat(drawn(this)?)).into()))
        .get("SoftEdge As Object", |_, this| Ok(Object::new(SoftEdgeFormat(drawn(this)?)).into()))
        .get("Reflection As Object", |_, this| Ok(Object::new(ReflectionFormat(drawn(this)?)).into()))
        .get("TextFrame2 As TextFrame2", |_, this| Ok(Object::new(TextFrame2(drawn(this)?)).into()))
        .get("TextFrame As TextFrame", |_, this| Ok(Object::new(text::TextFrame(this.first()?)).into()))
        .get("Adjustments As Adjustments", |_, this| Ok(Object::new(parts::Adjustments(this.first()?)).into()))
        .get("PictureFormat As PictureFormat", |_, this| {
            let shape = this.first()?;
            if shape.kind()? != 13 {
                return Err(failed("This member can only be accessed for a picture."));
            }
            Ok(Object::new(parts::PictureFormat(shape)).into())
        })
        .get("Connector As Long", |_, this| all(this, |shape| Ok(state(shape.is_connector()?))))
        .get("ConnectorFormat As ConnectorFormat", |_, this| {
            let shape = this.first()?;
            if !shape.is_connector()? {
                return Err(failed("This member can only be accessed for a connector."));
            }
            Ok(Object::new(parts::ConnectorFormat(shape)).into())
        })
        .get("ConnectionSiteCount As Long", |_, this| Ok(Value::Long(parts::sites_of(&this.first()?)?.len() as i32)))
        .get("HasChart As Long", |_, this| all(this, |shape| Ok(state(shape.has_chart()?))))
        .get("HasSmartArt As Long", |_, this| {
            all(this, |shape| Ok(state(shape.markup()?.is_some_and(|object| object.has_diagram()))))
        })
        .get("Chart As Chart", |_, this| {
            let shape = this.first()?;
            if !shape.has_chart()? {
                return Err(failed("This member can only be accessed for a chart."));
            }
            Ok(Object::new(charts::Chart::of_drawing(shape.place.clone(), shape.id()?)).into())
        })
        .get("Child As Long", |_, this| all(this, |shape| Ok(state(matches!(shape.of, ShapeOf::Member(..))))))
        .get("ParentGroup As Shape", |_, this| match this.first()? {
            Shape { place, of: ShapeOf::Member(id, _) } => Ok(Object::new(Shape { place, of: ShapeOf::Drawing(id) }).into()),
            _ => Err(failed("This member can only be accessed for a shape in a group.")),
        })
        .get("GroupItems As GroupShapes", |_, this| {
            let shape = this.first()?;
            if shape.kind()? != 6 {
                return Err(failed("This member can only be accessed for a group."));
            }
            Ok(Object::new(GroupShapes { group: shape.id()?, place: shape.place }).into())
        })
        .get("Decorative As Long", |_, this| {
            all(this, |shape| {
                let object = shape.markup()?;
                let is_marked = |about: &Element| {
                    let mut found = false;
                    about.visit(&mut |own| found |= own.local == "decorative" && matches!(own.attr("val"), Some("1" | "true")));
                    found
                };
                Ok(state(object.as_ref().and_then(|object| about(object.content())).is_some_and(is_marked)))
            })
        });
}

/// The numbers of the drawings that shapes are, or are in.
fn ids_of<T: ShapeLike>(this: &T) -> Outcome<Vec<u32>> {
    let mut ids = Vec::new();
    for shape in this.shapes() {
        let id = shape.id()?;
        if !ids.contains(&id) {
            ids.push(id);
        }
    }
    Ok(ids)
}

/// The preset of a number of `MsoAutoShapeType`.
fn form_of(number: i32) -> Outcome<PresetShape> {
    let name = drawing::preset_of_shape(number).ok_or_else(Fault::argument)?;
    PresetShape::from_name(name).ok_or_else(Fault::argument)
}

/// The style of a number of `MsoShapeStyleIndex`: seven colors in each row, and lines from 10,001 on.
fn style_of(number: i32) -> Outcome<ShapeStyle> {
    let (effects, colors) = (StyleEffect::ALL, ShapeStyle::COLORS);
    match number {
        1..=42 => {
            let at = (number - 1) as usize;
            Ok(ShapeStyle::of_gallery(effects[at / 7], colors[at % 7]))
        }
        10_001..=10_021 => {
            let at = (number - 10_001) as usize;
            Ok(ShapeStyle::of_line(at as u32 / 7 + 1, colors[at % 7]))
        }
        _ => Err(Fault::argument()),
    }
}

impl Shape {
    fn change_transform(&self, change: &dyn Fn(&mut Element)) -> Outcome<()> {
        self.change_markup(false, &|element| {
            let holder = element.elements_mut().find(|own| matches!(&*own.local, "spPr" | "xfrm"));
            match holder {
                Some(holder) if holder.local == "xfrm" => change(holder),
                Some(holder) => {
                    if let Some(transform) = holder.child_mut(Ns::A, "xfrm") {
                        change(transform);
                    }
                }
                None => {}
            }
        })
    }

    fn is_connector(&self) -> Outcome<bool> {
        Ok(self.markup()?.is_some_and(|object| object.content().local == "cxnSp"))
    }

    /// The markup with the locks, such as `a:spLocks`.
    fn keeps_ratio(&self) -> Outcome<bool> {
        if let DrawingContent::Picture(_) = self.drawing()?.content {
            return Ok(true);
        }
        let Some(object) = self.markup()? else { return Ok(false) };
        let mut keeps = false;
        object.content().elements().take(1).for_each(|own| {
            own.visit(&mut |own| {
                keeps |= own.local.ends_with("Locks") && matches!(own.attr("noChangeAspect"), Some("1" | "true"))
            });
        });
        Ok(keeps)
    }

    fn keep_ratio(&self, keeps: bool) -> Outcome<()> {
        if self.keeps_ratio()? == keeps {
            return Ok(());
        }
        self.change_markup(false, &|element| {
            let name = match &*element.local {
                "sp" => "spLocks",
                "cxnSp" => "cxnSpLocks",
                "pic" => "picLocks",
                "grpSp" => "grpSpLocks",
                _ => "graphicFrameLocks",
            };
            // The locks are in the second element of the first one.
            let Some(holder) = element.elements_mut().next().and_then(|own| own.elements_mut().nth(1)) else { return };
            if holder.child_local(name).is_none() {
                holder.children.insert(0, ferroui_openxml::xml::Node::Element(Element::new(Ns::A, name)));
            }
            if let Some(locks) = holder.child_mut(Ns::A, name) {
                locks.set_attr(Ns::NONE, "noChangeAspect", if keeps { "1" } else { "0" });
            }
        })
    }

    pub fn rename(&self, name: &str) -> Outcome<()> {
        match self.of {
            ShapeOf::Drawing(_) => self.change(|drawing| drawing.name = name.into()),
            ShapeOf::Member(..) => self.change_markup(false, &|element| {
                if let Some(about) = about_mut(element) {
                    about.set_attr(Ns::NONE, "name", name);
                }
            }),
            ShapeOf::Note(_) => Ok(()),
        }
    }

    /// The size of a picture as it comes, in points.
    fn original_size(&self) -> Outcome<Option<(f64, f64)>> {
        let drawing = self.drawing()?;
        Ok(match &drawing.content {
            DrawingContent::Picture(picture) => place::image_size(&picture.data),
            _ => markup::object_of(&drawing).and_then(|object| {
                let mut id = None;
                object.content().visit(&mut |own| {
                    if own.local == "blip" {
                        id = id.take().or_else(|| own.attr_ns(Ns::R, "embed").map(str::to_owned));
                    }
                });
                match &object.part(&id?)?.content {
                    ferroui_spreadsheet_xlsx::PartContent::Data(data) => place::image_size(data),
                    ferroui_spreadsheet_xlsx::PartContent::Markup(_) => None,
                }
            }),
        })
    }

    fn style_number(&self) -> Outcome<Option<i32>> {
        let (_, style) = self.properties()?;
        Ok((1..=42).chain(10_001..=10_021).find(|number| style_of(*number).ok() == style && style.is_some()))
    }

    fn set_style(&self, style: &ShapeStyle) -> Outcome<()> {
        self.change_markup(true, &|element| {
            let is_shape = matches!(&*element.local, "sp" | "cxnSp");
            markup::change_look(element, |own| (own.fill, own.line, own.effects) = (None, None, None));
            if let Some(old) = element.child_mut(Ns::XDR, "style") {
                *old = style.write(Ns::XDR);
            } else if is_shape {
                let at = element.elements().position(|own| own.local == "txBody").unwrap_or(element.children.len());
                element.children.insert(at, ferroui_openxml::xml::Node::Element(style.write(Ns::XDR)));
            }
        })
    }
}

fn add_shape(library: &mut Library) {
    library.class::<Shape>("Shape", |class| {
        crate::common(class, |this| &this.place.excel, |this| this.place.object());
        add_common(class);
        class
            .get("TopLeftCell As Range", |_, this| Ok(Object::new(this.corner(false)?).into()))
            .get("BottomRightCell As Range", |_, this| Ok(Object::new(this.corner(true)?).into()))
            .get("Locked As Boolean", |_, this| Ok(Value::Boolean(this.drawing()?.is_locked)))
            .set("Locked(Value As Boolean)", |call, this| {
                let is_locked = call.flag(0)?;
                this.change(|drawing| drawing.is_locked = is_locked)
            })
            .get("Placement As XlPlacement", |_, this| Ok(Value::Long(placement_of(&this.drawing()?.anchor))))
            .set("Placement(Value As XlPlacement)", |call, this| {
                let placement = call.long(0)?;
                this.set_placement(placement)
            })
            .get("OnAction As String", |_, this| Ok(Value::text(action_text(&this.place.book, &this.macro_name()?))))
            .set("OnAction(Value As String)", |call, this| {
                let text = call.string(0)?;
                this.set_action(&text)
            })
            .get("FormControlType As XlFormControl", |_, this| Ok(Value::Long(controls::kind_number(this.control()?.kind))))
            .get("ControlFormat As ControlFormat", |_, this| {
                this.control()?;
                Ok(Object::new(controls::ControlFormat(this.clone())).into())
            })
            .method("Copy", |_, this| {
                this.excel().copy_drawings(vec![this.copied()?]);
                Ok(())
            })
            .method("CopyPicture([Appearance], [Format])", |_, this| {
                this.excel().copy_drawings(vec![this.copied()?]);
                Ok(())
            })
            .method("Cut", |_, this| {
                this.excel().copy_drawings(vec![this.copied()?]);
                this.delete()
            })
            .function("Duplicate As Shape", |_, this| Ok(Object::new(this.duplicate()?).into()))
            .function("Ungroup As ShapeRange", |_, this| Ok(Object::new(build::ungroup(&this.place, &[this.id()?])?).into()));
    });
}

/// `XlPlacement`
fn placement_of(anchor: &Anchor) -> i32 {
    match anchor {
        Anchor::TwoCells { behavior: AnchorBehavior::MoveAndSize, .. } => 1,
        Anchor::TwoCells { behavior: AnchorBehavior::Move, .. } | Anchor::OneCell { .. } => 2,
        Anchor::TwoCells { behavior: AnchorBehavior::Fixed, .. } | Anchor::Absolute { .. } => 3,
    }
}

impl Shape {
    fn set_placement(&self, number: i32) -> Outcome<()> {
        let behavior = match number {
            1 => AnchorBehavior::MoveAndSize,
            2 => AnchorBehavior::Move,
            3 => AnchorBehavior::Fixed,
            _ => return Err(Fault::argument()),
        };
        let (digit, area) = (self.place.book.digit_width(), self.area()?);
        let anchor = self.place.read(|_, sheet| place::anchor_at(sheet, digit, &Anchor::between_cells(behavior), area))?;
        self.change(|drawing| drawing.anchor = anchor)
    }

    fn set_action(&self, text: &str) -> Outcome<()> {
        let name = action_of(&self.place.book, text);
        if let DrawingContent::Control(_) = self.drawing()?.content {
            let (id, sheet) = (self.id()?, self.place.id);
            return self.excel().write(&self.place.book, |workbook| {
                workbook.change_controls(sheet, &[id], |control| control.macro_name = name.as_str().into())
            });
        }
        let set = |element: &mut Element| element.set_attr(Ns::NONE, "macro", name.as_str());
        if self.has_chart()? {
            return self.change_markup(false, &set);
        }
        self.change_markup(true, &set)
    }

    fn control(&self) -> Outcome<Arc<ferroui_spreadsheet_core::control::FormControl>> {
        match self.drawing()?.content {
            DrawingContent::Control(control) => Ok(control),
            _ => Err(failed("This member can only be accessed for a control.")),
        }
    }
}

fn add_range(library: &mut Library) {
    library.class::<ShapeRange>("ShapeRange", |class| {
        crate::common(class, |this| &this.place.excel, |this| this.place.object());
        add_common(class);
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.shapes.len() as i32)))
            .get("Item(Index) As Shape", |call, this| {
                let shapes = ShapeLike::shapes(this);
                let names = shapes.iter().map(|shape| Ok(shape.drawing()?.name.to_string())).collect::<Outcome<Vec<_>>>()?;
                let at = place_of(call, 0, shapes.len(), |at| names[at].clone())?;
                Ok(Object::new(shapes[at].clone()).into())
            })
            .is_default()
            .items(|_, this| Ok(listed(ShapeLike::shapes(this).into_iter().map(|shape| Object::new(shape).into()).collect())))
            .method("Align(AlignCmd As Long, RelativeTo As Long)", |call, this| {
                let command = call.long(0)?;
                build::align(this, command)
            })
            .method("Distribute(DistributeCmd As Long, RelativeTo As Long)", |call, this| {
                let is_vertical = call.long(0)? == 1;
                build::distribute(this, is_vertical)
            })
            .function("Group As Shape", |_, this| Ok(Object::new(build::group(&this.place, &ids_of(this)?)?).into()))
            .function("Regroup As Shape", |_, this| Ok(Object::new(build::group(&this.place, &ids_of(this)?)?).into()))
            .function("Ungroup As ShapeRange", |_, this| Ok(Object::new(build::ungroup(&this.place, &ids_of(this)?)?).into()))
            .function("Duplicate As ShapeRange", |_, this| {
                let made = ShapeLike::shapes(this).iter().map(|shape| Ok(shape.duplicate()?.of)).collect::<Outcome<_>>()?;
                Ok(Object::new(ShapeRange { place: this.place.clone(), shapes: made }).into())
            });
    });
    library.class::<GroupShapes>("GroupShapes", |class| {
        crate::common(
            class,
            |this| &this.place.excel,
            |this| Object::new(Shape { place: this.place.clone(), of: ShapeOf::Drawing(this.group) }),
        );
        fn members(this: &GroupShapes) -> Outcome<Vec<Shape>> {
            let group = Shape { place: this.place.clone(), of: ShapeOf::Drawing(this.group) };
            let count = group.group_members()?;
            Ok((0..count).map(|nth| Shape { of: ShapeOf::Member(this.group, nth), place: this.place.clone() }).collect())
        }
        class
            .get("Count As Long", |_, this| Ok(Value::Long(members(this)?.len() as i32)))
            .get("Item(Index) As Shape", |call, this| {
                let members = members(this)?;
                let names = members.iter().map(|shape| Ok(shape.drawing()?.name.to_string())).collect::<Outcome<Vec<_>>>()?;
                let at = place_of(call, 0, members.len(), |at| names[at].clone())?;
                Ok(Object::new(members[at].clone()).into())
            })
            .is_default()
            .get("Range(Index) As ShapeRange", |call, this| {
                let members = members(this)?;
                let names = members.iter().map(|shape| Ok(shape.drawing()?.name.to_string())).collect::<Outcome<Vec<_>>>()?;
                let shapes = chosen(call, &names)?.into_iter().map(|at| members[at].of).collect();
                Ok(Object::new(ShapeRange { place: this.place.clone(), shapes }).into())
            })
            .items(|_, this| Ok(listed(members(this)?.into_iter().map(|shape| Object::new(shape).into()).collect())));
    });
}

/// The places that an argument names: one of them, or a list of them.
fn chosen(call: &mut Call<'_>, names: &[String]) -> Outcome<Vec<usize>> {
    let of = |value: &Value| -> Outcome<usize> {
        if let Value::String(text) = value {
            let wanted = text.to_str().to_lowercase();
            let found = names.iter().position(|name| name.to_lowercase() == wanted);
            return found.ok_or_else(|| failed("The item with the specified name wasn't found."));
        }
        let at = usize::try_from(value.to_i32()? - 1).ok().filter(|at| *at < names.len());
        at.ok_or_else(|| failed("The index into the specified collection is out of bounds."))
    };
    match call.plain(0)? {
        Value::Array(list) => list.iter().map(|value| of(&value)).collect(),
        value => Ok(vec![of(&value)?]),
    }
}

impl Shapes {
    fn all(&self) -> Outcome<Vec<(u32, Arc<str>)>> {
        self.0.read(|_, sheet| sheet.drawings.iter().map(|own| (own.id, own.name.clone())).collect())
    }
}

fn add_list(library: &mut Library) {
    library.class::<Shapes>("Shapes", |class| {
        crate::common(class, |this| &this.0.excel, |this| this.0.object());
        insert::add_to_list(class);
        class
            .get("Count As Long", |_, this| Ok(Value::Long(this.all()?.len() as i32)))
            .function("Item(Index) As Shape", |call, this| {
                let all = this.all()?;
                let names: Vec<String> = all.iter().map(|own| own.1.to_string()).collect();
                let at = *chosen(call, &names)?.first().ok_or_else(Fault::argument)?;
                Ok(Object::new(Shape { place: this.0.clone(), of: ShapeOf::Drawing(all[at].0) }).into())
            })
            .is_default()
            .get("Range(Index) As ShapeRange", |call, this| {
                let all = this.all()?;
                let names: Vec<String> = all.iter().map(|own| own.1.to_string()).collect();
                let shapes = chosen(call, &names)?.into_iter().map(|at| ShapeOf::Drawing(all[at].0)).collect();
                Ok(Object::new(ShapeRange { place: this.0.clone(), shapes }).into())
            })
            .items(|_, this| {
                let all = this.all()?.into_iter();
                let shape = |(id, _)| Object::new(Shape { place: this.0.clone(), of: ShapeOf::Drawing(id) }).into();
                Ok(listed(all.map(shape).collect()))
            })
            .method("SelectAll", |_, this| {
                let ids: Vec<u32> = this.all()?.into_iter().map(|own| own.0).collect();
                this.0.book.select_drawings(&ids);
                Ok(())
            });
    });
}

pub(crate) fn add(library: &mut Library) {
    drawing::add_shape_classes(library);
    add_shape(library);
    add_range(library);
    add_list(library);
    insert::add(library);
    parts::add(library);
    text::add(library);
    controls::add(library);
    old::add(library);
}

/// The shape of a drawing.
pub(crate) fn shape(place: &SheetPlace, id: u32) -> Shape {
    Shape { place: place.clone(), of: ShapeOf::Drawing(id) }
}

/// The drawings of a sheet with their numbers.
pub(crate) fn drawings_of(place: &SheetPlace, is_wanted: impl Fn(&Drawing) -> bool) -> Outcome<Vec<u32>> {
    place.read(|_, sheet| sheet.drawings.iter().filter(|own| is_wanted(own)).map(|own| own.id).collect())
}
