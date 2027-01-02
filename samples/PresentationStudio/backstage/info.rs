//! What is known about the presentation.

use super::{action, heading, input, row, stack, text, Context, Page};
use ferroui_base::layout::Orientation;
use ferroui_base::Ref;
use ferroui_controls::{Button, Control, StackPanel, TextBlock, TextBox};
use ferroui_controls_presentation::EditorCommand;
use ferroui_openxml::properties::CoreProperties;
use ferroui_openxml::units::EMU_PER_INCH;
use std::cell::RefCell;
use std::rc::Rc;

type Field = fn(&mut CoreProperties) -> &mut Option<String>;

const FIELDS: [(&str, Field); 6] = [
    ("Title", |properties| &mut properties.title),
    ("Subject", |properties| &mut properties.subject),
    ("Author", |properties| &mut properties.creator),
    ("Tags", |properties| &mut properties.keywords),
    ("Category", |properties| &mut properties.category),
    ("Comments", |properties| &mut properties.description),
];

/// What protects a presentation, and what it says about it.
const PROTECTION: [(EditorCommand, &str, &str); 5] = [
    (EditorCommand::EncryptWithPassword, "LockShape", "Only who knows the password can open the file."),
    (
        EditorCommand::ModifyPassword,
        "LockShape",
        "Everyone can read the presentation, and who knows the password can change it.",
    ),
    (EditorCommand::MarkAsFinal, "Info", "Says that the presentation is finished, and opens it for reading."),
    (
        EditorCommand::InspectDocument,
        "InspectDocument",
        "Removes comments, notes, hidden objects and the author before others get the file.",
    ),
    (
        EditorCommand::CheckAccessibility,
        "Accessibility",
        "Finds what makes the presentation hard to use for people who do not see it, or not well.",
    ),
];

/// What can be done for a presentation that is lost.
const RECOVERY: (EditorCommand, &str, &str) =
    (EditorCommand::RecoverPresentations, "Open", "Opens what was not saved when the program stopped.");

pub(super) struct InfoPage {
    context: Context,
    name: Ref<TextBlock>,
    inputs: Vec<Ref<TextBox>>,
    facts: Ref<StackPanel>,
    commands: Vec<(EditorCommand, Ref<Button>)>,
    /// The properties that the fields showed.
    shown: RefCell<CoreProperties>,
}

/// A date as it is in a file, without its seconds.
fn date(value: &str) -> String {
    let (day, time) = value.split_once('T').unwrap_or((value, ""));
    let time: Vec<&str> = time.trim_end_matches('Z').split(':').take(2).collect();
    format!("{day} {}", time.join(":")).trim_end().to_owned()
}

impl InfoPage {
    pub fn new(context: &Context) -> (Rc<Self>, Ref<Control>) {
        let content = stack(Orientation::Vertical, 8.0);
        let name = heading("");
        content.children().add(name.clone());
        let add = |(command, icon, about): (EditorCommand, &str, &str)| {
            let run = context.clone();
            let button = action(icon, command.label(), about, move || run.run(command));
            content.children().add(button.clone());
            (command, button)
        };
        content.children().add(heading("Protect and Inspect"));
        let mut commands = PROTECTION.map(add).to_vec();
        content.children().add(heading("Manage Presentation"));
        commands.push(add(RECOVERY));
        content.children().add(heading("Properties"));
        let mut inputs = Vec::new();
        for (field, _) in FIELDS {
            let input = input(field);
            content.children().add(row(field, input.clone()));
            inputs.push(input);
        }
        let facts = stack(Orientation::Vertical, 6.0);
        content.children().add(facts.clone());
        let shown = RefCell::default();
        (Rc::new(Self { context: context.clone(), name, inputs, facts, commands, shown }), content.upcast())
    }

    fn fact(&self, name: &str, value: &str) {
        self.facts.children().add(row(name, text(value)));
    }
}

impl Page for InfoPage {
    fn show(&self) {
        let session = &self.context.session;
        let document = session.document();
        let path = session.path();
        let place = path.as_ref().map(|path| path.to_string_lossy().into_owned());
        self.name.set_text(Some(place.as_deref().unwrap_or("This presentation is not in a file yet.")));
        let mut properties = CoreProperties::clone(&document.properties);
        for ((_, field), input) in FIELDS.iter().zip(&self.inputs) {
            input.set_text(Some(field(&mut properties).as_deref().unwrap_or_default()));
        }
        let status = self.context.editor.status();
        for (command, button) in &self.commands {
            button.set_is_enabled(status.as_ref().is_some_and(|status| status.is_enabled(*command)));
        }
        self.facts.children().clear();
        self.facts.children().add(heading("Statistics"));
        let statistics = document.statistics();
        let slides = match statistics.hidden_slides {
            0 => statistics.slides.to_string(),
            hidden => format!("{}, of which {hidden} are hidden", statistics.slides),
        };
        self.fact("Slides", &slides);
        self.fact("Words", &statistics.words.to_string());
        self.fact("Paragraphs", &statistics.paragraphs.to_string());
        self.fact("Notes", &statistics.notes.to_string());
        let (width, height) = document.slide_size();
        let inches = |length: i64| length as f64 / EMU_PER_INCH as f64;
        self.fact("Slide size", &format!("{:.2} \u{D7} {:.2} in", inches(width), inches(height)));
        if let Some(size) = path.and_then(|path| std::fs::metadata(path).ok()).map(|file| file.len()) {
            self.fact("File size", &format!("{:.1} kB", size as f64 / 1_000.0));
        }
        let dates = [
            ("Created", properties.created.as_deref().map(date)),
            ("Modified", properties.modified.as_deref().map(date)),
            ("Modified by", properties.last_modified_by.clone()),
        ];
        for (name, value) in dates {
            if let Some(value) = value.filter(|value| !value.is_empty()) {
                self.fact(name, &value);
            }
        }
        *self.shown.borrow_mut() = properties;
    }

    /// What was typed becomes one step that can be undone.
    fn leave(&self) {
        let mut properties = self.shown.borrow().clone();
        for ((_, field), input) in FIELDS.iter().zip(&self.inputs) {
            let value = input.text().unwrap_or_default().trim().to_owned();
            let known = field(&mut properties);
            if known.as_deref().unwrap_or_default() != value {
                *known = Some(value).filter(|value| !value.is_empty());
            }
        }
        if properties != *self.shown.borrow() {
            self.context.session.edit(|editor| {
                editor.change_document("Properties", |document| {
                    document.set_properties(properties);
                    true
                })
            });
        }
    }
}
