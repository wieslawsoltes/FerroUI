//! The objects that came before `Shapes`: `Buttons`, `CheckBoxes`, `Pictures` and the like. Recorded
//! macros still use them, and they are what `Selection` is when a drawing is selected.

use super::controls::{self, HasControl};
use super::{action_text, ids_of, insert, text, Area, Shape, ShapeLike, ShapeOf, ShapeRange};
use crate::excel::failed;
use crate::format::{self, Font, Interior};
use crate::range::{characters_of, CharacterSource};
use crate::sheets::{SheetObject, SheetPlace};
use crate::{charts, listed, Book, Excel};
use ferroui_drawingml::text::{TextAlignment, TextAnchor};
use ferroui_spreadsheet_core::control::ControlKind;
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_core::SheetId;
use ferroui_spreadsheet_xlsx::{shapes as markup, DrawingObject};
use ferroui_visualbasic_host::drawing::{read_file, DrawnObject};
use ferroui_visualbasic_runtime::{Call, ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;
use std::sync::Arc;

/// What a collection has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Kind {
    Control(ControlKind),
    Picture,
    TextBox,
    Form(&'static str),
    Line,
    /// Shapes with other forms.
    Drawing,
    Group,
    Chart,
    All,
}

/// The names of the collections and of what is in them. A shape is the first that it fits.
const KINDS: [(&str, &str, Kind); 17] = [
    ("ChartObjects", "ChartObject", Kind::Chart),
    ("Buttons", "Button", Kind::Control(ControlKind::Button)),
    ("CheckBoxes", "CheckBox", Kind::Control(ControlKind::CheckBox)),
    ("DropDowns", "DropDown", Kind::Control(ControlKind::DropDown)),
    ("GroupBoxes", "GroupBox", Kind::Control(ControlKind::GroupBox)),
    ("Labels", "Label", Kind::Control(ControlKind::Label)),
    ("ListBoxes", "ListBox", Kind::Control(ControlKind::ListBox)),
    ("OptionButtons", "OptionButton", Kind::Control(ControlKind::OptionButton)),
    ("ScrollBars", "ScrollBar", Kind::Control(ControlKind::ScrollBar)),
    ("Spinners", "Spinner", Kind::Control(ControlKind::SpinButton)),
    ("Pictures", "Picture", Kind::Picture),
    ("TextBoxes", "TextBox", Kind::TextBox),
    ("Rectangles", "Rectangle", Kind::Form("rect")),
    ("Ovals", "Oval", Kind::Form("ellipse")),
    ("Lines", "Line", Kind::Line),
    ("Drawings", "Drawing", Kind::Drawing),
    ("GroupObjects", "GroupObject", Kind::Group),
];

fn has_kind(drawing: &Drawing, kind: Kind) -> bool {
    let object = || markup::object_of(drawing);
    let form = || {
        object().filter(|object| object.content().local == "sp").and_then(|object| {
            let own = object.content().child_local("spPr")?;
            Some(own.child_local("prstGeom").and_then(|form| form.attr("prst")).unwrap_or("").to_owned())
        })
    };
    let is_text = || {
        let object = object()?;
        object.content().child_local("nvSpPr")?.child_local("cNvSpPr")?.attr("txBox").map(|is| is == "1" || is == "true")
    };
    match kind {
        Kind::Control(kind) => matches!(&drawing.content, DrawingContent::Control(control) if control.kind == kind),
        Kind::Picture => markup::is_picture(drawing),
        Kind::TextBox => is_text() == Some(true),
        Kind::Form(name) => is_text() != Some(true) && form().is_some_and(|own| own == name),
        Kind::Line => object().is_some_and(|object| object.content().local == "cxnSp"),
        Kind::Drawing => is_text() != Some(true) && form().is_some_and(|own| own != "rect" && own != "ellipse"),
        Kind::Group => object().is_some_and(|object| object.content().local == "grpSp"),
        Kind::Chart => object().is_some_and(|object| object.chart().is_some()),
        Kind::All => true,
    }
}

/// One of them.
pub(crate) struct OldObject {
    pub shape: Shape,
    class: &'static str,
}

impl HostObject for OldObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", self.class)
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn std::any::Any).downcast_ref::<Self>().is_some_and(|other| HostObject::is(&self.shape, &other.shape))
    }
}

/// All of them on a sheet, or those that are selected.
struct OldObjects {
    place: SheetPlace,
    class: &'static str,
    chosen: Option<Vec<u32>>,
}

