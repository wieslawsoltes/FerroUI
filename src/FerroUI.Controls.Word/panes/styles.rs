//! The pane with the styles of the document: one click gives the selected text a style.

use super::rows::Rows;
use super::solid;
use super::{flat_button, Pane};
use crate::describe::{describe_paragraph, describe_run};
use crate::dialogs::form::{boxed, row, Check, Choice, Form, View};
use crate::menus::Entry;
use crate::session::SessionChange;
use crate::WordCommand;
use ferroui_base::input::InputElement;
use ferroui_base::layout::{HorizontalAlignment, VerticalAlignment};
use ferroui_base::media::{Color, FontFamily, FontStyle, FontWeight, TextTrimming};
use ferroui_base::{Point, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Dock, DockPanel, TextBlock, ToolTip};
use ferroui_word_model::edit::{Editor, Format};
use ferroui_word_model::*;
use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::{Rc, Weak};
use std::sync::Arc;

/// Which styles are in the list.
#[derive(Clone, Copy, PartialEq)]
enum Which {
    Recommended,
    Used,
    Document,
    All,
}

/// A style in the list.
#[derive(Clone, PartialEq)]
struct Item {
    /// Absent for a style of the program that the document does not have yet.
    id: Option<Str>,
    name: Str,
    kind: StyleKind,
    is_linked: bool,
    look: Option<Look>,
}

/// What of a style its name shows.
#[derive(Clone, PartialEq)]
struct Look {
    font: Option<Str>,
    /// Half-points.
    size: i32,
    bold: bool,
    italic: bool,
    color: Option<[u8; 3]>,
}

struct Styles {
    pane: Weak<Pane>,
    rows: Rows,
    which: Choice<Which>,
    previews: Check,
    items: RefCell<Rc<[Item]>>,
    is_dark: Cell<bool>,
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let form = &pane.form;
    let which = form.choice(
        &[
            (Which::Recommended, "Recommended"),
            (Which::Used, "In use"),
            (Which::Document, "In this document"),
            (Which::All, "All styles"),
        ],
        Some(&Which::Recommended),
    );
    AutomationProperties::set_name(&which.view(), Some("Styles to show"));
    let previews = form.check("Show preview", Some(true));
    let clear = flat_button("Clear All", "Clear All Formatting");
    let weak = Rc::downgrade(pane);
    clear.click(move |_, _| {
        if let Some(editor) = weak.upgrade().and_then(|pane| pane.editor()) {
            editor.run(WordCommand::ClearFormat);
        }
    });
    let new = flat_button("New Style\u{2026}", "Create a style from the formatting");
    let weak = Rc::downgrade(pane);
    new.click(move |_, _| {
        if let Some(editor) = weak.upgrade().and_then(|pane| pane.editor()) {
            editor.run(WordCommand::NewStyleDialog);
        }
    });
    let choice = which.view();
    choice.set_margin(Thickness::new(10.0, 2.0, 10.0, 4.0));
    pane.add(Dock::Top, choice);
    let reveal = flat_button("Inspect", WordCommand::RevealPane.name());
    let weak = Rc::downgrade(pane);
    reveal.click(move |_, _| {
        if let Some(editor) = weak.upgrade().and_then(|pane| pane.editor()) {
            editor.run(WordCommand::RevealPane);
        }
    });
    let under = row([new.upcast(), clear.upcast(), reveal.upcast()]);
    under.set_margin(Thickness::new(6.0, 2.0, 6.0, 6.0));
    pane.add(Dock::Bottom, under);
    let check = previews.view();
    check.set_margin(Thickness::new(10.0, 2.0, 10.0, 0.0));
    pane.add(Dock::Bottom, check);
    let rows = Rows::new();
    AutomationProperties::set_name(&rows.view, Some("Styles"));
    pane.set_focus(rows.view.clone().upcast());
    pane.fill(rows.view.clone().upcast());

