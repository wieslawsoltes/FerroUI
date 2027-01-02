//! `Shape`, and what one shape and several have alike.

use crate::drawn::Several;
use crate::place::SheetPlace;
use crate::powerpoint::{failed, only_for};
use crate::{
    animation, charts, common, count, details, diagrams, flag, host_object, links, looks, parts, range, slides, tables,
    text, Member, PowerPoint, EMU_PER_POINT, MIXED,
};
use ferroui_drawingml::color::{SchemeColor, SchemeSlot};
use ferroui_drawingml::geometry::PresetShape;
use ferroui_drawingml::properties::{Geometry, ShapeStyle, StyleEffect};
use ferroui_drawingml::transform::Transform2D;
use ferroui_geometry::Point;
use ferroui_openxml::units::pixels_to_emu;
use ferroui_presentation::edit::{Order, Selection, TextPlace};
use ferroui_presentation::model::{Shape as Drawing, ShapeContent, ShapeLock};
use ferroui_visualbasic_host::drawing::{
    preset_of_shape, shape_of_preset, DrawnObject, FillFormat, GlowFormat, LineFormat, ReflectionFormat, ShadowFormat,
    ShapeNodes, SoftEdgeFormat, TextFrame2,
};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// What a shape is: one on the sheet or in a group, a cell of a table, or the background.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ShapeOf {
    Shape(u32),
    /// The table, the row and the column.
    Cell(u32, usize, usize),
    Background,
}

/// `Shape`
#[derive(Clone)]
pub(crate) struct Shape {
    pub place: SheetPlace,
    pub of: ShapeOf,
}
host_object!(Shape, "Shape", |this, other| this.of == other.of && this.place.is(&other.place));

impl Member for Shape {
    fn app(&self) -> &PowerPoint {
        self.place.app()
    }

    fn parent(&self) -> Object {
        slides::sheet_object(&self.place)
    }
}

fn gone() -> Fault {
    failed("Shape (unknown member) : Object does not exist.")
}

/// A place in points, as macros have it.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Area {
    pub left: f64,
    pub top: f64,
    pub width: f64,
    pub height: f64,
}

impl Area {
    pub fn to_emu(self) -> ferroui_drawingml::transform::EmuRect {
        let Self { left, top, width, height } = self;
        ferroui_drawingml::transform::EmuRect::new(
            crate::emu(left),
            crate::emu(top),
            crate::emu(width.max(0.0)),
            crate::emu(height.max(0.0)),
        )
    }
}

impl Shape {
    pub fn new(place: &SheetPlace, id: u32) -> Self {
        Self { place: place.clone(), of: ShapeOf::Shape(id) }
    }

    /// The number of the shape, or of the table that it is a cell of.
    pub fn id(&self) -> Outcome<u32> {
        match self.of {
            ShapeOf::Shape(id) | ShapeOf::Cell(id, ..) => Ok(id),
            ShapeOf::Background => Err(only_for("a shape")),
        }
    }

    /// The shape as it is in the document; of a cell it is that of the table.
    pub fn get(&self) -> Outcome<Arc<Drawing>> {
        let id = self.id()?;
        self.place.get()?.shape(id).cloned().ok_or_else(gone)
    }

    pub fn change_shape<T>(&self, change: impl FnOnce(&mut Drawing) -> T) -> Outcome<T> {
        let id = self.id()?;
        self.place.change(|sheet| sheet.change_shape(id, change))?.ok_or_else(gone)
    }

    /// Runs commands of the editor with this shape selected.
    pub fn edit<T>(&self, work: impl FnOnce(&mut ferroui_presentation::edit::Editor) -> T) -> Outcome<T> {
        let id = self.get()?.id;
        self.place.with_selected(&[id], work)
    }

    pub fn text_place(&self) -> Outcome<TextPlace> {
        match self.of {
            ShapeOf::Shape(shape) => Ok(TextPlace { shape, cell: None }),
            ShapeOf::Cell(shape, row, column) => Ok(TextPlace { shape, cell: Some((row, column)) }),
            ShapeOf::Background => Err(only_for("a shape that can have a text")),
        }
    }

