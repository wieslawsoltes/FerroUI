//! `Shapes`, `Placeholders`, `GroupShapes` and `ShapeRange`

use crate::place::SheetPlace;
use crate::powerpoint::{failed, only_for};
use crate::shapes::{form_of, names, Area, Shape, ShapeLike, ShapeOf};
use crate::{
    charts, common, count, emu, host_object, listed, parts, place_of, presentations, shapes, slides, state, Member,
    PowerPoint,
};
use ferroui_drawingml::geometry::{Merge, PathCommand};
use ferroui_drawingml::properties::Geometry;
use ferroui_drawingml::text::{Autofit, TextFont, VerticalText};
use ferroui_drawingml::transform::{EmuRect, Transform2D};
use ferroui_geometry::Point;
use ferroui_presentation::edit::{image_type, Alignment, ConnectorEnd, ConnectorKind, Selection};
use ferroui_presentation::model::{ObjectFile, PasteLook, Placeholder, PlaceholderKind, ShapeContent, SheetRef};
use ferroui_visualbasic_host::drawing::layout_of_object;
use ferroui_visualbasic_runtime::{Array, Call, Fault, Library, Object, Outcome, Value};
use std::cell::RefCell;
use std::sync::Arc;

/// `Shapes`
pub(crate) struct Shapes(pub SheetPlace);
host_object!(Shapes, "Shapes", |this, other| this.0.is(&other.0));

/// `Placeholders`
struct Placeholders(SheetPlace);
host_object!(Placeholders, "Placeholders");

/// `GroupShapes`
struct GroupShapes(Shape);
host_object!(GroupShapes, "GroupShapes");

/// `ShapeRange`
pub(crate) struct ShapeRange {
    pub place: SheetPlace,
    pub shapes: Vec<ShapeOf>,
}
host_object!(ShapeRange, "ShapeRange");

impl Member for Shapes {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        slides::sheet_object(&self.0)
    }
}

impl Member for Placeholders {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        all(&self.0)
    }
}

impl Member for GroupShapes {
    fn app(&self) -> &PowerPoint {
        self.0.app()
    }

    fn parent(&self) -> Object {
        Object::new(self.0.clone())
    }
}

impl Member for ShapeRange {
    fn app(&self) -> &PowerPoint {
        self.place.app()
    }

