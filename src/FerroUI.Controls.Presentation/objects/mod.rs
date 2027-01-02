//! Editors for the files of other programs that are embedded in a slide.

mod cells;
mod slides;

use crate::commands::EditorCommand;
use crate::editor::PresentationEditor;
use ferroui_base::{Ref, WeakRef};
use ferroui_controls::Control;
pub use ferroui_presentation::edit::ObjectPicture;
pub use ferroui_presentation::model::ObjectFile;
use ferroui_presentation::render::SlideRenderer;
use std::rc::Rc;

/// Edits the file of an object under the slide, such as the cells of a workbook.
///
/// Workbooks and presentations have one. An application can add one for the files of another program
/// with [`PresentationEditor::add_object_editor`].
pub trait ObjectEditor {
    /// What is shown under the slide.
    fn control(&self) -> Ref<Control>;

    /// Buttons beside the name of the file.
    fn actions(&self) -> Vec<Ref<Control>> {
        Vec::new()
    }

    /// Shows another version of the file, such as the one before a step that was undone. Returns
    /// whether it can be read.
    fn open(&self, file: &ObjectFile) -> bool;

    /// Takes what is still being typed into the file, such as the text of a cell. This comes before the
    /// file is closed and before each command around. Returns whether nothing is typed any more: an
    /// editor can refuse a text, and say why.
    fn finish(&self) -> bool {
        true
    }

    /// The file with all that was changed.
    fn file(&self) -> Option<ObjectFile>;

    /// What a slide shows of the file.
    fn picture(&self) -> Option<ObjectPicture>;

    /// Gives the keys to the editor.
    fn focus(&self);
}

/// Makes an editor for a file, or none when it cannot be read.
pub(crate) type ObjectEditorFactory = Rc<dyn Fn(&ObjectHost, &ObjectFile) -> Option<Rc<dyn ObjectEditor>>>;

/// The presentation editor around an [`ObjectEditor`].
#[derive(Clone)]
pub struct ObjectHost {
    owner: WeakRef<PresentationEditor>,
}

impl ObjectHost {
    pub(crate) fn new(owner: &PresentationEditor) -> Self {
        Self { owner: owner.to_ref().downgrade() }
    }

    /// Says that the file or what is seen of it changed. The slide follows a moment later.
    pub fn changed(&self) {
        if let Some(owner) = self.owner.upgrade() {
            owner.object_changed();
        }
    }

    /// Runs a command of the presentation around, such as [`EditorCommand::Save`], whose file is the
    /// one that the object is in. Returns whether it did something.
    pub fn execute(&self, command: EditorCommand) -> bool {
        self.owner.upgrade().is_some_and(|owner| owner.execute(command))
    }

    /// What draws the slides, with the fonts and pictures that it knows.
    pub(crate) fn renderer(&self) -> Option<Rc<SlideRenderer>> {
        Some(self.owner.upgrade()?.session()?.renderer())
    }
}

/// The extensions of files that are edited here, and what makes their editors.
pub(crate) fn built_in(extension: &str) -> Option<ObjectEditorFactory> {
    match extension {
        "xlsx" | "xlsm" => Some(Rc::new(|host, file| Some(cells::Cells::open_file(host, file)?))),
        "pptx" | "pptm" | "sldx" | "ppt" => Some(Rc::new(|host, file| Some(slides::Slides::open_file(host, file)?))),
        _ => None,
    }
}

/// A workbook with nothing in it.
pub(crate) fn empty_workbook() -> Option<ObjectFile> {
    cells::empty_workbook()
}