    /// Where the shape is on the sheet, also when it is in a group.
    pub fn frame(&self) -> Outcome<Transform2D> {
        let (id, context) = (self.id()?, self.place.context()?);
        if let ShapeOf::Cell(_, row, column) = self.of {
            return tables::cell_frame(self, row, column);
        }
        let path = context.sheet.path(id);
        let (own, groups) = path.split_last().ok_or_else(gone)?;
        let mut place = context.transform(own).unwrap_or_default();
        if matches!(own.content, ShapeContent::Table(_)) {
            // The rows are as high as their texts need.
            let size = self.laid(|laid| laid.size())?;
            (place.bounds.width, place.bounds.height) = (pixels_to_emu(size.width), pixels_to_emu(size.height));
        }
        for group in groups.iter().rev() {
            place = place.out_of_group(&context.transform(group).unwrap_or_default());
        }
        Ok(place)
    }

    /// What of the shape is known only when the sheet is laid out.
    pub fn laid<T>(&self, read: impl FnOnce(&ferroui_presentation::render::LaidShape) -> T) -> Outcome<T> {
        let (id, place) = (self.id()?, self.place.clone());
        self.place.deck.editor(|editor| {
            let sheet = editor.laid_at(place.find(editor.document())?).ok_or_else(gone)?;
            Ok(read(sheet.shape(id).ok_or_else(gone)?))
        })?
    }

    pub fn set_frame(&self, new: Transform2D) -> Outcome<()> {
        let (ShapeOf::Shape(id), old) = (self.of, self.frame()?) else { return Err(only_for("a shape")) };
        if old == new {
            return Ok(());
        }
        let is_member = self.place.get()?.path(id).len() > 1;
        self.edit(|editor| {
            let mut place = new;
            if is_member {
                // In a group, the place is that in the coordinates of the group.
                let laid = editor.laid();
                let Some(laid) = laid.shape(id) else { return };
                let Some(back) = laid.around().try_invert() else { return };
                let center = new.bounds.to_pixels().center() * back;
                place = laid.transform;
                let (width, height) = (new.bounds.width, new.bounds.height);
                place.bounds = ferroui_drawingml::transform::EmuRect::new(
                    pixels_to_emu(center.x) - width / 2,
                    pixels_to_emu(center.y) - height / 2,
                    width,
                    height,
                );
                let turned = new.rotation_degrees() - old.rotation_degrees();
                let is_mirrored =
                    place.flips_horizontally ^ place.flips_vertically ^ old.flips_horizontally ^ old.flips_vertically;
                place.set_rotation_degrees(place.rotation_degrees() + if is_mirrored { -turned } else { turned });
                place.flips_horizontally ^= new.flips_horizontally ^ old.flips_horizontally;
                place.flips_vertically ^= new.flips_vertically ^ old.flips_vertically;
            }
            editor.set_transform("Macro", id, place);
        })
    }

    pub fn area(&self) -> Outcome<Area> {
        let bounds = self.frame()?.bounds;
        let of = |emu: i64| emu as f64 / EMU_PER_POINT;
        Ok(Area { left: of(bounds.x), top: of(bounds.y), width: of(bounds.width), height: of(bounds.height) })
    }

    pub fn set_area(&self, area: Area) -> Outcome<()> {
        if let (ShapeOf::Shape(_), ShapeContent::Table(_)) = (self.of, &self.get()?.content) {
            return tables::set_area(self, area);
        }
        let mut frame = self.frame()?;
        frame.bounds = area.to_emu();
        self.set_frame(frame)
    }

    pub fn has_text(&self) -> Outcome<bool> {
        Ok(match self.of {
            ShapeOf::Shape(_) => self.get()?.can_have_text(),
            ShapeOf::Cell(..) => true,
            ShapeOf::Background => false,
        })
    }

    pub fn is_connector(&self) -> Outcome<bool> {
        Ok(self.get()?.content == ShapeContent::Connector)
    }