    let this = Rc::new(Styles {
        pane: Rc::downgrade(pane),
        rows,
        which,
        previews,
        items: RefCell::new(Rc::new([])),
        is_dark: Cell::new(false),
    });
    let weak = Rc::downgrade(&this);
    this.rows.on_pick(move |index| {
        if let Some(this) = weak.upgrade() {
            this.give(index);
        }
    });
    let weak = Rc::downgrade(pane);
    this.rows.on_enter(move |_| {
        if let Some(editor) = weak.upgrade().and_then(|pane| pane.editor()) {
            editor.canvas().focus();
        }
    });
    let weak = Rc::downgrade(&this);
    this.rows
        .view
        .add_handler(InputElement::context_requested_event(), move |_, e| {
            let Some(this) = weak.upgrade() else { return };
            let editor = this.pane.upgrade().and_then(|pane| pane.editor());
            let Some(editor) = editor else { return };
            this.show_menu(e.try_get_position(Some(&editor)).unwrap_or_default());
            e.set_handled(true);
        });
    let weak = Rc::downgrade(&this);
    form.on_change(move || {
        if let Some(this) = weak.upgrade() {
            this.find(true);
        }
    });
    pane.on_update(move |change: SessionChange| {
        if change.document {
            this.find(false);
        }
        this.mark_here();
    });
}

/// The styles that the text of a document has.
fn used(document: &Document) -> HashSet<Str> {
    let mut used = HashSet::new();
    let mut note = |id: &Option<Str>| {
        if let Some(id) = id {
            if !used.contains(id) {
                used.insert(id.clone());
            }
        }
    };
    let usual = document.styles.default_style(StyleKind::Paragraph);
    note(&usual.map(|style| style.id.clone()));
    for story in document.shown_stories() {
        let Some(story) = document.story(story) else {
            continue;
        };
        story.visit_paragraphs(&mut |paragraph| {
            note(&paragraph.props.style);
            for run in &paragraph.runs {
                note(&run.props.style);
            }
        });
    }
    used
}

fn look_of(editor: &mut Editor, style: &Style) -> Look {
    let (mut paragraph, mut run) = (ParagraphProps::default(), RunProps::default());
    match style.kind {
        StyleKind::Character => run.style = Some(style.id.clone()),
        _ => paragraph.style = Some(style.id.clone()),
    }
    let resolver = editor.resolver();
    let format = Format::of(resolver, &Arc::new(paragraph), &Arc::new(run));
    let color = format.run.color.as_ref();
    Look {
        font: format.font.clone(),
        size: format.run.size.unwrap_or(22),
        bold: format.run.bold == Some(true),
        italic: format.run.italic == Some(true),
        color: color.and_then(|color| resolver.rgb(color)),
    }
}

impl Styles {
    fn form(&self) -> Option<Rc<Form>> {
        Some(self.pane.upgrade()?.form.clone())
    }

    /// Makes the list again when it is another one.
    fn find(self: &Rc<Self>, always: bool) {
        let Some(form) = self.form() else { return };
        let which = self.which.get().unwrap_or(Which::Recommended);
        let shows_looks = self.previews.is_on();
        let editor = form.editor.upgrade();
        let is_dark = editor.is_some_and(|editor| super::is_dark(&editor));
        let items: Rc<[Item]> = form
            .session
            .ask(|editor| items_of(editor, which, shows_looks))
            .into();
        if !always && *self.items.borrow() == items && self.is_dark.get() == is_dark {
            return;
        }
        self.is_dark.set(is_dark);
        *self.items.borrow_mut() = Rc::clone(&items);
        let chosen = self.rows.chosen().filter(|index| *index < items.len());
        let weak = Rc::downgrade(self);
        self.rows.fill(items.len(), chosen, move |index| {
            let this = weak.upgrade()?;
            Some(this.row(items.get(index)?))
        });
        self.mark_here();
    }