impl HostObject for OldObjects {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", self.class)
    }
}

impl ShapeLike for OldObject {
    fn sheet(&self) -> &SheetPlace {
        &self.shape.place
    }

    fn members(&self) -> Vec<ShapeOf> {
        vec![self.shape.of]
    }
}

impl HasControl for OldObject {
    fn shape(&self) -> &Shape {
        &self.shape
    }
}

impl ShapeLike for OldObjects {
    fn sheet(&self) -> &SheetPlace {
        &self.place
    }

    fn members(&self) -> Vec<ShapeOf> {
        self.ids().unwrap_or_default().into_iter().map(ShapeOf::Drawing).collect()
    }
}

/// The object of a drawing as a selection or a list has it.
pub(crate) fn old_object(shape: Shape) -> Outcome<Object> {
    let drawing = shape.drawing()?;
    let class = KINDS.iter().find(|known| has_kind(&drawing, known.2)).map_or("DrawingObject", |known| known.1);
    Ok(Object::new(OldObject { shape, class }))
}

/// `ChartObjects`
pub(crate) fn chart_objects(place: &SheetPlace) -> Object {
    Object::new(OldObjects { place: place.clone(), class: "ChartObjects", chosen: None })
}

/// What is selected when it is not cells.
pub(crate) fn selected(excel: &Excel, book: &Rc<dyn Book>, sheet: SheetId, drawings: &[u32]) -> Object {
    let place = SheetPlace { excel: excel.clone(), book: book.clone(), id: sheet };
    if let [id] = drawings {
        let shape = super::shape(&place, *id);
        if shape.has_chart().unwrap_or(false) {
            return charts::selected_part(&place, *id).unwrap_or_else(|| {
                old_object(super::shape(&place, *id)).unwrap_or_else(|_| Object::new(super::shape(&place, *id)))
            });
        }
        if let Ok(object) = old_object(shape) {
            return object;
        }
    }
    Object::new(OldObjects { place, class: "DrawingObjects", chosen: Some(drawings.to_vec()) })
}

impl OldObjects {
    fn kind(&self) -> Kind {
        KINDS.iter().find(|known| known.0 == self.class).map_or(Kind::All, |known| known.2)
    }

    fn ids(&self) -> Outcome<Vec<u32>> {
        match &self.chosen {
            Some(ids) => Ok(ids.clone()),
            None => super::drawings_of(&self.place, |drawing| has_kind(drawing, self.kind())),
        }
    }

    /// The one that an argument names, or a list of some.
    fn item(&self, call: &mut Call<'_>) -> Outcome<Object> {
        let ids = self.ids()?;
        let names = self.place.read(|_, sheet| {
            let name = |id: &u32| sheet.drawings.iter().find(|own| own.id == *id).map(|own| own.name.to_string());
            ids.iter().map(|id| name(id).unwrap_or_default()).collect::<Vec<_>>()
        })?;
        let chosen = super::chosen(call, &names)?;
        match chosen[..] {
            [at] => old_object(super::shape(&self.place, ids[at])),
            _ => {
                let chosen = Some(chosen.into_iter().map(|at| ids[at]).collect());
                Ok(Object::new(Self { place: self.place.clone(), class: self.class, chosen }))
            }
        }
    }

    /// `Add(Left, Top, Width, Height)`; a line has its two ends.
    fn insert(&self, call: &mut Call<'_>) -> Outcome<Object> {
        let numbers = [call.number(0)?, call.number(1)?, call.number(2)?, call.number(3)?];
        let area = Area::new(numbers[0], numbers[1], numbers[2], numbers[3]);
        let shape = match self.kind() {
            Kind::Control(kind) => insert::put_control(&self.place, kind, area)?,
            Kind::TextBox => insert::put_text_box(&self.place, 1, area, false)?,
            Kind::Form(form) => insert::put_object(
                &self.place,
                if form == "rect" { "Rectangle" } else { "Oval" },
                DrawingObject::of_shape(form, ""),
                area,
            )?,
            Kind::Line => insert::put_line(&self.place, "line", numbers)?,
            Kind::Chart => charts::insert_empty(&self.place, area)?,
            _ => return Err(Fault::error(438)),
        };
        old_object(shape)
    }
}

