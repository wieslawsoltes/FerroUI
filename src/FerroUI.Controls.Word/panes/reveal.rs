//! The pane that tells how the selected text is formatted, where that comes from, and what is
//! different between two selections.

use super::{shown_name, solid, Pane};
use crate::commands::{cell_props, WordCommand};
use crate::describe::{describe_paragraph, describe_run, describe_section, describe_table};
use crate::dialogs::form::{boxed, Check, View};
use crate::session::SessionChange;
use ferroui_base::media::{Color, FontWeight, TextTrimming, TextWrapping};
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{
    Border, Control, Dock, HyperlinkButton, ScrollViewer, StackPanel, TextBlock,
};
use ferroui_word_model::edit::Editor;
use ferroui_word_model::{ParagraphProps, RunProps, Str};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// One thing that has formatting, with the command that changes it.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Group {
    pub title: &'static str,
    pub command: Option<WordCommand>,
    pub parts: Vec<Part>,
}

/// Formatting from one place.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Part {
    /// The style, the defaults of the document, or the text itself. Empty for all together.
    pub source: String,
    pub words: Vec<String>,
}

/// The formatting of some text as it was when it was looked at.
#[derive(Clone, Debug, PartialEq)]
struct Look {
    text: String,
    groups: Vec<Group>,
}

/// What is on, without what is just not there.
fn told(words: Vec<String>) -> Vec<String> {
    let is_none = |word: &String| {
        let mut starts = ["Not ", "No ", "Normal "].iter();
        starts.any(|start| word.starts_with(start))
    };
    words.into_iter().filter(|word| !is_none(word)).collect()
}

/// The styles that a style is based on, from the first one to itself.
fn chain(editor: &Editor, id: &Str) -> Vec<Str> {
    let styles = &editor.document().styles;
    let mut chain: Vec<Str> = Vec::new();
    let mut next = Some(id.clone());
    while let Some(id) = next.filter(|id| !chain.contains(id)) {
        next = styles.get(&id).and_then(|style| style.based_on.clone());
        chain.push(id);
    }
    chain.reverse();
    chain
}

/// The formatting of the selection. `sources` keeps apart what comes from different places.
pub(crate) fn groups(editor: &mut Editor, sources: bool, metric: bool) -> Vec<Group> {
    let format = editor.format();
    let at = editor.selection().range().start;
    let document = editor.document();
    let Some(paragraph) = document.paragraph(&at) else {
        return Vec::new();
    };
    // The caret has the formatting of the character in front of it.
    let offset = at.offset as usize;
    let behind = editor.selection().is_caret() && offset > 0;
    let run = paragraph.run_of(if behind { offset - 1 } else { offset });
    let run = run.map_or(paragraph.mark.clone(), |run| run.props.clone());
    let props = paragraph.props.clone();

    let mut runs: Vec<(String, RunProps)> = Vec::new();
    let mut paragraphs: Vec<(String, ParagraphProps)> = Vec::new();
    if sources {
        let styles = &document.styles;
        let defaults = || "Document defaults".to_owned();
        runs.push((defaults(), RunProps::clone(&styles.run_defaults)));
        paragraphs.push((
            defaults(),
            ParagraphProps::clone(&styles.paragraph_defaults),
        ));
        let of_style = |kind: &str, id: &Str| {
            let found = chain(editor, id).into_iter();
            let found = found.filter_map(|id| styles.get(&id));
            let found = found.map(|style| {
                let source = format!("{kind} style: {}", shown_name(&style.name));
                (source, style.props.clone())
            });
            found.collect::<Vec<_>>()
        };
        if let Some(id) = &format.paragraph_style {
            for (source, props) in of_style("Paragraph", id) {
                runs.push((source.clone(), RunProps::clone(&props.run)));
                paragraphs.push((source, ParagraphProps::clone(&props.paragraph)));
            }
        }
        if let Some(Some(id)) = &format.character_style {
            for (source, props) in of_style("Character", id) {
                runs.push((source, RunProps::clone(&props.run)));
            }
        }
        runs.push(("Direct formatting".to_owned(), RunProps::clone(&run)));
        paragraphs.push((
            "Direct formatting".to_owned(),
            ParagraphProps::clone(&props),
        ));
    } else {
        runs.push((String::new(), format.run.clone()));
        paragraphs.push((String::new(), format.paragraph.clone()));
    }

    let section = describe_section(&editor.section_format(), metric);
    let table = editor.table_props().cloned().zip(cell_props(editor));
    let table = table.map(|(table, cell)| describe_table(&table, &cell, metric));
    let shown = |words: Vec<String>| if sources { words } else { told(words) };
    let resolver = editor.resolver();
    let runs = runs.into_iter().map(|(source, props)| Part {
        source,
        words: shown(describe_run(&props, resolver)),
    });
    let runs: Vec<Part> = runs.filter(|part| !part.words.is_empty()).collect();
    let paragraphs = paragraphs.into_iter().map(|(source, props)| Part {
        source,
        words: shown(describe_paragraph(&props, metric)),
    });
    let paragraphs: Vec<Part> = paragraphs.filter(|part| !part.words.is_empty()).collect();
    let whole = |words: Vec<String>| {
        vec![Part {
            source: String::new(),
            words,
        }]
    };
    let mut groups = vec![
        Group {
            title: "Font",
            command: Some(WordCommand::FontDialog),
            parts: runs,
        },
        Group {
            title: "Paragraph",
            command: Some(WordCommand::ParagraphDialog),
            parts: paragraphs,
        },
    ];
    if let Some(words) = table {
        groups.push(Group {
            title: "Table",
            command: Some(WordCommand::TableDialog),
            parts: whole(words),
        });
    }
    groups.push(Group {
        title: "Section",
        command: Some(WordCommand::PageSetupDialog),
        parts: whole(section),
    });
    groups
}