    fn row(&self, item: &Item) -> View {
        let line = DockPanel::new();
        let sign = TextBlock::new();
        sign.set_text(Some(match (item.kind, item.is_linked) {
            (_, true) => "\u{B6}a",
            (StyleKind::Character, _) => "a",
            _ => "\u{B6}",
        }));
        sign.set_opacity(0.6);
        sign.set_font_size(12.0);
        sign.set_margin(Thickness::new(8.0, 0.0, 2.0, 0.0));
        sign.set_vertical_alignment(VerticalAlignment::Center);
        DockPanel::set_dock(&sign, Dock::Right);
        line.children().add(sign);
        let name = TextBlock::new();
        name.set_text(Some(&shown_name(&item.name)));
        name.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        name.set_vertical_alignment(VerticalAlignment::Center);
        name.set_horizontal_alignment(HorizontalAlignment::Left);
        if let Some(look) = &item.look {
            if let Some(font) = &look.font {
                name.set_font_family(FontFamily::new(font));
            }
            // As large as it is, but a title has to have room too.
            name.set_font_size((f64::from(look.size) * 2.0 / 3.0).clamp(10.0, 22.0));
            if look.bold {
                name.set_font_weight(FontWeight::Bold);
            }
            if look.italic {
                name.set_font_style(FontStyle::Italic);
            }
            if let Some([red, green, blue]) = look.color {
                let light = 2 * u32::from(red) + 5 * u32::from(green) + u32::from(blue);
                // A color that cannot be seen on the ground of the pane is left out.
                let is_seen = if self.is_dark.get() {
                    light > 900
                } else {
                    light < 1600
                };
                if is_seen && [red, green, blue] != [0, 0, 0] {
                    let color = Color::from_rgb(red, green, blue);
                    name.set_foreground(Some(solid(color)));
                }
            }
        }
        line.children().add(name);
        AutomationProperties::set_name(&line, Some(&shown_name(&item.name)));
        if let Some(words) = self.describe(item) {
            ToolTip::set_tip(&line, Some(boxed(&words)));
        }
        line.upcast()
    }

    /// What a style says itself, and what it is based on.
    fn describe(&self, item: &Item) -> Option<String> {
        let form = self.form()?;
        let id = item.id.as_ref()?;
        form.session.ask(|editor| {
            let styles = editor.document().styles.clone();
            let style = styles.get(id)?;
            let mut words = describe_run(&style.props.run, editor.resolver());
            words.extend(describe_paragraph(&style.props.paragraph, form.metric));
            let base = style.based_on.as_ref().and_then(|id| styles.get(id));
            let mut text = shown_name(&style.name);
            if !words.is_empty() {
                text = format!("{text}: {}", words.join(", "));
            }
            if let Some(base) = base {
                text = format!("{text}\nBased on: {}", shown_name(&base.name));
            }
            Some(text)
        })
    }

    fn give(&self, index: usize) {
        let item = self.items.borrow().get(index).cloned();
        let Some((form, item)) = self.form().zip(item) else {
            return;
        };
        form.session.edit(|editor| match &item.id {
            Some(id) => editor.set_style(id),
            None => editor.set_style_by_name(&item.name),
        });
    }

    /// Chooses the style of the selected text.
    fn mark_here(&self) {
        let Some(form) = self.form() else { return };
        let format = form.session.ask(Editor::format);
        let usual = form.session.read(|editor| {
            let styles = &editor.document().styles;
            styles
                .default_style(StyleKind::Paragraph)
                .map(|style| style.id.clone())
        });
        let style = match format.character_style {
            Some(Some(style)) => Some(style),
            _ => format.paragraph_style.or(usual),
        };
        let items = self.items.borrow();
        let here = items
            .iter()
            .position(|item| item.id.is_some() && item.id == style);
        self.rows.choose(here, true);
    }