impl OldObject {
    /// The looks of the shape as those of a cell.
    fn look(&self) -> Rc<dyn format::Formatted> {
        let parent = old_object(self.shape.clone()).unwrap_or_else(|_| Object::new(self.shape.clone()));
        self.shape.drawn().look(parent)
    }
}

fn add_one(class: &mut ClassBuilder<'_, OldObject>) {
    crate::common(class, |this| &this.shape.place.excel, |this| this.shape.place.object());
    controls::add_members(class);
    fn resize(this: &OldObject, change: impl Fn(&mut Area)) -> Outcome<()> {
        let mut area = this.shape.area()?;
        change(&mut area);
        this.shape.set_area(area)
    }
    fn caption(this: &OldObject) -> Outcome {
        Ok(Value::text(CharacterSource::text(&this.shape)?))
    }
    class
        .get("Left As Double", |_, this| Ok(Value::Double(this.shape.area()?.left)))
        .set("Left(Value As Double)", |call, this| {
            let value = call.number(0)?;
            resize(this, |area| area.left = value)
        })
        .get("Top As Double", |_, this| Ok(Value::Double(this.shape.area()?.top)))
        .set("Top(Value As Double)", |call, this| {
            let value = call.number(0)?;
            resize(this, |area| area.top = value)
        })
        .get("Width As Double", |_, this| Ok(Value::Double(this.shape.area()?.width)))
        .set("Width(Value As Double)", |call, this| {
            let value = call.number(0)?;
            resize(this, |area| area.width = value)
        })
        .get("Height As Double", |_, this| Ok(Value::Double(this.shape.area()?.height)))
        .set("Height(Value As Double)", |call, this| {
            let value = call.number(0)?;
            resize(this, |area| area.height = value)
        })
        .get("Name As String", |_, this| Ok(Value::text(&*this.shape.drawing()?.name)))
        .set("Name(Value As String)", |call, this| {
            let name = call.string(0)?;
            this.shape.rename(&name)
        })
        .get("Index As Long", |_, this| {
            let kind = KINDS.iter().find(|known| known.1 == this.class).map_or(Kind::All, |known| known.2);
            let (ids, own) = (super::drawings_of(&this.shape.place, |drawing| has_kind(drawing, kind))?, this.shape.id()?);
            Ok(Value::Long(ids.iter().position(|id| *id == own).map_or(1, |at| at as i32 + 1)))
        })
        .get("Visible As Boolean", |_, this| Ok(Value::Boolean(!this.shape.drawing()?.is_hidden)))
        .set("Visible(Value As Boolean)", |call, this| {
            let is_visible = call.flag(0)?;
            this.shape.change(|drawing| drawing.is_hidden = !is_visible)
        })
        .get("Locked As Boolean", |_, this| Ok(Value::Boolean(this.shape.drawing()?.is_locked)))
        .set("Locked(Value As Boolean)", |call, this| {
            let is_locked = call.flag(0)?;
            this.shape.change(|drawing| drawing.is_locked = is_locked)
        })
        .get("Placement As Variant", |_, this| Ok(Value::Long(super::placement_of(&this.shape.drawing()?.anchor))))
        .set("Placement(Value As Variant)", |call, this| {
            let placement = call.long(0)?;
            this.shape.set_placement(placement)
        })
        .get("OnAction As String", |_, this| Ok(Value::text(action_text(&this.shape.place.book, &this.shape.macro_name()?))))
        .set("OnAction(Value As String)", |call, this| {
            let text = call.string(0)?;
            this.shape.set_action(&text)
        })
        .get("TopLeftCell As Range", |_, this| Ok(Object::new(this.shape.corner(false)?).into()))
        .get("BottomRightCell As Range", |_, this| Ok(Object::new(this.shape.corner(true)?).into()))
        .get("ShapeRange As ShapeRange", |_, this| {
            Ok(Object::new(ShapeRange { place: this.shape.place.clone(), shapes: vec![this.shape.of] }).into())
        })
        .get("Caption As String", |_, this| caption(this))
        .set("Caption(Value As String)", |call, this| CharacterSource::replace(&this.shape, 0, None, &call.string(0)?))
        .get("Text As String", |_, this| caption(this))
        .set("Text(Value As String)", |call, this| CharacterSource::replace(&this.shape, 0, None, &call.string(0)?))
        .get("Characters([Start], [Length]) As Characters", |call, this| characters_of(call, Rc::new(this.shape.clone())))
        .get("Font As Font", |_, this| Ok(Object::new(Font(CharacterSource::font(&this.shape, 0, None))).into()))
        .get("Interior As Interior", |_, this| Ok(Object::new(Interior(this.look())).into()))
        .get("Border As Border", |_, this| {
            Ok(Object::new(format::Borders { of: this.look(), side: Some(format::Side::Left) }).into())
        })
        .get("Shadow As Boolean", |_, this| {
            let own = DrawnObject::properties(&this.shape)?.0;
            Ok(Value::Boolean(own.effects.is_some_and(|effects| effects.outer_shadow.is_some())))
        })
        .set("Shadow(Value As Boolean)", |call, this| {
            let is_on = if call.flag(0)? { -1 } else { 0 };
            let shadow = Object::new(ferroui_visualbasic_host::drawing::ShadowFormat(Rc::new(this.shape.clone())));
            call.machine.invoke(&shadow, "visible", ferroui_visualbasic_runtime::CallKind::Let, &[Value::Long(is_on)]).map(drop)
        })
        .get("PrintObject As Boolean", |_, this| Ok(Value::Boolean(this.shape.drawing()?.is_printed)))
        .set("PrintObject(Value As Boolean)", |call, this| {
            let is_printed = call.flag(0)?;
            this.shape.change(|drawing| drawing.is_printed = is_printed)
        })
        .get("ZOrder As Long", |_, this| {
            let id = this.shape.id()?;
            let at = this.shape.place.read(|_, sheet| sheet.drawings.iter().position(|own| own.id == id))?;
            Ok(Value::Long(at.map_or(1, |at| at as i32 + 1)))
        })
        .get("HorizontalAlignment As Variant", |_, this| {
            let body = DrawnObject::text(&this.shape)?;
            let side = body.paragraphs.first().and_then(|own| own.properties.alignment);
            Ok(format::number_of(&text::ALIGNMENTS, side.unwrap_or(TextAlignment::Left)))
        })
        .set("HorizontalAlignment(Value As Variant)", |call, this| {
            let side = format::of_number(&text::ALIGNMENTS, call.long(0)?)?;
            this.shape.change_text(&mut |body| {
                let all = body.all();
                body.change_paragraphs(all, |own| own.alignment = Some(side));
            })
        })
        .get("VerticalAlignment As Variant", |_, this| {
            Ok(Value::Long(match DrawnObject::text(&this.shape)?.properties.anchor() {
                TextAnchor::Top => -4160,
                TextAnchor::Center => -4108,
                _ => -4107,
            }))
        })
        .set("VerticalAlignment(Value As Variant)", |call, this| {
            let anchor = match call.long(0)? {
                -4160 => TextAnchor::Top,
                -4108 => TextAnchor::Center,
                -4107 => TextAnchor::Bottom,
                _ => return Err(Fault::argument()),
            };
            this.shape.change_text(&mut |body| Arc::make_mut(&mut body.properties).anchor = Some(anchor))
        })
        .get("Display3DShading As Boolean", |_, this| Ok(Value::Boolean(HasControl::control(this)?.has_depth)))
        .set("Display3DShading(Value As Boolean)", |call, this| {
            let has_depth = call.flag(0)?;
            this.change_control(|control| control.has_depth = has_depth)
        })
        .function("Delete As Variant", |_, this| this.shape.delete().map(|()| Value::TRUE))
        .function("Copy As Variant", |_, this| {
            this.shape.excel().copy_drawings(vec![this.shape.copied()?]);
            Ok(Value::TRUE)
        })
        .function("Cut As Variant", |_, this| {
            this.shape.excel().copy_drawings(vec![this.shape.copied()?]);
            this.shape.delete().map(|()| Value::TRUE)
        })
        .function("Duplicate As Object", |_, this| Ok(old_object(this.shape.duplicate()?)?.into()))
        .function("BringToFront As Variant", |_, this| arrange(&this.shape, super::Arrange::ToFront))
        .function("SendToBack As Variant", |_, this| arrange(&this.shape, super::Arrange::ToBack))
        .function("Select([Replace]) As Variant", |call, this| {
            let replaces = call.flag_or(0, true)?;
            select(this, replaces)
        });
    crate::keep(class, &[("Enabled", "Boolean", 1), ("LockedText", "Boolean", 1), ("AutoSize", "Boolean", 0)], |call| {
        let own = call.this.as_ref().and_then(|this| this.downcast::<OldObject>());
        Ok(own.ok_or_else(|| Fault::error(91))?.shape.place.excel.clone())
    });
}

