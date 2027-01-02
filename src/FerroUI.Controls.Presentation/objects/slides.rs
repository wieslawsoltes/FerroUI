//! Presentations that are embedded in a slide.

use super::{ObjectEditor, ObjectFile, ObjectHost, ObjectPicture};
use crate::commands::EditorCommand;
use crate::editor::PresentationEditor;
use crate::export::ExportOptions;
use crate::session::PresentationSession;
use ferroui_base::reactive::Subscription;
use ferroui_base::Ref;
use ferroui_controls::Control;
use ferroui_presentation::model::{Presentation, SheetRef};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// The pixels of the picture of a slide for each unit: 1920 pixels of a wide slide.
const SCALE: f64 = 1.5;

/// The slides of an embedded presentation.
pub(super) struct Slides {
    session: Rc<PresentationSession>,
    editor: Ref<PresentationEditor>,
    name: RefCell<String>,
    /// Whether what changes comes from opening a file.
    is_opening: Cell<bool>,
    changes: RefCell<Vec<Subscription>>,
}

/// The presentation in a file.
fn read(file: &ObjectFile) -> Option<Presentation> {
    Presentation::open(file.data.clone()).ok().filter(|document| document.slide_count() > 0)
}

impl Slides {
    pub fn open_file(host: &ObjectHost, file: &ObjectFile) -> Option<Rc<Self>> {
        let session = PresentationSession::with_renderer(host.renderer()?, read(file)?);
        let editor = PresentationEditor::new();
        editor.set_shows_notes(false);
        editor.set_list_width(130.0);
        editor.set_session(Some(&session));
        let this = Rc::new(Self {
            session: Rc::clone(&session),
            editor: editor.clone(),
            name: RefCell::new(today_name(file)),
            is_opening: Cell::new(false),
            changes: RefCell::default(),
        });
        let (weak, own) = (Rc::downgrade(&this), host.clone());
        let change = session.changed(move |change| {
            if change.document && weak.upgrade().is_some_and(|this| !this.is_opening.get()) {
                own.changed();
            }
        });
        let host = host.clone();
        let request = editor.command_requested(move |request| {
            // The presentation has no file of its own.
            use EditorCommand as C;
            if matches!(request.command, C::Save | C::SaveAs | C::Open | C::NewPresentation) {
                request.handle();
                host.execute(request.command);
            }
        });
        this.changes.borrow_mut().extend([change, request]);
        Some(this)
    }
}

/// The name of the file, which is saved in the format of today.
fn today_name(file: &ObjectFile) -> String {
    match file.name.rsplit_once('.') {
        Some((stem, extension)) if extension.eq_ignore_ascii_case("ppt") => format!("{stem}.pptx"),
        _ => file.name.clone(),
    }
}

impl ObjectEditor for Slides {
    fn control(&self) -> Ref<Control> {
        self.editor.clone().upcast()
    }

    fn open(&self, file: &ObjectFile) -> bool {
        let Some(document) = read(file) else { return false };
        let slide = self.session.read(|editor| editor.slide()).unwrap_or(0).min(document.slide_count() - 1);
        self.is_opening.set(true);
        self.session.open(document, None);
        self.session.edit(|editor| editor.set_view(SheetRef::Slide(slide)));
        self.is_opening.set(false);
        *self.name.borrow_mut() = today_name(file);
        true
    }

    fn finish(&self) -> bool {
        // An object in one of these slides can be open as well.
        self.editor.write_object();
        true
    }

    fn file(&self) -> Option<ObjectFile> {
        let data = self.session.document().save().ok()?;
        Some(ObjectFile::new(&self.name.borrow(), data))
    }

    fn picture(&self) -> Option<ObjectPicture> {
        let data = self.session.slide_png(0, ExportOptions { scale: SCALE, ..ExportOptions::default() }).ok()?;
        let size = self.session.read(|editor| editor.document().slide_size());
        Some(ObjectPicture { data: data.into(), size, is_icon: false })
    }

    fn focus(&self) {
        self.editor.focus_slide();
    }
}
