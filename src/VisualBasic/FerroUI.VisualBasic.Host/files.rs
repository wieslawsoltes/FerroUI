//! Requests for files that the user chooses.

use ferroui_visualbasic_runtime::{Fault, Outcome, Request, Value};
use std::rc::Rc;

/// Files of a kind, such as `Excel Files` with `*.xlsx;*.xlsm`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FileFilter {
    pub name: String,
    /// The patterns with `;` between them.
    pub patterns: String,
}

impl FileFilter {
    /// The filters of a text such as `Text Files (*.txt),*.txt,All Files (*.*),*.*`.
    pub fn parse(text: &str) -> Vec<Self> {
        let parts: Vec<&str> = text.split(',').map(str::trim).collect();
        let pairs = parts.as_chunks::<2>().0.iter();
        pairs.map(|[name, patterns]| Self { name: (*name).to_owned(), patterns: (*patterns).to_owned() }).collect()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileRequestKind {
    /// A file that is there.
    Open,
    /// Several files that are there.
    OpenSeveral,
    /// The name of a file to write.
    Save,
    Folder,
}

type Finish = Box<dyn Fn(Option<Vec<String>>) -> Outcome>;

/// A question for a file. A macro asks it with [`Request::Host`].
pub struct FileRequest {
    pub kind: FileRequestKind,
    pub title: String,
    pub filters: Vec<FileFilter>,
    /// The filter to begin with.
    pub filter: usize,
    /// The name or the folder to begin with.
    pub name: String,
    finish: Finish,
}

impl FileRequest {
    /// A question whose answer is the value that `finish` makes of the chosen paths, which are
    /// `None` when the user cancels.
    pub fn new(
        kind: FileRequestKind,
        title: impl Into<String>,
        finish: impl Fn(Option<Vec<String>>) -> Outcome + 'static,
    ) -> Self {
        Self { kind, title: title.into(), filters: Vec::new(), filter: 0, name: String::new(), finish: Box::new(finish) }
    }

    /// Lets the macro wait for the answer.
    pub fn ask(self) -> Fault {
        Fault::ask(Request::Host(Rc::new(self)))
    }

    /// The answer for [`crate::Macros::answer`].
    pub fn finish(&self, chosen: Option<Vec<String>>) -> Outcome<Value> {
        (self.finish)(chosen)
    }
}
