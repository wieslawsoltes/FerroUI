//! Presentations that their authors protect: files with a password to open them, and what is not to
//! be changed, because it is final or has a password to modify it. That is open for reading until the
//! user says otherwise.

use super::dialogs::Questions;
use super::PresentationEditor;
use crate::panes::form::{button, label};
use crate::util::solid;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{Color, TextWrapping};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::{Border, Button, Control, Dock, DockPanel, Panel, TextBlock, TextBox, ThemeVariantScope};
use ferroui_openxml_encryption::{decrypt, EncryptionError};
use ferroui_presentation::model::Presentation;
use std::cell::Cell;
use std::rc::Rc;

/// Why a presentation that could be changed is not.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    /// Its author said that it is finished.
    Final,
    /// It has a password to modify it, which was not given.
    Password,
}

impl Protection {
    fn about(self) -> (&'static str, &'static str) {
        match self {
            Self::Final => {
                ("The author marked this presentation as final. It is not meant to be changed.", "Edit Anyway")
            }
            Self::Password => ("This presentation is open for reading. Changes need a password.", "Enter Password…"),
        }
    }
}

/// What is in a file with a password.
fn decrypted(data: &[u8], password: &str) -> Result<Vec<u8>, EncryptionError> {
    if !Presentation::is_old_file(data) {
        return decrypt(data, password);
    }
    // Files of older versions are encrypted in parts, so only a presentation comes out of them.
    let mut document = Presentation::open_with_password(data, password)?;
    document.set_password(None);
    document.save().map_err(|_| EncryptionError::Damaged("the presentation cannot be read"))
}

/// The bar above the slide that says so.
pub(super) struct Notice {
    control: Ref<ThemeVariantScope>,
    text: Ref<TextBlock>,
    button: Ref<Button>,
}

/// A note has the color of paper for notes in the light and in the dark variant of a theme.
const PAPER: Color = Color::from_argb(255, 255, 244, 206);
const PAPER_EDGE: Color = Color::from_argb(255, 226, 205, 142);

impl Notice {
    pub(super) fn new(run: impl Fn() + 'static) -> Self {
        let text = label("");
        text.set_text_wrapping(TextWrapping::Wrap);
        text.set_vertical_alignment(VerticalAlignment::Center);
        text.set_foreground(Some(solid(Color::from_argb(255, 32, 31, 30))));
        let button = button("", run);
        button.set_margin(Thickness::new(8.0, 0.0, 0.0, 0.0));
        DockPanel::set_dock(&button, Dock::Right);
        let row = DockPanel::new();
        row.children().add(button.clone());
        row.children().add(text.clone());
        let border = Border::new();
        border.set_background(Some(solid(PAPER)));
        border.set_border_brush(Some(solid(PAPER_EDGE)));
        border.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
        border.set_padding(Thickness::new(12.0, 4.0, 8.0, 4.0));
        border.set_horizontal_alignment(HorizontalAlignment::Stretch);
        border.set_child(Some(row.upcast::<Control>()));
        let control = ThemeVariantScope::new();
        control.set_requested_theme_variant(Some(ThemeVariant::light()));
        control.set_child(Some(border.upcast::<Control>()));
        control.set_is_visible(false);
        Self { control, text, button }
    }

    pub(super) fn add_to(&self, panel: &Panel) {
        panel.children().add(self.control.clone());
    }

    fn show(&self, protection: Option<Protection>) {
        if let Some((text, answer)) = protection.map(Protection::about) {
            self.text.set_text(Some(text));
            self.button.set_content(Some(Rc::new(answer.to_owned())));
        }
        self.control.set_is_visible(protection.is_some());
    }
}

impl PresentationEditor {
    /// What keeps the presentation from being changed, beside
    /// [`is_read_only`](Self::is_read_only).
    pub fn protection(&self) -> Option<Protection> {
        self.protection.get()
    }

    /// Whether the presentation cannot be changed now: the editor is only for reading, or the
    /// presentation is protected.
    pub fn is_locked(&self) -> bool {
        self.is_read_only() || self.protection.get().is_some()
    }

    /// Looks at the presentation again after it was changed.
    pub(super) fn follow_protection(&self) {
        let session = self.session();
        let protection = session.and_then(|session| {
            session.read(|editor| match editor.document() {
                document if document.is_final() => Some(Protection::Final),
                document if document.has_write_password() && !self.is_unlocked.get() => Some(Protection::Password),
                _ => None,
            })
        });
        if self.protection.replace(protection) != protection {
            if let Some(notice) = &*self.notice.borrow() {
                notice.show(protection);
            }
            self.follow_lock();
        }
    }

    /// Tells the parts whether they can change something.
    pub(super) fn follow_lock(&self) {
        let is_locked = self.is_locked();
        self.slide_editor().set_is_read_only(is_locked);
        self.notes_box().set_is_read_only(is_locked);
        self.post_status();
    }

    /// Does what the user has to do before a protected presentation can be changed.
    pub(super) fn edit_anyway(&self) -> bool {
        match self.protection.get() {
            Some(Protection::Final) => self.mark_as_final(false),
            Some(Protection::Password) => self.ask_to_unlock(),
            None => false,
        }
    }

