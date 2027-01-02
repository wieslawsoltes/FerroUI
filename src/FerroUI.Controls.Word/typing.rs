//! What typed text becomes: quotes, dashes, lists, links and lines, as steps that can be undone.

use ferroui_document_text::{correct, curved_quote, CorrectOptions, Correction};
use ferroui_word_model::edit::{Action, Editor, Selection};
use ferroui_word_model::{
    AbstractList, Border, BorderKind, Color, Hyperlink, NumberFormat, ParagraphBorders,
    ParagraphProps, Position, RunProps, TextRange, VerticalPosition,
};
use std::ops::Range;
use std::sync::Arc;

/// The list that begins with a sign.
fn list(sign: &str) -> Option<AbstractList> {
    use NumberFormat::{Decimal, LowerLetter, LowerRoman, UpperLetter, UpperRoman};
    Some(match sign {
        "*" | "•" => AbstractList::usual_bullets(),
        "-" => AbstractList::bullets("-", None),
        ">" => AbstractList::bullets("\u{27A2}", None),
        "1." => AbstractList::numbers(Decimal, "%1."),
        "1)" => AbstractList::numbers(Decimal, "%1)"),
        "a." => AbstractList::numbers(LowerLetter, "%1."),
        "a)" => AbstractList::numbers(LowerLetter, "%1)"),
        "A." => AbstractList::numbers(UpperLetter, "%1."),
        "i." => AbstractList::numbers(LowerRoman, "%1."),
        "I." => AbstractList::numbers(UpperRoman, "%1."),
        _ => return None,
    })
}

/// The line that three or more of a sign make.
fn line(text: &str) -> Option<Border> {
    let sign = text.chars().next()?;
    if text.chars().count() < 3 || text.chars().any(|other| other != sign) {
        return None;
    }
    let (kind, size) = match sign {
        '-' => (BorderKind::Single, 6),
        '_' => (BorderKind::Single, 12),
        '=' => (BorderKind::Double, 6),
        '*' => (BorderKind::Dotted, 24),
        '#' => (BorderKind::ThinThickThinMediumGap, 24),
        '~' => (BorderKind::Wave, 6),
        _ => return None,
    };
    Some(Border {
        kind,
        size,
        space: 1,
        color: Color::Auto,
        ..Border::NONE
    })
}

/// The text of the paragraph before the caret. Characters that stand for objects are kept, so
/// that the letters have their places.
fn before_caret(editor: &Editor) -> String {
    let start = editor.selection().range().start;
    let Some(paragraph) = editor.document().paragraph(&start) else {
        return String::new();
    };
    String::from_utf16_lossy(&paragraph.text[..(start.offset as usize).min(paragraph.len())])
}

/// Types text as a key gives it, with the corrections after it. Each of them is a step of its own,
/// so undo brings back what was really typed.
pub(crate) fn type_text(editor: &mut Editor, text: &str, options: &CorrectOptions) -> bool {
    let curved = options
        .quotes
        .then(|| curved_quote(&before_caret(editor), text))
        .flatten();
    if !editor.insert_text(curved.unwrap_or(text)) {
        return false;
    }
    correct_typed(editor, text, options);
    true
}

/// Begins another paragraph as the key for it does.
pub(crate) fn type_paragraph(editor: &mut Editor, options: &CorrectOptions) -> bool {
    if options.symbols && editor.selection().is_caret() && draw_line(editor) {
        return true;
    }
    correct_typed(editor, "\n", options);
    editor.new_paragraph()
}

/// Makes the signs the paragraph has a line below the one before.
fn draw_line(editor: &mut Editor) -> bool {
    let caret = editor.selection().focus.clone();
    let Some(paragraph) = editor.document().paragraph(&caret) else {
        return false;
    };
    if paragraph.len() != caret.offset as usize {
        return false;
    }
    let Some(line) = line(&String::from_utf16_lossy(&paragraph.text)) else {
        return false;
    };
    let before = editor
        .document()
        .story(caret.story)
        .and_then(|story| story.previous(&caret.path));
    let over = ParagraphProps {
        borders: Some(Arc::new(ParagraphBorders {
            bottom: Some(line),
            ..ParagraphBorders::default()
        })),
        ..ParagraphProps::default()
    };
    editor.end_typing();
    editor.change(Action::Correct, |editor| {
        let all = Selection::new(caret.with_offset(0), caret.clone());
        editor.select(all);
        editor.delete_backward(None);
        match before.filter(|path| path.is_beside(&caret.path)) {
            Some(path) => {
                editor.set_caret(Position::new(caret.story, path, 0));
                editor.format_paragraphs(&over);
                editor.set_caret(caret.with_offset(0));
            }
            None => {
                editor.format_paragraphs(&over);
                editor.new_paragraph();
                let none = ParagraphProps {
                    borders: Some(Arc::new(ParagraphBorders {
                        bottom: Some(Border::NONE),
                        ..ParagraphBorders::default()
                    })),
                    ..ParagraphProps::default()
                };
                editor.format_paragraphs(&none);
            }
        }
    });
    true
}

fn correct_typed(editor: &mut Editor, typed: &str, options: &CorrectOptions) {
    if !editor.selection().is_caret() {
        return;
    }
    let before = before_caret(editor);
    let in_list = editor.in_list();
    let Some(correction) = correct(&before, typed, in_list, options) else {
        return;
    };
    let caret = editor.selection().focus.clone();
    let range = |bytes: Range<usize>| {
        let place = |at: usize| caret.with_offset(before[..at].encode_utf16().count());
        TextRange::new(place(bytes.start), place(bytes.end))
    };
    editor.end_typing();
    match correction {
        Correction::Replace(bytes, text) => {
            let range = range(bytes);
            let moved = text.encode_utf16().count() as i64
                - i64::from(range.end.offset - range.start.offset);
            editor.change(Action::Correct, |editor| {
                editor.select_range(range);
                editor.insert_text(&text);
                let offset = (i64::from(caret.offset) + moved).max(0) as usize;
                editor.set_caret(caret.with_offset(offset));
            });
        }
        Correction::Raise(bytes) => {
            let over = RunProps {
                vertical: Some(VerticalPosition::Superscript),
                ..RunProps::default()
            };
            editor.change(Action::Correct, |editor| {
                editor.format_range(&range(bytes), &over)
            });
        }
        Correction::Link(bytes, address) => {
            let behind = before[bytes.end..].encode_utf16().count();
            let range = range(bytes);
            editor.change(Action::Correct, |editor| {
                editor.select_range(range);
                editor.set_link(&Hyperlink::to(&address), None);
                let end = editor.selection().range().end;
                editor.set_caret(end.with_offset(end.offset as usize + behind));
            });
        }
        Correction::List(sign) => {
            let Some(list) = list(&sign) else { return };
            editor.change(Action::Correct, |editor| {
                editor.select(Selection::new(caret.with_offset(0), caret.clone()));
                editor.delete_backward(None);
                editor.toggle_list(&list);
            });
        }
    }
    // The next letter begins another step.
    editor.end_typing();
}
