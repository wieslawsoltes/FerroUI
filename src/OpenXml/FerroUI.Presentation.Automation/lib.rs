//! The object model of presentations for macros: presentations, slides, shapes, text, tables,
//! animations and shows, with the names, the numbers and the behavior that macros know from
//! PowerPoint.
//!
//! An application that shows presentations implements [`Host`] and [`Deck`], and makes one
//! [`PowerPoint`] of them. [`PowerPoint::application_of`] is what the macros of a presentation run
//! with:
//!
//! ```
//! use ferroui_presentation_automation::{MemoryHost, PowerPoint};
//! use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
//! use std::rc::Rc;
//!
//! # let backend = ferroui_render::Renderer::new().unwrap();
//! # let locator = ferroui_platform_core::FerroLocator::current_mutable();
//! # use ferroui_rendering_contracts::platform::{IFontManagerImpl, IPlatformRenderInterface, ITextShaperImpl};
//! # locator.bind::<dyn IFontManagerImpl>().to_constant(backend.font_manager().clone());
//! # locator.bind::<dyn ITextShaperImpl>().to_constant(backend.text_shaper().unwrap().clone());
//! # locator.bind::<dyn IPlatformRenderInterface>().to_constant(backend.render_interface().clone());
//! # let text = ferroui_document_text::TextContext::new();
//! # let renderer = ferroui_presentation::render::SlideRenderer::new(backend.render_interface().clone(), text);
//! let host = Rc::new(MemoryHost::new(Rc::new(renderer)));
//! let app = PowerPoint::new(host.clone());
//! let deck = host.add_deck(&app, "Presentation1", ferroui_presentation::model::Presentation::new());
//! let mut project = VisualBasicProject::new("VBAProject");
//! let code = "Function Title()\nWith ActivePresentation.Slides(1).Shapes(1).TextFrame.TextRange\n\
//!             .Text = \"Sales\"\n.Font.Size = 40\nTitle = .Text & .Font.Size\nEnd With\nEnd Function\n";
//! project.modules.push(ProjectModule::standard("Module1", code));
//! deck.macros().set_project(Some(project));
//! deck.macros().set_enabled(true);
//! assert_eq!(deck.run(&app, "Title").unwrap().to_str().unwrap(), "Sales40");
//! ```
//!
//! What a macro changes is one step for undo. Slides and shapes are known by their numbers and not
//! by their places, so a macro can keep them while it moves others.

mod animation;
mod application;
mod charts;
mod details;
mod diagrams;
mod drawn;
mod host;
mod languages;
mod links;
mod looks;
mod masters;
mod memory;
mod parts;
mod place;
mod powerpoint;
mod presentations;
mod project;
mod range;
mod shapes;
mod show;
mod slides;
mod tables;
#[cfg(test)]
mod tests;
mod text;
mod transition;
mod windows;

pub use host::{
    Appearance, Deck, Host, OpenRequest, PictureRequest, PrintRequest, SaveRequest, ShapePictureRequest, Show,
    ShowRequest, ShowState, VideoRequest, VideoStatus,
};
pub use memory::{MemoryDeck, MemoryHost};
pub use powerpoint::{Asked, PowerPoint};

use ferroui_visualbasic_host::enumerations;
use ferroui_visualbasic_runtime::{
    Call, CallKind, ClassBuilder, Fault, HostObject, Items, Library, Object, Outcome, Value,
};
use std::rc::Rc;

/// The name of the library.
pub(crate) const LIBRARY: &str = "PowerPoint";

/// An object of the library: its class, and whether two of them are the same thing.
macro_rules! host_object {
    ($type:ty, $name:expr) => {
        impl ferroui_visualbasic_runtime::HostObject for $type {
            fn class(&self) -> (&'static str, &'static str) {
                (crate::LIBRARY, $name)
            }
        }
    };
    ($type:ty, $name:expr, |$this:ident, $other:ident| $is:expr) => {
        impl ferroui_visualbasic_runtime::HostObject for $type {
            fn class(&self) -> (&'static str, &'static str) {
                (crate::LIBRARY, $name)
            }

            fn is(&self, other: &dyn ferroui_visualbasic_runtime::HostObject) -> bool {
                let $this = self;
                (other as &dyn std::any::Any).downcast_ref::<Self>().is_some_and(|$other| $is)
            }
        }
    };
}
pub(crate) use host_object;

/// What nearly every object has.
pub(crate) trait Member: HostObject {
    fn app(&self) -> &PowerPoint;
    fn parent(&self) -> Object;
}

/// The object of a call.
pub(crate) fn this<'a, T: HostObject>(call: &'a Call<'_>) -> Outcome<&'a T> {
    let object = call.this.as_ref().ok_or_else(|| Fault::error(91))?;
    object.downcast::<T>().ok_or_else(|| Fault::error(438))
}

/// `Application`, `Parent` and `Creator`
pub(crate) fn common<T: Member>(class: &mut ClassBuilder<'_, T>) {
    class
        .get("Application As Application", |_, this| Ok(application::object(this.app()).into()))
        .get("Parent As Object", |_, this| Ok(this.parent().into()))
        .get("Creator As Long", |_, _| Ok(Value::Long(0x5050_5433)));
}

