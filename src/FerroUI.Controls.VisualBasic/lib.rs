//! Visual Basic in applications that are made with FerroUI.
//!
//! [`MacroRunner`] runs the macros of a document without blocking the application, and shows what
//! they ask the user: message boxes, boxes for a text, and files. It shows them on a [`Desk`], a
//! layer above the content of the application, so that they look the same in a window, on a phone
//! and in a browser. [`MacroList`] lists the macros and runs them.

// The markup of other crates names the types of this crate by the name of the crate.
extern crate self as ferroui_controls_visualbasic;

mod boxes;
mod desk;
#[cfg(feature = "editor")]
mod editor;
mod environment;
#[cfg(feature = "forms")]
mod forms;
mod list;
mod record;
mod register_types;
mod runner;
mod rust_paths;
mod security;
mod style;
#[cfg(test)]
mod tests;

pub use boxes::{MessageButton, MessageIcon, MessageOptions};
pub use desk::{Desk, DeskWindow, WindowOptions, WindowState};
#[cfg(feature = "editor")]
pub use editor::{
    CodeOptions, EditorDocument, EditorHost, EditorOnDemand, EditorPane, EditorProperty, MarkMargin, VisualBasicCommand,
    VisualBasicEditor, VisualBasicIcon,
};
pub use environment::RunnerEnvironment;
#[cfg(feature = "forms")]
pub use forms::{FormControl, FormList};
pub use list::{MacroAction, MacroList, MacroListOptions};
pub use record::{NameCheck, NewMacro, RecordOptions};
pub use register_types::{register_types, ASSEMBLY};
pub use runner::{MacroDebugger, MacroRunner, MacroSurface};
pub use security::{MacroBar, MacroSecurity};