    fn show_menu(self: &Rc<Self>, at: Point) {
        let editor = self.pane.upgrade().and_then(|pane| pane.editor());
        let item = self
            .rows
            .chosen()
            .and_then(|index| self.items.borrow().get(index).cloned());
        let Some((editor, item)) = editor.zip(item) else {
            return;
        };
        let Some(id) = item.id.clone() else { return };
        let (is_default, is_quick) = editor
            .session()
            .and_then(|session| {
                session.read(|editor| {
                    let style = editor.document().styles.get(&id)?;
                    Some((style.default, style.quick))
                })
            })
            .unwrap_or_default();
        let name = shown_name(&item.name);
        let edit = |text: String, edit: fn(&mut Editor, &str)| {
            let id = id.clone();
            Entry::Other(
                text,
                false,
                Rc::new(move |editor| {
                    if let Some(session) = editor.session() {
                        session.edit(|editor| edit(editor, &id));
                    }
                }),
            )
        };
        let own = id.clone();
        let mut entries = vec![
            edit(format!("Update {name} to Match Selection"), |editor, id| {
                editor.update_style(id);
            }),
            Entry::Other(
                "Modify\u{2026}".to_owned(),
                false,
                Rc::new(move |editor| {
                    editor.open_style_dialog(&own);
                }),
            ),
            edit(
                "Select All Text with This Style".to_owned(),
                |editor, id| {
                    editor.select_style(id);
                },
            ),
            Entry::Line,
        ];
        if !is_default {
            entries.push(edit(format!("Delete {name}"), |editor, id| {
                editor.delete_style(id);
            }));
        }
        let gallery = match is_quick {
            true => "Remove from Style Gallery",
            false => "Add to Style Gallery",
        };
        entries.push(edit(gallery.to_owned(), |editor, id| {
            let style = editor.document().styles.get(id);
            if let Some(mut style) = style.map(|style| (**style).clone()) {
                style.quick = !style.quick;
                editor.put_style(style);
            }
        }));
        editor.show_menu_over(entries, at);
    }
}

fn items_of(editor: &mut Editor, which: Which, shows_looks: bool) -> Vec<Item> {
    let document = editor.document().clone();
    let used = match which {
        Which::All | Which::Document => HashSet::new(),
        _ => used(&document),
    };
    let is_listed = |style: &Style| {
        let is_used = used.contains(&style.id);
        !style.hidden
            && matches!(style.kind, StyleKind::Paragraph | StyleKind::Character)
            && match which {
                Which::Recommended => {
                    is_used || !style.semi_hidden && (!style.unhide_when_used || style.custom)
                }
                Which::Used => is_used,
                Which::Document | Which::All => true,
            }
    };
    // The character style of a linked one is not shown beside it.
    let is_half = |style: &Style| style.kind == StyleKind::Character && style.link.is_some();
    let mut styles: Vec<Arc<Style>> = document
        .styles
        .iter()
        .filter(|style| is_listed(style) && !is_half(style))
        .cloned()
        .collect();
    let mut others = Vec::new();
    if which == Which::All {
        for name in text_style_names() {
            if document.styles.by_name(name).is_none() {
                others.extend(builtin_style(name));
            }
        }
    }
    let by_priority = which == Which::Recommended;
    let key = |style: &Style| {
        let priority = if by_priority {
            style.priority.unwrap_or(0)
        } else {
            0
        };
        (priority, style.name.to_lowercase())
    };
    styles.sort_by_key(|style| key(style));
    let mut items: Vec<Item> = styles
        .iter()
        .map(|style| Item {
            id: Some(style.id.clone()),
            name: style.name.clone(),
            kind: style.kind,
            is_linked: style.link.is_some(),
            look: shows_looks.then(|| look_of(editor, style)),
        })
        .collect();
    others.sort_by_key(key);
    items.extend(others.into_iter().map(|style| Item {
        id: None,
        name: style.name,
        kind: style.kind,
        is_linked: false,
        look: None,
    }));
    items
}

/// The name of a style as it is shown: files write some without capitals.
pub(crate) fn shown_name(name: &str) -> String {
    let is_plain = builtin_style(name).is_some() && name.starts_with(char::is_lowercase);
    if !is_plain {
        return name.to_owned();
    }
    let words = name.split(' ').map(|word| {
        let mut letters = word.chars();
        let first = letters.next().map(|letter| letter.to_ascii_uppercase());
        let word: String = first.into_iter().chain(letters).collect();
        if word == "Toc" {
            "TOC".to_owned()
        } else {
            word
        }
    });
    words.collect::<Vec<_>>().join(" ")
}
