//! Copies of the presentation while it has changes that are not saved, and those that were left behind
//! when the program or the computer stopped.

use super::dialogs::Questions;
use super::protection::text;
use super::PresentationEditor;
use crate::panes::form::label;
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::utilities::{DateTime, DateTimeKind};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Control, ListBox, StackPanel};
use ferroui_controls_office::{recovered_copies, RecoveredCopy, RecoveryCopy};
use ferroui_presentation::model::Presentation;
use std::cell::{Cell, RefCell};
use std::io;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

const TITLE: &str = "Document Recovery";
/// The ticks of a [`DateTime`] where the time of the system begins, and how many a second has.
const EPOCH: i64 = 621_355_968_000_000_000;
const TICKS: i64 = 10_000_000;

/// Where the copies are, and the one of this editor.
pub(super) struct Recovery {
    folder: PathBuf,
    copy: RefCell<Option<RecoveryCopy>>,
    /// The version of the presentation that is in the copy.
    version: Cell<Option<u64>>,
    _timer: Subscription,
}

impl Recovery {
    fn clear(&self) {
        self.version.set(None);
        if let Some(copy) = &mut *self.copy.borrow_mut() {
            copy.clear();
        }
    }
}

/// A time of a file as the clock of the computer shows it.
fn time_text(time: SystemTime) -> Option<String> {
    let seconds = i64::try_from(time.duration_since(UNIX_EPOCH).ok()?.as_secs()).ok()?;
    let time = DateTime::from_ticks_kind(EPOCH + seconds.checked_mul(TICKS)?, DateTimeKind::Utc).to_local_time();
    let (date, clock) = ((time.year(), time.month(), time.day()), (time.hour(), time.minute()));
    Some(format!("{}-{:02}-{:02} {:02}:{:02}", date.0, date.1, date.2, clock.0, clock.1))
}

impl PresentationEditor {
    /// Keeps a copy of the presentation in a folder while it has changes that are not saved, for when the
    /// program or the computer stops. The copy is written `every` so often when something changed, and
    /// deleted when the presentation is saved or closed. Any number of editors and programs can have the
    /// same folder. `None` keeps no copies.
    pub fn set_recovery(&self, folder: Option<&Path>, every: Duration) {
        let recovery = folder.map(|folder| {
            let weak = self.to_ref().downgrade();
            let write = move || {
                let Some(this) = weak.upgrade() else { return false };
                // What did not work now is tried again the next time.
                let _ = this.write_recovery();
                true
            };
            Recovery {
                folder: folder.to_owned(),
                copy: RefCell::default(),
                version: Cell::default(),
                _timer: DispatcherTimer::run(write, every, DispatcherPriority::BACKGROUND),
            }
        });
        *self.recovery.borrow_mut() = recovery.map(Rc::new);
        self.post_status();
    }

    /// Whether the editor keeps copies.
    pub(super) fn has_recovery(&self) -> bool {
        self.recovery.borrow().is_some()
    }

    /// Writes the copy of the presentation now, when there is something that is neither saved nor in the
    /// copy. The file is made beside the user interface.
    ///
    /// # Errors
    ///
    /// The folder cannot be written to, or the copy before this one could not be written.
    pub fn write_recovery(&self) -> io::Result<()> {
        let recovery = self.recovery.borrow();
        let (Some(recovery), Some(session)) = (&*recovery, self.session()) else { return Ok(()) };
        let before = recovery.copy.borrow_mut().as_mut().map_or(Ok(()), RecoveryCopy::finish);
        if before.is_err() {
            recovery.version.set(None);
        }
        if !session.read(|editor| editor.is_modified()) {
            recovery.clear();
            return before;
        }
        if recovery.version.get() == Some(session.read(|editor| editor.version())) {
            return before;
        }
        let document = session.document();
        let path = session.path();
        let name = path.as_ref().and_then(|path| path.file_name()).map(|name| name.to_string_lossy().into_owned());
        let title =
            || document.slides().next().and_then(|slide| slide.title()).filter(|title| !title.trim().is_empty());
        let name = name.or_else(title).unwrap_or_else(|| "Presentation".to_owned());
        let mut copy = recovery.copy.borrow_mut();
        let copy = match &mut *copy {
            Some(copy) => copy,
            none => none.insert(RecoveryCopy::new(&recovery.folder)?),
        };
        copy.write(&name, path.as_deref(), move || document.save().map_err(io::Error::other))?;
        recovery.version.set(Some(session.read(|editor| editor.version())));
        before
    }