fn arrange(shape: &Shape, how: super::Arrange) -> Outcome {
    let (place, id) = (&shape.place, shape.id()?);
    place.excel.write(&place.book, |workbook| workbook.arrange_drawings(place.id, &[id], how)).map(|()| Value::TRUE)
}

fn select<T: ShapeLike>(this: &T, replaces: bool) -> Outcome {
    let (book, mut ids) = (this.sheet().book.clone(), ids_of(this)?);
    if !replaces {
        ids.extend(book.selected_drawings().into_iter().filter(|id| !ids.contains(id)).collect::<Vec<_>>());
    }
    book.select_drawings(&ids);
    Ok(Value::TRUE)
}

/// The places and sizes that all objects of a list get.
fn add_sizes(class: &mut ClassBuilder<'_, OldObjects>) {
    type Side = fn(&mut super::place::Area) -> &mut f64;
    const SIDES: [(&str, Side); 4] = [
        ("Left", |area| &mut area.left),
        ("Top", |area| &mut area.top),
        ("Width", |area| &mut area.width),
        ("Height", |area| &mut area.height),
    ];
    fn this_of<'a>(call: &'a Call<'_>) -> Outcome<&'a OldObjects> {
        call.this.as_ref().and_then(|this| this.downcast::<OldObjects>()).ok_or_else(|| Fault::error(91))
    }
    for (name, side) in SIDES {
        class
            .member(ferroui_visualbasic_runtime::CallKind::Get, format!("{name} As Variant"), move |call| {
                let all =
                    this_of(call)?.shapes().iter().map(|shape| Ok(*side(&mut shape.area()?))).collect::<Outcome<Vec<_>>>()?;
                Ok(crate::format::common_value(all, Value::Double))
            })
            .member(ferroui_visualbasic_runtime::CallKind::Let, format!("{name}(Value)"), move |call| {
                let value = call.number(0)?;
                super::each(this_of(call)?, |shape| {
                    let mut area = shape.area()?;
                    *side(&mut area) = value;
                    shape.set_area(area)
                })?;
                Ok(Value::Empty)
            });
    }
}