    fn parent(&self) -> Object {
        slides::sheet_object(&self.place)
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

pub(crate) fn all(place: &SheetPlace) -> Object {
    Object::new(Shapes(place.clone()))
}

pub(crate) fn of_shapes(place: &SheetPlace, shapes: Vec<ShapeOf>) -> Object {
    Object::new(ShapeRange { place: place.clone(), shapes })
}

pub(crate) fn group_items(shape: &Shape) -> Outcome<Object> {
    let own = shape.get()?;
    if !own.is_group() && !matches!(own.content, ShapeContent::Diagram(_)) {
        return Err(only_for("a group"));
    }
    Ok(Object::new(GroupShapes(shape.clone())))
}

fn object(place: &SheetPlace, id: u32) -> Value {
    Object::new(Shape::new(place, id)).into()
}

/// The object of something that an editor put on a sheet.
fn made(place: &SheetPlace, id: Option<u32>) -> Outcome {
    id.map(|id| object(place, id))
        .ok_or_else(|| failed("Shapes (unknown member) : Invalid request.  The shape could not be made."))
}

/// The members of a list that an argument with one of them or an array names.
fn chosen(call: &mut Call<'_>, at: usize, collection: &str, all: &[(u32, String)]) -> Outcome<Vec<ShapeOf>> {
    if !call.has(at) {
        return Ok(all.iter().map(|own| ShapeOf::Shape(own.0)).collect());
    }
    let place = |value: &Value| crate::place_of_value(value, collection, all.len(), |at| all[at].1.clone());
    crate::values_of(call, at)?.iter().map(|value| Ok(ShapeOf::Shape(all[place(value)?].0))).collect()
}

impl GroupShapes {
    /// The shapes in the group, also those in groups in it.
    fn members(&self) -> Outcome<Vec<(u32, String)>> {
        let mut members = Vec::new();
        for part in self.0.get()?.parts() {
            part.visit(&mut |shape| {
                if !shape.is_group() {
                    members.push((shape.id, shape.name.to_string()));
                }
            });
        }
        Ok(members)
    }
}

impl Placeholders {
    fn members(&self) -> Outcome<Vec<(u32, String)>> {
        let sheet = self.0.get()?;
        let placeholders = sheet.shapes.iter().filter(|shape| shape.placeholder.is_some());
        let mut placeholders: Vec<_> = placeholders.map(|shape| (shape.id, shape.name.to_string())).collect();
        let title = sheet.title_shape().map(|title| title.id);
        // The title comes first, wherever it stands.
        placeholders.sort_by_key(|own| Some(own.0) != title);
        Ok(placeholders)
    }
}

/// The place that the arguments from `at` on say, in points.
fn area(call: &mut Call<'_>, at: usize, size: (f64, f64)) -> Outcome<Area> {
    Ok(Area {
        left: call.number_or(at, 0.0)?,
        top: call.number_or(at + 1, 0.0)?,
        width: call.number_or(at + 2, size.0)?,
        height: call.number_or(at + 3, size.1)?,
    })
}

fn bounds(call: &mut Call<'_>, at: usize) -> Outcome<EmuRect> {
    Ok(area(call, at, (100.0, 100.0))?.to_emu())
}

/// A point of a macro in the pixels of the editor.
fn pixels(x: f64, y: f64) -> Point {
    Point::new(x / 0.75, y / 0.75)
}

/// The direction of a text by the numbers of `MsoTextOrientation`.
fn direction(number: i32) -> Option<VerticalText> {
    match number {
        2 => Some(VerticalText::Rotated270),
        3 => Some(VerticalText::Rotated90),
        4 => Some(VerticalText::EastAsian),
        5 => Some(VerticalText::Stacked),
        _ => None,
    }
}

impl Shapes {
    fn insert(
        &self,
        name: &'static str,
        shape: ferroui_presentation::model::Shape,
        label: &str,
    ) -> Outcome<Option<u32>> {
        self.0.with_selected(&[], |editor| {
            let mut shape = shape;
            editor.start_from_default(&mut shape);
            editor.insert_shape(name, shape, label)
        })
    }

    /// A text box, which is as high as its text. A label does not wrap.
    fn text_box(&self, call: &mut Call<'_>, is_label: bool) -> Outcome {
        let (direction, bounds) = (direction(call.long(0)?), bounds(call, 1)?);
        let mut shape = ferroui_presentation::model::Shape::drawn_text_box(bounds, !is_label);
        if let Some(direction) = direction {
            Arc::make_mut(&mut shape.text_mut().properties).vertical = Some(direction);
        }
        made(&self.0, self.insert("Macro", shape, "TextBox")?)
    }

    fn connector(&self, kind: ConnectorKind, [x1, y1, x2, y2]: [f64; 4], is_line: bool) -> Outcome {
        let end = |x: f64, y: f64| ConnectorEnd { point: pixels(x, y), connection: None };
        let id = self.0.with_selected(&[], |editor| {
            editor.insert_connector(kind, end(x1, y1), end(x2, y2), |shape| {
                if is_line {
                    shape.properties_mut().geometry = Some(Geometry::of_name("line"));
                }
            })
        })?;
        made(&self.0, id)
    }

    /// An outline of its own, whose points are on the sheet, in points.
    fn outline(&self, commands: &[PathCommand]) -> Outcome<Option<u32>> {
        let shape = ferroui_presentation::model::Shape::drawn_path(commands).ok_or_else(Fault::argument)?;
        self.insert("Macro", shape, "Freeform")
    }

    fn picture(&self, call: &mut Call<'_>) -> Outcome {
        let path = call.string(0)?;
        let data: Arc<[u8]> = presentations::read_file(call.machine, &path)?.into();
        if image_type(&data).is_none() {
            return Err(failed("Shapes (unknown member) : Invalid request.  The specified file wasn't a picture."));
        }
        let (left, top) = (call.number(3)?, call.number(4)?);
        // A size of -1 is that of the picture.
        let size = |value: f64| Some(value).filter(|value| *value >= 0.0);
        let (width, height) = (size(call.number_or(5, -1.0)?), size(call.number_or(6, -1.0)?));
        let id = self.0.with_selected(&[], |editor| {
            let (own_width, own_height) = editor.image_size(&data)?;
            let of = |emu: i64| emu as f64 / crate::EMU_PER_POINT;
            let (own_width, own_height) = (of(own_width).max(1.0e-3), of(own_height).max(1.0e-3));
            let (width, height) = match (width, height) {
                (Some(width), Some(height)) => (width, height),
                (Some(width), None) => (width, own_height * width / own_width),
                (None, Some(height)) => (own_width * height / own_height, height),
                (None, None) => (own_width, own_height),
            };
            let id = editor.insert_picture(&data, "", Some(pixels(left + width / 2.0, top + height / 2.0)))?;
            let place = Transform2D::new(Area { left, top, width, height }.to_emu());
            editor.set_transform("Macro", id, place);
            Some(id)
        })?;
        made(&self.0, id)
    }

    fn media(&self, call: &mut Call<'_>, place: usize) -> Outcome {
        let path = call.string(0)?;
        let data: Arc<[u8]> = presentations::read_file(call.machine, &path)?.into();
        let own = area(call, place, (-1.0, -1.0))?;
        let file = parts::media_file(self.0.app(), &path, data).ok_or_else(|| {
            failed(
                "Shapes (unknown member) : Invalid request.  The file is no sound and no video that can be inserted.",
            )
        })?;
        let id = self.0.with_selected(&[], |editor| {
            let (width, height) = (file.size.width * 0.75, file.size.height * 0.75);
            let width = if own.width > 0.0 { own.width } else { width };
            let height = if own.height > 0.0 { own.height } else { height };
            let middle = pixels(own.left + width / 2.0, own.top + height / 2.0);
            let id = editor.insert_media(&file, "", Some(middle))?;
            let place = Transform2D::new(Area { width, height, ..own }.to_emu());
            editor.set_transform("Macro", id, place);
            Some(id)
        })?;
        made(&self.0, id)
    }

    fn table(&self, call: &mut Call<'_>) -> Outcome {
        let number = |value: i32| usize::try_from(value).ok().filter(|value| (1..=75).contains(value));
        let (rows, columns) = (number(call.long(0)?), number(call.long(1)?));
        let (rows, columns) = (rows.ok_or_else(Fault::argument)?, columns.ok_or_else(Fault::argument)?);
        let slide = self.0.deck.read(|document| self.0.find(document).map(|view| document.sheet_size(view)))??;
        let width = slide.0 as f64 / crate::EMU_PER_POINT * 0.8;
        let mut own = area(call, 2, (width, -1.0))?;
        own.width = if own.width > 0.0 { own.width } else { width };
        let usual = 29.2 * rows as f64;
        own.height = if own.height > 0.0 { own.height } else { usual };
        if !call.has(2) {
            own.left = (slide.0 as f64 / crate::EMU_PER_POINT - own.width) / 2.0;
        }
        if !call.has(3) {
            own.top = (slide.1 as f64 / crate::EMU_PER_POINT - own.height) / 2.0;
        }
        let id = self.0.with_selected(&[], |editor| {
            editor.insert_table(rows, columns, Some(own.to_emu()), crate::tables::USUAL_STYLE)
        })?;
        made(&self.0, id)
    }

    /// Art of letters: a text box with a large text.
    fn text_effect(&self, call: &mut Call<'_>) -> Outcome {
        let (text, font, size) = (call.string(1)?, call.string(2)?, call.number(3)?);
        let (is_bold, is_italic) = (call.flag(4)?, call.flag(5)?);
        let (left, top) = (call.number(6)?, call.number(7)?);
        let bounds = Area { left, top, width: 72.0, height: 36.0 }.to_emu();
        let shape = ferroui_presentation::model::Shape::drawn_text_box(bounds, false);
        let id = self.insert("Macro", shape, "WordArt")?;
        let value = made(&self.0, id)?;
        if let Some(id) = id {
            let own = Shape::new(&self.0, id);
            use ferroui_visualbasic_host::drawing::DrawnObject;
            own.change_text(&mut |body| {
                body.set_text(&text.replace("\r\n", "\n").replace('\r', "\n"));
                Arc::make_mut(&mut body.properties).autofit = Some(Autofit::Shape);
                let all = body.all();
                body.change_characters(all, |own| {
                    (own.latin, own.size) = (Some(TextFont::new(&font)), Some((size * 100.0).round() as i32));
                    (own.bold, own.italic) = (Some(is_bold), Some(is_italic));
                });
            })?;
        }
        Ok(value)
    }

    fn object(&self, call: &mut Call<'_>) -> Outcome {
        let own = area(call, 0, (-1.0, -1.0))?;
        if !call.has(5) {
            return Err(failed("Shapes.AddOLEObject : Invalid request.  Only files can be embedded."));
        }
        let path = call.string(5)?;
        let name = path.rsplit(['/', '\\']).next().unwrap_or(&path).to_owned();
        let file = ObjectFile::new(&name, presentations::read_file(call.machine, &path)?);
        let id = self.0.with_selected(&[], |editor| {
            let id = editor.insert_object(&file, None, Some(pixels(own.left, own.top)))?;
            let size = editor.sheet().shape(id)?.transform()?.bounds;
            let width = if own.width > 0.0 { emu(own.width) } else { size.width };
            let height = if own.height > 0.0 { emu(own.height) } else { size.height };
            let place = Transform2D::new(EmuRect::new(emu(own.left), emu(own.top), width, height));
            editor.set_transform("Macro", id, place);
            Some(id)
        })?;
        made(&self.0, id)
    }

    /// Adds a title again that was deleted.
    fn add_title(&self) -> Outcome {
        if self.0.get()?.title_shape().is_some() {
            return Err(failed("Shapes.AddTitle : Invalid request.  The slide has a title already."));
        }
        self.add_placeholder(1, None)
    }

    /// Adds a placeholder again that the layout has, or a new one on a layout and a master.
    fn add_placeholder(&self, number: i32, bounds: Option<EmuRect>) -> Outcome {
        let (kind, is_vertical) = parts::placeholder_kind(number).ok_or_else(Fault::argument)?;
        let (view, context) = (self.0.view()?, self.0.context()?);
        let id = if matches!(view, SheetRef::Layout(..) | SheetRef::Master(_)) {
            let bounds = bounds.unwrap_or_else(|| Area { left: 72.0, top: 72.0, width: 288.0, height: 216.0 }.to_emu());
            self.0.with_selected(&[], |editor| editor.insert_placeholder(kind, is_vertical, bounds))?
        } else {
            let sheet = &context.sheet;
            let layout = context.layout.as_ref().or(context.master.as_ref());
            let has = |own: &Placeholder| {
                let of = |shape: &&Arc<ferroui_presentation::model::Shape>| {
                    shape.placeholder.as_ref().is_some_and(|other| other.index == own.index)
                };
                sheet.shapes.iter().any(|shape| of(&shape))
            };
            let fits = |own: &Placeholder| {
                own.kind.is_same(kind) || kind == PlaceholderKind::Object && own.kind == PlaceholderKind::Body
            };
            let missing = layout.and_then(|layout| {
                layout.shapes.iter().find(|shape| shape.placeholder.as_ref().is_some_and(|own| fits(own) && !has(own)))
            });
            let missing = missing.ok_or_else(|| {
                failed("Shapes.AddPlaceholder : Invalid request.  The layout has no such placeholder that the slide lacks.")
            })?;
            let (own, name) = (missing.placeholder.clone().ok_or_else(Fault::argument)?, missing.name.to_string());
            let stem = name.trim_end_matches(|sign: char| sign.is_ascii_digit() || sign == ' ').to_owned();
            self.0.change(|sheet| {
                let mut own = own;
                own.has_custom_prompt = false;
                let text = ferroui_drawingml::text::TextBody::new("");
                let mut shape = ferroui_presentation::model::Shape::placeholder(own, text);
                if let Some(bounds) = bounds {
                    shape.set_transform(Some(Transform2D::new(bounds)));
                }
                Some(sheet.add_shape(shape, &stem))
            })?
        };
        made(&self.0, id)
    }

    /// Pastes what was copied, as something of `PpPasteDataType`. Shapes are where they were.
    fn paste(&self, kind: i32) -> Outcome {
        let shapes = paste(&self.0, kind)?.into_iter().map(ShapeOf::Shape).collect();
        Ok(of_shapes(&self.0, shapes).into())
    }
}

/// Pastes what was copied on a sheet, and gives the new shapes.
pub(crate) fn paste(place: &SheetPlace, kind: i32) -> Outcome<Vec<u32>> {
    let refused = |reason: &str| failed(format_args!("Shapes.PasteSpecial : Invalid request.  {reason}"));
    let clip = place.app().0.clip.borrow().clone();
    let clip = clip.filter(|clip| !clip.shapes().is_empty() || !clip.text().is_empty()).ok_or_else(|| {
        failed("Shapes.Paste : Invalid request.  Clipboard is empty or contains data which may not be pasted here.")
    })?;
    let none = "The specified data type is unavailable.";
    let picture = match kind {
        1..=6 => Some(place.app().host().picture_of(&clip).ok_or_else(|| refused(none))?),
        0 | 7..=9 | 11 => None,
        _ => return Err(refused(none)),
    };
    place.with_selected(&[], |editor| {
        match (kind, picture) {
            (_, Some((data, size))) => drop(editor.paste_picture(&data, size)),
            (7..=9, _) => drop(editor.paste_text(&clip.text())),
            _ => drop(editor.paste(&clip, PasteLook::Destination)),
        }
        editor.selection().shapes.clone()
    })
}

/// The points of `AddPolyline` and `AddCurve`: a table with two columns.
fn points_argument(call: &mut Call<'_>) -> Outcome<Vec<Point>> {
    let Value::Array(list) = call.plain(0)? else { return Err(Fault::mismatch()) };
    fn number(list: &Array, at: usize) -> Outcome<f64> {
        list.iter().nth(at).ok_or_else(Fault::mismatch)?.to_f64()
    }
    let [rows, columns] = &list.bounds[..] else { return Err(Fault::mismatch()) };
    if columns.count != 2 || rows.count < 2 {
        return Err(Fault::argument());
    }
    let rows = rows.count as usize;
    (0..rows).map(|row| Ok(pixels(number(&list, row)?, number(&list, rows + row)?))).collect()
}

fn close(commands: &mut Vec<PathCommand>, first: Point, last: Point) {
    if (first.x - last.x).abs() < 1e-6 && (first.y - last.y).abs() < 1e-6 {
        commands.push(PathCommand::Close);
    }
}

/// A part of an outline that a macro builds.
enum Segment {
    Line(Point),
    Curve([Point; 3]),
    /// A curve that finds its way itself.
    Smooth(Point),
}

/// `FreeformBuilder`
struct FreeformBuilder {
    place: SheetPlace,
    first: Point,
    segments: RefCell<Vec<Segment>>,
}
host_object!(FreeformBuilder, "FreeformBuilder");

impl Member for FreeformBuilder {
    fn app(&self) -> &PowerPoint {
        self.place.app()
    }

    fn parent(&self) -> Object {
        all(&self.place)
    }
}

impl FreeformBuilder {
    fn commands(&self) -> Vec<PathCommand> {
        let segments = self.segments.borrow();
        let end = |segment: &Segment| match segment {
            Segment::Line(to) | Segment::Smooth(to) | Segment::Curve([_, _, to]) => *to,
        };
        let points: Vec<Point> = std::iter::once(self.first).chain(segments.iter().map(end)).collect();
        let mut commands = vec![PathCommand::MoveTo(self.first)];
        // A smooth curve goes through a point in the direction of its neighbours.
        let way = |at: usize| {
            let (before, after) = (points[at.saturating_sub(1)], points[(at + 1).min(points.len() - 1)]);
            ((after.x - before.x) / 6.0, (after.y - before.y) / 6.0)
        };
        for (at, segment) in segments.iter().enumerate() {
            commands.push(match segment {
                Segment::Line(to) => PathCommand::LineTo(*to),
                Segment::Curve([one, two, to]) => PathCommand::CubicTo(*one, *two, *to),
                Segment::Smooth(to) => {
                    let (from, (out_x, out_y), (in_x, in_y)) = (points[at], way(at), way(at + 1));
                    let (one, two) = (Point::new(from.x + out_x, from.y + out_y), Point::new(to.x - in_x, to.y - in_y));
                    PathCommand::CubicTo(one, two, *to)
                }
            });
        }
        close(&mut commands, self.first, points[points.len() - 1]);
        commands
    }
}

/// The forms of the callouts that `AddCallout` makes, by `MsoCalloutType`.
const CALLOUTS: [&str; 4] = ["borderCallout1", "borderCallout1", "borderCallout2", "borderCallout3"];

/// `MsoConnectorType`
pub(crate) fn connector_kind(number: i32) -> Outcome<ConnectorKind> {
    Ok(match number {
        1 => ConnectorKind::Straight,
        2 => ConnectorKind::Elbow,
        3 => ConnectorKind::Curved,
        _ => return Err(Fault::argument()),
    })
}

fn add_shapes(library: &mut Library) {
    library.class::<Shapes>("Shapes", |class| {
        common(class);
        class
            .function("Item(Index) As Shape", |call, this| {
                let names = names(&this.0)?;
                let at = place_of(call, 0, "Shapes", names.len(), |at| names[at].1.clone())?;
                Ok(object(&this.0, names[at].0))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.0.get()?.shapes.len())))
            .function("Range([Index]) As ShapeRange", |call, this| {
                let shapes = chosen(call, 0, "Shapes", &names(&this.0)?)?;
                Ok(of_shapes(&this.0, shapes).into())
            })
            .items(|_, this| Ok(listed(names(&this.0)?.iter().map(|own| object(&this.0, own.0)).collect())))
            .get("Placeholders As Placeholders", |_, this| Ok(Object::new(Placeholders(this.0.clone())).into()))
            .get("HasTitle As MsoTriState", |_, this| Ok(state(this.0.get()?.title_shape().is_some())))
            .get("Title As Shape", |_, this| {
                let title = this.0.get()?.title_shape().map(|title| title.id);
                let title = title
                    .ok_or_else(|| failed("Shapes.Title : Invalid request.  This slide does not have a title."))?;
                Ok(object(&this.0, title))
            })
            .method("SelectAll", |_, this| {
                let ids: Vec<u32> = names(&this.0)?.into_iter().map(|own| own.0).collect();
                this.0.deck.editor(|editor| {
                    let view = this.0.find(editor.document())?;
                    if editor.view() == view {
                        editor.select(Selection::shapes(ids));
                    }
                    Ok(())
                })?
            });
        add_new(class);
    });
}

fn add_new(class: &mut ferroui_visualbasic_runtime::ClassBuilder<'_, Shapes>) {
    class
        .function(
            "AddShape(Type As MsoAutoShapeType, Left As Single, Top As Single, Width As Single, Height As Single) As Shape",
            |call, this| {
                let (form, bounds) = (form_of(call.long(0)?)?, bounds(call, 1)?);
                let shape = ferroui_presentation::model::Shape::drawn(Geometry::preset(form), bounds);
                made(&this.0, this.insert("Macro", shape, form.label())?)
            },
        )
        .function(
            "AddTextbox(Orientation As MsoTextOrientation, Left As Single, Top As Single, Width As Single, Height As Single) As Shape",
            |call, this| this.text_box(call, false),
        )
        .function(
            "AddLabel(Orientation As MsoTextOrientation, Left As Single, Top As Single, Width As Single, Height As Single) As Shape",
            |call, this| this.text_box(call, true),
        )
        .function("AddLine(BeginX As Single, BeginY As Single, EndX As Single, EndY As Single) As Shape", |call, this| {
            let ends = [call.number(0)?, call.number(1)?, call.number(2)?, call.number(3)?];
            this.connector(ConnectorKind::Straight, ends, true)
        })
        .function(
            "AddConnector(Type As MsoConnectorType, BeginX As Single, BeginY As Single, EndX As Single, EndY As Single) As Shape",
            |call, this| {
                let kind = connector_kind(call.long(0)?)?;
                this.connector(kind, [call.number(1)?, call.number(2)?, call.number(3)?, call.number(4)?], false)
            },
        )
        .function(
            "AddCallout(Type As MsoCalloutType, Left As Single, Top As Single, Width As Single, Height As Single) As Shape",
            |call, this| {
                let form = usize::try_from(call.long(0)? - 1).ok().and_then(|at| CALLOUTS.get(at));
                let form = Geometry::of_name(form.ok_or_else(Fault::argument)?);
                let shape = ferroui_presentation::model::Shape::drawn(form, bounds(call, 1)?);
                made(&this.0, this.insert("Macro", shape, "Line Callout")?)
            },
        )
        .function(
            "AddTextEffect(PresetTextEffect As MsoPresetTextEffect, Text As String, FontName As String, FontSize As Single, \
             FontBold As MsoTriState, FontItalic As MsoTriState, Left As Single, Top As Single) As Shape",
            |call, this| this.text_effect(call),
        )
        .function(
            "AddSmartArt(Layout As SmartArtLayout, [Left As Single], [Top As Single], [Width As Single], [Height As Single]) As Shape",
            |call, this| {
                let kind = layout_of_object(&call.object(0)?)?;
                let bounds = if (1..=4).any(|at| call.has(at)) { Some(area(call, 1, (480.0, 320.0))?.to_emu()) } else { None };
                let nodes: Vec<(usize, &str)> = kind.usual_levels().iter().map(|level| (*level, "")).collect();
                made(&this.0, this.0.with_selected(&[], |editor| editor.insert_diagram_at(kind, &nodes, bounds))?)
            },
        )
        .function("AddPolyline(SafeArrayOfPoints) As Shape", |call, this| {
            let points = points_argument(call)?;
            let mut commands = vec![PathCommand::MoveTo(points[0])];
            commands.extend(points[1..].iter().map(|point| PathCommand::LineTo(*point)));
            close(&mut commands, points[0], points[points.len() - 1]);
            made(&this.0, this.outline(&commands)?)
        })
        .function("AddCurve(SafeArrayOfPoints) As Shape", |call, this| {
            let points = points_argument(call)?;
            // A point, and three more for each curve.
            if points.len() % 3 != 1 {
                return Err(Fault::argument());
            }
            let mut commands = vec![PathCommand::MoveTo(points[0])];
            commands.extend(points[1..].as_chunks().0.iter().map(|[one, two, end]| PathCommand::CubicTo(*one, *two, *end)));
            close(&mut commands, points[0], points[points.len() - 1]);
            made(&this.0, this.outline(&commands)?)
        })
        .function("BuildFreeform(EditingType As MsoEditingType, X1 As Single, Y1 As Single) As FreeformBuilder", |call, this| {
            let first = pixels(call.number(1)?, call.number(2)?);
            Ok(Object::new(FreeformBuilder { place: this.0.clone(), first, segments: RefCell::default() }).into())
        })
        .function(
            "AddPicture(FileName As String, LinkToFile As MsoTriState, SaveWithDocument As MsoTriState, Left As Single, \
             Top As Single, [Width As Single], [Height As Single]) As Shape",
            |call, this| this.picture(call),
        )
        .function(
            "AddPicture2(FileName As String, LinkToFile As MsoTriState, SaveWithDocument As MsoTriState, Left As Single, \
             Top As Single, [Width As Single], [Height As Single], [compress As MsoPictureCompress]) As Shape",
            |call, this| this.picture(call),
        )
        .function(
            "AddMediaObject2(FileName As String, [LinkToFile As MsoTriState], [SaveWithDocument As MsoTriState], \
             [Left As Single], [Top As Single], [Width As Single], [Height As Single]) As Shape",
            |call, this| this.media(call, 3),
        )
        .function(
            "AddMediaObject(FileName As String, [Left As Single], [Top As Single], [Width As Single], [Height As Single]) As Shape",
            |call, this| this.media(call, 1),
        )
        .function(
            "AddTable(NumRows As Long, NumColumns As Long, [Left As Single], [Top As Single], [Width As Single], \
             [Height As Single]) As Shape",
            |call, this| this.table(call),
        )
        .function(
            "AddChart2([Style As Long], [Type As XlChartType], [Left As Single], [Top As Single], [Width As Single], \
             [Height As Single], [NewLayout As Boolean]) As Shape",
            |call, this| {
                let (kind, own) = (call.long_or(1, charts::USUAL_KIND)?, area(call, 2, (-1.0, -1.0))?);
                made(&this.0, charts::insert(&this.0, kind, own, call.has(2))?)
            },
        )
        .function(
            "AddChart([Type As XlChartType], [Left As Single], [Top As Single], [Width As Single], [Height As Single]) As Shape",
            |call, this| {
                let (kind, own) = (call.long_or(0, charts::USUAL_KIND)?, area(call, 1, (-1.0, -1.0))?);
                made(&this.0, charts::insert(&this.0, kind, own, call.has(1))?)
            },
        )
        .function(
            "AddOLEObject([Left As Single], [Top As Single], [Width As Single], [Height As Single], [ClassName As String], \
             [FileName As String], [DisplayAsIcon As MsoTriState], [IconFileName As String], [IconIndex As Long], \
             [IconLabel As String], [Link As MsoTriState]) As Shape",
            |call, this| this.object(call),
        )
        .function("AddTitle As Shape", |_, this| this.add_title())
        .function(
            "AddPlaceholder(Type As PpPlaceholderType, [Left As Single], [Top As Single], [Width As Single], \
             [Height As Single]) As Shape",
            |call, this| {
                let (number, has_place) = (call.long(0)?, call.has(1));
                let bounds = if has_place { Some(bounds(call, 1)?) } else { None };
                this.add_placeholder(number, bounds)
            },
        )
        .function("Paste As ShapeRange", |_, this| this.paste(0))
        .function(
            "PasteSpecial([DataType As PpPasteDataType], [DisplayAsIcon As MsoTriState], [IconFileName As String], \
             [IconIndex As Long], [IconLabel As String], [Link As MsoTriState]) As ShapeRange",
            |call, this| this.paste(call.long_or(0, 0)?),
        );
}

impl ShapeRange {
    fn with<T>(&self, work: impl FnOnce(&mut ferroui_presentation::edit::Editor) -> T) -> Outcome<T> {
        self.place.with_selected(&self.ids()?, work)
    }

