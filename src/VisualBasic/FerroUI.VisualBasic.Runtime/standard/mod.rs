//! The standard library: the functions, classes and constants that every program has.

mod collection;
mod constants;
mod conversion;
mod dates;
mod files;
mod financial;
mod information;
mod interaction;
mod math;
mod regular;
mod scripting;
mod strings;

pub use collection::Collection;

use crate::{Call, Library, Outcome, Value};
use std::rc::Rc;

/// The libraries that every program has: `VBA`, and `Scripting` and `VBScript_RegExp_55` for
/// dictionaries, files and patterns.
pub fn standard_library() -> Vec<Rc<Library>> {
    let mut library = Library::new("VBA", "Visual Basic For Applications");
    strings::add(&mut library);
    conversion::add(&mut library);
    dates::add(&mut library);
    files::add(&mut library);
    financial::add(&mut library);
    information::add(&mut library);
    interaction::add(&mut library);
    math::add(&mut library);
    collection::add(&mut library);
    constants::add(&mut library);
    vec![Rc::new(library), Rc::new(scripting::library()), Rc::new(regular::library())]
}

/// Whether the first argument is `Null`, which many functions give back.
fn is_null(call: &mut Call<'_>) -> Outcome<bool> {
    Ok(call.plain(0)?.is_null())
}

fn text(text: impl Into<crate::Text>) -> Outcome {
    Ok(Value::String(text.into()))
}
