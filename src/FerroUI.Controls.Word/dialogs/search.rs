//! The formatting to look for, or to give to what is found.

use super::font::FontFields;
use super::form::{wide, Form};
use super::paragraph::ParagraphFields;
use super::DialogButtons;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_base::Ref;
use ferroui_word_model::edit::Format;
use ferroui_word_model::{ParagraphProps, RunProps};
use std::cell::Cell;
use std::rc::Rc;

/// Asks for the formatting of text. Fields that stay empty say nothing about it.
pub(crate) fn ask_font(
    editor: &Ref<WordEditor>,
    session: &Rc<WordSession>,
    start: &RunProps,
    title: &str,
    done: impl Fn(RunProps) + 'static,
) -> bool {
    let form = Form::new(editor, session);
    let font = |font: &Option<ferroui_word_model::FontRef>| {
        let font = font.as_ref()?;
        Some(session.ask(|editor| editor.resolver().font(font)))
    };
    let format = Format {
        run: start.clone(),
        font: font(&start.font_ascii),
        font_east_asia: font(&start.font_east_asia),
        ..Format::default()
    };
    let fields = Rc::new(FontFields::new(&form, &format, Vec::new()));
    let (own, last) = (fields.clone(), Cell::default());
    form.on_change(move || own.settle(&last));
    let (start, weak) = (start.clone(), Rc::downgrade(&form));
    let view = fields.view.clone();
    form.show(title, view, DialogButtons::default(), move || {
        let Some(form) = weak.upgrade() else {
            return true;
        };
        let mut run = start.clone();
        run.apply(&fields.props(&form));
        done(run);
        true
    })
}

/// Asks for the formatting of paragraphs.
pub(crate) fn ask_paragraph(
    editor: &Ref<WordEditor>,
    session: &Rc<WordSession>,
    start: &ParagraphProps,
    title: &str,
    done: impl Fn(ParagraphProps) + 'static,
) -> bool {
    let form = Form::new(editor, session);
    let fields = Rc::new(ParagraphFields::new(&form, start, Vec::new()));
    let own = fields.clone();
    form.on_change(move || own.settle());
    let start = start.clone();
    let view = wide(fields.view.clone(), 560.0);
    form.show(title, view, DialogButtons::default(), move || {
        let mut props = start.clone();
        props.apply(&fields.props());
        done(props);
        true
    })
}