/// What is different from one formatting to another: `old` → `new`, or only one of them.
fn differences(old: &[Group], new: &[Group]) -> Vec<Group> {
    let words = |groups: &[Group], title: &str| -> Vec<String> {
        let own = groups.iter().filter(|group| group.title == title);
        let parts = own.flat_map(|group| &group.parts);
        parts.flat_map(|part| part.words.clone()).collect()
    };
    let mut all: Vec<&Group> = old.iter().collect();
    all.extend(new.iter().filter(|group| {
        let mut known = old.iter();
        !known.any(|old| old.title == group.title)
    }));
    let groups = all.into_iter().filter_map(|group| {
        let (old, new) = (words(old, group.title), words(new, group.title));
        let mut gone: Vec<&String> = old.iter().filter(|word| !new.contains(word)).collect();
        let mut came: Vec<&String> = new.iter().filter(|word| !old.contains(word)).collect();
        let name = |word: &String| word.split_once(": ").map(|(name, _)| name.to_owned());
        let mut words = Vec::new();
        gone.retain(|word| {
            let Some(name) = name(word) else { return true };
            let same = came.iter().position(|other| {
                let other = other.split_once(": ");
                other.is_some_and(|(other, _)| other == name)
            });
            let Some(same) = same else { return true };
            let other = came.remove(same);
            let value = other.split_once(": ").map_or("", |(_, value)| value);
            words.push(format!("{word} \u{2192} {value}"));
            false
        });
        words.extend(gone.into_iter().map(|word| format!("{word} \u{2192} not")));
        words.extend(came.into_iter().map(|word| format!("not \u{2192} {word}")));
        (!words.is_empty()).then(|| Group {
            parts: vec![Part {
                source: String::new(),
                words,
            }],
            ..group.clone()
        })
    });
    groups.collect()
}

struct Reveal {
    pane: Weak<Pane>,
    sample: Ref<TextBlock>,
    other: Ref<TextBlock>,
    other_frame: Ref<Border>,
    compares: Check,
    sources: Check,
    list: Ref<StackPanel>,
    /// What is on the pane now.
    shown: RefCell<Option<(Look, Option<Look>)>>,
    /// The first of two selections that are compared.
    first: RefCell<Option<Look>>,
    is_looking: Cell<bool>,
}

