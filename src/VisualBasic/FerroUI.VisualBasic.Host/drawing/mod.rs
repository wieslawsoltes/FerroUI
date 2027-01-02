//! The looks and the texts of shapes, which the applications of Office share: `FillFormat`,
//! `LineFormat`, `ShadowFormat`, `TextFrame2` and what belongs to them.
//!
//! An application implements [`DrawnObject`] for what it draws, and gives macros the objects of this
//! module for it. The classes with a name of their own in each application (`FillFormat` and the
//! like) come into its library with [`add_shape_classes`]; the others are in the library `Office`.

mod color;
mod diagram;
mod effects;
mod fill;
mod line;
mod nodes;
mod shapes;
mod tabs;
mod text;

pub use color::{color_number, rgb_of_number, ColorFormat};
pub use diagram::{layout_of_object, smart_art_colors, smart_art_layouts, smart_art_styles, DrawnDiagram, SmartArt};
pub use effects::{GlowFormat, ReflectionFormat, ShadowFormat, SoftEdgeFormat};
pub use fill::{image_type, read_file, FillFormat};
pub use line::LineFormat;
pub use nodes::ShapeNodes;
pub use shapes::{preset_of_shape, shape_of_preset};
pub use tabs::{add_ruler, Ruler, RulerNames, OFFICE_RULER};
pub use text::{Font2, ParagraphFormat2, TextFrame2, TextRange2};

use ferroui_drawingml::color::{ColorBase, ColorMap, DrawingColor, SchemeColor};
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::geometry::Outline;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::picture::Blip;
use ferroui_drawingml::properties::{Appearance, ShapeProperties, ShapeStyle, Styled, ThemeContext};
use ferroui_drawingml::text::{CharacterProperties, TextBody};
use ferroui_drawingml::theme::Theme;
use ferroui_visualbasic_runtime::{ClassBuilder, Fault, HostObject, Library, Object, Outcome, Value};
use std::rc::Rc;

/// Something with a look: a shape, a part of a chart.
pub trait DrawnObject {
    /// The library of the application, such as `Excel`.
    fn library(&self) -> &'static str;

    fn application(&self) -> Object;

    /// The object that macros know this as.
    fn parent(&self) -> Object;

    fn theme(&self) -> Outcome<(Rc<Theme>, ColorMap)>;

    /// What is said of the look, and the style of the theme that says the rest.
    fn properties(&self) -> Outcome<(ShapeProperties, Option<ShapeStyle>)>;

    fn change(&self, change: &mut dyn FnMut(&mut ShapeProperties)) -> Outcome<()>;

    fn text(&self) -> Outcome<TextBody> {
        Err(no_text())
    }

    fn change_text(&self, _change: &mut dyn FnMut(&mut TextBody)) -> Outcome<()> {
        Err(no_text())
    }

    /// The outline of a freeform, in points from the corner of its sheet.
    fn outline(&self) -> Outcome<Outline> {
        Err(Fault::application("This member can only be accessed for a freeform."))
    }

    fn set_outline(&self, _outline: &Outline) -> Outcome<()> {
        Err(Fault::application("This member can only be accessed for a freeform."))
    }

    /// What the characters are that do not say it themselves.
    fn usual_characters(&self) -> Outcome<CharacterProperties> {
        Ok(CharacterProperties::default())
    }

    /// A color of the palette that files had before themes, for `SchemeColor`.
    fn indexed_color(&self, _index: i32) -> Option<u32> {
        None
    }

    /// A color of the theme that the application has a number for in `SchemeColor`.
    fn numbered_color(&self, _index: i32) -> Option<SchemeColor> {
        None
    }

    /// Fills it with a picture. Only what has parts of a file around it can do that.
    fn fill_with_picture(&self, _data: &[u8], _content_type: &str) -> Outcome<()> {
        Err(Fault::application("The specified value is out of range."))
    }

    /// Adds a picture to the file, for bullets that are pictures.
    fn add_picture(&self, _data: &[u8]) -> Outcome<Blip> {
        Err(Fault::application("The specified value is out of range."))
    }
}

