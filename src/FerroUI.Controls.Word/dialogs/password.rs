//! The password of an encrypted file.

use super::form::{above, column, later, text, wide, Form, View};
use super::DialogButtons;
use crate::word_editor::WordEditor;
use ferroui_base::media::TextWrapping;
use ferroui_base::Ref;
use ferroui_controls::TextBlock;
use std::rc::Rc;

/// What is wrong with the password, once it is.
fn warning(message: &str) -> Ref<TextBlock> {
    let view = TextBlock::new();
    view.set_text(Some(message));
    view.set_text_wrapping(TextWrapping::Wrap);
    view.set_is_visible(false);
    view
}

/// Gives the document a password, or takes it away.
pub(super) fn open(form: &Rc<Form>) -> bool {
    let session = form.session.clone();
    let known = session.password();
    let known = known.as_deref().unwrap_or_default();
    let (first, again) = (
        form.line(Some(known)).secret(),
        form.line(Some(known)).secret(),
    );
    let wrong = warning("The passwords are not the same.");
    let mut parts: Vec<View> = vec![
        text("The file is encrypted, and only those who know the password can open it."),
        above("Password", first.view()),
        above("Reenter password to confirm", again.view()),
        wrong.clone().upcast(),
        text("A lost password cannot be found again, and nobody can open the document without it."),
    ];
    if !known.is_empty() {
        parts.push(text(
            "Without a password the file is not encrypted any more.",
        ));
    }
    let field = first.clone();
    later(move || {
        field.text_box().focus();
    });
    form.show(
        "Encrypt with Password",
        wide(column(parts), 380.0),
        DialogButtons::default(),
        move || {
            let password = first.get();
            if password != again.get() {
                wrong.set_is_visible(true);
                return false;
            }
            session.set_password(Some(password.as_str()).filter(|password| !password.is_empty()));
            true
        },
    )
}

/// What came out of a password.
pub(crate) enum Unlocked {
    Open,
    Wrong,
    /// It is no use to ask again.
    Failed(String),
}

impl WordEditor {
    /// Asks for the password of a file until it is right.
    pub(crate) fn ask_password(
        &self,
        title: &'static str,
        name: &str,
        unlock: impl Fn(&WordEditor, &str) -> Unlocked + 'static,
    ) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let form = Form::new(&self.to_ref(), &session);
        let password = form.line(Some("")).secret();
        let wrong = warning("The password is not correct.");
        let view = column([
            above(
                &format!("Enter the password to open {name}"),
                password.view(),
            ),
            wrong.clone().upcast(),
        ]);
        let field = password.clone();
        later(move || {
            field.text_box().focus();
        });
        let weak = self.to_ref().downgrade();
        form.show(
            "Password",
            wide(view, 380.0),
            DialogButtons::default(),
            move || {
                let Some(this) = weak.upgrade() else {
                    return true;
                };
                match unlock(&this, &password.get()) {
                    Unlocked::Open => true,
                    Unlocked::Wrong => {
                        wrong.set_is_visible(true);
                        password.text_box().select_all();
                        false
                    }
                    Unlocked::Failed(error) => {
                        later(move || this.tell(title, &error));
                        true
                    }
                }
            },
        )
    }
}
