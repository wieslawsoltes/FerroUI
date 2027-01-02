//! New shapes, lines, pictures, controls and charts.

use super::{form_of, new_anchor, parts, place, Area, Shape, Shapes};
use crate::excel::failed;
use crate::sheets::SheetPlace;
use crate::{charts, Excel};
use ferroui_drawingml::geometry::{custom_geometry, PathCommand, PathFill, ShapePath};
use ferroui_drawingml::properties::edit;
use ferroui_drawingml::text::{Autofit, TextWrap, VerticalText};
use ferroui_openxml::Ns;
use ferroui_rendering_contracts::geometry::{Point, Rect};
use ferroui_spreadsheet_core::control::{ControlKind, FormControl};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent, Picture};
use ferroui_spreadsheet_xlsx::DrawingObject;
use ferroui_visualbasic_host::drawing::{image_type, read_file, DrawnObject};
use ferroui_visualbasic_runtime::{Array, Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::cell::RefCell;
use std::sync::Arc;

/// Puts a drawing on a sheet, in front of all others.
pub(crate) fn put(place: &SheetPlace, mut drawing: Drawing, area: Area) -> Outcome<Shape> {
    let digit = place.book.digit_width();
    drawing.anchor = place.read(|_, sheet| new_anchor(sheet, digit, area))?;
    let id = place.excel.write(&place.book, |workbook| workbook.add_drawing(place.id, drawing))?;
    Ok(super::shape(place, id))
}

/// A name for something new: all shapes of a sheet are counted together.
pub(super) fn new_name(place: &SheetPlace, stem: &str) -> Outcome<Arc<str>> {
    place.read(|_, sheet| {
        let is_free = |name: &str| sheet.drawings.iter().all(|own| &*own.name != name);
        let names = (sheet.drawings.len() + 1..).map(|number| format!("{stem} {number}"));
        names.into_iter().find(|name| is_free(name)).unwrap_or_default().into()
    })
}

/// Puts something new on a sheet, with a name that begins with `stem`.
pub(crate) fn put_new(place: &SheetPlace, stem: &str, content: DrawingContent, area: Area) -> Outcome<Shape> {
    let name = new_name(place, stem)?;
    put(place, Drawing::new(name, ferroui_spreadsheet_core::drawing::Anchor::between_cells(Default::default()), content), area)
}

pub(super) fn put_object(place: &SheetPlace, stem: &str, object: DrawingObject, area: Area) -> Outcome<Shape> {
    put_new(place, stem, DrawingContent::Other(Arc::new(object)), area)
}

/// The place that the arguments from `at` on say.
fn area_argument(call: &mut Call<'_>, at: usize) -> Outcome<Area> {
    Ok(Area::new(call.number(at)?, call.number(at + 1)?, call.number(at + 2)?, call.number(at + 3)?))
}

pub(crate) fn put_control(place: &SheetPlace, kind: ControlKind, area: Area) -> Outcome<Shape> {
    let digit = place.book.digit_width();
    let mut control = FormControl::new(kind);
    control.is_horizontal = kind == ControlKind::ScrollBar && area.width > area.height;
    let anchor = place.read(|_, sheet| new_anchor(sheet, digit, area))?;
    let id = place.excel.write(&place.book, |workbook| workbook.insert_control(place.id, control, anchor))?;
    Ok(super::shape(place, id))
}

/// A line between two points.
pub(super) fn put_line(place: &SheetPlace, form: &str, [x1, y1, x2, y2]: [f64; 4]) -> Outcome<Shape> {
    let object = DrawingObject::connector(form, (false, false));
    let stem = match form {
        "bentConnector3" => "Elbow Connector",
        "curvedConnector3" => "Curved Connector",
        _ => "Straight Connector",
    };
    let shape = put_object(place, stem, object, Area::new(x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs()))?;
    parts::set_ends(&shape, (x1, y1), (x2, y2))?;
    Ok(shape)
}

pub(crate) fn put_picture(
    place: &SheetPlace,
    data: Vec<u8>,
    (left, top): (f64, f64),
    (width, height): (Option<f64>, Option<f64>),
) -> Outcome<Shape> {
    let content_type = image_type(&data).ok_or_else(|| failed("The specified file wasn't a picture."))?;
    let (own_width, own_height) = place::image_size(&data).unwrap_or((96.0, 96.0));
    let (width, height) = match (width.filter(|size| *size >= 0.0), height.filter(|size| *size >= 0.0)) {
        (Some(width), Some(height)) => (width, height),
        (Some(width), None) => (width, own_height * width / own_width.max(1.0)),
        (None, Some(height)) => (own_width * height / own_height.max(1.0), height),
        (None, None) => (own_width, own_height),
    };
    let picture = Picture { data: data.into(), content_type: content_type.into(), crop: [0; 4] };
    put_new(place, "Picture", DrawingContent::Picture(picture), Area::new(left, top, width, height))
}

/// A text box with the direction of its text.
pub(crate) fn put_text_box(place: &SheetPlace, direction: i32, area: Area, is_label: bool) -> Outcome<Shape> {
    let vertical = match direction {
        2 => Some(VerticalText::Rotated270),
        3 => Some(VerticalText::Rotated90),
        4 => Some(VerticalText::EastAsian),
        5 => Some(VerticalText::Stacked),
        _ => None,
    };
    let shape = put_object(place, "TextBox", DrawingObject::text_box(""), area)?;
    if is_label {
        // A label has no look of its own, and is as large as its text.
        DrawnObject::change(&shape, &mut |own| {
            own.fill = Some(ferroui_drawingml::fill::Fill::None);
            own.line = None;
        })?;
        shape.change_text(&mut |body| {
            let body = Arc::make_mut(&mut body.properties);
            (body.wrap, body.autofit) = (Some(TextWrap::None), Some(Autofit::Shape));
        })?;
    }
    if vertical.is_some() {
        shape.change_text(&mut |body| Arc::make_mut(&mut body.properties).vertical = vertical)?;
    }
    Ok(shape)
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
    (0..rows).map(|row| Ok(Point::new(number(&list, row)?, number(&list, rows + row)?))).collect()
}

/// A shape with an outline of its own. Its points are on the sheet.
fn put_outline(place: &SheetPlace, commands: Vec<PathCommand>) -> Outcome<Shape> {
    let path = ShapePath { commands, fill: PathFill::Normal, is_stroked: true, is_extrusion_allowed: false };
    let bounds = path.bounds().unwrap_or(Rect::new(0.0, 0.0, 0.0, 0.0));
    let is_closed = path.is_closed();
    let scale = place::EMU_PER_POINT;
    let path = path.map(|point| Point::new((point.x - bounds.x) * scale, (point.y - bounds.y) * scale));
    let form = custom_geometry(&[path], bounds.width * scale, bounds.height * scale);
    let object = DrawingObject::of_shape("rect", "").with_changes(|element| {
        if let Some(own) = element.child_mut(Ns::XDR, "spPr") {
            edit::set_geometry(own, form);
            if !is_closed {
                edit::set_fill(own, Some(&ferroui_drawingml::fill::Fill::None));
            }
        }
    });
    put_object(place, "Freeform", object, Area::new(bounds.x, bounds.y, bounds.width, bounds.height))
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

impl HostObject for FreeformBuilder {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "FreeformBuilder")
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

/// The names of the callouts that `AddCallout` makes, by `MsoCalloutType`.
const CALLOUTS: [&str; 4] = ["borderCallout1", "borderCallout1", "borderCallout2", "borderCallout3"];

pub(super) fn add_to_list(class: &mut ClassBuilder<'_, Shapes>) {
    fn object(shape: Shape) -> Outcome {
        Ok(Object::new(shape).into())
    }
    class
        .function(
            "AddShape(Type As Long, Left As Single, Top As Single, Width As Single, Height As Single) As Shape",
            |call, this| {
                let form = form_of(call.long(0)?)?;
                let area = area_argument(call, 1)?;
                object(put_object(&this.0, form.label(), DrawingObject::of_shape(form.name(), ""), area)?)
            },
        )
        .function(
            "AddTextbox(Orientation As Long, Left As Single, Top As Single, Width As Single, Height As Single) As Shape",
            |call, this| {
                let direction = call.long(0)?;
                let area = area_argument(call, 1)?;
                object(put_text_box(&this.0, direction, area, false)?)
            },
        )
        .function(
            "AddLabel(Orientation As Long, Left As Single, Top As Single, Width As Single, Height As Single) As Shape",
            |call, this| {
                let direction = call.long(0)?;
                let area = area_argument(call, 1)?;
                object(put_text_box(&this.0, direction, area, true)?)
            },
        )
        .function("AddLine(BeginX As Single, BeginY As Single, EndX As Single, EndY As Single) As Shape", |call, this| {
            let ends = [call.number(0)?, call.number(1)?, call.number(2)?, call.number(3)?];
            object(put_line(&this.0, "line", ends)?)
        })
        .function(
            "AddConnector(Type As Long, BeginX As Single, BeginY As Single, EndX As Single, EndY As Single) As Shape",
            |call, this| {
                let form = parts::connector_form(call.long(0)?)?;
                let ends = [call.number(1)?, call.number(2)?, call.number(3)?, call.number(4)?];
                object(put_line(&this.0, form, ends)?)
            },
        )
        .function(
            "AddCallout(Type As Long, Left As Single, Top As Single, Width As Single, Height As Single) As Shape",
            |call, this| {
                let form = usize::try_from(call.long(0)? - 1).ok().and_then(|at| CALLOUTS.get(at));
                let form = *form.ok_or_else(Fault::argument)?;
                let area = area_argument(call, 1)?;
                object(put_object(&this.0, "Line Callout", DrawingObject::of_shape(form, ""), area)?)
            },
        )
        .function(
            "AddTextEffect(PresetTextEffect As Long, Text As String, FontName As String, FontSize As Single, \
             FontBold As Long, FontItalic As Long, Left As Single, Top As Single) As Shape",
            |call, this| {
                let (text, font, size) = (call.string(1)?, call.string(2)?, call.number(3)?);
                let (is_bold, is_italic) = (call.flag(4)?, call.flag(5)?);
                let longest = text.lines().map(|line| line.chars().count()).max().unwrap_or(1).max(1);
                let (width, height) = (longest as f64 * size * 0.6 + 14.4, text.lines().count().max(1) as f64 * size * 1.2 + 7.2);
                let area = Area::new(call.number(6)?, call.number(7)?, width, height);
                let shape = put_text_box(&this.0, 1, area, true)?;
                shape.change_text(&mut |body| {
                    body.set_text(&text);
                    let all = body.all();
                    body.change_characters(all, |own| {
                        own.latin = Some(ferroui_drawingml::text::TextFont::new(&font));
                        own.size = Some((size * 100.0).round() as i32);
                        (own.bold, own.italic) = (Some(is_bold), Some(is_italic));
                    });
                })?;
                object(shape)
            },
        )
        .function("AddPolyline(SafeArrayOfPoints) As Shape", |call, this| {
            let points = points_argument(call)?;
            let mut commands = vec![PathCommand::MoveTo(points[0])];
            commands.extend(points[1..].iter().map(|point| PathCommand::LineTo(*point)));
            close(&mut commands, points[0], points[points.len() - 1]);
            object(put_outline(&this.0, commands)?)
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
            object(put_outline(&this.0, commands)?)
        })
        .function("BuildFreeform(EditingType As Long, X1 As Single, Y1 As Single) As FreeformBuilder", |call, this| {
            let first = Point::new(call.number(1)?, call.number(2)?);
            Ok(Object::new(FreeformBuilder { place: this.0.clone(), first, segments: RefCell::default() }).into())
        })
        .function(
            "AddPicture(FileName As String, LinkToFile As Long, SaveWithDocument As Long, Left As Single, Top As Single, \
             Width As Single, Height As Single) As Shape",
            add_picture,
        )
        .function(
            "AddPicture2(FileName As String, LinkToFile As Long, SaveWithDocument As Long, Left As Single, Top As Single, \
             [Width As Single], [Height As Single], [Compress As Long]) As Shape",
            add_picture,
        )
        .function(
            "AddFormControl(Type As XlFormControl, Left As Long, Top As Long, Width As Long, Height As Long) As Shape",
            |call, this| {
                let kind = super::controls::kind_of(call.long(0)?)?;
                let area = area_argument(call, 1)?;
                object(put_control(&this.0, kind, area)?)
            },
        )
        .function("AddChart2([Style], [XlChartType], [Left], [Top], [Width], [Height], [NewLayout]) As Shape", |call, this| {
            let (style, kind) = (call.long_or(0, -1)?, call.long_or(1, charts::USUAL_KIND)?);
            let area = chart_area(call, 2, &this.0)?;
            object(charts::insert(call.machine, &this.0, kind, Some(style), area)?)
        })
        .function("AddChart([XlChartType], [Left], [Top], [Width], [Height]) As Shape", |call, this| {
            let kind = call.long_or(0, charts::USUAL_KIND)?;
            let area = chart_area(call, 1, &this.0)?;
            object(charts::insert(call.machine, &this.0, kind, None, area)?)
        });
}

fn add_picture(call: &mut Call<'_>, this: &Shapes) -> Outcome {
    let path = call.string(0)?;
    let (left, top) = (call.number(3)?, call.number(4)?);
    let size = (call.number_or(5, -1.0)?, call.number_or(6, -1.0)?);
    let data = read_file(call, &path)?;
    Ok(Object::new(put_picture(&this.0, data, (left, top), (Some(size.0), Some(size.1)))?).into())
}

/// The place of a new chart, which is in the middle of what is seen when nothing is said.
fn chart_area(call: &mut Call<'_>, at: usize, place: &SheetPlace) -> Outcome<Area> {
    let (width, height) = (call.number_or(at + 2, 360.0)?, call.number_or(at + 3, 216.0)?);
    let (left, top) = middle_of(place, (width, height))?;
    Ok(Area::new(call.number_or(at, left)?, call.number_or(at + 1, top)?, width, height))
}

/// Where something of a size is in the middle of what is seen.
pub(crate) fn middle_of(place: &SheetPlace, (width, height): (f64, f64)) -> Outcome<(f64, f64)> {
    let (digit, seen) = (place.book.digit_width(), place.book.visible_cells());
    place.read(|_, sheet| {
        seen.map_or((100.0, 50.0), |cells| {
            use crate::range::{column_points, row_points};
            let middle = |from: f64, to: f64, size: f64| ((from + to - size) / 2.0).max(from);
            let (x, y) = (column_points(sheet, digit, 0, cells.start.column), row_points(sheet, 0, cells.start.row));
            let right = x + column_points(sheet, digit, cells.start.column, cells.end.column + 1);
            let bottom = y + row_points(sheet, cells.start.row, cells.end.row + 1);
            (middle(x, right, width), middle(y, bottom, height))
        })
    })
}

pub(super) fn add(library: &mut Library) {
    library.class::<FreeformBuilder>("FreeformBuilder", |class| {
        fn excel(this: &FreeformBuilder) -> &Excel {
            &this.place.excel
        }
        crate::common(class, excel, |this| this.place.object());
        class
            .method(
                "AddNodes(SegmentType As Long, EditingType As Long, X1 As Single, Y1 As Single, [X2 As Single], \
                 [Y2 As Single], [X3 As Single], [Y3 As Single])",
                |call, this| {
                    let (is_curve, is_corner) = (call.long(0)? == 1, call.long(1)? == 1);
                    let first = Point::new(call.number(2)?, call.number(3)?);
                    let segment = match (is_curve, is_corner) {
                        (false, _) => Segment::Line(first),
                        (true, false) => Segment::Smooth(first),
                        (true, true) => {
                            let second = Point::new(call.number(4)?, call.number(5)?);
                            Segment::Curve([first, second, Point::new(call.number(6)?, call.number(7)?)])
                        }
                    };
                    this.segments.borrow_mut().push(segment);
                    Ok(())
                },
            )
            .function("ConvertToShape As Shape", |_, this| {
                if this.segments.borrow().is_empty() {
                    return Err(failed("A freeform needs at least two points."));
                }
                Ok(Object::new(put_outline(&this.place, this.commands())?).into())
            });
    });
}

/// What a paste puts on a sheet: the copied drawings, with their first corner at a place.
pub(crate) fn paste(place: &SheetPlace, at: (f64, f64)) -> Outcome<bool> {
    let Some(copied) = place.excel.0.drawings.borrow().clone() else { return Ok(false) };
    let Some(around) = copied.iter().map(|own| own.1).reduce(Area::union) else { return Ok(false) };
    let mut made = Vec::new();
    for (drawing, area) in copied.iter() {
        let area = Area { left: area.left - around.left + at.0, top: area.top - around.top + at.1, ..*area };
        let is_free = place.read(|_, sheet| sheet.drawings.iter().all(|own| own.name != drawing.name))?;
        let mut drawing = drawing.clone();
        if !is_free {
            let stem = drawing.name.trim_end_matches(|sign: char| sign.is_ascii_digit()).trim_end().to_owned();
            drawing.name = new_name(place, &stem)?;
        }
        made.push(put(place, drawing, area)?.id()?);
    }
    place.book.select_drawings(&made);
    Ok(true)
}