    fn group(&self) -> Outcome {
        let id = self.with(|editor| editor.group().then(|| editor.selection().single()).flatten())?;
        let id = id.ok_or_else(|| {
            failed("ShapeRange.Group : Invalid request.  Grouping is disabled for the selected shapes.")
        })?;
        Ok(object(&self.place, id))
    }
}

fn add_range(library: &mut Library) {
    library.class::<ShapeRange>("ShapeRange", |class| {
        class
            .function("Item(Index) As Shape", |call, this| {
                let shapes = this.shapes();
                let value = call.plain(0)?;
                let name = |at: usize| shapes[at].get().map(|own| own.name.to_string()).unwrap_or_default();
                let at = crate::place_of_value(&value, "ShapeRange", shapes.len(), name)?;
                Ok(Object::new(shapes[at].clone()).into())
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.shapes.len())))
            .items(|_, this| Ok(listed(this.shapes().into_iter().map(|own| Object::new(own).into()).collect())))
            .function("Group As Shape", |_, this| this.group())
            .function("Regroup As Shape", |_, this| {
                let id = this.with(|editor| editor.regroup().then(|| editor.selection().single()).flatten())?;
                match id {
                    Some(id) => Ok(object(&this.place, id)),
                    None => this.group(),
                }
            })
            .method("Align(AlignCmd As MsoAlignCmd, RelativeTo As MsoTriState)", |call, this| {
                let alignment = match call.long(0)? {
                    0 => Alignment::Left,
                    1 => Alignment::Center,
                    2 => Alignment::Right,
                    3 => Alignment::Top,
                    4 => Alignment::Middle,
                    5 => Alignment::Bottom,
                    _ => return Err(Fault::argument()),
                };
                let to_slide = call.flag(1)?;
                if this.shapes.len() < 2 && !to_slide {
                    return Err(failed("ShapeRange.Align : Invalid request.  You must select at least 2 shapes."));
                }
                this.with(|editor| editor.align_shapes(alignment, to_slide)).map(drop)
            })
            .method("Distribute(DistributeCmd As MsoDistributeCmd, RelativeTo As MsoTriState)", |call, this| {
                let (is_vertical, to_slide) = (call.long(0)? == 1, call.flag(1)?);
                if this.shapes.len() < 3 && !to_slide {
                    return Err(failed("ShapeRange.Distribute : Invalid request.  You must select at least 3 shapes."));
                }
                this.with(|editor| editor.distribute_shapes(is_vertical, to_slide)).map(drop)
            })
            .method("MergeShapes(MergeCmd As MsoMergeCmd, [PrimaryShape As Shape])", |call, this| {
                let how = match call.long(0)? {
                    1 => Merge::Union,
                    2 => Merge::Combine,
                    3 => Merge::Intersect,
                    4 => Merge::Subtract,
                    5 => Merge::Fragment,
                    _ => return Err(Fault::argument()),
                };
                let mut ids = this.ids()?;
                if call.has(1) {
                    let first = call.object(1)?.downcast::<Shape>().ok_or_else(Fault::mismatch)?.id()?;
                    ids.sort_by_key(|id| *id != first);
                }
                let is_done = this.place.with_selected(&ids, |editor| editor.merge_shapes(how))?;
                is_done.then_some(()).ok_or_else(|| failed("ShapeRange.MergeShapes : Invalid request."))
            });
        shapes::add_members(class);
    });
}