fn add_many(class: &mut ClassBuilder<'_, OldObjects>, name: &str) {
    crate::common(class, |this| &this.place.excel, |this| this.place.object());
    add_sizes(class);
    class
        .get("Count As Long", |_, this| Ok(Value::Long(this.ids()?.len() as i32)))
        .get("Item(Index) As Object", |call, this| Ok(this.item(call)?.into()))
        .is_default()
        .items(|_, this| {
            let objects = this.shapes().into_iter().map(|shape| Ok(old_object(shape)?.into()));
            Ok(listed(objects.collect::<Outcome<_>>()?))
        })
        .get("ShapeRange As ShapeRange", |_, this| {
            Ok(Object::new(ShapeRange { place: this.place.clone(), shapes: this.members() }).into())
        })
        .get("Locked As Variant", |_, this| {
            let all = this.shapes().iter().map(|shape| Ok(shape.drawing()?.is_locked)).collect::<Outcome<Vec<_>>>()?;
            Ok(crate::format::common_value(all, Value::Boolean))
        })
        .get("PrintObject As Variant", |_, this| {
            let all = this.shapes().iter().map(|shape| Ok(shape.drawing()?.is_printed)).collect::<Outcome<Vec<_>>>()?;
            Ok(crate::format::common_value(all, Value::Boolean))
        })
        .set("Visible(Value As Boolean)", |call, this| {
            let is_visible = call.flag(0)?;
            super::each(this, |shape| shape.change(|drawing| drawing.is_hidden = !is_visible))
        })
        .set("OnAction(Value As String)", |call, this| {
            let text = call.string(0)?;
            super::each(this, |shape| shape.set_action(&text))
        })
        .set("Placement(Value As Variant)", |call, this| {
            let placement = call.long(0)?;
            super::each(this, |shape| shape.set_placement(placement))
        })
        .set("Value(Value As Variant)", |call, this| {
            let value = call.plain(0)?;
            super::each(this, |shape| OldObject { shape, class: "" }.set_number(&value))
        })
        .set("Locked(Value As Boolean)", |call, this| {
            let value = call.flag(0)?;
            super::each(this, |shape| shape.change(|drawing| drawing.is_locked = value))
        })
        .set("PrintObject(Value As Boolean)", |call, this| {
            let value = call.flag(0)?;
            super::each(this, |shape| shape.change(|drawing| drawing.is_printed = value))
        })
        .function("Duplicate As Object", |_, this| {
            let made = this.shapes().iter().map(|shape| shape.duplicate()?.id()).collect::<Outcome<Vec<_>>>()?;
            this.place.book.select_drawings(&made);
            Ok(Value::TRUE)
        })
        .function("Cut As Variant", |_, this| {
            let copied = this.shapes().iter().map(Shape::copied).collect::<Outcome<_>>()?;
            this.place.excel.copy_drawings(copied);
            super::each(this, |shape| shape.delete()).map(|()| Value::TRUE)
        })
        .function("Delete As Variant", |_, this| super::each(this, |shape| shape.delete()).map(|()| Value::TRUE))
        .function("Copy As Variant", |_, this| {
            let copied = this.shapes().iter().map(Shape::copied).collect::<Outcome<_>>()?;
            this.place.excel.copy_drawings(copied);
            Ok(Value::TRUE)
        })
        .function("Select([Replace]) As Variant", |call, this| {
            let replaces = call.flag_or(0, true)?;
            select(this, replaces)
        });
    if name == "Pictures" {
        class
            .function("Insert(Filename As String, [Converter]) As Object", |call, this| {
                let path = call.string(0)?;
                let data = read_file(call, &path)?;
                let cell = crate::range::selection_of(&this.place.excel, &this.place.book, this.place.id)?.corner()?;
                let digit = this.place.book.digit_width();
                let (left, top) = this.place.read(|_, sheet| {
                    (crate::range::column_points(sheet, digit, 0, cell.column), crate::range::row_points(sheet, 0, cell.row))
                })?;
                Ok(old_object(insert::put_picture(&this.place, data, (left, top), (None, None))?)?.into())
            })
            .function("Paste([Link]) As Object", |_, this| {
                let cell = crate::range::selection_of(&this.place.excel, &this.place.book, this.place.id)?;
                if !paste(&this.place, &cell)? {
                    return Err(failed("Paste method of Pictures class failed"));
                }
                let made = this.place.book.selected_drawings().last().copied().ok_or_else(|| Fault::error(5))?;
                Ok(old_object(super::shape(&this.place, made))?.into())
            });
    } else if name != "Drawings" && name != "GroupObjects" && name != "DrawingObjects" {
        let signature = match name {
            "Lines" => "Add(X1 As Double, Y1 As Double, X2 As Double, Y2 As Double) As Object",
            _ => "Add(Left As Double, Top As Double, Width As Double, Height As Double, [Text]) As Object",
        };
        class.function(signature, |call, this| Ok(this.insert(call)?.into()));
    }
}