    /// The form, where the shape has one; also that of its layout.
    pub fn form(&self) -> Outcome<Option<Geometry>> {
        let (shape, context) = (self.get()?, self.place.context()?);
        Ok(context.geometry(&shape))
    }

    /// `MsoShapeType`
    pub fn kind(&self) -> Outcome<i32> {
        let shape = self.get()?;
        if matches!(self.of, ShapeOf::Shape(_)) && shape.placeholder.is_some() {
            return Ok(14);
        }
        Ok(match &shape.content {
            _ if shape.media().is_some() => 16,
            ShapeContent::Shape => match &shape.properties.geometry {
                _ if matches!(self.of, ShapeOf::Cell(..)) => 1,
                _ if shape.is_text_box() => 17,
                Some(Geometry::Custom(_)) => 5,
                _ => 1,
            },
            ShapeContent::Connector => match &shape.properties.geometry {
                Some(Geometry::Preset(form)) if form.shape.name() == "line" => 9,
                _ => 1,
            },
            ShapeContent::Picture(_) => 13,
            ShapeContent::Group(_) => 6,
            ShapeContent::Table(_) => 19,
            ShapeContent::Chart { .. } => 3,
            ShapeContent::Diagram(_) => 24,
            ShapeContent::Object { .. } => match shape.object(&*self.place.get()?) {
                Some(object) if object.link.is_some() => 10,
                _ => 7,
            },
            ShapeContent::Graphic { .. } | ShapeContent::Other(_) => MIXED,
        })
    }

    fn keeps_ratio(&self) -> Outcome<bool> {
        Ok(self.get()?.is_locked(ShapeLock::ChangeAspect))
    }
}

/// What stands for one shape or for several.
pub(crate) trait ShapeLike: Member {
    fn sheet(&self) -> &SheetPlace;
    fn members(&self) -> Vec<ShapeOf>;

    fn shapes(&self) -> Vec<Shape> {
        self.members().into_iter().map(|of| Shape { place: self.sheet().clone(), of }).collect()
    }

    fn first(&self) -> Outcome<Shape> {
        let of = self.members().into_iter().next().ok_or_else(|| failed("The specified collection has no members."))?;
        Ok(Shape { place: self.sheet().clone(), of })
    }

