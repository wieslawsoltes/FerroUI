//! The world around a program that runs on a computer: its files, its variables and other programs.

mod declared;
mod files;

pub use files::NativeFiles;

use crate::{Environment, Fault, FileSystem, Outcome, Value};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::{Instant, SystemTime, UNIX_EPOCH};

/// The day 1 January 1970 as a date of Visual Basic.
const UNIX_DAY: f64 = 25_569.0;

/// A time as a date of Visual Basic, in UTC.
pub(crate) fn date_of(time: SystemTime) -> f64 {
    let seconds = match time.duration_since(UNIX_EPOCH) {
        Ok(after) => after.as_secs_f64(),
        Err(before) => -before.duration().as_secs_f64(),
    };
    UNIX_DAY + seconds / 86_400.0
}

/// An environment with the files of the computer, which can start other programs. A host gives it
/// to programs that the user trusts.
pub struct NativeEnvironment {
    files: Rc<NativeFiles>,
    /// How far the local time is from UTC, in days.
    offset: f64,
    output: Box<dyn Fn(&str)>,
    command_line: String,
    /// The folder with the settings of `SaveSetting`.
    settings: Option<PathBuf>,
    started: Instant,
    /// The settings of applications that were read.
    read: RefCell<BTreeMap<String, Sections>>,
}

/// The keys and values of the sections of an application.
type Sections = BTreeMap<String, BTreeMap<String, String>>;

impl NativeEnvironment {
    /// An environment that gives the lines of `Debug.Print` to a function.
    pub fn new(output: impl Fn(&str) + 'static) -> Self {
        Self {
            files: Rc::new(NativeFiles::new(0.0)),
            offset: 0.0,
            output: Box::new(output),
            command_line: String::new(),
            settings: None,
            started: Instant::now(),
            read: RefCell::default(),
        }
    }

    /// The local time, by its distance from UTC in minutes.
    #[must_use]
    pub fn with_offset(mut self, minutes: i32) -> Self {
        self.offset = f64::from(minutes) / 1440.0;
        self.files = Rc::new(NativeFiles::new(self.offset));
        self
    }

    /// What `Command` gives.
    #[must_use]
    pub fn with_command_line(mut self, text: &str) -> Self {
        self.command_line = text.to_owned();
        self
    }

    /// The folder that settings are stored in. Without one, `SaveSetting` is not permitted.
    #[must_use]
    pub fn with_settings(mut self, folder: impl Into<PathBuf>) -> Self {
        self.settings = Some(folder.into());
        self
    }

    fn settings_file(&self, application: &str) -> Option<PathBuf> {
        let is_name = !application.is_empty() && !application.contains(['/', '\\', ':', '\0']) && !application.starts_with('.');
        self.settings.as_ref().filter(|_| is_name).map(|folder| folder.join(format!("{application}.ini")))
    }

    /// The settings of an application. Their file has a line for each section and each value.
    fn sections(&self, application: &str) -> Sections {
        if let Some(sections) = self.read.borrow().get(application) {
            return sections.clone();
        }
        let text = self.settings_file(application).and_then(|file| std::fs::read_to_string(file).ok()).unwrap_or_default();
        let mut sections = Sections::new();
        let mut section = None;
        for line in text.lines() {
            if let Some(name) = line.strip_prefix('[').and_then(|line| line.strip_suffix(']')) {
                section = Some(unescaped(name));
                sections.entry(unescaped(name)).or_default();
            } else if let (Some(section), Some((key, value))) = (&section, line.split_once('=')) {
                sections.entry(section.clone()).or_default().insert(unescaped(key), unescaped(value));
            }
        }
        self.read.borrow_mut().insert(application.to_owned(), sections.clone());
        sections
    }
}

/// A text without the signs that have a meaning in the file.
fn escaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for character in text.chars() {
        match character {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '=' => out.push_str("\\e"),
            character => out.push(character),
        }
    }
    out
}

fn unescaped(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut characters = text.chars();
    while let Some(character) = characters.next() {
        if character != '\\' {
            out.push(character);
            continue;
        }
        match characters.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('e') => out.push('='),
            Some(other) => out.push(other),
            None => {}
        }
    }
    out
}

