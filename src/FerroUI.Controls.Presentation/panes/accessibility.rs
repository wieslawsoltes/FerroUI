//! The pane with what makes the presentation hard to use for those who do not see it, or not well.

use super::form::{button, label};
use super::rows::Rows;
use super::{frame, Pane};
use crate::editor::PresentationEditor;
use crate::session::{PresentationSession, SessionChange};
use ferroui_base::media::{FontWeight, TextWrapping};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::{DispatcherPriority, DispatcherTimer};
use ferroui_base::{Ref, Thickness, WeakRef};
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, Control, StackPanel, TextBlock, TextBox};
use ferroui_presentation::edit::{AccessibilityIssue, IssueKind, IssueLevel};
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

/// How long nothing has to change until the presentation is looked at again.
const DELAY: Duration = Duration::from_millis(600);

/// An issue, with the heading of its level when it is the first one.
#[derive(Clone, Debug, PartialEq)]
struct Row {
    heading: Option<&'static str>,
    issue: AccessibilityIssue,
}

/// What can be done about an issue.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Fix {
    Describe,
    Decorative,
    HeaderRow,
    AddTitle,
}

const FIXES: [(Fix, &str); 4] = [
    (Fix::Describe, "Save Description"),
    (Fix::Decorative, "Mark as Decorative"),
    (Fix::HeaderRow, "Use First Row as Header"),
    (Fix::AddTitle, "Add Slide Title"),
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
        IssueKind::NoSlideTitle => "Missing slide title",
        IssueKind::LowContrast => "Text that is hard to read",
        IssueKind::SameTitle => "Slide title that is used before",
    }
}

fn reason(kind: IssueKind) -> &'static str {
    match kind {
        IssueKind::NoDescription => {
            "Who does not see the slide hears the description. Say in a few words what is there to see. What is \
             only there to look nice needs none."
        }
        IssueKind::NoHeaderRow => "With a header row, a screen reader says which column a cell is in.",
        IssueKind::NoSlideTitle => {
            "Titles are how people find a slide who do not see it. A title can also be outside of the slide."
        }
        IssueKind::LowContrast => {
            "The color of the text is close to the one behind it. Choose a darker or a lighter color for one of them."
        }
        IssueKind::SameTitle => "With a title of its own, a slide can be told from the others in a list.",
    }
}

pub(super) struct AccessibilityPane {
    control: Ref<Control>,
    editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>>,
    session: RefCell<Option<Rc<PresentationSession>>>,
    changes: RefCell<Option<Subscription>>,
    weak: Weak<Self>,
    note: Ref<TextBlock>,
    rows: Rc<Rows<Row>>,
    details: Ref<StackPanel>,
    about: Ref<TextBlock>,
    description: Ref<TextBox>,
    fixes: Vec<(Fix, Ref<Button>)>,
    chosen: RefCell<Option<AccessibilityIssue>>,
    timer: RefCell<Option<Subscription>>,
    /// Something changed since the timer began.
    is_changed: Cell<bool>,
}

fn stack(parts: impl IntoIterator<Item = Ref<Control>>) -> Ref<StackPanel> {
    let stack = StackPanel::new();
    stack.set_spacing(8.0);
    for part in parts {
        stack.children().add(part);
    }
    stack
}

fn wrapped(text: &str) -> Ref<TextBlock> {
    let label = label(text);
    label.set_text_wrapping(TextWrapping::Wrap);
    label
}

fn show_row(row: &Row) -> Ref<Control> {
    let issue = &row.issue;
    let lines = StackPanel::new();
    if let Some(heading) = row.heading {
        let heading = label(heading);
        heading.set_font_weight(FontWeight::SemiBold);
        heading.set_margin(Thickness::new(0.0, 0.0, 0.0, 6.0));
        lines.children().add(heading);
    }
    lines.children().add(wrapped(kind_name(issue.kind)));
    let place = match issue.name.trim() {
        "" => format!("Slide {}", issue.slide + 1),
        name => format!("Slide {}: {name}", issue.slide + 1),
    };
    let text = wrapped(&place);
    text.set_opacity(0.75);
    text.set_font_size(12.0);
    lines.children().add(text);
    AutomationProperties::set_name(&lines, Some(&format!("{}, {place}", kind_name(issue.kind))));
    lines.upcast()
}

