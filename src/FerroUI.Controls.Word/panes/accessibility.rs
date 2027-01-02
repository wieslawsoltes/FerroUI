//! The pane with what makes the document hard to use for those who do not see it, or not well.

use super::rows::Rows;
use super::Pane;
use crate::dialogs::form::{heading, text, Line, View};
use crate::session::{SessionChange, WordSession};
use ferroui_base::media::TextTrimming;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, Dock, StackPanel, TextBlock};
use ferroui_word_model::edit::{AccessibilityIssue, IssueKind, IssueLevel, Mend};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

const MENDS: [(Mend, &str); 9] = [
    (Mend::Describe, "Save Description"),
    (Mend::Decorative, "Mark as Decorative"),
    (Mend::HeaderRow, "Use First Row as Header"),
    (Mend::InLine, "Place in Line with Text"),
    (Mend::AutomaticColor, "Use Automatic Color"),
    (Mend::LinkText, "Change Text of Link"),
    (Mend::Level, "Correct Heading Level"),
    (Mend::RemoveEmpty, "Remove Empty Paragraphs"),
    (Mend::Title, "Save Title"),
];

fn level_name(level: IssueLevel) -> &'static str {
    match level {
        IssueLevel::Error => "Errors",
        IssueLevel::Warning => "Warnings",
        IssueLevel::Tip => "Tips",
    }
}

fn kind_name(kind: IssueKind) -> &'static str {
    match kind {
        IssueKind::NoDescription => "Missing description",
        IssueKind::NoHeaderRow => "Table without a header row",
        IssueKind::LowContrast => "Text that is hard to read",
        IssueKind::ComplexTable => "Table with merged cells or a table in it",
        IssueKind::Floating => "Object that is not in line with the text",
        IssueKind::UnclearLink => "Link with an unclear text",
        IssueKind::SkippedLevel => "Heading that skips a level",
        IssueKind::NoHeadings => "Long text without headings",
        IssueKind::EmptyParagraphs => "Empty paragraphs in a row",
        IssueKind::NoTitle => "Document without a title",
    }
}

fn reason(kind: IssueKind) -> &'static str {
    match kind {
        IssueKind::NoDescription => {
            "Who does not see the page hears the description. Say in a few words what is there to \
             see. What is only there to look nice needs none."
        }
        IssueKind::NoHeaderRow => {
            "With a header row, a screen reader says which column a cell is in."
        }
        IssueKind::LowContrast => {
            "The color of the text is close to the one behind it. The automatic color can be read \
             on every ground."
        }
        IssueKind::ComplexTable => {
            "Screen readers count the cells of a row to say where a cell is. A simple table, or \
             two of them, is easier to follow."
        }
        IssueKind::Floating => {
            "A screen reader comes to the object at its place in the text, which can be far from \
             where it is seen."
        }
        IssueKind::UnclearLink => {
            "Many people go from link to link and hear only their texts. Say what is there."
        }
        IssueKind::SkippedLevel => {
            "The levels of headings say what belongs together. Under a heading comes one of the \
             next level."
        }
        IssueKind::NoHeadings => {
            "With headings, people find their way through a long text without reading all of it. \
             Use the styles for headings."
        }
        IssueKind::EmptyParagraphs => {
            "A screen reader says \u{201C}blank\u{201D} for each of them. The distance before or \
             after a paragraph makes the same room."
        }
        IssueKind::NoTitle => {
            "The title is the first thing that is read of a document, also of a PDF document that \
             is made of it."
        }
    }
}

struct Issues {
    pane: Weak<Pane>,
    rows: Rows,
    note: Ref<TextBlock>,
    details: Ref<StackPanel>,
    about: View,
    line: Line,
    buttons: Vec<(Mend, Ref<Button>)>,
    /// What is in the list, the errors first.
    shown: RefCell<Rc<[AccessibilityIssue]>>,
    chosen: RefCell<Option<AccessibilityIssue>>,
}

pub(super) fn fill(pane: &Rc<Pane>) {
    let form = &pane.form;
    let note = TextBlock::new();
    note.set_text_wrapping(ferroui_base::media::TextWrapping::Wrap);
    note.set_margin(Thickness::new(12.0, 2.0, 10.0, 8.0));
    pane.add(Dock::Top, note.clone().upcast());

    let line = form.line(Some("")).tall(64.0);
    let about = text("");
    let details = StackPanel::new();
    details.set_spacing(8.0);
    details.set_margin(Thickness::new(12.0, 8.0, 10.0, 10.0));
    details.children().add(about.clone());
    details.children().add(line.view());
    pane.add(Dock::Bottom, details.clone().upcast());

    let rows = Rows::new();
    AutomationProperties::set_name(&rows.view, Some("Issues"));
    pane.set_focus(rows.view.clone().upcast::<ferroui_controls::Control>());
    pane.fill(rows.view.clone().upcast());

    let this = Rc::new_cyclic(|weak: &Weak<Issues>| {
        let buttons = MENDS.map(|(mend, name)| {
            let own = weak.clone();
            let button = form.button(name, move || {
                if let Some(this) = own.upgrade() {
                    this.mend(mend);
                }
            });
            details.children().add(button.clone());
            (mend, button)
        });
        Issues {
            pane: Rc::downgrade(pane),
            rows,
            note,
            details,
            about,
            line,
            buttons: buttons.into(),
            shown: RefCell::new(Rc::new([])),
            chosen: RefCell::default(),
        }
    });
    let own = Rc::downgrade(&this);
    this.rows.on_pick(move |index| {
        if let Some(this) = own.upgrade() {
            this.choose(index);
        }
    });
    pane.on_update(move |change: SessionChange| {
        if change.document {
            this.look();
        }
    });
}