    fn ids(&self) -> Outcome<Vec<u32>> {
        self.shapes().iter().map(Shape::id).collect()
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

/// The object for a part of the look: of one shape, or the same change for several.
pub(crate) fn drawn<T: ShapeLike>(this: &T) -> Outcome<Rc<dyn DrawnObject>> {
    let mut shapes = this.shapes();
    Ok(match shapes.len() {
        0 => return Err(failed("The specified collection has no members.")),
        1 => Rc::new(shapes.remove(0)),
        _ => Rc::new(Several { place: this.sheet().clone(), shapes }),
    })
}

/// The value of a property of all shapes, or the sign that they differ.
fn all<T: ShapeLike>(this: &T, read: impl Fn(&Shape) -> Outcome<i32>) -> Outcome {
    let values = this.shapes().iter().map(read).collect::<Outcome<Vec<_>>>()?;
    let first = values.first().copied().unwrap_or(MIXED);
    Ok(Value::Long(if values.iter().all(|value| *value == first) { first } else { MIXED }))
}

fn is<T: ShapeLike>(this: &T, read: impl Fn(&Shape) -> Outcome<bool>) -> Outcome {
    all(this, |shape| Ok(if read(shape)? { -1 } else { 0 }))
}

fn each<T: ShapeLike>(this: &T, work: impl FnMut(Shape) -> Outcome<()>) -> Outcome<()> {
    this.shapes().into_iter().try_for_each(work)
}

/// The form of a shape for a number of `MsoAutoShapeType`.
pub(crate) fn form_of(number: i32) -> Outcome<PresetShape> {
    preset_of_shape(number).and_then(PresetShape::from_name).ok_or_else(Fault::argument)
}

/// The styles of shapes by the numbers of `MsoShapeStyleIndex`: rows of seven colors, and for lines
/// from 10001 on.
fn style_of(number: i32) -> Option<ShapeStyle> {
    let colors =
        || std::iter::once(SchemeSlot::Dark1).chain(SchemeSlot::ALL[4..10].iter().copied()).map(SchemeColor::Slot);
    if let Ok(line) = usize::try_from(number - 10_001) {
        let weight = u32::try_from(line / 7).ok().filter(|row| *row < 3)? + 1;
        return Some(ShapeStyle::of_line(weight, colors().nth(line % 7)?));
    }
    let index = usize::try_from(number - 1).ok()?;
    let effects = [
        StyleEffect::ColoredOutline,
        StyleEffect::ColoredFill,
        StyleEffect::LightOutline,
        StyleEffect::Subtle,
        StyleEffect::Moderate,
        StyleEffect::Intense,
    ];
    Some(ShapeStyle::of_gallery(*effects.get(index / 7)?, colors().nth(index % 7)?))
}

fn number_of_style(shape: &Shape) -> Outcome<i32> {
    let own = shape.get()?.style.clone();
    let Some(own) = own else { return Ok(MIXED) };
    Ok((1..=42).chain(10_001..=10_021).find(|number| style_of(*number).as_ref() == Some(&*own)).unwrap_or(MIXED))
}

fn resize<T: ShapeLike>(this: &T, change: impl Fn(&mut Area)) -> Outcome<()> {
    each(this, |shape| {
        let (mut area, keeps) = (shape.area()?, shape.keeps_ratio()?);
        let old = area;
        change(&mut area);
        if area.width < 0.0 || area.height < 0.0 {
            return Err(failed("The specified value is out of range."));
        }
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
            true => {
                let id = shape.id()?;
                let size = shape.edit(|editor| editor.picture_size(id))?;
                let (width, height) = size.ok_or_else(|| {
                    failed("The RelativeToOriginalSize argument applies only to a picture or an OLE object.")
                })?;
                (width as f64 / EMU_PER_POINT, height as f64 / EMU_PER_POINT)
            }
            false => (area.width, area.height),
        };
        // msoScaleFromTopLeft 0, msoScaleFromMiddle 1, msoScaleFromBottomRight 2
        let share = f64::from(from.clamp(0, 2)) / 2.0;
        let (width, height) = if is_width { (size.0 * factor, area.height) } else { (area.width, size.1 * factor) };
        area.left += (area.width - width) * share;
        area.top += (area.height - height) * share;
        (area.width, area.height) = (width, height);
        shape.set_area(area)
    })
}

fn turn<T: ShapeLike>(this: &T, degrees: impl Fn(f64) -> f64) -> Outcome<()> {
    each(this, |shape| {
        let mut frame = shape.frame()?;
        frame.set_rotation_degrees(degrees(frame.rotation_degrees()).rem_euclid(360.0));
        shape.set_frame(frame)
    })
}

/// Copies shapes for `Paste`.
pub(crate) fn copy<T: ShapeLike>(this: &T) -> Outcome<()> {
    let ids = this.ids()?;
    let clip = this.sheet().with_selected(&ids, |editor| editor.copy())?;
    *this.app().0.clip.borrow_mut() = clip.map(Rc::new);
    Ok(())
}

fn delete<T: ShapeLike>(this: &T) -> Outcome<()> {
    let ids = this.ids()?;
    let is_known = |id: &u32| this.sheet().get().is_ok_and(|sheet| sheet.shape(*id).is_some());
    if !ids.iter().all(is_known) {
        return Err(gone());
    }
    this.sheet().with_selected(&ids, |editor| editor.delete_shapes()).map(drop)
}

/// The names of the shapes of a sheet with their numbers.
pub(crate) fn names(place: &SheetPlace) -> Outcome<Vec<(u32, String)>> {
    Ok(place.get()?.shapes.iter().map(|shape| (shape.id, shape.name.to_string())).collect())
}

/// The members that one shape and several have.
pub(crate) fn add_members<T: ShapeLike>(class: &mut ClassBuilder<'_, T>) {
    common(class);
    add_place(class);
    add_state(class);
    add_work(class);
    add_parts(class);
}

fn add_place<T: ShapeLike>(class: &mut ClassBuilder<'_, T>) {
    fn single(value: f64) -> Value {
        Value::Single(value as f32)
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
            turn(this, |old| old + by)
        })
        .get("Rotation As Single", |_, this| Ok(single(this.first()?.frame()?.rotation_degrees().rem_euclid(360.0))))
        .set("Rotation(Value As Single)", |call, this| {
            let degrees = call.number(0)?;
            turn(this, |_| degrees)
        })
        .method(
            "ScaleWidth(Factor As Single, RelativeToOriginalSize As MsoTriState, [fScale As MsoScaleFrom])",
            |call, this| scale(call, this, true),
        )
        .method(
            "ScaleHeight(Factor As Single, RelativeToOriginalSize As MsoTriState, [fScale As MsoScaleFrom])",
            |call, this| scale(call, this, false),
        )
        .method("Flip(FlipCmd As MsoFlipCmd)", |call, this| {
            let is_vertical = call.long(0)? == 1;
            each(this, |shape| {
                let mut frame = shape.frame()?;
                match is_vertical {
                    true => frame.flips_vertically ^= true,
                    false => frame.flips_horizontally ^= true,
                }
                frame.set_rotation_degrees(-frame.rotation_degrees());
                shape.set_frame(frame)
            })
        })
        .get("HorizontalFlip As MsoTriState", |_, this| is(this, |shape| Ok(shape.frame()?.flips_horizontally)))
        .get("VerticalFlip As MsoTriState", |_, this| is(this, |shape| Ok(shape.frame()?.flips_vertically)))
        .get("LockAspectRatio As MsoTriState", |_, this| is(this, Shape::keeps_ratio))
        .set("LockAspectRatio(Value As MsoTriState)", |call, this| {
            for shape in this.shapes() {
                let keeps = flag(call, 0, || shape.keeps_ratio())?;
                shape.change_shape(|own| own.set_lock(ShapeLock::ChangeAspect, keeps))?;
            }
            Ok(())
        })
        .get("ZOrderPosition As Long", |_, this| {
            let (id, sheet) = (this.first()?.id()?, this.sheet().get()?);
            // The shapes of a group are counted with the others.
            let (mut at, mut number) = (0, 0);
            sheet.visit(&mut |shape| {
                number += 1;
                if shape.id == id {
                    at = number;
                }
            });
            Ok(Value::Long(at))
        })
        .method("ZOrder(ZOrderCmd As MsoZOrderCmd)", |call, this| {
            let order = match call.long(0)? {
                0 => Order::ToFront,
                1 => Order::ToBack,
                2 => Order::Forward,
                3 => Order::Backward,
                _ => return Err(Fault::argument()),
            };
            let ids = this.ids()?;
            this.sheet().with_selected(&ids, |editor| editor.order_shapes(order)).map(drop)
        });
}