/// Properties that only keep what they are given, as they have no meaning here. Each has its type and
/// its first value.
pub(crate) fn keep<T: Member>(class: &mut ClassBuilder<'_, T>, list: &[(&'static str, &'static str, i32)]) {
    for (name, of, first) in list {
        let key = format!("{}.{name}", std::any::type_name::<T>());
        let usual = match *of {
            "Single" => Value::Single(*first as f32),
            "Boolean" => Value::Boolean(*first != 0),
            "String" => Value::text(""),
            _ => Value::Long(*first),
        };
        let known = key.clone();
        class.member(CallKind::Get, format!("{name} As {of}"), move |call| {
            let app = this::<T>(call)?.app().clone();
            let value = app.0.kept.borrow().get(&known).cloned();
            Ok(value.unwrap_or_else(|| usual.clone()))
        });
        class.member(CallKind::Let, format!("{name}(Value As {of})"), move |call| {
            let value = call.plain(0)?;
            let app = this::<T>(call)?.app().clone();
            app.0.kept.borrow_mut().insert(key.clone(), value);
            Ok(Value::Empty)
        });
    }
}

/// What `For Each` goes through.
pub(crate) fn listed(values: Vec<Value>) -> Items {
    let mut values = values.into_iter();
    Box::new(move |_| Ok(values.next()))
}

/// `MsoTriState`
pub(crate) const fn state(is_on: bool) -> Value {
    Value::Long(if is_on { -1 } else { 0 })
}

/// The number for what differs.
pub(crate) const MIXED: i32 = -2;

pub(crate) fn mixed(value: Option<bool>) -> Value {
    value.map_or(Value::Long(MIXED), state)
}

/// A tri-state argument: `msoTriStateToggle` turns the old state around.
pub(crate) fn flag(call: &mut Call<'_>, at: usize, old: impl FnOnce() -> Outcome<bool>) -> Outcome<bool> {
    match call.plain(at)? {
        Value::Long(-3) | Value::Integer(-3) => Ok(!old()?),
        value => value.to_bool(),
    }
}

pub(crate) const EMU_PER_POINT: f64 = 12_700.0;

pub(crate) fn emu(points: f64) -> i64 {
    (points * EMU_PER_POINT).round() as i64
}

pub(crate) fn points(emu: i64) -> Value {
    Value::Single((emu as f64 / EMU_PER_POINT) as f32)
}

pub(crate) fn count(count: usize) -> Value {
    Value::Long(i32::try_from(count).unwrap_or(i32::MAX))
}

/// The place in a collection that an argument names: a number from 1 on, or a name.
pub(crate) fn place_of(
    call: &mut Call<'_>,
    at: usize,
    collection: &str,
    count: usize,
    name: impl Fn(usize) -> String,
) -> Outcome<usize> {
    let value = call.plain(at)?;
    place_of_value(&value, collection, count, name)
}

pub(crate) fn place_of_value(
    value: &Value,
    collection: &str,
    count: usize,
    name: impl Fn(usize) -> String,
) -> Outcome<usize> {
    if let Value::String(text) = value {
        let (text, lower) = (text.to_str(), text.to_str().to_lowercase());
        let found = (0..count).find(|at| name(*at).to_lowercase() == lower);
        return found.ok_or_else(|| powerpoint::not_found(collection, &text));
    }
    let index = value.to_i32()?;
    let place = usize::try_from(index).ok().and_then(|place| place.checked_sub(1)).filter(|place| *place < count);
    place.ok_or_else(|| powerpoint::out_of_range(collection, index, count))
}

/// The values of an argument that can be one of them or a list.
pub(crate) fn values_of(call: &mut Call<'_>, at: usize) -> Outcome<Vec<Value>> {
    Ok(match call.plain(at)? {
        Value::Array(list) => list.iter().collect(),
        value => vec![value],
    })
}

impl PowerPoint {
    /// The library `PowerPoint` with all classes and enumerations.
    pub fn library(&self) -> Rc<Library> {
        self.0.library.get_or_init(build).clone()
    }
}

/// What PowerPoint has and this application does not, such as broadcasts and servers.
const MISSING: &str = include_str!("missing.txt");

fn build() -> Rc<Library> {
    let mut library = library_without_missing();
    library.complete(MISSING);
    Rc::new(library)
}

fn library_without_missing() -> Library {
    let mut library = Library::new(LIBRARY, "Microsoft PowerPoint 16.0 Object Library");
    application::add(&mut library);
    presentations::add(&mut library);
    slides::add(&mut library);
    masters::add(&mut library);
    shapes::add(&mut library);
    range::add(&mut library);
    looks::add(&mut library);
    text::add(&mut library);
    tables::add(&mut library);
    transition::add(&mut library);
    animation::add(&mut library);
    links::add(&mut library);
    parts::add(&mut library);
    details::add(&mut library);
    charts::add(&mut library);
    show::add(&mut library);
    windows::add(&mut library);
    enumerations::add(&mut library, enumerations::POWERPOINT);
    library
}