    pub(super) fn mark_as_final(&self, value: bool) -> bool {
        self.session().is_some_and(|session| {
            session.edit(|editor| {
                editor.change_document("Mark as Final", |document| {
                    document.set_final(value);
                    true
                })
            })
        })
    }

    /// Gives what is in a file to `take`, after it asked for the password when the file is encrypted.
    /// `take` also gets the password.
    pub(super) fn unlock(
        &self,
        title: &'static str,
        name: &str,
        data: Vec<u8>,
        take: impl FnOnce(&Self, Vec<u8>, Option<&str>) -> Result<(), String> + 'static,
    ) -> Result<(), String> {
        if !Presentation::needs_password(&data) {
            return take(self, data, None);
        }
        let questions = Questions::new();
        questions.add(text(&format!("{name} is protected. Enter its password to open it.")));
        let password = questions.password("Password");
        let wrong = questions.error("This is not the password.");
        let (first, take) = (password.clone().upcast(), Cell::new(Some(take)));
        self.ask("Password", &questions, &[("OK", false)], Some(first), move |this, _| {
            let given = password.text().unwrap_or_default();
            let opened = match decrypted(&data, &given) {
                Err(EncryptionError::WrongPassword) => {
                    wrong.set_is_visible(true);
                    return false;
                }
                Ok(data) => take.take().map_or(Ok(()), |take| take(this, data, Some(&given))),
                Err(error) => Err(error.to_string()),
            };
            if let Err(error) = opened {
                this.tell(title, &error);
            }
            true
        });
        Ok(())
    }

    /// Asks for the password to open the file with, which encrypts it. An empty one takes it away.
    pub(super) fn ask_for_open_password(&self) -> bool {
        self.ask_for_new_password(
            "Encrypt with Password",
            "The file is encrypted when it is saved, and cannot be opened without this password. Nobody can \
             recover it when it is lost. Without one, everyone can open the file.",
            |this, password| {
                let Some(session) = this.session() else { return };
                session.edit(|editor| {
                    editor.change_document("Encrypt with Password", |document| {
                        document.set_password(password);
                        true
                    })
                });
            },
        )
    }

    /// Asks for the password to modify the presentation.
    pub(super) fn ask_to_unlock(&self) -> bool {
        let questions = Questions::new();
        questions.add(text("Enter the password to change this presentation, or cancel to only read it."));
        let password = questions.password("Password");
        let wrong = questions.error("This is not the password.");
        let first = password.clone().upcast();
        self.ask("Password to Modify", &questions, &[("OK", false)], Some(first), move |this, _| {
            let Some(session) = this.session() else { return true };
            let given = password.text().unwrap_or_default();
            let is_right = session.read(|editor| editor.document().accepts_write_password(&given));
            wrong.set_is_visible(!is_right);
            if is_right {
                this.is_unlocked.set(true);
                this.follow_protection();
            }
            is_right
        })
    }

    /// Asks for a new password to modify the presentation. An empty one takes it away.
    pub(super) fn ask_for_write_password(&self) -> bool {
        self.ask_for_new_password(
            "Password to Modify",
            "Everyone can read the presentation. To change it, this password is needed. Without one, everyone can.",
            |this, password| {
                let Some(session) = this.session() else { return };
                this.is_unlocked.set(true);
                session.edit(|editor| {
                    editor.change_document("Password to Modify", |document| {
                        document.set_write_password(password);
                        true
                    })
                });
            },
        )
    }

    /// Asks for a password two times, as nobody sees what is typed.
    fn ask_for_new_password(&self, title: &str, about: &str, take: impl Fn(&Self, Option<&str>) + 'static) -> bool {
        let questions = Questions::new();
        questions.add(text(about));
        let password = questions.password("Password");
        let again = questions.password("Password again");
        let wrong = questions.error("The passwords are not the same.");
        let first = password.clone().upcast();
        self.ask(title, &questions, &[("OK", false)], Some(first), move |this, _| {
            let given = password.text().unwrap_or_default();
            let is_same = given == again.text().unwrap_or_default();
            wrong.set_is_visible(!is_same);
            if is_same {
                take(this, Some(given.as_str()).filter(|password| !password.is_empty()));
            }
            is_same
        })
    }
}

/// A text of several lines above the questions.
pub(super) fn text(text: &str) -> Ref<TextBlock> {
    let label = label(text);
    label.set_max_width(380.0);
    label.set_text_wrapping(TextWrapping::Wrap);
    label.set_horizontal_alignment(HorizontalAlignment::Left);
    label
}

impl Questions {
    /// A box for a password.
    pub(super) fn password(&self, name: &str) -> Ref<TextBox> {
        let input = self.text(name, "");
        input.set_password_char('\u{2022}');
        input
    }

    /// What was wrong with an answer, which is seen later.
    pub(super) fn error(&self, about: &str) -> Ref<TextBlock> {
        let error = text(about);
        error.set_foreground(Some(solid(Color::from_argb(255, 209, 52, 56))));
        error.set_is_visible(false);
        self.add(error.clone());
        error
    }
}