fn add_state<T: ShapeLike>(class: &mut ClassBuilder<'_, T>) {
    class
        .get("Name As String", |_, this| Ok(Value::text(&*this.first()?.get()?.name)))
        .set("Name(Value As String)", |call, this| {
            let (name, shape) = (call.string(0)?, this.first()?);
            let id = shape.id()?;
            if names(&shape.place)?.iter().any(|own| own.0 != id && own.1 == name) {
                return Err(failed("Shape.Name : Permission denied."));
            }
            shape.change_shape(|own| own.name = name.as_str().into())
        })
        .get("Id As Long", |_, this| Ok(Value::Long(this.first()?.id()? as i32)))
        .get("Type As MsoShapeType", |_, this| all(this, Shape::kind))
        .get("Visible As MsoTriState", |_, this| is(this, |shape| Ok(!shape.get()?.is_hidden)))
        .set("Visible(Value As MsoTriState)", |call, this| {
            for shape in this.shapes() {
                let is_visible = flag(call, 0, || Ok(!shape.get()?.is_hidden))?;
                shape.change_shape(|own| own.is_hidden = !is_visible)?;
            }
            Ok(())
        })
        .get("AlternativeText As String", |_, this| {
            Ok(Value::text(this.first()?.get()?.description.as_deref().unwrap_or_default()))
        })
        .set("AlternativeText(Value As String)", |call, this| {
            let text = call.string(0)?;
            each(this, |shape| {
                shape.change_shape(|own| own.description = (!text.is_empty()).then(|| text.as_str().into()))
            })
        })
        .get("Title As String", |_, this| Ok(Value::text(this.first()?.get()?.title.as_deref().unwrap_or_default())))
        .set("Title(Value As String)", |call, this| {
            let text = call.string(0)?;
            each(this, |shape| shape.change_shape(|own| own.title = (!text.is_empty()).then(|| text.as_str().into())))
        })
        .get("Decorative As MsoTriState", |_, this| is(this, |shape| Ok(shape.get()?.is_decorative())))
        .set("Decorative(Value As MsoTriState)", |call, this| {
            for shape in this.shapes() {
                let is_it = flag(call, 0, || Ok(shape.get()?.is_decorative()))?;
                shape.change_shape(|own| own.set_decorative(is_it))?;
            }
            Ok(())
        })
        .get("AutoShapeType As MsoAutoShapeType", |_, this| {
            all(this, |shape| {
                Ok(match shape.form()? {
                    _ if !matches!(shape.get()?.content, ShapeContent::Shape | ShapeContent::Picture(_)) => MIXED,
                    Some(Geometry::Preset(form)) => shape_of_preset(form.shape.name()),
                    // msoShapeNotPrimitive
                    Some(Geometry::Custom(_)) => 138,
                    None => 1,
                })
            })
        })
        .set("AutoShapeType(Value As MsoAutoShapeType)", |call, this| {
            let form = form_of(call.long(0)?)?;
            each(this, |shape| {
                let can_change = matches!(shape.get()?.content, ShapeContent::Shape | ShapeContent::Picture(_));
                if !can_change {
                    return Err(only_for("an AutoShape"));
                }
                shape.change_shape(|own| own.properties_mut().geometry = Some(Geometry::preset(form)))
            })
        })
        .get("ShapeStyle As MsoShapeStyleIndex", |_, this| all(this, number_of_style))
        .set("ShapeStyle(Value As MsoShapeStyleIndex)", |call, this| {
            let number = call.long(0)?;
            let (ids, style) = (this.ids()?, style_of(number).ok_or_else(Fault::argument)?);
            let line = if number > 10_000 {
                style.clone()
            } else {
                ShapeStyle::of_line(1, SchemeColor::Slot(SchemeSlot::Accent1))
            };
            this.sheet().with_selected(&ids, |editor| editor.set_style(&style, &line)).map(drop)
        })
        .get("BlackWhiteMode As MsoBlackWhiteMode", |_, this| all(this, looks::tones))
        .set("BlackWhiteMode(Value As MsoBlackWhiteMode)", |call, this| {
            let mode = call.long(0)?;
            each(this, |shape| looks::set_tones(&shape, mode))
        })
        .get("HasTextFrame As MsoTriState", |_, this| is(this, Shape::has_text))
        .get("HasTable As MsoTriState", |_, this| {
            is(this, |shape| Ok(matches!(shape.get()?.content, ShapeContent::Table(_))))
        })
        .get("HasChart As MsoTriState", |_, this| {
            is(this, |shape| Ok(matches!(shape.get()?.content, ShapeContent::Chart { .. })))
        })
        .get("HasSmartArt As MsoTriState", |_, this| {
            is(this, |shape| Ok(matches!(shape.get()?.content, ShapeContent::Diagram(_))))
        })
        .get("SmartArt As SmartArt", |_, this| Ok(diagrams::object(&this.first()?)?.into()))
        .method("ConvertTextToSmartArt(Layout As SmartArtLayout)", |call, this| {
            diagrams::from_text(&this.first()?, &call.object(0)?)
        })
        .get("Nodes As ShapeNodes", |_, this| {
            let shape = this.first()?;
            // What is no freeform says so.
            shape.outline()?;
            Ok(Object::new(ShapeNodes(Rc::new(shape))).into())
        })
        .get("Vertices", |_, this| ShapeNodes(Rc::new(this.first()?)).vertices())
        .get("Connector As MsoTriState", |_, this| is(this, Shape::is_connector))
        .get("ConnectionSiteCount As Long", |_, this| Ok(count(parts::sites(&this.first()?)?.len())))
        .get("MediaType As PpMediaType", |_, this| {
            let media = this.first()?.get()?.media().ok_or_else(|| only_for("a media object"))?;
            Ok(Value::Long(if media.is_video { 3 } else { 2 }))
        })
        .get("Child As MsoTriState", |_, this| is(this, |shape| Ok(shape.place.get()?.path(shape.id()?).len() > 1)))
        .get("ParentGroup As Shape", |_, this| {
            let (shape, sheet) = (this.first()?, this.sheet().get()?);
            let path = sheet.path(shape.id()?);
            if path.len() < 2 {
                return Err(only_for("a shape in a group"));
            }
            Ok(Object::new(Shape::new(&shape.place, path[0].id)).into())
        });
}