pub(crate) fn add(library: &mut Library) {
    add_shapes(library);
    add_range(library);
    library.class::<Placeholders>("Placeholders", |class| {
        common(class);
        class
            .function("Item(Index As Long) As Shape", |call, this| {
                let members = this.members()?;
                let at = place_of(call, 0, "Placeholders", members.len(), |at| members[at].1.clone())?;
                Ok(object(&this.0, members[at].0))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.members()?.len())))
            .function("FindByName(Index) As Shape", |call, this| {
                let members = this.members()?;
                let at = place_of(call, 0, "Placeholders", members.len(), |at| members[at].1.clone())?;
                Ok(object(&this.0, members[at].0))
            })
            .items(|_, this| Ok(listed(this.members()?.iter().map(|own| object(&this.0, own.0)).collect())));
    });
    library.class::<GroupShapes>("GroupShapes", |class| {
        common(class);
        class
            .function("Item(Index) As Shape", |call, this| {
                let members = this.members()?;
                let at = place_of(call, 0, "GroupShapes", members.len(), |at| members[at].1.clone())?;
                Ok(object(&this.0.place, members[at].0))
            })
            .is_default()
            .get("Count As Long", |_, this| Ok(count(this.members()?.len())))
            .function("Range([Index]) As ShapeRange", |call, this| {
                let shapes = chosen(call, 0, "GroupShapes", &this.members()?)?;
                Ok(of_shapes(&this.0.place, shapes).into())
            })
            .items(|_, this| Ok(listed(this.members()?.iter().map(|own| object(&this.0.place, own.0)).collect())));
    });
    library.class::<FreeformBuilder>("FreeformBuilder", |class| {
        common(class);
        class
            .method(
                "AddNodes(SegmentType As MsoSegmentType, EditingType As MsoEditingType, X1 As Single, Y1 As Single, \
                 [X2 As Single], [Y2 As Single], [X3 As Single], [Y3 As Single])",
                |call, this| {
                    let (is_curve, is_corner) = (call.long(0)? == 1, call.long(1)? == 1);
                    let first = pixels(call.number(2)?, call.number(3)?);
                    let segment = match (is_curve, is_corner) {
                        (false, _) => Segment::Line(first),
                        (true, false) => Segment::Smooth(first),
                        (true, true) => {
                            let second = pixels(call.number(4)?, call.number(5)?);
                            Segment::Curve([first, second, pixels(call.number(6)?, call.number(7)?)])
                        }
                    };
                    this.segments.borrow_mut().push(segment);
                    Ok(())
                },
            )
            .function("ConvertToShape As Shape", |_, this| {
                if this.segments.borrow().is_empty() {
                    return Err(failed(
                        "FreeformBuilder.ConvertToShape : Invalid request.  A freeform needs at least two points.",
                    ));
                }
                made(&this.place, Shapes(this.place.clone()).outline(&this.commands())?)
            });
    });
}
