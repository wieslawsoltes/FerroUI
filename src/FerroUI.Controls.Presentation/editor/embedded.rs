//! The file of an object that is edited under the slide.

use super::PresentationEditor;
use crate::objects::{built_in, empty_workbook, ObjectEditor, ObjectEditorFactory, ObjectHost};
use crate::panes::flat_button;
use crate::panes::form::label;
use crate::session::PresentationSession;
use ferroui_base::layout::{Orientation, VerticalAlignment};
use ferroui_base::media::FontWeight;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{Control, Dock, DockPanel, StackPanel};
use ferroui_presentation::edit::{ObjectPicture, Selection};
use ferroui_presentation::model::{ObjectFile, ObjectInfo, SheetRef};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

/// Files from this size on are written only after a pause, as each time takes a while.
const LARGE: usize = 1 << 20;
const PAUSE: Duration = Duration::from_millis(400);

/// An object whose file is open.
pub(super) struct Embedded {
    view: SheetRef,
    shape: u32,
    /// The slide shows an icon, whatever is in the file.
    is_icon: bool,
    editor: Rc<dyn ObjectEditor>,
    control: Ref<Control>,
    /// The part of the file, to see whether somebody else changed it.
    part: RefCell<Option<Arc<[u8]>>>,
    /// How large what is seen of the file is by itself.
    size: Cell<(i64, i64)>,
    /// Whether what changes comes from here.
    is_writing: Cell<bool>,
    /// The editor has something that is not in the slide yet.
    is_changed: Cell<bool>,
    /// Writes it after a pause.
    timer: RefCell<Option<Subscription>>,
}

/// What is under the slide: a heading with what can be done, and the editor itself.
pub(super) fn frame_below(
    owner: &PresentationEditor,
    title: &str,
    actions: Vec<Ref<Control>>,
    content: Ref<Control>,
    close: fn(&PresentationEditor),
) -> Ref<Control> {
    let heading = DockPanel::new();
    heading.set_margin(Thickness::new(10.0, 4.0, 4.0, 4.0));
    let button = flat_button("✕", "Close");
    let weak = owner.to_ref().downgrade();
    button.click(move |_, _| {
        if let Some(owner) = weak.upgrade().filter(|owner| owner.finish_below()) {
            close(&owner);
        }
    });
    DockPanel::set_dock(&button, Dock::Right);
    heading.children().add(button);
    let row = StackPanel::new();
    row.set_orientation(Orientation::Horizontal);
    row.set_spacing(8.0);
    row.set_vertical_alignment(VerticalAlignment::Center);
    let title = label(title);
    title.set_font_weight(FontWeight::SemiBold);
    row.children().add(title);
    for action in actions {
        row.children().add(action);
    }
    heading.children().add(row);
    let frame = DockPanel::new();
    DockPanel::set_dock(&heading, Dock::Top);
    frame.children().add(heading);
    frame.children().add(content);
    frame.upcast()
}

impl PresentationEditor {
    /// Adds an editor for embedded files with some extensions, such as `docx`. It is asked before the
    /// ones for workbooks and presentations that are always there. `make` returns none when a file
    /// cannot be read.
    pub fn add_object_editor(
        &self,
        extensions: &[&str],
        make: impl Fn(&ObjectHost, &ObjectFile) -> Option<Rc<dyn ObjectEditor>> + 'static,
    ) {
        let extensions = extensions.iter().map(|extension| extension.to_ascii_lowercase()).collect();
        self.object_editors.borrow_mut().insert(0, (extensions, Rc::new(make)));
    }

    fn object_factory(&self, extension: &str) -> Option<ObjectEditorFactory> {
        let own = self.object_editors.borrow();
        let own = own.iter().find(|(extensions, _)| extensions.iter().any(|known| known == extension));
        own.map(|(_, make)| Rc::clone(make)).or_else(|| built_in(extension))
    }

    /// Whether there is an editor for the file of an object.
    pub(super) fn can_edit_object(&self, object: &ObjectInfo) -> bool {
        object.link.is_none() && self.object_factory(&object.extension).is_some()
    }

    /// What a slide shows of a file. There is none when the presentation crate knows it itself.
    pub(super) fn object_picture(&self, file: &ObjectFile) -> Option<ObjectPicture> {
        let extension = file.extension();
        if matches!(extension.as_str(), "pptx" | "pptm" | "sldx" | "ppt") {
            return None;
        }
        self.object_factory(&extension)?(&ObjectHost::new(self), file)?.picture()
    }

    /// The editor of the object whose file is open.
    pub fn object_editor(&self) -> Option<Rc<dyn ObjectEditor>> {
        self.embedded.borrow().as_ref().map(|open| Rc::clone(&open.editor))
    }

    pub(super) fn object_control(&self) -> Option<Ref<Control>> {
        self.embedded.borrow().as_ref().map(|open| open.control.clone())
    }