impl AccessibilityPane {
    pub fn create() -> Rc<dyn Pane> {
        Rc::new_cyclic(|weak: &Weak<Self>| {
            let editor: Rc<RefCell<Option<WeakRef<PresentationEditor>>>> = Rc::default();
            let note = wrapped("");
            let pane = weak.clone();
            let rows = Rows::new(show_row, move |chosen: &[usize]| {
                let Some(pane) = pane.upgrade() else { return };
                if let Some(row) = chosen.first().and_then(|index| pane.rows.item(*index)) {
                    pane.choose(row.issue);
                }
            });
            rows.list.set_max_height(340.0);
            AutomationProperties::set_name(&rows.list, Some("Issues"));
            let about = wrapped("");
            let description = TextBox::new();
            description.set_text_wrapping(TextWrapping::Wrap);
            description.set_accepts_return(false);
            description.set_min_height(64.0);
            AutomationProperties::set_name(&description, Some("Description"));
            let fixes = FIXES.map(|(fix, name)| {
                let pane = weak.clone();
                let run = move || {
                    if let Some(pane) = pane.upgrade() {
                        pane.fix(fix);
                    }
                };
                (fix, button(name, run))
            });
            let details = stack([about.clone().upcast(), description.clone().upcast()]);
            fixes.iter().for_each(|(_, button)| details.children().add(button.clone()));
            let content = stack([note.clone().upcast(), rows.list.clone().upcast(), details.clone().upcast()]);
            content.set_spacing(10.0);
            Self {
                control: frame("Accessibility", &editor, None, content.upcast()).upcast(),
                editor,
                session: RefCell::default(),
                changes: RefCell::default(),
                weak: weak.clone(),
                note,
                rows,
                details,
                about,
                description,
                fixes: fixes.into(),
                chosen: RefCell::default(),
                timer: RefCell::default(),
                is_changed: Cell::new(false),
            }
        })
    }

    fn session(&self) -> Option<Rc<PresentationSession>> {
        self.session.borrow().clone()
    }

    /// Looks for everything again. What was chosen stays so while it is there.
    fn look(&self) {
        let mut issues = self.session().map(|session| session.read(|editor| editor.accessibility_issues()));
        if let Some(issues) = &mut issues {
            issues.sort_by_key(|issue| issue.kind.level());
        }
        let issues = issues.unwrap_or_default();
        self.note.set_text(Some(&match issues.len() {
            0 => "No issues were found. People who do not see the slides can use this presentation.".to_owned(),
            1 => "There is one thing that makes this presentation hard to use for someone.".to_owned(),
            count => format!("There are {count} things that make this presentation hard to use for someone."),
        }));
        let chosen = self.chosen.borrow().clone();
        let same = |one: &AccessibilityIssue, two: &AccessibilityIssue| {
            (one.kind, one.slide, one.shape) == (two.kind, two.slide, two.shape)
        };
        let index = chosen.and_then(|chosen| issues.iter().position(|issue| same(issue, &chosen)));
        let mut level = None;
        let rows = issues.into_iter().map(|issue| {
            let own = issue.kind.level();
            Row { heading: (level.replace(own) != Some(own)).then(|| level_name(own)), issue }
        });
        let rows: Vec<Row> = rows.collect();
        self.rows.list.set_is_visible(!rows.is_empty());
        self.show(index.map(|index| rows[index].issue.clone()));
        self.rows.set(rows, index.as_slice());
    }