fn add_work<T: ShapeLike>(class: &mut ClassBuilder<'_, T>) {
    class
        .method("Delete", |_, this| delete(this))
        .method("Copy", |_, this| copy(this))
        .method("Cut", |_, this| {
            copy(this)?;
            delete(this)
        })
        .function("Duplicate As ShapeRange", |_, this| {
            let (ids, place) = (this.ids()?, this.sheet());
            let copies = place.with_selected(&ids, |editor| {
                let is_done = editor.duplicate();
                is_done.then(|| editor.selection().shapes.clone())
            })?;
            let copies = copies.ok_or_else(|| failed("The shape cannot be duplicated."))?;
            Ok(range::of_shapes(place, copies.into_iter().map(ShapeOf::Shape).collect()).into())
        })
        .method("Select([Replace As MsoTriState])", |call, this| {
            let (mut ids, place, replaces) = (this.ids()?, this.sheet(), call.flag_or(0, true)?);
            place.deck.editor(|editor| {
                let view = place.find(editor.document())?;
                if editor.view() != view {
                    return Err(failed("Shape.Select : Invalid request.  To select a shape, its view must be active."));
                }
                if !replaces {
                    let old =
                        editor.selection().shapes.iter().copied().filter(|old| !ids.contains(old)).collect::<Vec<_>>();
                    ids.splice(0..0, old);
                }
                editor.select(Selection::shapes(ids));
                Ok(())
            })?
        })
        .method("PickUp", |_, this| {
            let properties = this.first()?.properties()?;
            *this.app().0.picked.borrow_mut() = Some(properties);
            Ok(())
        })
        .method("Apply", |_, this| {
            let known = this.app().0.picked.borrow().clone();
            let (properties, style) =
                known.ok_or_else(|| failed("Shape.Apply : Invalid request.  Nothing was picked up."))?;
            each(this, |shape| {
                if let Some(style) = &style {
                    shape.change_shape(|own| own.style = Some(Arc::new(style.clone())))?;
                }
                DrawnObject::change(&shape, &mut |own| {
                    (own.fill, own.line) = (properties.fill.clone(), properties.line.clone());
                    own.effects = properties.effects.clone();
                })
            })
        })
        .method("PickupAnimation", |_, this| {
            let ids = this.ids()?;
            let effects = this.sheet().with_selected(&ids[..1.min(ids.len())], |editor| editor.copy_effects())?;
            *this.app().0.picked_effects.borrow_mut() = effects;
            Ok(())
        })
        .method("ApplyAnimation", |_, this| {
            let (ids, effects) = (this.ids()?, this.app().0.picked_effects.borrow());
            let effects = effects.as_ref().ok_or_else(|| failed("Shape.ApplyAnimation : Invalid request."))?;
            this.sheet().with_selected(&ids, |editor| editor.paste_effects(effects)).map(drop)
        })
        .method("SetShapesDefaultProperties", |_, this| this.first()?.edit(|editor| editor.set_as_default()).map(drop))
        .method("RerouteConnections", |_, this| {
            let ids = this.ids()?;
            this.sheet().with_selected(&ids, |editor| editor.reroute_connectors()).map(drop)
        })
        .function("Ungroup As ShapeRange", |_, this| {
            let (ids, place) = (this.ids()?, this.sheet());
            let parts =
                place.with_selected(&ids, |editor| editor.ungroup().then(|| editor.selection().shapes.clone()))?;
            let parts = parts.ok_or_else(|| only_for("a group"))?;
            Ok(range::of_shapes(place, parts.into_iter().map(ShapeOf::Shape).collect()).into())
        })
        .method(
            "Export(PathName As String, Filter As PpShapeFormatType, [ScaleWidth As Long], [ScaleHeight As Long], \
             [ExportMode As PpExportMode])",
            |call, this| parts::export(call, &this.first()?),
        );
}

