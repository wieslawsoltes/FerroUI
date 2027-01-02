//! Styles: new ones, what they look like, and which one is for what.

use super::font::FontFields;
use super::form::{above, column, grid, heading, pile, row, wide, Form};
use super::paragraph::{sample, ParagraphFields};
use super::preview::{select_paragraph, Preview};
use super::DialogButtons;
use crate::commands::WordCommand;
use ferroui_word_model::edit::{Editor, Format};
use ferroui_word_model::*;
use std::rc::Rc;
use std::sync::Arc;

/// What a new style is for.
#[derive(Clone, Copy, PartialEq)]
enum Use {
    Paragraph,
    Character,
    /// A paragraph, and with its characters also a part of one.
    Linked,
    Table,
}

/// Opens the dialog for a style, or for a new one with the formatting of the selection.
pub(super) fn open(form: &Rc<Form>, id: Option<&str>) -> bool {
    let session = form.session.clone();
    let known = id.and_then(|id| session.read(|editor| editor.document().styles.get(id).cloned()));
    let is_new = known.is_none();
    let style = match known {
        Some(style) => (*style).clone(),
        None => {
            let Some(style) = session.read(draft) else {
                return false;
            };
            style
        }
    };
    if style.kind == StyleKind::Table {
        return super::table_style::open(form, id);
    }
    let styles: Vec<(Str, Str, StyleKind)> = session.read(|editor| {
        let document = editor.document();
        let all = document.styles.iter().filter(|style| !style.hidden);
        let mut all: Vec<_> = all
            .map(|style| (style.id.clone(), style.name.clone(), style.kind))
            .collect();
        all.sort_by_key(|(_, name, _)| name.to_lowercase());
        all
    });
    let name = form.line(Some(&style.name));
    // The name of a style of the program is what other programs know it by.
    name.enable(is_new || style.custom);
    let of_kind = |kind: StyleKind| {
        styles
            .iter()
            .filter(move |(_, _, other)| *other == kind)
            .map(|(id, name, _)| (Some(id.clone()), &**name))
    };
    let bases: Vec<(Option<Str>, &str)> = [(None, "(no style)")]
        .into_iter()
        .chain(of_kind(style.kind).filter(|(id, _)| id.as_ref() != Some(&style.id)))
        .collect();
    let based = form.choice(&bases, Some(&style.based_on));
    // Character styles are based on others of their kind.
    let letters: Vec<(Option<Str>, &str)> = of_kind(StyleKind::Character).collect();
    let usual = session.read(|editor| {
        let usual = editor.document().styles.default_style(StyleKind::Character);
        usual.map(|style| style.id.clone())
    });
    let based_letters = form.choice(&letters, Some(&usual));
    let bases = pile([based.view(), based_letters.view()]);
    based_letters.view().set_is_visible(false);
    let nexts: Vec<(Option<Str>, &str)> = [(None, "(the same)")]
        .into_iter()
        .chain(of_kind(StyleKind::Paragraph))
        .collect();
    let next_now = style.next.clone().filter(|next| *next != style.id);
    let next = form.choice(&nexts, Some(&next_now));
    let is_paragraph = style.kind == StyleKind::Paragraph;
    next.enable(is_paragraph);
    let quick = form.check("Add to the Styles gallery", Some(style.quick));
    let auto = form.check("Automatically update", Some(style.auto_redefine));
    auto.enable(is_paragraph);
    let new_kind = form.choice(
        &[
            (Use::Paragraph, "Paragraph"),
            (Use::Character, "Character"),
            (Use::Linked, "Linked (paragraph and character)"),
            (Use::Table, "Table"),
        ],
        Some(&Use::Paragraph),
    );
    let kind = match style.kind {
        StyleKind::Paragraph if style.link.is_some() => "Linked (paragraph and character)",
        StyleKind::Paragraph => "Paragraph",
        StyleKind::Character => "Character",
        StyleKind::Table => "Table",
        StyleKind::Numbering => "List",
    };
    let kind = if is_new {
        new_kind.view()
    } else {
        super::form::text(kind)
    };

    // The formatting as text of the style has it.
    let format = session.ask(|editor| match style.kind {
        _ if is_new => editor.format(),
        StyleKind::Character => Format::of(
            editor.resolver(),
            &Arc::default(),
            &Arc::new(RunProps {
                style: Some(style.id.clone()),
                ..RunProps::default()
            }),
        ),
        StyleKind::Paragraph => Format::of(
            editor.resolver(),
            &Arc::new(ParagraphProps {
                style: Some(style.id.clone()),
                ..ParagraphProps::default()
            }),
            &Arc::default(),
        ),
        // What a table gives its text has no style of its own.
        _ => Format::of(editor.resolver(), &style.props.paragraph, &style.props.run),
    });
    let preview = Preview::sized(&session, 560.0, 96.0);
    let properties = column([
        grid(
            "*,*",
            [
                above("Name", name.view()),
                above("Style type", kind),
                above("Style based on", bases),
                above("Style for following paragraph", next.view()),
            ],
        ),
        row([quick.view(), auto.view()]),
    ]);
    let font_fields = Rc::new(FontFields::new(form, &format, Vec::new()));
    let paragraph_fields =
        is_paragraph.then(|| Rc::new(ParagraphFields::new(form, &format.paragraph, Vec::new())));
    let mut pages = vec![("Style", properties), ("Font", font_fields.view.clone())];
    if let Some(fields) = &paragraph_fields {
        pages.push(("Paragraph", fields.view.clone()));
    }
    let pages = super::form::tabs(pages);
    let tabs = pages.clone();
    let view = wide(
        column([pages.upcast(), heading("Preview"), preview.clone().upcast()]),
        580.0,
    );

    let changed = {
        let (font_fields, paragraph_fields) = (font_fields.clone(), paragraph_fields.clone());
        let (style, weak) = (style.clone(), Rc::downgrade(form));
        let (name, based, next) = (name.clone(), based.clone(), next.clone());
        let (quick, auto) = (quick.clone(), auto.clone());
        let (new_kind, based_letters) = (new_kind.clone(), based_letters.clone());
        move || {
            let mut style = style.clone();
            let text = name.get();
            if !text.trim().is_empty() {
                style.name = text.trim().into();
            }
            if let Some(based) = based.changed() {
                style.based_on = based;
            }
            if let Some(next) = next.changed() {
                style.next = next;
            }
            style.quick = quick.is_on();
            style.auto_redefine = auto.is_on();
            if let Some(form) = weak.upgrade() {
                let run = font_fields.props(&form);
                Arc::make_mut(&mut style.props.run).apply(&run);
            }
            if let Some(fields) = &paragraph_fields {
                Arc::make_mut(&mut style.props.paragraph).apply_over(&fields.props());
            }
            if is_new && new_kind.get() == Some(Use::Character) {
                style.kind = StyleKind::Character;
                (style.based_on, style.next) = (based_letters.get().flatten(), None);
                (style.auto_redefine, style.props.paragraph) = (false, Arc::default());
            }
            style
        }
    };
    let base = sample(&preview, form);
    let (own, last) = (changed.clone(), std::cell::Cell::default());
    let (weak, chosen) = (Rc::downgrade(form), new_kind.clone());
    form.on_change(move || {
        if chosen.get() == Some(Use::Table) {
            if let Some(form) = weak.upgrade() {
                form.change_to(WordCommand::NewTableStyleDialog);
            }
            return;
        }
        let is_letters = chosen.get() == Some(Use::Character);
        if is_new {
            based.view().set_is_visible(!is_letters);
            based_letters.view().set_is_visible(is_letters);
            next.enable(!is_letters);
            auto.enable(!is_letters);
            if let Some(page) = tabs.container_from_index(2) {
                page.set_is_visible(!is_letters);
            }
        }
        font_fields.settle(&last);
        if let Some(fields) = &paragraph_fields {
            fields.settle();
        }
        let style = own();
        let mut editor = Editor::new(base.clone());
        let id = style.id.clone();
        editor.put_style(style);
        select_paragraph(&mut editor, 1);
        if is_paragraph {
            editor.clear_format();
        }
        editor.set_style(&id);
        preview.show(editor.document());
    });
    let title = if is_new {
        "Create New Style"
    } else {
        "Modify Style"
    };
    form.show(title, view, DialogButtons::default(), move || {
        let style = changed();
        let is_taken = session.read(|editor| {
            let other = editor.document().styles.by_name(&style.name);
            other.is_some_and(|other| other.id != style.id)
        });
        if is_taken || style.name.is_empty() {
            return false;
        }
        session.edit(|editor| {
            editor.change(ferroui_word_model::edit::Action::Style, |editor| {
                let id = style.id.clone();
                editor.put_style(style);
                if is_new && new_kind.get() == Some(Use::Linked) {
                    editor.link_style(&id);
                }
                if is_new {
                    editor.set_style(&id);
                }
            });
        });
        true
    })
}

/// A new style with the formatting at the caret.
fn draft(editor: &Editor) -> Option<Style> {
    let document = editor.document();
    let at = &editor.selection().range().start;
    let paragraph = document.paragraph(at)?;
    let mut number = 1;
    let name = loop {
        let name = format!("Style{number}");
        if document.styles.by_name(&name).is_none() {
            break name;
        }
        number += 1;
    };
    let id = document.styles.free_id(&name);
    let mut style = Style::new(StyleKind::Paragraph, id, name);
    style.custom = true;
    style.quick = true;
    style.based_on = paragraph.props.style.clone().or_else(|| {
        let usual = document.styles.default_style(StyleKind::Paragraph);
        usual.map(|style| style.id.clone())
    });
    let mut props = (*paragraph.props).clone();
    (props.style, props.change, props.frame) = (None, None, None);
    style.props.paragraph = Arc::new(props);
    let run = paragraph
        .spans()
        .find(|(start, run)| start + run.length as usize > at.offset as usize)
        .map_or(&paragraph.mark, |(_, run)| &run.props);
    let mut run = (**run).clone();
    (run.style, run.change) = (None, None);
    style.props.run = Arc::new(run);
    Some(style)
}