/// The entry with a name, in any case.
fn entry<'a, T>(map: &'a BTreeMap<String, T>, name: &str) -> Option<(&'a String, &'a T)> {
    map.iter().find(|(own, _)| ferroui_visualbasic_syntax::is_same_name(own, name))
}

/// Cuts a command into its words. Quotation marks hold what belongs together.
fn words(command: &str) -> Vec<String> {
    let mut words = Vec::new();
    let mut word: Option<String> = None;
    let mut is_quoted = false;
    for character in command.chars() {
        match character {
            '"' => {
                is_quoted = !is_quoted;
                word.get_or_insert_default();
            }
            ' ' | '\t' if !is_quoted => words.extend(word.take()),
            character => word.get_or_insert_default().push(character),
        }
    }
    words.extend(word);
    words
}

impl Environment for NativeEnvironment {
    fn now(&self) -> f64 {
        date_of(SystemTime::now()) + self.offset
    }

    fn print(&self, line: &str) {
        (self.output)(line);
    }

    fn files(&self) -> Option<Rc<dyn FileSystem>> {
        Some(self.files.clone())
    }

    fn call_declared(&self, library: &str, function: &str, arguments: &mut [Value]) -> Outcome {
        declared::call(self, library, function, arguments).unwrap_or_else(|| Err(Fault::error(453)))
    }

    fn start_program(&self, command: &str, _style: i32) -> Outcome<f64> {
        let words = words(command);
        let (program, arguments) = words.split_first().ok_or_else(Fault::argument)?;
        let started = std::process::Command::new(program).args(arguments).current_dir(self.files.folder()).spawn();
        started.map(|child| f64::from(child.id())).map_err(|error| files::fault(&error))
    }

    fn variable(&self, name: &str) -> Option<String> {
        let found = std::env::vars_os().find(|(own, _)| own.to_str().is_some_and(|own| own.eq_ignore_ascii_case(name)))?;
        Some(found.1.to_string_lossy().into_owned())
    }

    fn setting(&self, application: &str, section: &str, key: &str) -> Option<String> {
        let sections = self.sections(application);
        entry(entry(&sections, section)?.1, key).map(|(_, value)| value.clone())
    }

    fn settings(&self, application: &str, section: &str) -> Vec<(String, String)> {
        let sections = self.sections(application);
        entry(&sections, section).map(|(_, values)| values.clone().into_iter().collect()).unwrap_or_default()
    }

    fn change_setting(&self, application: &str, section: Option<&str>, key: Option<&str>, value: Option<&str>) -> Outcome<()> {
        let file = self.settings_file(application).ok_or_else(|| Fault::error(70))?;
        let mut sections = self.sections(application);
        let own = section.map(|name| entry(&sections, name).map_or_else(|| name.to_owned(), |(own, _)| own.clone()));
        match (own, key, value) {
            (Some(section), Some(key), Some(value)) => {
                let values = sections.entry(section).or_default();
                let key = entry(values, key).map_or_else(|| key.to_owned(), |(own, _)| own.clone());
                values.insert(key, value.to_owned());
            }
            (Some(section), Some(key), None) => {
                let values = sections.get_mut(&section).ok_or_else(Fault::argument)?;
                let key = entry(values, key).map(|(own, _)| own.clone()).ok_or_else(Fault::argument)?;
                values.remove(&key);
            }
            (Some(section), None, _) => {
                sections.remove(&section).ok_or_else(Fault::argument)?;
            }
            (None, ..) => sections.clear(),
        }
        let mut text = String::new();
        for (name, values) in &sections {
            text.push_str(&format!("[{}]\n", escaped(name)));
            for (key, value) in values {
                text.push_str(&format!("{}={}\n", escaped(key), escaped(value)));
            }
        }
        if let Some(folder) = file.parent() {
            std::fs::create_dir_all(folder).map_err(|error| files::fault(&error))?;
        }
        std::fs::write(file, text).map_err(|error| files::fault(&error))?;
        self.read.borrow_mut().insert(application.to_owned(), sections);
        Ok(())
    }