/// A frame with the beginning of some text.
fn sample(name: &str) -> (Ref<Border>, Ref<TextBlock>) {
    let text = TextBlock::new();
    text.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
    text.set_max_lines(1);
    AutomationProperties::set_name(&text, Some(name));
    let frame = Border::new();
    frame.set_border_brush(Some(solid(Color::from_argb(0x80, 0x80, 0x80, 0x80))));
    frame.set_border_thickness(Thickness::uniform(1.0));
    frame.set_padding(Thickness::new(8.0, 5.0, 8.0, 5.0));
    frame.set_margin(Thickness::new(12.0, 2.0, 10.0, 4.0));
    frame.set_child(Some(text.clone().upcast()));
    (frame, text)
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let form = &pane.form;
    let (frame, text) = sample("Selected text");
    pane.add(Dock::Top, frame.upcast());
    let (other_frame, other) = sample("Text to compare with");
    pane.add(Dock::Top, other_frame.clone().upcast());
    let compares = form.check("Compare to another selection", Some(false));
    let view = compares.view();
    view.set_margin(Thickness::new(12.0, 0.0, 10.0, 2.0));
    pane.add(Dock::Top, view);
    let sources = form.check("Distinguish style source", Some(false));
    let view = sources.view();
    view.set_margin(Thickness::new(12.0, 2.0, 10.0, 6.0));
    pane.add(Dock::Bottom, view);

    let list = StackPanel::new();
    list.set_margin(Thickness::new(12.0, 2.0, 10.0, 8.0));
    AutomationProperties::set_name(&list, Some("Formatting of the selected text"));
    let scroll = ScrollViewer::new();
    scroll.set_content(Some(Control::boxed(&list)));
    pane.fill(scroll.upcast());

    let this = Rc::new(Reveal {
        pane: Rc::downgrade(pane),
        sample: text,
        other,
        other_frame,
        compares,
        sources,
        list,
        shown: RefCell::default(),
        first: RefCell::default(),
        is_looking: Cell::default(),
    });
    let own = Rc::downgrade(&this);
    form.on_change(move || {
        if let Some(this) = own.upgrade() {
            this.look();
        }
    });
    pane.on_update(move |change: SessionChange| {
        if change.reset {
            this.first.borrow_mut().take();
        }
        if change.document || change.selection {
            this.look();
        }
    });
}

impl Reveal {
    fn read(&self) -> Option<Look> {
        let pane = self.pane.upgrade()?;
        let (sources, metric) = (self.sources.is_on(), pane.form.metric);
        pane.form.session.ask(|editor| {
            let range = editor.selection().range();
            let document = editor.document();
            let text = match range.is_empty() {
                true => document
                    .paragraph(&range.start)
                    .map(|paragraph| paragraph.plain_text())?,
                false => document.text_of(&range),
            };
            let words: Vec<&str> = text.split_whitespace().take(20).collect();
            Some(Look {
                text: words.join(" "),
                groups: groups(editor, sources, metric),
            })
        })
    }

    fn look(&self) {
        if self.is_looking.replace(true) {
            return;
        }
        let compares = self.compares.is_on();
        // Two selections are told in the same way.
        self.sources.enable(!compares);
        if compares {
            self.sources.set(false);
        }
        self.is_looking.set(false);
        let Some(look) = self.read() else { return };
        let first = match compares {
            true => Some(
                self.first
                    .borrow_mut()
                    .get_or_insert_with(|| look.clone())
                    .clone(),
            ),
            false => {
                self.first.borrow_mut().take();
                None
            }
        };
        let new = Some((look.clone(), first.clone()));
        if *self.shown.borrow() == new {
            return;
        }
        *self.shown.borrow_mut() = new;
        self.other_frame.set_is_visible(first.is_some());
        let children = self.list.children();
        children.clear();
        match first {
            Some(first) => {
                self.sample.set_text(Some(&first.text));
                self.other.set_text(Some(&look.text));
                let groups = differences(&first.groups, &look.groups);
                if groups.is_empty() {
                    children.add(line("No formatting differences", 0.0));
                }
                self.show(&groups);
            }
            None => {
                self.sample.set_text(Some(&look.text));
                self.show(&look.groups);
            }
        }
    }

    fn show(&self, groups: &[Group]) {
        for group in groups {
            self.list.children().add(self.heading(group));
            for part in &group.parts {
                let depth = if part.source.is_empty() { 0.0 } else { 10.0 };
                if !part.source.is_empty() {
                    let source = line(&part.source, 0.0);
                    if let Some(text) = source.downcast_ref::<TextBlock>() {
                        text.set_font_weight(FontWeight::SemiBold);
                    }
                    self.list.children().add(source);
                }
                for word in &part.words {
                    self.list.children().add(line(word, depth));
                }
            }
        }
    }

    /// The name of a group, which opens the dialog for it.
    fn heading(&self, group: &Group) -> View {
        let button = HyperlinkButton::new();
        button.set_content(Some(boxed(group.title)));
        button.set_padding(Thickness::default());
        button.set_margin(Thickness::new(0.0, 8.0, 0.0, 2.0));
        AutomationProperties::set_name(&button, Some(group.title));
        let (weak, command) = (self.pane.clone(), group.command);
        button.click(move |_, _| {
            let editor = weak.upgrade().and_then(|pane| pane.editor());
            if let Some((editor, command)) = editor.zip(command) {
                editor.run(command);
            }
        });
        button.upcast()
    }
}

fn line(text: &str, depth: f64) -> View {
    let view = TextBlock::new();
    view.set_text(Some(text));
    view.set_text_wrapping(TextWrapping::Wrap);
    view.set_margin(Thickness::new(8.0 + depth, 1.0, 0.0, 1.0));
    view.upcast()
}