fn no_text() -> Fault {
    Fault::application("This member can only be accessed for a shape that can have a text.")
}

pub(crate) const EMU_PER_POINT: f64 = 12_700.0;

pub(crate) fn emu(points: f64) -> i64 {
    (points * EMU_PER_POINT).round() as i64
}

pub(crate) fn points(emu: i64) -> Value {
    Value::Single((emu as f64 / EMU_PER_POINT) as f32)
}

/// `MsoTriState`
pub(crate) const fn state(is_on: bool) -> Value {
    Value::Long(if is_on { -1 } else { 0 })
}

/// The look of an object with the style and the theme.
pub(crate) fn seen(object: &dyn DrawnObject) -> Outcome<Appearance> {
    let ((own, style), (theme, map)) = (object.properties()?, object.theme()?);
    Ok(Appearance::resolve(&[&own], style.as_ref(), None, ThemeContext { theme: &theme, map: &map }))
}

/// Gives a color of the theme that is for the color of the shape the name that the shape has for it, so
/// that it stands by itself.
fn own_color(color: &mut DrawingColor, name: Option<&DrawingColor>) {
    if let (ColorBase::Scheme(SchemeColor::Placeholder), Some(name)) = (&color.base, name) {
        let mut own = name.clone();
        own.transforms.extend(color.transforms.drain(..));
        *color = own;
    }
}

fn own_fill(mut fill: Fill, name: Option<&DrawingColor>) -> Fill {
    match &mut fill {
        Fill::Solid(color) => own_color(color, name),
        Fill::Gradient(gradient) => gradient.stops.iter_mut().for_each(|stop| own_color(&mut stop.color, name)),
        Fill::Pattern(pattern) => {
            own_color(&mut pattern.foreground, name);
            own_color(&mut pattern.background, name);
        }
        Fill::None | Fill::Picture(_) | Fill::Group => {}
    }
    fill
}

/// The fill of an object as it is seen.
pub(crate) fn fill_of(object: &dyn DrawnObject) -> Outcome<Fill> {
    let name = object.properties()?.1.and_then(|style| style.fill.color);
    Ok(seen(object)?.fill.map_or(Fill::None, |fill| own_fill(fill.value, name.as_ref())))
}

/// The line of an object as it is seen.
pub(crate) fn line_of(object: &dyn DrawnObject) -> Outcome<Line> {
    let Some(Styled { mut value, .. }) = seen(object)?.line else { return Ok(Line::none()) };
    let name = object.properties()?.1.and_then(|style| style.line.color);
    value.fill = value.fill.take().map(|fill| own_fill(fill, name.as_ref()));
    Ok(value)
}

/// `Application`, `Creator` and `Parent`
pub(crate) fn common<T: HostObject>(class: &mut ClassBuilder<'_, T>, of: fn(&T) -> &Rc<dyn DrawnObject>) {
    class.member(ferroui_visualbasic_runtime::CallKind::Get, "Application As Object", move |call| {
        Ok(of(this::<T>(call.this.as_ref())?).application().into())
    });
    class.member(ferroui_visualbasic_runtime::CallKind::Get, "Parent As Object", move |call| {
        Ok(of(this::<T>(call.this.as_ref())?).parent().into())
    });
}

pub(crate) fn this<T: HostObject>(object: Option<&Object>) -> Outcome<&T> {
    object.and_then(|object| object.downcast::<T>()).ok_or_else(|| Fault::error(438))
}

/// Adds the classes that each application has in its own library.
pub fn add_shape_classes(library: &mut Library) {
    color::add(library);
    fill::add(library);
    line::add(library);
    effects::add_shadow(library);
    nodes::add(library);
}

/// Adds the classes of the library `Office`.
pub(crate) fn add(library: &mut Library) {
    effects::add(library);
    text::add(library);
    diagram::add(library);
    add_ruler(library, &OFFICE_RULER);
}
