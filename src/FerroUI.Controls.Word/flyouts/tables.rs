//! Galleries for tables.

use super::gallery::{palette, Choice, Gallery};
use super::sample::{Frame, Samples};
use super::WordFlyout;
use crate::colors::Colors;
use crate::commands::WordCommand as C;
use crate::session::WordSession;
use crate::word_editor::WordEditor;
use ferroui_base::Ref;
use ferroui_controls::{Control, StackPanel};
use ferroui_controls_office::{PaletteColor, TableSizePicker};
use ferroui_word_model::edit::Editor;
use ferroui_word_model::{
    builtin_style, table_style_names, Color, LineRule, ParagraphProps, RunProps, Shading, Str,
    StyleKind,
};
use std::rc::Rc;

/// A table style of the gallery: its identifier, unless the document does not have it yet, and
/// its name.
type TableStyle = (Option<Str>, Str);

/// The styles in the groups of the gallery.
fn styles(session: &WordSession) -> [(&'static str, Vec<TableStyle>); 4] {
    session.read(|editor| {
        let styles = &editor.document().styles;
        let mut own: Vec<TableStyle> = Vec::new();
        for style in styles.iter() {
            let is_shown = style.kind == StyleKind::Table && !style.hidden;
            if is_shown && builtin_style(&style.name).is_none() && !is_usual(&style.name) {
                own.push((Some(style.id.clone()), style.name.clone()));
            }
        }
        let (mut plain, mut grids, mut lists) = (Vec::new(), Vec::new(), Vec::new());
        for name in table_style_names() {
            let known = styles.by_name(&name);
            let style = (known.map(|style| style.id.clone()), Str::from(&*name));
            if name.starts_with("Grid Table") {
                grids.push(style);
            } else if name.starts_with("List Table") {
                lists.push(style);
            } else {
                plain.push(style);
            }
        }
        [
            ("Custom", own),
            ("Plain Tables", plain),
            ("Grid Tables", grids),
            ("List Tables", lists),
        ]
    })
}

fn is_usual(name: &str) -> bool {
    name.eq_ignore_ascii_case("Normal Table")
}

fn give_style(editor: &mut Editor, (id, name): &TableStyle) {
    let id = id.clone().or_else(|| {
        let known = editor.document().styles.by_name(name);
        known.map(|style| style.id.clone())
    });
    let id = id.or_else(|| {
        let style = builtin_style(name)?;
        let id = style.id.clone();
        editor.put_style(style);
        Some(id)
    });
    if let Some(id) = id {
        editor.set_table_style(&id);
    }
}

pub(super) fn style_gallery(session: &Rc<WordSession>) -> Option<Gallery> {
    let (now, look) = session.read(|editor| {
        let props = editor.table_props()?;
        Some((props.style.clone(), props.look))
    })?;
    let samples = Samples::new(session);
    let mut gallery = Gallery::new((56.0, 42.0), 7);
    let (mut chosen, mut index) = (None, 0);
    for (title, styles) in styles(session) {
        let choices = styles.into_iter().map(|style| {
            if style.0.is_some() && style.0 == now {
                chosen = Some(index);
            }
            index += 1;
            let seen = style.clone();
            let draw = samples.tile(Frame::paper(132.0, 96.0).margins(6.0, 6.0), move |editor| {
                let mut small = RunProps::default();
                small.set_size(12);
                editor.insert_table(5, 5);
                editor.change_table(|table| {
                    table.look = look;
                    // Its own distances would make the cells wider than they are.
                    table.indent = None;
                });
                editor.select_table();
                editor.format_text(&small);
                editor.format_paragraphs(&ParagraphProps {
                    before: Some(0),
                    after: Some(0),
                    line: Some(240),
                    line_rule: Some(LineRule::Exact),
                    ..ParagraphProps::default()
                });
                give_style(editor, &seen);
            });
            let name = crate::panes::shown_name(&style.1);
            Choice::new(name, draw, move |editor| give_style(editor, &style))
        });
        let choices: Vec<Choice> = choices.collect();
        if !choices.is_empty() {
            gallery = gallery.part(title, choices);
        }
    }
    Some(
        gallery
            .selected(chosen)
            .row("Clear", "ClearTable", |editor| {
                if let Some(session) = editor.session() {
                    session.edit(Editor::clear_table_style);
                }
            })
            .rows(&[C::TableDialog]),
    )
}

pub(super) fn set_shading(editor: &mut Editor, colors: &Colors, color: PaletteColor) {
    let shading = match color {
        PaletteColor::None => Shading::fill(Color::Auto),
        color => Shading::fill(colors.to_model(color)),
    };
    if editor.selected_cells().is_some() {
        editor.change_cells(|cell| cell.shading = Some(shading));
    } else if editor.selection().is_caret() {
        editor.format_paragraphs(&ParagraphProps {
            shading: Some(shading),
            ..ParagraphProps::default()
        });
    } else {
        // Whole paragraphs have the color up to their edges, and words behind the text.
        let range = editor.selection().range();
        if range.start.path == range.end.path {
            editor.format_text(&RunProps {
                shading: Some(shading),
                ..RunProps::default()
            });
        } else {
            editor.format_paragraphs(&ParagraphProps {
                shading: Some(shading),
                ..ParagraphProps::default()
            });
        }
    }
}

pub(super) fn shading_palette(
    editor: &WordEditor,
    session: &Rc<WordSession>,
    flyout: WordFlyout,
    done: &Rc<dyn Fn()>,
) -> Ref<Control> {
    let colors = Rc::new(Colors::of(session));
    palette(
        editor,
        (false, Some("No Color")),
        None,
        done,
        move |editor, color| set_shading(editor, &colors, color),
        move |editor, color| editor.remember_choice(flyout, color),
    )
    .upcast()
}

/// The size of a new table, chosen on a grid.
pub(super) fn picker(editor: &WordEditor, done: &Rc<dyn Fn()>) -> Ref<Control> {
    let picker = TableSizePicker::new();
    let weak = editor.to_ref().downgrade();
    picker
        .previewed(move |size| {
            let editor = weak.upgrade();
            let Some(session) = editor.and_then(|editor| editor.session()) else {
                return;
            };
            match size {
                Some((columns, rows)) => session.preview(Some(&|editor: &mut Editor| {
                    editor.insert_table(rows, columns);
                })),
                None => session.preview(None),
            }
        })
        .detach();
    let (weak, close) = (editor.to_ref().downgrade(), Rc::clone(done));
    picker
        .picked(move |columns, rows| {
            let Some(editor) = weak.upgrade() else { return };
            let Some(session) = editor.session() else {
                return;
            };
            close();
            session.preview(None);
            session.edit(|editor| editor.insert_table(rows, columns));
            editor.canvas().focus();
        })
        .detach();
    let stack = StackPanel::new();
    stack.children().add(picker);
    let rows = [C::InsertTableDialog, C::TextToTableDialog]
        .map(super::gallery::Row::Command)
        .into();
    super::gallery::add_rows(&stack, rows, editor, done);
    stack.upcast()
}
