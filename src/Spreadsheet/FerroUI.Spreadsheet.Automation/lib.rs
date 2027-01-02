//! The object model of spreadsheets for macros: workbooks, worksheets, ranges and what belongs to
//! them, with the names, the numbers and the behavior that macros know from Excel.
//!
//! An application that shows workbooks implements [`Host`] and [`Book`], and makes one [`Excel`] of
//! them. [`Excel::application_of`] is what the macros of a workbook run with:
//!
//! ```
//! use ferroui_spreadsheet_automation::{Excel, MemoryHost};
//! use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
//! use std::rc::Rc;
//!
//! let host = Rc::new(MemoryHost::default());
//! let excel = Excel::new(host.clone());
//! let book = host.add_book(&excel, "Book1", Default::default());
//! let mut project = VisualBasicProject::new("VBAProject");
//! let code = "Sub Fill()\nRange(\"A1:A3\").Value = 7\nRange(\"A4\").Formula = \"=SUM(A1:A3)\"\nEnd Sub\n";
//! project.modules.push(ProjectModule::standard("Module1", code));
//! book.macros().set_project(Some(project));
//! book.macros().set_enabled(true);
//! book.run(&excel, "Fill").unwrap();
//! assert_eq!(book.text("A4"), "21");
//! ```
//!
//! What a macro changes is one step for undo. Ranges are the addresses of cells and not copies of
//! them, and arrays are written and read at once, so that macros for many cells are fast.

mod analysis;
mod application;
#[cfg(feature = "forms")]
mod bound;
mod calls;
mod charts;
mod comments;
mod dialogs;
mod excel;
mod extras;
mod format;
mod host;
mod lists;
mod memory;
mod modules;
mod names;
mod page;
mod pivots;
mod printing;
mod project;
mod range;
mod record;
mod reference;
mod rules;
mod search;
mod shapes;
mod sheets;
mod styles;
#[cfg(test)]
mod tests;
mod values;
mod windows;
mod workbook;

pub use calls::Registration;
pub use dialogs::DialogRequest;
pub use excel::{Excel, KeyMacro, Timer};
pub use host::{Appearance, Book, Host, Mark, OpenRequest, SaveRequest};
pub use memory::{MemoryBook, MemoryHost};
pub use printing::Printed;
pub use range::Range;
pub use record::{MacroDescription, RecordedStep, Recorder, StepDetails};

use ferroui_visualbasic_host::enumerations;
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Items, Library, Object, Outcome, Value};
use std::rc::Rc;

/// `Application`, `Creator` and `Parent`, which nearly every object has.
pub(crate) fn common<T: HostObject>(class: &mut ClassBuilder<'_, T>, excel: fn(&T) -> &Excel, parent: fn(&T) -> Object) {
    fn this<T: HostObject, R>(call: &Call<'_>, work: impl FnOnce(&T) -> R) -> Outcome<R> {
        let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
        Ok(work(object.downcast::<T>().ok_or_else(|| Fault::error(438))?))
    }
    class
        .member(CallKind::Get, "Application As Application", move |call| {
            Ok(application::object(&this(call, |own| excel(own).clone())?).into())
        })
        .member(CallKind::Get, "Parent As Object", move |call| Ok(this(call, parent)?.into()))
        .member(CallKind::Get, "Creator As XlCreator", |_| Ok(Value::Long(0x5843_454C)));
}

/// Properties that only keep what they are given, as they have no meaning here. Each has its type
/// and its first value. A name can have its class before a dot, where several classes have it.
pub(crate) fn keep<T: HostObject>(
    class: &mut ClassBuilder<'_, T>,
    list: &[(&'static str, &'static str, i32)],
    excel: fn(&Call<'_>) -> Outcome<Excel>,
) {
    for (name, of, first) in list {
        let (key, first) = (*name, *first);
        let name = key.rsplit_once('.').map_or(key, |(_, name)| name);
        let usual = match *of {
            "Boolean" => Value::Boolean(first != 0),
            "Double" => Value::Double(f64::from(first)),
            _ => Value::Long(first),
        };
        class.member(CallKind::Get, format!("{name} As {of}"), move |call| {
            Ok(excel(call)?.0.kept.borrow().get(key).cloned().unwrap_or_else(|| usual.clone()))
        });
        class.member(CallKind::Let, format!("{name}(Value As {of})"), move |call| {
            let value = call.plain(0)?;
            excel(call)?.0.kept.borrow_mut().insert(key, value);
            Ok(Value::Empty)
        });
    }
}

/// What `For Each` goes through.
pub(crate) fn listed(values: Vec<Value>) -> Items {
    let mut values = values.into_iter();
    Box::new(move |_| Ok(values.next()))
}

/// The place in a list that an argument names: a number from 1 on, or a name.
pub(crate) fn place_of(call: &mut Call<'_>, at: usize, count: usize, name: impl Fn(usize) -> String) -> Outcome<usize> {
    let value = call.plain(at)?;
    if let Value::String(text) = &value {
        let wanted = text.to_str().to_lowercase();
        return (0..count).find(|at| name(*at).to_lowercase() == wanted).ok_or_else(|| Fault::error(9));
    }
    let place = usize::try_from(value.to_i32()?).ok().and_then(|place| place.checked_sub(1));
    place.filter(|place| *place < count).ok_or_else(|| Fault::error(9))
}

impl Excel {
    /// The library `Excel` with all classes and enumerations.
    pub fn library(&self) -> Rc<Library> {
        self.0.library.get_or_init(build).clone()
    }
}

/// What Excel has and this application does not, such as data models, mail and lists on servers.
const MISSING: &str = include_str!("missing.txt");

fn build() -> Rc<Library> {
    let mut library = library_without_missing();
    library.complete(MISSING);
    Rc::new(library)
}

fn library_without_missing() -> Library {
    let mut library = Library::new("Excel", "Microsoft Excel 16.0 Object Library");
    application::add(&mut library);
    workbook::add(&mut library);
    sheets::add(&mut library);
    windows::add(&mut library);
    range::add(&mut library);
    format::add(&mut library);
    search::add_classes(&mut library);
    styles::add(&mut library);
    names::add(&mut library);
    comments::add(&mut library);
    lists::add(&mut library);
    rules::add(&mut library);
    page::add(&mut library);
    shapes::add(&mut library);
    charts::add(&mut library);
    pivots::add(&mut library);
    analysis::add(&mut library);
    extras::add(&mut library);
    dialogs::add(&mut library);
    enumerations::add(&mut library, enumerations::EXCEL);
    library
}
