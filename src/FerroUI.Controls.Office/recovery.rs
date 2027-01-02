//! Copies of documents with changes that are not saved, for when the program or the computer stops.
//!
//! A folder holds the copies of all windows and all programs that use it. Each has three files with
//! the same number: the lock, the name of the document with the path of its file, and the copy. A
//! program keeps the lock as long as it runs, and the system releases it in any case when the program
//! ends. So a copy whose lock is free was left behind.

use std::fs::{self, File, OpenOptions, TryLockError};
use std::io;
use std::path::{Path, PathBuf};
use std::thread::{Builder, JoinHandle};
use std::time::SystemTime;

const LOCK: &str = "lock";
const NAMES: &str = "txt";
const COPY: &str = "copy";
/// Where looking for a free number ends.
const MAX_COPIES: usize = 10_000;

/// The place of one document in a folder of copies. The copy is deleted when this is dropped.
#[derive(Debug)]
pub struct RecoveryCopy {
    place: PathBuf,
    /// Keeps others from the copy.
    _lock: File,
    writer: Option<JoinHandle<io::Result<()>>>,
    is_kept: bool,
}

/// A copy that another run of the program left behind. Nobody else is offered it meanwhile.
#[derive(Debug)]
pub struct RecoveredCopy {
    place: PathBuf,
    /// What the document was called.
    pub name: String,
    /// The file that it was from, when it had one.
    pub path: Option<PathBuf>,
    /// When the copy was written.
    pub time: Option<SystemTime>,
    _lock: File,
}

fn with_kind(place: &Path, kind: &str) -> PathBuf {
    place.with_extension(kind)
}

fn open_lock(path: &Path, is_new: bool) -> io::Result<File> {
    let file = OpenOptions::new().read(true).write(true).create_new(is_new).open(path)?;
    match file.try_lock() {
        // Somebody can have cleaned the folder between the two steps.
        Ok(()) if path.exists() => Ok(file),
        Ok(()) => Err(io::ErrorKind::WouldBlock.into()),
        Err(TryLockError::WouldBlock) => Err(io::ErrorKind::WouldBlock.into()),
        Err(TryLockError::Error(error)) => Err(error),
    }
}

/// Deletes the files of a copy. The lock goes last, so that nobody takes the number before.
fn delete(place: &Path) {
    for kind in [COPY, NAMES, LOCK] {
        let _ = fs::remove_file(with_kind(place, kind));
    }
}

/// Writes a file so that the old one stays when something fails.
fn replace(path: &Path, data: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    let written = fs::write(&new, data).and_then(|()| fs::rename(&new, path));
    if written.is_err() {
        let _ = fs::remove_file(&new);
    }
    written
}

impl RecoveryCopy {
    /// Takes a place in a folder, which is made when it is not there.
    ///
    /// # Errors
    ///
    /// The folder cannot be written to.
    pub fn new(folder: &Path) -> io::Result<Self> {
        fs::create_dir_all(folder)?;
        for number in 1..=MAX_COPIES {
            let place = folder.join(number.to_string());
            match open_lock(&with_kind(&place, LOCK), true) {
                Ok(lock) => return Ok(Self { place, _lock: lock, writer: None, is_kept: false }),
                Err(error) if matches!(error.kind(), io::ErrorKind::AlreadyExists | io::ErrorKind::WouldBlock) => {}
                Err(error) => return Err(error),
            }
        }
        Err(io::ErrorKind::StorageFull.into())
    }

    /// Writes the document as it is now. `make` gives the bytes of its file, and runs beside the user
    /// interface where there are threads. An error of the copy before this one is told now.
    ///
    /// # Errors
    ///
    /// The folder cannot be written to.
    pub fn write(
        &mut self,
        name: &str,
        path: Option<&Path>,
        make: impl FnOnce() -> io::Result<Vec<u8>> + Send + 'static,
    ) -> io::Result<()> {
        let before = self.finish();
        let names =
            format!("{}\n{}", name.replace(['\r', '\n'], " "), path.map(Path::to_string_lossy).unwrap_or_default());
        let place = self.place.clone();
        let write = move || {
            let data = make()?;
            replace(&with_kind(&place, NAMES), names.as_bytes())?;
            replace(&with_kind(&place, COPY), &data)
        };
        if cfg!(target_family = "wasm") {
            write()?;
        } else {
            self.writer = Some(Builder::new().name("recovery".to_owned()).spawn(write)?);
        }
        before
    }

    /// Waits until the copy is written.
    ///
    /// # Errors
    ///
    /// The copy could not be written.
    pub fn finish(&mut self) -> io::Result<()> {
        match self.writer.take() {
            Some(writer) => writer.join().unwrap_or_else(|_| Err(io::ErrorKind::Other.into())),
            None => Ok(()),
        }
    }

    /// Deletes the copy, because everything is saved. The place stays taken.
    pub fn clear(&mut self) {
        let _ = self.finish();
        for kind in [COPY, NAMES] {
            let _ = fs::remove_file(with_kind(&self.place, kind));
        }
    }

    /// Lets the copy stay in the folder, where the next run of the program finds it.
    pub fn keep(mut self) {
        let _ = self.finish();
        self.is_kept = true;
    }
}

