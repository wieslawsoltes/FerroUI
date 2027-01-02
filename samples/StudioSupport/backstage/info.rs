//! What is known about the document.

use super::{action, heading, input, row, stack, text, Context, Page};
use crate::File;
use ferroui_base::layout::Orientation;
use ferroui_base::Ref;
use ferroui_controls::{Button, Control, StackPanel, TextBlock, TextBox};
use ferroui_openxml::properties::CoreProperties;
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

/// The properties of the document, which can be changed, and what is counted in it.
pub struct InfoPage<H: File> {
    context: Context<H>,
    name: Ref<TextBlock>,
    inputs: Vec<Ref<TextBox>>,
    facts: Ref<StackPanel>,
    protection: Vec<(H::Command, Ref<Button>)>,
    /// The properties that the fields showed.
    shown: RefCell<CoreProperties>,
}

/// A date as it is in a file, without its seconds.
fn date(value: &str) -> String {
    let (day, time) = value.split_once('T').unwrap_or((value, ""));
    let time: Vec<&str> = time.trim_end_matches('Z').split(':').take(2).collect();
    format!("{day} {}", time.join(":")).trim_end().to_owned()
}

impl<H: File> InfoPage<H> {
    pub fn new(context: &Context<H>) -> (Rc<Self>, Ref<Control>) {
        let content = stack(Orientation::Vertical, 8.0);
        let name = heading("");
        content.children().add(name.clone());
        let commands = context.host.protection();
        if !commands.is_empty() {
            content.children().add(heading("Protect and Inspect"));
        }
        let protection = commands.into_iter().map(|(command, does)| {
            let about = context.host.about(command);
            let run = context.clone();
            let button = action(about.icon, &about.label, does, move || {
                run.run(command);
            });
            content.children().add(button.clone());
            (command, button)
        });
        let protection = protection.collect();
        content.children().add(heading("Properties"));
        let mut inputs = Vec::new();
        for (field, _) in FIELDS {
            let input = input(field);
            content.children().add(row(field, input.clone()));
            inputs.push(input);
        }
        let facts = stack(Orientation::Vertical, 6.0);
        content.children().add(facts.clone());
        let this = Self {
            context: context.clone(),
            name,
            inputs,
            facts,
            protection,
            shown: RefCell::default(),
        };
        (Rc::new(this), content.upcast())
    }

    fn fact(&self, name: &str, value: &str) {
        self.facts.children().add(row(name, text(value)));
    }
}

impl<H: File> Page for InfoPage<H> {
    fn show(&self) {
        let path = self.context.host.path();
        let place = match &path {
            Some(path) => path.to_string_lossy().into_owned(),
            None => format!("This {} is not in a file yet.", H::KIND),
        };
        self.name.set_text(Some(&place));
        if let Some(status) = self.context.host.status() {
            for (command, button) in &self.protection {
                button.set_is_enabled(self.context.host.state(&status, *command).is_enabled);
            }
        }
        let mut properties = self.context.host.properties();
        for ((_, field), input) in FIELDS.iter().zip(&self.inputs) {
            let value = field(&mut properties).as_deref().unwrap_or_default();
            input.set_text(Some(value));
        }
        self.facts.children().clear();
        self.facts.children().add(heading("Statistics"));
        for (name, value) in self.context.host.facts() {
            self.fact(&name, &value);
        }
        let file = path.and_then(|path| std::fs::metadata(path).ok());
        if let Some(size) = file.map(|file| file.len()) {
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
            self.context.host.set_properties(properties);
        }
    }
}