    /// Deletes the copy when what is in it is saved, or belongs to another presentation.
    pub(super) fn follow_recovery(&self, is_other: bool) {
        if let (Some(recovery), Some(session)) = (&*self.recovery.borrow(), self.session()) {
            if is_other || !session.read(|editor| editor.is_modified()) {
                recovery.clear();
            }
        }
    }

    /// Shows the copies in the folder of [`Self::set_recovery`] that were left behind, to open them or to
    /// delete them. Returns whether there are any.
    pub fn show_recovered(&self) -> bool {
        let folder = self.recovery.borrow().as_ref().map(|recovery| recovery.folder.clone());
        let copies = folder.map(|folder| recovered_copies(&folder)).unwrap_or_default();
        !copies.is_empty() && self.ask_for_recovered(copies)
    }

    /// Does [`Self::show_recovered`], and says when there is nothing to show.
    pub(super) fn recover(&self) -> bool {
        if !self.show_recovered() {
            self.tell(TITLE, "There are no presentations that were not saved.");
        }
        true
    }

    fn ask_for_recovered(&self, copies: Vec<RecoveredCopy>) -> bool {
        let questions = Questions::new();
        questions.add(text("These presentations had changes that were not saved when the program stopped."));
        let list = ListBox::new();
        list.set_max_height(300.0);
        for copy in &copies {
            let row = StackPanel::new();
            row.children().add(label(&copy.name));
            let time = copy.time.and_then(time_text).unwrap_or_default();
            let about = label(&time);
            about.set_opacity(0.7);
            row.children().add(about);
            AutomationProperties::set_name(&row, Some(&format!("{} {time}", copy.name)));
            list.items().add(Some(Rc::new(row.upcast::<Control>())));
        }
        list.set_selected_index(0);
        questions.add(list.clone());
        let copies = RefCell::new(copies);
        self.ask(TITLE, &questions, &[("Open", false), ("Delete", true)], None, move |this, deletes| {
            let index = usize::try_from(list.selected_index()).ok().filter(|index| *index < copies.borrow().len());
            let Some(index) = index else { return false };
            let copy = copies.borrow_mut().remove(index);
            if deletes {
                copy.delete();
                let others = copies.take();
                if !others.is_empty() {
                    this.ask_for_recovered(others);
                }
            } else if let Err(error) = this.open_recovered(copy) {
                this.tell(TITLE, &error);
            }
            true
        })
    }

    /// Opens a copy as the presentation that it was made of. It stays until that one is saved.
    fn open_recovered(&self, copy: RecoveredCopy) -> Result<(), String> {
        let session = self.session().ok_or("the editor has no place for it")?;
        let data = copy.read().map_err(|error| error.to_string())?;
        let name = copy.name.clone();
        self.unlock(TITLE, &name, data, move |this, data, password| {
            let mut document = Presentation::open(data).map_err(|error| error.to_string())?;
            document.set_password(password);
            let weak = this.to_ref().downgrade();
            this.leave(move || {
                session.open(document, copy.path.as_deref());
                session.edit(|editor| editor.mark_changed());
                if let Some(recovery) = weak.upgrade().as_ref().and_then(|this| this.recovery.borrow().clone()) {
                    *recovery.copy.borrow_mut() = Some(copy.take_over());
                }
            });
            Ok(())
        })
    }
}