impl Drop for RecoveryCopy {
    fn drop(&mut self) {
        let _ = self.finish();
        if !self.is_kept {
            delete(&self.place);
        }
    }
}

impl RecoveredCopy {
    /// What is in the copy: the bytes of a file.
    ///
    /// # Errors
    ///
    /// The copy cannot be read.
    pub fn read(&self) -> io::Result<Vec<u8>> {
        fs::read(with_kind(&self.place, COPY))
    }

    /// Deletes the copy.
    pub fn delete(self) {
        delete(&self.place);
    }

    /// Makes it the copy of a document that is open again. It stays until that one is written.
    pub fn take_over(self) -> RecoveryCopy {
        RecoveryCopy { place: self.place, _lock: self._lock, writer: None, is_kept: false }
    }
}

/// The copies in a folder that were left behind, the newest first. Places without a copy are cleaned.
pub fn recovered_copies(folder: &Path) -> Vec<RecoveredCopy> {
    let entries = fs::read_dir(folder).into_iter().flatten().flatten().map(|entry| entry.path());
    let locks = entries.filter(|path| path.extension().is_some_and(|kind| kind == LOCK));
    let found = locks.filter_map(|path| {
        let lock = open_lock(&path, false).ok()?;
        let place = path.with_extension("");
        let Ok(copy) = fs::metadata(with_kind(&place, COPY)) else {
            delete(&place);
            return None;
        };
        let names = fs::read_to_string(with_kind(&place, NAMES)).unwrap_or_default();
        let (name, path) = names.split_once('\n').unwrap_or((&names, ""));
        Some(RecoveredCopy {
            place,
            name: name.to_owned(),
            path: (!path.is_empty()).then(|| PathBuf::from(path)),
            time: copy.modified().ok(),
            _lock: lock,
        })
    });
    let mut found: Vec<_> = found.collect();
    found.sort_by_key(|copy| std::cmp::Reverse(copy.time));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let folder = std::env::temp_dir().join(format!("ferroui-recovery-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&folder);
            Self(folder)
        }

        fn count(&self) -> usize {
            fs::read_dir(&self.0).unwrap().count()
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn write(copy: &mut RecoveryCopy, name: &str, path: Option<&str>, data: &[u8]) {
        let data = data.to_vec();
        copy.write(name, path.map(Path::new), move || Ok(data)).unwrap();
    }

    #[test]
    fn a_copy_is_found_when_its_program_is_gone() {
        let folder = Folder::new("found");
        assert!(recovered_copies(&folder.0).is_empty(), "there is no folder yet");
        let mut one = RecoveryCopy::new(&folder.0).unwrap();
        let mut two = RecoveryCopy::new(&folder.0).unwrap();
        write(&mut one, "One", Some("/home/one.pptx"), b"old");
        write(&mut one, "One", Some("/home/one.pptx"), b"new");
        write(&mut two, "Two\nlines", None, b"2");
        two.finish().unwrap();
        one.finish().unwrap();
        assert!(recovered_copies(&folder.0).is_empty(), "both programs run");

        one.keep();
        let found = recovered_copies(&folder.0);
        assert_eq!(found.len(), 1);
        assert_eq!((&*found[0].name, found[0].path.as_deref()), ("One", Some(Path::new("/home/one.pptx"))));
        assert_eq!(found[0].read().unwrap(), b"new");
        assert!(found[0].time.is_some());
        assert!(recovered_copies(&folder.0).is_empty(), "somebody has it already");

        two.keep();
        let other = recovered_copies(&folder.0).remove(0);
        assert_eq!((&*other.name, &other.path), ("Two lines", &None));
        // The one that opens it goes on with it.
        drop(other.take_over());
        // What is only looked at stays.
        drop(found);
        let found = recovered_copies(&folder.0);
        assert_eq!(found.len(), 1);
        found.into_iter().for_each(RecoveredCopy::delete);
        assert_eq!(folder.count(), 0);
    }

    #[test]
    fn nothing_stays_of_what_was_saved_or_closed() {
        let folder = Folder::new("closed");
        let mut copy = RecoveryCopy::new(&folder.0).unwrap();
        write(&mut copy, "One", None, b"1");
        copy.clear();
        assert_eq!(folder.count(), 1, "only the lock");
        write(&mut copy, "One", None, b"2");
        drop(copy);
        assert_eq!(folder.count(), 0);

        // A program that stopped before its first copy leaves only a lock.
        RecoveryCopy::new(&folder.0).unwrap().keep();
        assert_eq!(folder.count(), 1);
        assert!(recovered_copies(&folder.0).is_empty());
        assert_eq!(folder.count(), 0);
    }

    #[test]
    fn an_error_is_told_and_the_last_copy_stays() {
        let folder = Folder::new("error");
        let mut copy = RecoveryCopy::new(&folder.0).unwrap();
        write(&mut copy, "One", None, b"good");
        copy.write("One", None, || Err(io::ErrorKind::InvalidData.into())).unwrap();
        assert_eq!(copy.finish().unwrap_err().kind(), io::ErrorKind::InvalidData);
        copy.keep();
        assert_eq!(recovered_copies(&folder.0)[0].read().unwrap(), b"good");
    }
}
