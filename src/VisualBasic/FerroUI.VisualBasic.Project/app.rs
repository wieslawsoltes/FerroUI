//! `App`, which tells a program of Visual Basic 6 about itself.

use crate::Executable;
use ferroui_visualbasic_runtime::{HostObject, Library, Outcome, Value};
use std::cell::RefCell;

/// The object `App`.
pub struct App {
    settings: Vec<(String, String)>,
    /// The folder of the program.
    path: String,
    title: RefCell<String>,
}

impl App {
    /// What a program in a folder says of itself.
    pub fn new(executable: &Executable, path: &str) -> Self {
        let title = executable.setting("Title").filter(|title| !title.is_empty()).or_else(|| executable.setting("Name"));
        let title = RefCell::new(title.unwrap_or_default().to_owned());
        Self { settings: executable.settings.clone(), path: path.to_owned(), title }
    }

    /// The title of its messages.
    pub fn title(&self) -> String {
        self.title.borrow().clone()
    }

    fn setting(&self, name: &str) -> &str {
        self.settings.iter().find(|(own, _)| own.eq_ignore_ascii_case(name)).map_or("", |(_, value)| value)
    }

    fn number(&self, name: &str) -> Outcome {
        Ok(Value::Integer(self.setting(name).trim().parse().unwrap_or(0)))
    }

    fn text(&self, name: &str) -> Outcome {
        Ok(Value::text(self.setting(name)))
    }

    /// The name of the program without the ending of its file.
    fn file(&self) -> &str {
        let name = Some(self.setting("ExeName32")).filter(|name| !name.is_empty()).unwrap_or(self.setting("Name"));
        name.rsplit_once('.').map_or(name, |(name, _)| name)
    }
}

impl HostObject for App {
    fn class(&self) -> (&'static str, &'static str) {
        ("VB", "App")
    }
}

/// Adds the class of `App` to the library `VB`. Its host gives the object for the property `App` of a
/// global class.
pub fn add_app(library: &mut Library) {
    library.class::<App>("App", |class| {
        class
            .get("Comments As String", |_, own| own.text("VersionComments"))
            .get("CompanyName As String", |_, own| own.text("VersionCompanyName"))
            .get("EXEName As String", |_, own| Ok(Value::text(own.file())))
            .get("FileDescription As String", |_, own| own.text("VersionFileDescription"))
            .get("HelpFile As String", |_, own| own.text("HelpFile"))
            .get("hInstance As Long", |_, _| Ok(Value::Long(1)))
            .get("LegalCopyright As String", |_, own| own.text("VersionLegalCopyright"))
            .get("LegalTrademarks As String", |_, own| own.text("VersionLegalTrademarks"))
            .get("Major As Integer", |_, own| own.number("MajorVer"))
            .get("Minor As Integer", |_, own| own.number("MinorVer"))
            .get("Path As String", |_, own| Ok(Value::text(own.path.as_str())))
            .get("PrevInstance As Boolean", |_, _| Ok(Value::Boolean(false)))
            .get("ProductName As String", |_, own| own.text("VersionProductName"))
            .get("Revision As Integer", |_, own| own.number("RevisionVer"))
            .get("ThreadID As Long", |_, _| Ok(Value::Long(1)))
            .get("Title As String", |_, own| Ok(Value::text(own.title())))
            .set("Title(Value As String)", |call, own| {
                let title = call.string(0)?;
                *own.title.borrow_mut() = title;
                Ok(())
            })
            .method("LogEvent(LogBuffer As String, [EventType])", |call, _| {
                let text = call.string(0)?;
                call.machine.environment().print(&text);
                Ok(())
            })
            .method("StartLogging(LogTarget As String, LogModes As Long)", |_, _| Ok(()));
    });
}
