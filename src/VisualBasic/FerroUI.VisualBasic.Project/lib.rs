//! The files that programs in Visual Basic are in.
//!
//! [`VisualBasicProject`] is a project in memory: its modules with their sources, its references
//! and its settings. Two kinds of files have one:
//!
//! * `vbaProject.bin`, the part of `.xlsm`, `.docm` and `.pptm` files with the macros ([MS-OVBA]):
//!   [`VisualBasicProject::from_binary`] and [`VisualBasicProject::to_binary`];
//! * the projects of Visual Basic 6, a `.vbp` file with its modules (`.bas`), classes (`.cls`) and
//!   forms (`.frm`, `.frx`): [`VisualBasicProject::open`] and [`VisualBasicProject::to_files`].
//!
//! With the feature `packages`, [`project_of`] and [`set_project`] work on the whole files of Office.
//!
//! [`VisualBasicProject::to_compiler`] gives a project to `ferroui-visualbasic-compiler`, and
//! an [`Executable`] is a compiled program without its sources. Nothing here runs a program.
//!
//! ```
//! use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
//!
//! let mut project = VisualBasicProject::new("VBAProject");
//! project.modules.push(ProjectModule::standard("Module1", "Sub Hello()\n    MsgBox \"Hello\"\nEnd Sub\n"));
//! let bytes = project.to_binary()?;
//! let back = VisualBasicProject::from_binary(&bytes)?;
//! assert_eq!(back.modules[0].code, project.modules[0].code);
//! # Ok::<(), ferroui_visualbasic_project::ProjectError>(())
//! ```

#![forbid(unsafe_code)]

mod app;
mod binary;
mod codepage;
mod compress;
mod designer;
#[cfg(feature = "packages")]
mod documents;
mod executable;
mod files;
mod model;
#[cfg(feature = "packages")]
mod package;
mod protect;
mod resources;
mod source;
#[cfg(test)]
mod tests;

pub use app::{add_app, App};
pub use codepage::CodePage;
pub use compress::{compress, decompress};
pub use designer::{DesignerNode, ObjectReference, Property, PropertyValue};
#[cfg(feature = "packages")]
pub use documents::{DOCUMENT_BASE, SHEET_BASE, WORKBOOK_BASE};
pub use executable::{Executable, ExecutableForm};
pub use ferroui_visualbasic_runtime::ModuleKind;
pub use model::{Designer, ProjectKind, ProjectModule, Reference, ReferenceKind, VisualBasicProject};
#[cfg(feature = "packages")]
pub use package::{has_project, project_of, set_project, set_project_bytes};
pub use protect::{Protection, StoredPassword};
pub use resources::{Resource, Resources};
pub use source::{join, split};

/// Why a project cannot be read or written.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ProjectError {
    /// The file is no project.
    NotAProject,
    /// What of the file cannot be read.
    Damaged(&'static str),
    /// A file of the project that is not there.
    Missing(String),
    /// The project has too much for its kind of file.
    TooLarge,
}

impl std::fmt::Display for ProjectError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::NotAProject => f.write_str("the file is no project of Visual Basic"),
            Self::Damaged(what) => write!(f, "the project is damaged: {what} cannot be read"),
            Self::Missing(file) => write!(f, "the project needs the file {file}"),
            Self::TooLarge => f.write_str("the project is too large"),
        }
    }
}

impl std::error::Error for ProjectError {}