/// Puts copied drawings at a cell. Says whether there are any.
pub(crate) fn paste(place: &SheetPlace, at: &crate::range::Range) -> Outcome<bool> {
    let (cell, digit) = (at.corner()?, place.book.digit_width());
    let corner = place.read(|_, sheet| {
        (crate::range::column_points(sheet, digit, 0, cell.column), crate::range::row_points(sheet, 0, cell.row))
    })?;
    insert::paste(place, corner)
}

pub(super) fn add(library: &mut Library) {
    for (many, one, _) in KINDS {
        library.class::<OldObject>(one, |class| {
            if one == "ChartObject" {
                charts::add_to_object(class);
            }
            add_one(class);
        });
        library.class::<OldObjects>(many, |class| add_many(class, many));
    }
    library.class::<OldObject>("DrawingObject", add_one);
    library.class::<OldObjects>("DrawingObjects", |class| add_many(class, "DrawingObjects"));
}

/// `Worksheet.Buttons([Index])` and the like.
pub(crate) fn add_to_sheet(class: &mut ClassBuilder<'_, SheetObject>) {
    let names = KINDS.iter().map(|known| known.0).chain(["DrawingObjects"]);
    for name in names {
        class.member(ferroui_visualbasic_runtime::CallKind::Get, format!("{name}([Index]) As Object"), move |call| {
            let sheet = call.this.as_ref().and_then(|this| this.downcast::<SheetObject>()).ok_or_else(|| Fault::error(91))?;
            let all = OldObjects { place: sheet.place.clone(), class: name, chosen: None };
            if call.has(0) {
                Ok(all.item(call)?.into())
            } else {
                Ok(Object::new(all).into())
            }
        });
    }
}