    fn beep(&self) {
        use std::io::{IsTerminal, Write};
        let mut out = std::io::stderr();
        if out.is_terminal() {
            let _ = out.write_all(b"\x07");
        }
    }

    fn command_line(&self) -> String {
        self.command_line.clone()
    }
}

/// The folder for the settings of programs of the user.
pub fn settings_folder() -> Option<PathBuf> {
    let variable = |name: &str| std::env::var_os(name).filter(|value| !value.is_empty()).map(PathBuf::from);
    let folder = if cfg!(windows) {
        variable("APPDATA")?
    } else if cfg!(target_os = "macos") {
        variable("HOME")?.join("Library").join("Application Support")
    } else {
        variable("XDG_CONFIG_HOME").or_else(|| Some(variable("HOME")?.join(".config")))?
    };
    Some(folder.join("VB and VBA Program Settings"))
}

/// The folder for files that are thrown away.
fn temporary_folder() -> String {
    let mut folder = std::env::temp_dir().to_string_lossy().into_owned();
    if !folder.ends_with(std::path::MAIN_SEPARATOR) {
        folder.push(std::path::MAIN_SEPARATOR);
    }
    folder
}

/// The name of a file without its folders.
fn name_of(path: &Path) -> String {
    path.file_name().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A folder that goes away with the test.
    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("ferroui-vb-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&folder);
            std::fs::create_dir_all(&folder).expect("a folder for the test");
            Self(folder)
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn settings_stay() {
        let folder = Folder::new("settings");
        let open = || NativeEnvironment::new(|_| {}).with_settings(&folder.0);
        let own = open();
        assert!(own.change_setting("App", Some("Win=dow"), Some("Left"), Some("1\n=\\2")).is_ok());
        assert!(own.change_setting("App", Some("win=DOW"), Some("TOP"), Some("5")).is_ok());
        let own = open();
        assert_eq!(own.setting("App", "WIN=DOW", "left").as_deref(), Some("1\n=\\2"));
        assert_eq!(own.settings("App", "Win=dow").len(), 2);
        assert!(own.change_setting("App", Some("Win=dow"), Some("top"), None).is_ok());
        assert!(own.change_setting("App", Some("Win=dow"), Some("top"), None).is_err());
        assert!(own.change_setting("../App", Some("x"), Some("y"), Some("z")).is_err());
        assert_eq!(open().settings("App", "Win=dow"), [("Left".to_owned(), "1\n=\\2".to_owned())]);
        assert!(NativeEnvironment::new(|_| {}).change_setting("App", Some("x"), Some("y"), Some("z")).is_err());
    }

    #[test]
    fn files_are_found_in_any_case() {
        let folder = Folder::new("files");
        let files = NativeFiles::new(0.0);
        let root = folder.0.to_string_lossy().into_owned();
        assert!(files.create_folder(&format!("{root}\\Sub")).is_ok());
        assert!(files.write(&format!("{root}\\Sub\\File.txt"), b"text").is_ok());
        assert_eq!(files.read(&format!("{root}\\SUB\\file.TXT")).ok().as_deref(), Some(&b"text"[..]));
        assert!(files.change_folder(&format!("{root}/sub")).is_ok());
        assert_eq!(files.info("FILE.txt").map(|info| (info.name, info.length)).ok(), Some(("File.txt".to_owned(), 4)));
        assert_eq!(files.list("").map(|list| list.len()).ok(), Some(1));
        assert_eq!(files.read("missing.txt").map_err(|fault| fault.number()), Err(53));
        assert_eq!(files.read("no/missing.txt").map_err(|fault| fault.number()), Err(76));
        assert!(files.rename("file.txt", "Other.txt").is_ok() && files.delete("other.TXT").is_ok());
        assert_eq!(files.rename("file.txt", "x").map_err(|fault| fault.number()), Err(53));
    }

    #[test]
    fn a_command_has_words() {
        assert_eq!(words("\"a b\" c  \"\" d\"e f\""), ["a b", "c", "", "de f"]);
    }
}
