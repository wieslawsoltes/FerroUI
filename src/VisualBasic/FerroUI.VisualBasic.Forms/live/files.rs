//! The lists of drives, folders and files of Visual Basic 6.

use super::action::after;
use super::values::Raised;
use super::FormItem;
use ferroui_visualbasic_runtime::{Fault, FileInfo, FileSystem, Machine, Outcome, Value};

/// The bits of `GetAttr`.
const READ_ONLY: i32 = 1;
const HIDDEN: i32 = 2;
const SYSTEM: i32 = 4;
const FOLDER: i32 = 16;
const ARCHIVE: i32 = 32;

/// Whether a name fits a pattern with `*` and `?`. Upper and lower case are the same.
fn fits(name: &str, pattern: &str) -> bool {
    let name: Vec<char> = name.to_lowercase().chars().collect();
    let pattern: Vec<char> = pattern.trim().to_lowercase().chars().collect();
    if pattern == ['*', '.', '*'] {
        return true;
    }
    let (mut at, mut sign) = (0, 0);
    let mut again: Option<(usize, usize)> = None;
    while at < name.len() {
        match pattern.get(sign) {
            Some('*') => {
                again = Some((sign, at));
                sign += 1;
            }
            Some(own) if *own == '?' || *own == name[at] => {
                at += 1;
                sign += 1;
            }
            _ => {
                let Some((star, from)) = again else { return false };
                again = Some((star, from + 1));
                (sign, at) = (star + 1, from + 1);
            }
        }
    }
    pattern[sign..].iter().all(|own| *own == '*')
}

/// The folder that holds another one, and the name in it.
fn parent_of(path: &str, separator: char) -> Option<(&str, &str)> {
    let path = path.trim_end_matches(separator);
    let (parent, name) = path.rsplit_once(separator)?;
    Some((parent, name))
}

fn join(folder: &str, name: &str, separator: char) -> String {
    if folder.ends_with(separator) {
        format!("{folder}{name}")
    } else {
        format!("{folder}{separator}{name}")
    }
}

fn set_rows(item: &FormItem, names: Vec<String>) {
    item.set_rows(names.into_iter().map(|own| vec![Value::text(own)]).collect(), false);
}

/// Fills the lists of a form that was just loaded.
pub(crate) fn fill(machine: &Machine, form: &FormItem) {
    let Some(files) = machine.environment().files() else { return };
    let now = files.current_folder();
    for item in form.controls() {
        match item.class().name {
            "DirListBox" | "FileListBox" if item.own("Path") == Value::text("") => {
                item.keep("Path", Value::text(now.as_str()));
                list(&*files, &item);
            }
            "DriveListBox" if item.rows().is_empty() => {
                let drive = drive_of(&now, files.separator());
                set_rows(&item, vec![drive.clone()]);
                item.keep("Drive", Value::text(drive));
                item.choose_row(Some(0));
            }
            _ => {}
        }
    }
}

/// `c:`, or the whole system where there are no drives.
fn drive_of(path: &str, separator: char) -> String {
    match path.split_once(':') {
        Some((drive, _)) => format!("{}:", drive.to_lowercase()),
        None => separator.to_string(),
    }
}

/// Lists the folders or the files in `Path`.
fn list(files: &dyn FileSystem, item: &FormItem) {
    let path = item.own("Path").to_str().unwrap_or_default();
    let mut all = files.list(&path).unwrap_or_default();
    all.sort_by_key(|own| own.name.to_lowercase());
    let flag = |name: &str| item.own(name).to_bool().unwrap_or_default();
    if item.class().name == "FileListBox" {
        let pattern = item.own("Pattern").to_str().unwrap_or_default();
        let is_wanted = |own: &FileInfo| {
            let bits = own.attributes;
            let others = [(READ_ONLY, "ReadOnly"), (HIDDEN, "Hidden"), (SYSTEM, "System"), (ARCHIVE, "Archive")];
            let is_allowed = others.iter().all(|(bit, name)| bits & bit == 0 || flag(name));
            let is_plain = others.iter().all(|(bit, _)| bits & bit == 0);
            bits & FOLDER == 0
                && is_allowed
                && (!is_plain || flag("Normal"))
                && pattern.split(';').any(|one| fits(&own.name, one))
        };
        all.retain(is_wanted);
        set_rows(item, all.into_iter().map(|own| own.name).collect());
        return;
    }
    // The folders around the chosen one, itself and those in it.
    let separator = files.separator();
    let mut rows = Vec::new();
    let mut next = Some(path.as_str());
    while let Some((parent, name)) = next.and_then(|path| parent_of(path, separator)) {
        rows.push(name.to_owned());
        next = Some(parent);
    }
    rows.push(next.filter(|own| !own.is_empty()).map_or_else(|| separator.to_string(), |own| format!("{own}{separator}")));
    rows.reverse();
    let current = rows.len() - 1;
    rows.extend(
        all.into_iter().filter(|own| own.attributes & FOLDER != 0 && own.name != "." && own.name != "..").map(|own| own.name),
    );
    set_rows(item, rows);
    item.choose_row(Some(current));
}

/// The program or the user gave one of the lists another folder, drive, pattern or kind of files.
pub(crate) fn changed(machine: &mut Machine, item: &FormItem, name: &str) -> Outcome {
    let files = machine.environment().files().ok_or_else(|| Fault::error(70))?;
    let event = match name {
        "Path" => {
            let path = item.own("Path").to_str()?;
            files.list(&path).map_err(|_| Fault::error(76))?;
            list(&*files, item);
            if item.class().name == "FileListBox" {
                "PathChange"
            } else {
                "Change"
            }
        }
        "Drive" => {
            let drive = item.own("Drive").to_str()?;
            set_rows(item, vec![drive]);
            item.choose_row(Some(0));
            "Change"
        }
        "FileName" => {
            let row = item.row_of_text(&item.own("FileName").to_str()?);
            item.choose_row(row);
            "Click"
        }
        _ => {
            list(&*files, item);
            if name == "Pattern" {
                "PatternChange"
            } else {
                ""
            }
        }
    };
    after(machine, vec![Raised::new(item, event)], |_, _| Ok(Value::Empty))
}

/// The rows of a list of folders before those of the folders in `path`.
fn depth_of(path: &str, separator: char) -> usize {
    path.trim_end_matches(separator).split(separator).count().max(1)
}

impl FormItem {
    /// How many rows of a list of folders are around those of the folders in the chosen one.
    pub fn folder_depth(&self) -> usize {
        let path = self.text("Path");
        depth_of(&path, if path.contains('\\') { '\\' } else { '/' })
    }

    /// The user opens the folder in a row of a list of folders.
    pub fn open_folder(&self, machine: &mut Machine, row: usize) -> Outcome {
        let Some(files) = machine.environment().files() else { return Ok(Value::Empty) };
        let separator = files.separator();
        let path = self.own("Path").to_str()?;
        // The rows before the chosen one are the folders around it.
        let depth = depth_of(&path, separator);
        let path = if row < depth {
            let parts: Vec<&str> = path.split(separator).take(row + 1).collect();
            let joined = parts.join(&separator.to_string());
            if row == 0 {
                format!("{joined}{separator}")
            } else {
                joined
            }
        } else {
            join(&path, &self.rows().text(row, 0), separator)
        };
        self.keep("Path", Value::text(path));
        changed(machine, self, "Path")
    }
}
