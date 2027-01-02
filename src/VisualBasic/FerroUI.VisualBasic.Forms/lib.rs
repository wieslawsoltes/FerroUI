//! Forms of Visual Basic without their windows.
//!
//! * [`Schema`] describes the controls: the properties with the values they have at first, the
//!   methods and the events. The controls of Microsoft Forms 2.0, which the macros of Office use,
//!   are [`Schema::office`].
//! * [`FormItem`] is a form, a control, a page or a tab with its state. It is the object that a
//!   program uses, and a window that shows it follows it with a [`FormView`]. What the user does
//!   goes through its functions, which raise the events of the program.
//! * [`forms_library`] has the members of the controls for the compiler and the machine.
//! * [`office`] reads and writes the forms in the projects of Office ([MS-OFORMS]) as the tree of
//!   controls that a form of Visual Basic 6 has in its `.frm` file.
//!
//! Nothing here draws. `ferroui-controls-visualbasic` has the windows of forms and their designer.

#![forbid(unsafe_code)]

mod library;
mod live;
pub mod office;
mod schema;

pub use library::{forms_library, standard_objects};
pub use live::{
    picture_of, Change, ClipboardRequest, CloseReason, DataObject, FontObject, FontStyle, FormData, FormItem, FormRequest,
    FormView, PictureObject, Question, ReturnValue, Rows, Stage, Task,
};
pub use schema::{ItemClass, Kind, PropertyInfo, Schema, Setting};

/// Why a form cannot be read or written.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum FormError {
    /// What of the form cannot be read.
    Damaged(&'static str),
    /// A control has more than its file can hold.
    TooLong,
}

impl std::fmt::Display for FormError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Damaged(what) => write!(f, "the form is damaged: {what}"),
            Self::TooLong => f.write_str("a control of the form has more than a file can hold"),
        }
    }
}

impl std::error::Error for FormError {}
