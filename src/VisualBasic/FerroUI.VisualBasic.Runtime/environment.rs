//! What a program needs from the world around it.

use crate::{Fault, Object, Outcome, Value};
use std::rc::Rc;

/// The world around a program. By default there is none: no files, no other programs and no
/// clock. A host gives what it allows.
pub trait Environment {
    /// The local date and time, in days since 30 December 1899.
    fn now(&self) -> f64 {
        0.0
    }

    /// Shows a line of `Debug.Print`.
    fn print(&self, _line: &str) {}

    fn files(&self) -> Option<Rc<dyn FileSystem>> {
        None
    }

    /// The object whose members are used without naming it, such as the application.
    fn global_object(&self, _library: &str, _class: &str) -> Option<Object> {
        None
    }

    /// The object of the host that a module belongs to, such as the sheet of a module of a sheet.
    fn object_of_module(&self, _module: &str) -> Option<Object> {
        None
    }

    /// `CreateObject` for classes that no library of the program has.
    fn create_object(&self, _class: &str) -> Outcome<Object> {
        Err(Fault::error(429))
    }

    /// `GetObject`
    fn get_object(&self, _path: &str, _class: &str) -> Outcome<Object> {
        Err(Fault::error(432))
    }

    /// Calls a function of a library that the program names with `Declare`.
    fn call_declared(&self, _library: &str, _function: &str, _arguments: &mut [Value]) -> Outcome {
        Err(Fault::error(453))
    }

    /// `Shell`
    fn start_program(&self, _command: &str, _style: i32) -> Outcome<f64> {
        Err(Fault::error(70))
    }

    /// `Environ`
    fn variable(&self, _name: &str) -> Option<String> {
        None
    }

    /// The value of `GetSetting`.
    fn setting(&self, _application: &str, _section: &str, _key: &str) -> Option<String> {
        None
    }

    /// The keys and values of a section, as `GetAllSettings` gives them.
    fn settings(&self, _application: &str, _section: &str) -> Vec<(String, String)> {
        Vec::new()
    }

    /// Stores a setting, or removes it, or a whole section without a key.
    fn change_setting(
        &self,
        _application: &str,
        _section: Option<&str>,
        _key: Option<&str>,
        _value: Option<&str>,
    ) -> Outcome<()> {
        Err(Fault::error(70))
    }

    fn beep(&self) {}

    /// `SendKeys`
    fn send_keys(&self, _keys: &str) -> Outcome<()> {
        Err(Fault::error(70))
    }

    /// `AppActivate`
    fn activate(&self, _title: &str) -> Outcome<()> {
        Err(Fault::error(5))
    }

    /// `Command`
    fn command_line(&self) -> String {
        String::new()
    }
}

/// An environment without anything.
pub struct NoEnvironment;

impl Environment for NoEnvironment {}

/// What is known about a file.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FileInfo {
    pub name: String,
    pub is_folder: bool,
    pub length: u64,
    /// When it changed last, as a date of Visual Basic.
    pub changed: f64,
    /// The sum of `vbReadOnly`, `vbHidden`, `vbSystem` and the others.
    pub attributes: i32,
}

/// The files that a program can use. Paths are as the program writes them.
pub trait FileSystem {
    fn read(&self, path: &str) -> Outcome<Vec<u8>>;
    fn write(&self, path: &str, content: &[u8]) -> Outcome<()>;
    fn info(&self, path: &str) -> Outcome<FileInfo>;
    /// The files and folders in a folder.
    fn list(&self, folder: &str) -> Outcome<Vec<FileInfo>>;
    fn delete(&self, path: &str) -> Outcome<()>;
    fn rename(&self, from: &str, to: &str) -> Outcome<()>;
    fn create_folder(&self, path: &str) -> Outcome<()>;
    fn delete_folder(&self, path: &str) -> Outcome<()>;

    fn set_attributes(&self, _path: &str, _attributes: i32) -> Outcome<()> {
        Ok(())
    }

    /// `CurDir`
    fn current_folder(&self) -> String;
    /// `ChDir`
    fn change_folder(&self, path: &str) -> Outcome<()>;
    /// The sign between folders.
    fn separator(&self) -> char;
}