    /// Shows what can be done about an issue.
    fn show(&self, issue: Option<AccessibilityIssue>) {
        self.details.set_is_visible(issue.is_some());
        let can_change = self.editor.borrow().as_ref().and_then(WeakRef::upgrade).is_some_and(|it| !it.is_locked());
        if let Some(issue) = &issue {
            self.about.set_text(Some(reason(issue.kind)));
            let is_about = |fix| match fix {
                Fix::Describe | Fix::Decorative => issue.kind == IssueKind::NoDescription,
                Fix::HeaderRow => issue.kind == IssueKind::NoHeaderRow,
                Fix::AddTitle => issue.kind == IssueKind::NoSlideTitle,
            };
            self.description.set_is_visible(is_about(Fix::Describe));
            self.description.set_is_enabled(can_change);
            for (fix, button) in &self.fixes {
                button.set_is_visible(is_about(*fix));
                button.set_is_enabled(can_change);
            }
        }
        if *self.chosen.borrow() != issue {
            self.description.set_text(Some(""));
            *self.chosen.borrow_mut() = issue;
        }
    }

    /// Goes to an issue that the user chose.
    fn choose(&self, issue: AccessibilityIssue) {
        if let Some(session) = self.session() {
            session.edit(|editor| editor.show_issue(&issue));
        }
        self.show(Some(issue));
    }

    fn fix(&self, fix: Fix) {
        let Some((session, issue)) = self.session().zip(self.chosen.borrow().clone()) else { return };
        let text = self.description.text().unwrap_or_default().trim().to_owned();
        if fix == Fix::Describe && text.is_empty() {
            self.description.focus();
            return;
        }
        let index = self.rows.list.selected_index();
        session.edit(|editor| {
            editor.show_issue(&issue);
            match fix {
                Fix::Describe => editor.set_alt_text(&text),
                Fix::Decorative => editor.set_decorative(true),
                Fix::HeaderRow => editor.change_table_properties(|table| table.first_row = true),
                Fix::AddTitle => editor.add_slide_title(issue.slide),
            }
        });
        self.look();
        // The title that was added is typed next; after the others comes the next issue.
        let next = usize::try_from(index).ok().and_then(|index| self.rows.item(index));
        match next {
            _ if fix == Fix::AddTitle => {
                if let Some(editor) = self.editor.borrow().as_ref().and_then(WeakRef::upgrade) {
                    editor.canvas().focus();
                }
            }
            Some(row) => {
                self.choose(row.issue);
                self.look();
            }
            None => {}
        }
    }

    /// Looks again once nothing changes any more: all slides are laid out for it.
    fn follow(&self, change: SessionChange) {
        if change.reset {
            self.look();
        }
        if !change.document {
            return;
        }
        self.is_changed.set(true);
        if self.timer.borrow().is_some() {
            return;
        }
        let weak = self.weak.clone();
        let look = move || {
            let Some(pane) = weak.upgrade() else { return false };
            if pane.is_changed.take() {
                return true;
            }
            *pane.timer.borrow_mut() = None;
            pane.look();
            false
        };
        *self.timer.borrow_mut() = Some(DispatcherTimer::run(look, DELAY, DispatcherPriority::BACKGROUND));
    }
}

impl Pane for AccessibilityPane {
    fn control(&self) -> Ref<Control> {
        self.control.clone()
    }

    fn set_editor(&self, editor: Option<&PresentationEditor>) {
        *self.editor.borrow_mut() = editor.map(|editor| editor.to_ref().downgrade());
        let session = editor.and_then(|editor| editor.session());
        let weak = self.weak.clone();
        *self.changes.borrow_mut() = session.as_ref().map(|session| {
            session.changed(move |change| {
                if let Some(pane) = weak.upgrade() {
                    pane.follow(change);
                }
            })
        });
        *self.session.borrow_mut() = session;
        drop(self.timer.take());
        self.look();
    }
}