impl Issues {
    fn session(&self) -> Option<Rc<WordSession>> {
        Some(self.pane.upgrade()?.form.session.clone())
    }

    /// Looks for everything again. What was chosen stays so while it is there.
    fn look(self: &Rc<Self>) {
        let Some(session) = self.session() else {
            return;
        };
        let mut issues = session.ask(|editor| editor.accessibility_issues());
        issues.sort_by_key(|issue| issue.kind.level());
        self.note.set_text(Some(&match issues.len() {
            0 => "No issues were found. People who do not see the pages can use this document."
                .to_owned(),
            1 => "There is one thing that makes this document hard to use for someone.".to_owned(),
            count => format!("{count} things make this document hard to use for someone."),
        }));
        let chosen = self.chosen.borrow().clone();
        let place = |issue: &AccessibilityIssue| {
            let start = issue.range.as_ref().map(|range| range.start.clone());
            (issue.kind, start)
        };
        let chosen = chosen.map(|chosen| place(&chosen));
        let index = chosen.and_then(|chosen| {
            let mut all = issues.iter();
            all.position(|issue| place(issue) == chosen)
        });
        self.show(index.map(|index| issues[index].clone()));
        let issues: Rc<[AccessibilityIssue]> = issues.into();
        if *self.shown.borrow() == issues {
            self.rows.choose(index, false);
            return;
        }
        *self.shown.borrow_mut() = issues.clone();
        self.rows
            .fill(issues.len(), index, move |index| row_of(&issues, index));
    }

    /// Shows what can be done about an issue.
    fn show(&self, issue: Option<AccessibilityIssue>) {
        self.details.set_is_visible(issue.is_some());
        let Some(pane) = self.pane.upgrade() else {
            return;
        };
        if let Some(issue) = &issue {
            let can_change = pane
                .editor()
                .is_some_and(|editor| !editor.canvas().is_read_only());
            if let Some(about) = self.about.downcast_ref::<TextBlock>() {
                about.set_text(Some(reason(issue.kind)));
            }
            let mends = issue.kind.mends();
            let asks = mends.iter().find(|mend| mend.takes_text());
            self.line.view().set_is_visible(asks.is_some());
            self.line.enable(can_change);
            let name = match asks {
                Some(Mend::Title) => "Title",
                Some(Mend::LinkText) => "Text of the link",
                _ => "Description",
            };
            AutomationProperties::set_name(self.line.text_box(), Some(name));
            for (mend, button) in &self.buttons {
                button.set_is_visible(mends.contains(mend));
                button.set_is_enabled(can_change);
            }
        }
        if *self.chosen.borrow() != issue {
            self.line.set("");
            *self.chosen.borrow_mut() = issue;
        }
    }

    /// Goes to an issue that the user chose.
    fn choose(&self, index: usize) {
        let issue = self.shown.borrow().get(index).cloned();
        let (Some(session), Some(issue)) = (self.session(), issue) else {
            return;
        };
        session.edit(|editor| editor.show_issue(&issue));
        self.show(Some(issue));
    }

    fn mend(self: &Rc<Self>, mend: Mend) {
        let issue = self.chosen.borrow().clone();
        let (Some(session), Some(issue)) = (self.session(), issue) else {
            return;
        };
        let text = self.line.get();
        if mend.takes_text() && text.trim().is_empty() {
            self.line.text_box().focus();
            return;
        }
        let index = self.rows.chosen();
        if !session.edit(|editor| editor.mend(&issue, mend, &text)) {
            return;
        }
        *self.chosen.borrow_mut() = None;
        self.look();
        // The next one is in its place now.
        let count = self.shown.borrow().len();
        if let Some(index) = index.filter(|_| count > 0).map(|it| it.min(count - 1)) {
            self.choose(index);
            self.rows.choose(Some(index), true);
        } else if let Some(editor) = self.pane.upgrade().and_then(|pane| pane.editor()) {
            // The button that was pressed is hidden now.
            editor.canvas().focus();
        }
    }
}

fn row_of(issues: &[AccessibilityIssue], index: usize) -> Option<View> {
    let issue = issues.get(index)?;
    let level = issue.kind.level();
    let lines = StackPanel::new();
    let is_first = index == 0 || issues[index - 1].kind.level() != level;
    if is_first {
        let heading = heading(level_name(level));
        heading.set_margin(Thickness::new(0.0, 2.0, 0.0, 6.0));
        lines.children().add(heading);
    }
    lines.children().add(text(kind_name(issue.kind)));
    if !issue.name.is_empty() {
        let name = TextBlock::new();
        name.set_text(Some(&issue.name));
        name.set_opacity(0.75);
        name.set_font_size(12.0);
        name.set_text_trimming(<dyn TextTrimming>::character_ellipsis());
        lines.children().add(name);
    }
    let name = format!("{}, {}", kind_name(issue.kind), issue.name);
    AutomationProperties::set_name(&lines, Some(name.trim_end_matches(", ")));
    Some(lines.upcast())
}
