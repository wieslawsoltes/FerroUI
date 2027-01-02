//! The files of the computer. Paths can be written as on Windows, and in any case.

use crate::{Fault, FileInfo, FileSystem, Outcome};
use std::cell::RefCell;
use std::fs;
use std::io::ErrorKind;
use std::path::{Component, Path, PathBuf};

/// The files of the computer, with a current folder that belongs to the program alone.
pub struct NativeFiles {
    current: RefCell<PathBuf>,
    /// How far the local time is from UTC, in days.
    offset: f64,
}

/// The error of Visual Basic for one of the system.
pub(super) fn fault(error: &std::io::Error) -> Fault {
    Fault::error(match error.kind() {
        ErrorKind::NotFound => 53,
        ErrorKind::PermissionDenied | ErrorKind::ReadOnlyFilesystem => 70,
        ErrorKind::AlreadyExists => 58,
        ErrorKind::StorageFull | ErrorKind::QuotaExceeded => 61,
        ErrorKind::CrossesDevices => 74,
        ErrorKind::InvalidFilename | ErrorKind::InvalidInput => 52,
        _ => 75,
    })
}

impl NativeFiles {
    pub(super) fn new(offset: f64) -> Self {
        Self { current: RefCell::new(std::env::current_dir().unwrap_or_default()), offset }
    }

    pub(super) fn folder(&self) -> PathBuf {
        self.current.borrow().clone()
    }

    /// The path of a file as the system has it.
    fn path(&self, path: &str) -> PathBuf {
        let path = if cfg!(windows) { path.to_owned() } else { path.replace('\\', "/") };
        let full = self.current.borrow().join(path.trim_end_matches(['\0', ' ']));
        if cfg!(windows) || full.exists() {
            return full;
        }
        // Names with other letters are the same for a program of Visual Basic.
        let mut found = PathBuf::new();
        for part in full.components() {
            let next = found.join(part);
            found = match part {
                Component::Normal(name) if !next.exists() => {
                    let name = name.to_string_lossy();
                    let same = |entry: &fs::DirEntry| {
                        ferroui_visualbasic_syntax::is_same_name(&entry.file_name().to_string_lossy(), &name)
                    };
                    let entries = fs::read_dir(&found).into_iter().flatten().flatten();
                    entries.into_iter().find(same).map_or(next, |entry| entry.path())
                }
                _ => next,
            };
        }
        found
    }

    /// The error for a path: a folder that is missing has one of its own.
    fn fault(path: &Path, error: &std::io::Error) -> Fault {
        let has_folder = path.parent().is_none_or(|folder| folder.as_os_str().is_empty() || folder.is_dir());
        if error.kind() == ErrorKind::NotFound && !has_folder {
            return Fault::error(76);
        }
        fault(error)
    }

    fn describe(&self, path: &Path, data: &fs::Metadata) -> FileInfo {
        let name = super::name_of(path);
        let is_hidden = name.starts_with('.') && !cfg!(windows);
        let attributes = i32::from(data.permissions().readonly()) + if is_hidden { 2 } else { 0 };
        let changed = data.modified().map_or(0.0, |time| super::date_of(time) + self.offset);
        // A date has whole seconds.
        let changed = (changed * 86_400.0).floor() / 86_400.0;
        FileInfo { name, is_folder: data.is_dir(), length: data.len(), changed, attributes }
    }
}

impl FileSystem for NativeFiles {
    fn read(&self, path: &str) -> Outcome<Vec<u8>> {
        let path = self.path(path);
        fs::read(&path).map_err(|error| Self::fault(&path, &error))
    }

    fn write(&self, path: &str, content: &[u8]) -> Outcome<()> {
        let path = self.path(path);
        fs::write(&path, content).map_err(|error| Self::fault(&path, &error))
    }

    fn info(&self, path: &str) -> Outcome<FileInfo> {
        let path = self.path(path);
        let data = fs::metadata(&path).map_err(|error| Self::fault(&path, &error))?;
        Ok(self.describe(&path, &data))
    }

    fn list(&self, folder: &str) -> Outcome<Vec<FileInfo>> {
        let folder = self.path(folder);
        let entries = fs::read_dir(&folder).map_err(|_| Fault::error(76))?;
        // What goes away in the meantime is left out.
        let describe = |entry: fs::DirEntry| Some(self.describe(&entry.path(), &fs::metadata(entry.path()).ok()?));
        Ok(entries.flatten().filter_map(describe).collect())
    }

    fn delete(&self, path: &str) -> Outcome<()> {
        let path = self.path(path);
        fs::remove_file(&path).map_err(|error| Self::fault(&path, &error))
    }

    fn rename(&self, from: &str, to: &str) -> Outcome<()> {
        let (from, to) = (self.path(from), self.path(to));
        // Another case of the same name is no other file.
        if to.exists() && from != to {
            return Err(Fault::error(58));
        }
        fs::rename(&from, &to).map_err(|error| Self::fault(&from, &error))
    }

    fn create_folder(&self, path: &str) -> Outcome<()> {
        let path = self.path(path);
        fs::create_dir(&path).map_err(|error| match error.kind() {
            ErrorKind::AlreadyExists => Fault::error(75),
            _ => Self::fault(&path, &error),
        })
    }

    fn delete_folder(&self, path: &str) -> Outcome<()> {
        let path = self.path(path);
        fs::remove_dir(&path)
            .map_err(|error| if error.kind() == ErrorKind::NotFound { Fault::error(76) } else { Fault::error(75) })
    }

    fn set_attributes(&self, path: &str, attributes: i32) -> Outcome<()> {
        let path = self.path(path);
        let mut rights = fs::metadata(&path).map_err(|error| Self::fault(&path, &error))?.permissions();
        let is_read_only = attributes & 1 != 0;
        if rights.readonly() == is_read_only {
            return Ok(());
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            // Only the owner can write again.
            let mode = if is_read_only { rights.mode() & !0o222 } else { rights.mode() | 0o200 };
            rights.set_mode(mode);
        }
        #[cfg(not(unix))]
        rights.set_readonly(is_read_only);
        fs::set_permissions(&path, rights).map_err(|error| Self::fault(&path, &error))
    }

    fn current_folder(&self) -> String {
        self.current.borrow().to_string_lossy().into_owned()
    }

    fn change_folder(&self, path: &str) -> Outcome<()> {
        let path = self.path(path);
        if !path.is_dir() {
            return Err(Fault::error(76));
        }
        *self.current.borrow_mut() = fs::canonicalize(&path).unwrap_or(path);
        Ok(())
    }

    fn separator(&self) -> char {
        std::path::MAIN_SEPARATOR
    }
}
