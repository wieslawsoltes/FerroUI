//! What the editor needs from the application that it belongs to.

use super::{VisualBasicCommand, VisualBasicEditor};
use ferroui_visualbasic_host::Macros;
use std::rc::Rc;

/// A document with a project.
#[derive(Clone)]
pub struct EditorDocument {
    /// The name of the document, such as `Book1.xlsm`.
    pub title: String,
    pub macros: Rc<Macros>,
}

/// A property in the list of the editor.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EditorProperty {
    pub name: String,
    /// The value as text.
    pub value: String,
    /// The values that there are, where the user chooses one.
    pub choices: Vec<String>,
    pub is_read_only: bool,
}

impl EditorProperty {
    /// A property with any text.
    pub fn new(name: &str, value: impl Into<String>) -> Self {
        Self { name: name.to_owned(), value: value.into(), ..Self::default() }
    }

    /// A property with one of some values.
    pub fn with_choices(name: &str, value: impl Into<String>, choices: &[&str]) -> Self {
        Self { choices: choices.iter().map(|own| (*own).to_owned()).collect(), ..Self::new(name, value) }
    }
}

/// The application of an editor for Visual Basic. Each function has a usual answer.
pub trait EditorHost {
    /// The name of the application.
    fn title(&self) -> String {
        "Visual Basic".to_owned()
    }

    /// The name of the [icon](super::VisualBasicIcon) of the application.
    fn icon(&self) -> &'static str {
        "Application"
    }

    /// The name of the icon for the module of an object of the application, such as a sheet.
    fn icon_of(&self, _macros: &Rc<Macros>, _module: &str) -> &'static str {
        "Document"
    }

    /// The documents that are open.
    fn documents(&self) -> Vec<EditorDocument>;

    /// The place of the document that is used now.
    fn current(&self) -> usize {
        0
    }

    /// The name that a user gave to the object of a module, such as that of a sheet.
    fn caption_of(&self, _macros: &Rc<Macros>, _module: &str) -> Option<String> {
        None
    }

    /// The properties of the object of a module that the editor shows.
    fn properties_of(&self, _macros: &Rc<Macros>, _module: &str) -> Vec<EditorProperty> {
        Vec::new()
    }

    /// Changes such a property. Says why it cannot.
    fn set_property(&self, _macros: &Rc<Macros>, _module: &str, _name: &str, _value: &str) -> Result<(), String> {
        Ok(())
    }

    /// Whether a module has an object that the application can show, such as a sheet. Forms are
    /// shown by the editor.
    fn has_object(&self, _macros: &Rc<Macros>, _module: &str) -> bool {
        false
    }

    /// Shows the object of a module.
    fn show_object(&self, _macros: &Rc<Macros>, _module: &str) {}

    /// The user gave a module another name.
    fn module_renamed(&self, _macros: &Rc<Macros>, _old: &str, _new: &str) {}

    /// The project of a document can get modules, or a document can get a project.
    fn can_change(&self, _macros: &Rc<Macros>) -> bool {
        true
    }

    /// The editor was made: the application can give it the options that the user had before.
    fn editor_made(&self, _editor: &Rc<VisualBasicEditor>) {}

    /// Saves the document of a project.
    fn save(&self, _macros: &Rc<Macros>) {}

    /// Shows the window of the application.
    fn show_application(&self) {}

    /// Whether the application does a command that the editor does not know how to do: those for
    /// whole projects.
    fn has_command(&self, _command: VisualBasicCommand) -> bool {
        false
    }

    /// Does such a command.
    fn run_command(&self, _editor: &Rc<VisualBasicEditor>, _command: VisualBasicCommand) {}
}