    /// Opens the file of the selected object under the slide.
    pub(super) fn open_object(&self) -> bool {
        let Some(session) = self.session().filter(|_| !self.is_locked()) else { return false };
        let found = session.read(|editor| {
            let id = editor.selection().single()?;
            let view = editor.view();
            Some((view, id, editor.object()?, editor.object_file()?, editor.object_part(view, id)))
        });
        let Some((view, shape, about, file, part)) = found else { return false };
        if self.embedded.borrow().as_ref().is_some_and(|open| (open.view, open.shape) == (view, shape)) {
            self.focus_object();
            return true;
        }
        self.close_object();
        let Some(make) = self.object_factory(&file.extension()) else { return false };
        let Some(editor) = make(&ObjectHost::new(self), &file) else {
            self.tell("Edit Object", &format!("{} cannot be read.", file.name));
            return false;
        };
        self.close_chart_data();
        let size = if about.is_icon { None } else { editor.picture() }.map_or((0, 0), |picture| picture.size);
        let control = frame_below(self, &file.name, editor.actions(), editor.control(), Self::close_object);
        self.embedded.replace(Some(Rc::new(Embedded {
            view,
            shape,
            is_icon: about.is_icon,
            editor,
            control,
            part: RefCell::new(part),
            size: Cell::new(size),
            is_writing: Cell::new(false),
            is_changed: Cell::new(false),
            timer: RefCell::default(),
        })));
        self.arrange_parts();
        self.post_status();
        // The editor takes the keys once it has its place.
        let weak = self.to_ref().downgrade();
        let focus = move || {
            if let Some(this) = weak.upgrade() {
                this.focus_object();
            }
        };
        Dispatcher::ui_thread().post_local(focus, DispatcherPriority::INPUT);
        true
    }

    fn focus_object(&self) {
        if let Some(editor) = self.object_editor() {
            editor.focus();
        }
    }

    /// Embeds a workbook with nothing in it, and opens its cells.
    pub(super) fn insert_spreadsheet(&self) -> bool {
        let (Some(session), Some(file)) = (self.session(), empty_workbook()) else { return false };
        let picture = self.object_picture(&file);
        session.edit(|editor| editor.insert_object(&file, picture.as_ref(), None)).is_some() && self.open_object()
    }

    /// Closes the file of an object, with what was changed in the slide.
    pub(super) fn close_object(&self) {
        self.write_object();
        if self.embedded.replace(None).is_some() {
            self.arrange_parts();
            self.post_status();
            self.focus_slide();
        }
    }

    /// Something of the open file changed: the slide follows as soon as there is nothing else to do.
    pub(crate) fn object_changed(&self) {
        let Some(open) = self.embedded.borrow().clone() else { return };
        let is_large = open.part.borrow().as_ref().is_some_and(|part| part.len() >= LARGE);
        let is_first = !open.is_changed.replace(true);
        let weak = self.to_ref().downgrade();
        let write = move || {
            // What is typed just now is not finished yet.
            if let Some(this) = weak.upgrade() {
                this.write_changes();
            }
        };
        if is_large {
            *open.timer.borrow_mut() = Some(DispatcherTimer::run_once(write, PAUSE, DispatcherPriority::BACKGROUND));
        } else if is_first {
            Dispatcher::ui_thread().post_local(write, DispatcherPriority::BACKGROUND);
        }
    }

    /// Takes what is typed into the cells of a chart or into the file of an object. Returns whether
    /// nothing is typed any more.
    pub(super) fn finish_below(&self) -> bool {
        self.chart_data_editor().is_none_or(|cells| cells.grid().finish_edit())
            && self.object_editor().is_none_or(|editor| editor.finish())
    }

    /// Writes what was changed in the open file of an object, and what is being typed there or in the
    /// data of a chart, into the presentation now. This happens by itself a moment after each change,
    /// and before each command of the editor.
    pub fn write_object(&self) {
        self.finish_below();
        self.write_changes();
    }

    fn write_changes(&self) {
        let (Some(open), Some(session)) = (self.embedded.borrow().clone(), self.session()) else { return };
        if !open.is_changed.take() {
            return;
        }
        drop(open.timer.take());
        let Some(file) = open.editor.file() else {
            self.tell("Edit Object", "The file of this object cannot be written.");
            return;
        };
        let picture = if open.is_icon { None } else { open.editor.picture() };
        let (before, now) = (open.size.get(), picture.as_ref().map_or((0, 0), |picture| picture.size));
        let growth = |before: i64, now: i64| if before > 0 && now > 0 { now as f64 / before as f64 } else { 1.0 };
        let growth = (growth(before.0, now.0), growth(before.1, now.1));
        open.is_writing.set(true);
        let (view, shape) = (open.view, open.shape);
        let part = session.edit(|editor| {
            // It is not the same object when somebody removed it or moved its slide.
            let is_same = editor.object_part(view, shape) == *open.part.borrow();
            (is_same && editor.change_object(view, shape, &file, picture.as_ref(), growth))
                .then(|| editor.object_part(view, shape))
        });
        if let Some(part) = part {
            open.size.set(now);
            *open.part.borrow_mut() = part;
        }
        open.is_writing.set(false);
    }

    /// Closes the file when another shape is selected, and shows what somebody else did to it, such as
    /// an undone step.
    pub(super) fn follow_object(&self, session: &PresentationSession) {
        let Some(open) = self.embedded.borrow().clone() else { return };
        if open.is_writing.get() {
            return;
        }
        let (is_here, part, file) = session.read(|editor| {
            let is_here = editor.view() == open.view && *editor.selection() == Selection::shape(open.shape);
            let part = if is_here { editor.object_part(open.view, open.shape) } else { None };
            let is_same = part == *open.part.borrow();
            (is_here, part, if is_here && !is_same { editor.object_file() } else { None })
        });
        if !is_here || part.is_none() {
            self.close_object();
            return;
        }
        let Some(file) = file else { return };
        open.is_changed.set(false);
        *open.part.borrow_mut() = part;
        if !open.editor.open(&file) {
            self.close_object();
            return;
        }
        if !open.is_icon {
            open.size.set(open.editor.picture().map_or((0, 0), |picture| picture.size));
        }
    }
}
