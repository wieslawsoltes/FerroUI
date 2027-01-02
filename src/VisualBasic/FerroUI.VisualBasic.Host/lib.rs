//! What applications that run macros share.
//!
//! [`Macros`] are the macros of one document: its project, whether the user lets them run, the
//! machine that runs them, the handlers of its events and the functions that its formulas call. An
//! application gives the libraries and the objects through [`MacroApplication`], and drives the
//! macros with [`Macros::step`], which never blocks: a message box, an input box, a form and a
//! pause are requests that the application answers when it has the answer.
//!
//! [`enumerations`] has the constants of the object models of Office, and [`office_library`] the
//! objects that its applications share: file dialogs, command bars and the properties of documents.
//!
//! With the feature `forms` the forms of a project can be used without anything of the
//! application: [`Macros`] gives their controls to the compiler, and makes their objects.
//!
//! ```
//! use ferroui_visualbasic_host::{MacroApplication, Macros};
//! use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
//! use ferroui_visualbasic_runtime::{NoEnvironment, Progress, Value};
//! use std::rc::Rc;
//!
//! struct Application;
//! impl MacroApplication for Application {
//!     fn environment(&self) -> Rc<dyn ferroui_visualbasic_runtime::Environment> {
//!         Rc::new(NoEnvironment)
//!     }
//! }
//!
//! let mut project = VisualBasicProject::new("VBAProject");
//! project.modules.push(ProjectModule::standard("Module1", "Function Twice(x)\nTwice = x * 2\nEnd Function\n"));
//! let macros = Macros::new(Rc::new(Application));
//! macros.set_project(Some(project));
//! macros.set_enabled(true);
//! macros.start("Twice", vec![Value::Long(21)]).unwrap();
//! assert!(matches!(macros.step(1000), Progress::Finished(Value::Long(42))));
//! ```

mod bars;
#[cfg(feature = "charts")]
pub mod charts;
#[cfg(feature = "drawing")]
pub mod drawing;
pub mod enumerations;
mod files;
#[cfg(feature = "forms")]
mod forms;
mod macros;
mod office;
#[cfg(feature = "packages")]
mod package_properties;
mod properties;
mod questions;
#[cfg(test)]
mod tests;
#[cfg(all(test, feature = "forms"))]
mod tests_of_classic_forms;
#[cfg(all(test, feature = "forms"))]
mod tests_of_forms;

pub use bars::{BarControl, BarControlKind, CommandBar, CommandBars};
pub use ferroui_visualbasic_compiler::Scope;
pub use files::{FileFilter, FileRequest, FileRequestKind};
pub use macros::{parse_macro_name, MacroApplication, MacroError, MacroInfo, MacroName, Macros};
pub use office::{office_library, FileDialog};
#[cfg(feature = "packages")]
pub use package_properties::{PackageOwner, PackageProperties};
pub use properties::{DocumentProperties, PropertyStore};
pub use questions::{Prompt, Question};
