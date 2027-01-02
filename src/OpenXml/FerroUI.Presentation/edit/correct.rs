//! What is corrected while text is typed, as steps that can be undone.

use super::{Editor, ListKind, TextSelection};
use crate::show::LinkAction;
pub use ferroui_document_text::CorrectOptions;
use ferroui_document_text::{correct, curved_quote, Correction};
use ferroui_drawingml::text::{AutoNumber, Bullet, CharacterProperties, TextPosition, TextRange};

/// The list that begins with a sign.
fn list(sign: &str) -> Option<ListKind> {
    Some(match sign {
        "*" | "•" => ListKind::BULLETS[0].clone(),
        "-" => ListKind::Bullet('-', None),
        ">" => ListKind::BULLETS[5].clone(),
        "1." => ListKind::Number(AutoNumber::ArabicPeriod, None),
        "1)" => ListKind::Number(AutoNumber::ArabicParenRight, None),
        "a." => ListKind::Number(AutoNumber::AlphaLowerPeriod, None),
        "a)" => ListKind::Number(AutoNumber::AlphaLowerParenRight, None),
        "A." => ListKind::Number(AutoNumber::AlphaUpperPeriod, None),
        "i." => ListKind::Number(AutoNumber::RomanLowerPeriod, None),
        "I." => ListKind::Number(AutoNumber::RomanUpperPeriod, None),
        _ => return None,
    })
}

impl Editor {
    /// Types text as a key gives it, with the corrections after it. Each of them is a step of its
    /// own, so undo brings back what was really typed.
    pub fn type_text(&mut self, text: &str, options: &CorrectOptions) -> bool {
        if self.is_in_equation() {
            return self.insert_text(text);
        }
        let curved = options.quotes.then(|| curved_quote(&self.text_before_caret(), text)).flatten();
        if !self.insert_text(curved.unwrap_or(text)) {
            return false;
        }
        self.correct(text, options);
        true
    }

    /// Begins another paragraph as the key for it does: at an empty item, the list ends.
    pub fn type_paragraph(&mut self, options: &CorrectOptions) -> bool {
        if self.is_in_equation() {
            return self.insert_break(false);
        }
        if let Some((_, selection, body)) = self.edited_text() {
            let paragraph = &body.paragraphs[selection.focus.paragraph];
            if selection.is_caret() && paragraph.is_empty() {
                let has_bullet = !matches!(self.text_format().paragraph.bullet, None | Some(Bullet::None));
                if has_bullet && paragraph.properties.level() > 0 {
                    return self.indent(false);
                }
                if has_bullet
                    && self
                        .sheet()
                        .shape(self.state.selection.shapes[0])
                        .is_some_and(|shape| shape.placeholder.is_none())
                {
                    return self.set_list(None);
                }
            }
        }
        self.correct("\n", options);
        self.insert_break(false)
    }

    /// The text of the paragraph before the caret.
    fn text_before_caret(&self) -> String {
        let Some((_, selection, body)) = self.edited_text() else { return String::new() };
        let at = selection.to_range().start;
        body.text_in(TextRange::new(TextPosition::new(at.paragraph, 0), at))
    }

    fn correct(&mut self, typed: &str, options: &CorrectOptions) {
        let Some((_, selection, _)) = self.edited_text().filter(|(_, selection, _)| selection.is_caret()) else {
            return;
        };
        let before = self.text_before_caret();
        let in_list = !matches!(self.text_format().paragraph.bullet, None | Some(Bullet::None));
        let Some(correction) = correct(&before, typed, in_list, options) else { return };
        let caret = selection.focus;
        let range = |bytes: std::ops::Range<usize>| {
            let place = |at: usize| TextPosition::new(caret.paragraph, before[..at].encode_utf16().count());
            TextRange::new(place(bytes.start), place(bytes.end))
        };
        match correction {
            Correction::Replace(bytes, text) => self.correct_to(range(bytes), &text),
            Correction::Raise(bytes) => {
                let raised = range(bytes);
                self.run("AutoFormat", None, |editor| {
                    let Some((place, ..)) = editor.edited_text() else { return false };
                    let raises = |own: &mut CharacterProperties| own.baseline = Some(30_000);
                    editor.change_body(place, |body| body.change_characters(raised, raises)).is_some()
                });
            }
            Correction::Link(bytes, address) => {
                let selected = TextSelection::range(range(bytes));
                self.run("AutoFormat", None, |editor| {
                    editor.state.selection.text = Some(selected);
                    let is_linked = editor.set_link(Some(&LinkAction::Open(address)), None, false);
                    editor.state.selection.text = Some(TextSelection::caret(caret));
                    is_linked
                });
            }
            Correction::List(sign) => {
                let Some(kind) = list(&sign) else { return };
                let all = range(0..before.len());
                self.run("AutoFormat", None, |editor| {
                    let Some((place, ..)) = editor.edited_text() else { return false };
                    editor.change_body(place, |body| body.delete(all));
                    editor.state.selection.text = Some(TextSelection::caret(all.start));
                    editor.set_list(Some(&kind))
                });
            }
        }
    }

    /// Replaces a part of the paragraph before the caret, which stays where it is in the text.
    fn correct_to(&mut self, range: TextRange, text: &str) {
        self.run("AutoCorrect", None, |editor| {
            let Some((place, selection, body)) = editor.edited_text() else { return false };
            let look = body.characters_in(range).first().map(|first| std::sync::Arc::clone(&first.2));
            editor.change_body(place, |body| {
                let at = body.delete(range);
                body.insert(at, text, look)
            });
            let length = range.end.offset - range.start.offset;
            let moved = selection.focus.offset - length + text.encode_utf16().count();
            let caret = TextPosition::new(selection.focus.paragraph, moved);
            editor.state.selection.text = Some(TextSelection::caret(caret));
            true
        });
    }
}