fn add_parts<T: ShapeLike>(class: &mut ClassBuilder<'_, T>) {
    class
        .get("Fill As FillFormat", |_, this| Ok(Object::new(FillFormat(drawn(this)?)).into()))
        .get("Line As LineFormat", |_, this| Ok(Object::new(LineFormat(drawn(this)?)).into()))
        .get("Shadow As ShadowFormat", |_, this| Ok(Object::new(ShadowFormat(drawn(this)?)).into()))
        .get("Glow As Object", |_, this| Ok(Object::new(GlowFormat(drawn(this)?)).into()))
        .get("SoftEdge As Object", |_, this| Ok(Object::new(SoftEdgeFormat(drawn(this)?)).into()))
        .get("Reflection As Object", |_, this| Ok(Object::new(ReflectionFormat(drawn(this)?)).into()))
        .get("ThreeD As ThreeDFormat", |_, this| Ok(looks::three_d(&this.first()?).into()))
        .get("TextFrame2 As TextFrame2", |_, this| Ok(Object::new(TextFrame2(drawn(this)?)).into()))
        .get("TextFrame As TextFrame", |_, this| {
            let shape = this.first()?;
            if !shape.has_text()? {
                return Err(only_for("a shape that can have a text"));
            }
            Ok(text::frame(&shape).into())
        })
        .get("TextEffect As TextEffectFormat", |_, this| Ok(text::effect(&this.first()?).into()))
        .get("Table As Table", |_, this| Ok(tables::object(&this.first()?)?.into()))
        .get("Chart As Chart", |_, this| Ok(charts::object(&this.first()?)?.into()))
        .get("Adjustments As Adjustments", |_, this| Ok(parts::adjustments(&this.first()?).into()))
        .get("PictureFormat As PictureFormat", |_, this| Ok(parts::picture(&this.first()?)?.into()))
        .get("MediaFormat As MediaFormat", |_, this| Ok(parts::media(&this.first()?)?.into()))
        .get("ConnectorFormat As ConnectorFormat", |_, this| Ok(parts::connector(&this.first()?)?.into()))
        .get("PlaceholderFormat As PlaceholderFormat", |_, this| Ok(parts::placeholder(&this.first()?)?.into()))
        .get("OLEFormat As OLEFormat", |_, this| Ok(parts::object_format(&this.first()?)?.into()))
        .get("ActionSettings As ActionSettings", |_, this| {
            Ok(links::actions(links::LinkOf::Shape(this.first()?)).into())
        })
        .get("AnimationSettings As AnimationSettings", |_, this| Ok(animation::settings(&this.first()?).into()))
        .get("Tags As Tags", |_, this| {
            let shape = this.first()?;
            let of = details::TagsOf::Shape(shape.place.key.clone(), shape.id()?);
            Ok(details::tags(&shape.place.deck, of).into())
        })
        .get("GroupItems As GroupShapes", |_, this| Ok(range::group_items(&this.first()?)?.into()));
}

/// The sites of a shape where connectors can hold on, in points on the sheet.
pub(crate) fn to_points(point: Point) -> (f64, f64) {
    (point.x * 0.75, point.y * 0.75)
}

pub(crate) fn add(library: &mut Library) {
    ferroui_visualbasic_host::drawing::add_shape_classes(library);
    library.class::<Shape>("Shape", add_members);
}
