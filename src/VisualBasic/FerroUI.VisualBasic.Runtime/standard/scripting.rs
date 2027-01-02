//! The library `Scripting`: dictionaries and the object for files.

use super::text;
use crate::environment::FileSystem;
use crate::{Call, Fault, HostObject, Library, Machine, Object, Outcome, Text, Type, Value};
use ferroui_visualbasic_syntax::fold;
use rustc_hash::FxHashMap;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// `Scripting.Dictionary`: values with keys, in the order in which they were added.
#[derive(Default)]
struct Dictionary {
    places: RefCell<FxHashMap<Key, usize>>,
    /// What was removed leaves a gap.
    entries: RefCell<Vec<Option<(Value, Value)>>>,
    ignores_case: Cell<bool>,
}

#[derive(Clone, PartialEq, Eq, Hash)]
enum Key {
    Text(String),
    Number(u64),
    Object(usize),
    Other(i16),
}

impl Dictionary {
    fn key(&self, value: &Value) -> Outcome<Key> {
        Ok(match value {
            Value::String(text) if self.ignores_case.get() => Key::Text(fold(&text.to_str())),
            Value::String(text) => Key::Text(text.to_str()),
            Value::Object(Some(object)) => Key::Object(object.address()),
            Value::Object(None) => Key::Other(9),
            Value::Empty | Value::Null | Value::Missing => Key::Other(value.var_type()),
            Value::Array(_) | Value::Record(_) => return Err(Fault::argument()),
            number => Key::Number((number.to_f64()? + 0.0).to_bits()),
        })
    }

    fn insert(&self, key: Value, value: Value) -> Outcome<()> {
        let own = self.key(&key)?;
        let mut entries = self.entries.borrow_mut();
        self.places.borrow_mut().insert(own, entries.len());
        entries.push(Some((key, value)));
        Ok(())
    }

    fn place(&self, key: &Value) -> Outcome<Option<usize>> {
        Ok(self.places.borrow().get(&self.key(key)?).copied())
    }

    fn remove(&self, key: &Value) -> Outcome<Option<(Value, Value)>> {
        let key = self.key(key)?;
        let Some(at) = self.places.borrow_mut().remove(&key) else { return Ok(None) };
        let mut entries = self.entries.borrow_mut();
        let removed = entries[at].take();
        // Many gaps are closed again.
        if entries.len() > 32 && self.places.borrow().len() * 2 < entries.len() {
            entries.retain(Option::is_some);
            let mut places = self.places.borrow_mut();
            places.clear();
            for (at, (key, _)) in entries.iter().flatten().enumerate() {
                places.insert(self.key(key)?, at);
            }
        }
        Ok(removed)
    }

    fn list(&self, of: fn(&(Value, Value)) -> &Value) -> Vec<Value> {
        self.entries.borrow().iter().flatten().map(|entry| of(entry).clone()).collect()
    }

    fn store(&self, key: Value, value: Value) -> Outcome<()> {
        match self.place(&key)? {
            Some(at) => {
                let old = self.entries.borrow_mut()[at].replace((key, value));
                drop(old);
                Ok(())
            }
            None => self.insert(key, value),
        }
    }
}

impl HostObject for Dictionary {
    fn class(&self) -> (&'static str, &'static str) {
        ("Scripting", "Dictionary")
    }
}

/// `Scripting.FileSystemObject`
struct FileSystemObject;

impl HostObject for FileSystemObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("Scripting", "FileSystemObject")
    }
}

/// A file or a folder.
struct Entry {
    path: String,
    is_folder: bool,
}

impl HostObject for Entry {
    fn class(&self) -> (&'static str, &'static str) {
        ("Scripting", if self.is_folder { "Folder" } else { "File" })
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        let other: &dyn std::any::Any = other;
        other.downcast_ref::<Self>().is_some_and(|other| other.path == self.path)
    }
}

/// The files, or the folders, in a folder.
struct Entries {
    folder: String,
    are_folders: bool,
}

impl HostObject for Entries {
    fn class(&self) -> (&'static str, &'static str) {
        ("Scripting", if self.are_folders { "Folders" } else { "Files" })
    }
}

impl Entries {
    fn paths(&self, machine: &Machine) -> Outcome<Vec<String>> {
        let files = files_of(machine)?;
        let mut names: Vec<_> = files.list(&self.folder)?.into_iter().filter(|info| info.is_folder == self.are_folders).collect();
        names.sort_by_key(|info| info.name.to_lowercase());
        Ok(names.into_iter().map(|info| joined(&*files, &self.folder, &info.name)).collect())
    }
}

/// A text that is read or written line by line.
struct TextStream {
    files: Rc<dyn FileSystem>,
    path: String,
    content: RefCell<Vec<u16>>,
    place: Cell<usize>,
    /// Whether the text is written, and whether as Unicode.
    writes: bool,
    is_unicode: bool,
    is_open: Cell<bool>,
}

impl TextStream {
    fn store(&self) -> Outcome<()> {
        if self.is_open.replace(false) && self.writes {
            let content = Text::new(self.content.borrow().clone());
            let bytes = if self.is_unicode {
                [0xFF, 0xFE].into_iter().chain(content.units().iter().flat_map(|unit| unit.to_le_bytes())).collect()
            } else {
                content.to_ansi()
            };
            self.files.write(&self.path, &bytes)?;
        }
        Ok(())
    }

    fn check(&self, writes: bool) -> Outcome<()> {
        if !self.is_open.get() || self.writes != writes {
            return Err(Fault::error(54));
        }
        Ok(())
    }

    /// Takes units up to a count, or up to the end of the line.
    fn take(&self, count: Option<usize>) -> Outcome<Text> {
        self.check(false)?;
        let content = self.content.borrow();
        let rest = &content[self.place.get()..];
        if rest.is_empty() {
            return Err(Fault::error(62));
        }
        if let Some(count) = count {
            let count = count.min(rest.len());
            self.place.set(self.place.get() + count);
            return Ok(Text::new(rest[..count].to_vec()));
        }
        let length = rest.iter().position(|unit| *unit == 10).unwrap_or(rest.len());
        self.place.set((self.place.get() + length + 1).min(content.len()));
        let line = &rest[..length];
        Ok(Text::new(line.strip_suffix(&[13]).unwrap_or(line).to_vec()))
    }

    fn put(&self, units: &[u16]) -> Outcome<()> {
        self.check(true)?;
        self.content.borrow_mut().extend_from_slice(units);
        Ok(())
    }
}

impl Drop for TextStream {
    fn drop(&mut self) {
        let _ = self.store();
    }
}

impl HostObject for TextStream {
    fn class(&self) -> (&'static str, &'static str) {
        ("Scripting", "TextStream")
    }
}

fn files_of(machine: &Machine) -> Outcome<Rc<dyn FileSystem>> {
    machine.environment.files().ok_or_else(|| Fault::error(70))
}

fn joined(files: &dyn FileSystem, folder: &str, name: &str) -> String {
    if folder.is_empty() || folder.ends_with(['/', '\\', ':']) {
        format!("{folder}{name}")
    } else {
        format!("{folder}{}{name}", files.separator())
    }
}

fn cut(path: &str) -> (&str, &str) {
    let path = path.trim_end_matches(['/', '\\']);
    path.rfind(['/', '\\']).map_or(("", path), |at| (&path[..at], &path[at + 1..]))
}

fn base_name(name: &str) -> &str {
    name.rfind('.').map_or(name, |at| &name[..at])
}

fn entry(machine: &Machine, path: &str, is_folder: bool) -> Outcome<Object> {
    let missing = || Fault::error(if is_folder { 76 } else { 53 });
    let info = files_of(machine)?.info(path).map_err(|_| missing())?;
    if info.is_folder != is_folder {
        return Err(missing());
    }
    Ok(Object::new(Entry { path: path.trim_end_matches(['/', '\\']).to_string(), is_folder }))
}

/// Opens a text: 1 reads it, 2 writes it anew and 8 writes behind it.
fn stream(machine: &Machine, path: &str, mode: i32, creates: bool, unicode: i32) -> Outcome {
    let files = files_of(machine)?;
    let is_there = files.info(path).is_ok_and(|info| !info.is_folder);
    if !is_there && (mode == 1 || !creates) {
        return Err(Fault::error(53));
    }
    let bytes = if is_there && mode != 2 { files.read(path)? } else { Vec::new() };
    let is_unicode = unicode == -1 || bytes.starts_with(&[0xFF, 0xFE]);
    let content = if is_unicode {
        let bytes = bytes.strip_prefix(&[0xFF, 0xFE]).unwrap_or(&bytes);
        bytes.as_chunks::<2>().0.iter().map(|pair| u16::from_le_bytes(*pair)).collect()
    } else {
        Text::from_ansi(&bytes).units().to_vec()
    };
    if mode != 1 && !is_there {
        files.write(path, &[])?;
    }
    Ok(Object::new(TextStream {
        files,
        path: path.into(),
        content: content.into(),
        place: Cell::new(0),
        writes: mode != 1,
        is_unicode,
        is_open: Cell::new(true),
    })
    .into())
}

fn copy_folder(files: &dyn FileSystem, from: &str, to: &str, levels: u32) -> Outcome<()> {
    if levels == 0 {
        return Err(Fault::error(75));
    }
    if files.info(to).is_err() {
        files.create_folder(to)?;
    }
    for info in files.list(from)? {
        let (from, to) = (joined(files, from, &info.name), joined(files, to, &info.name));
        if info.is_folder {
            copy_folder(files, &from, &to, levels - 1)?;
        } else {
            files.write(&to, &files.read(&from)?)?;
        }
    }
    Ok(())
}

fn delete_folder(files: &dyn FileSystem, path: &str, levels: u32) -> Outcome<()> {
    if levels == 0 {
        return Err(Fault::error(75));
    }
    for info in files.list(path)? {
        let inner = joined(files, path, &info.name);
        if info.is_folder {
            delete_folder(files, &inner, levels - 1)?;
        } else {
            files.delete(&inner)?;
        }
    }
    files.delete_folder(path)
}

/// Where a copy goes: into a folder when the path ends with its sign or is one.
fn goal(files: &dyn FileSystem, from: &str, to: &str) -> String {
    if to.ends_with(['/', '\\']) || files.info(to).is_ok_and(|info| info.is_folder) {
        joined(files, to, cut(from).1)
    } else {
        to.into()
    }
}

/// How deep folders can be inside of each other.
const LEVELS: u32 = 100;

fn change_entry(call: &mut Call<'_>, this: &Entry, moves: bool) -> Outcome<()> {
    let to = call.string(0)?;
    let files = files_of(call.machine)?;
    let to = goal(&*files, &this.path, &to);
    if moves {
        return files.rename(&this.path, &to);
    }
    if this.is_folder {
        return copy_folder(&*files, &this.path, &to, LEVELS);
    }
    files.write(&to, &files.read(&this.path)?)
}

fn dictionary(library: &mut Library) {
    library.class::<Dictionary>("Dictionary", |class| {
        class
            .create(|_| Ok(Object::new(Dictionary::default())))
            .get("Item(Key)", |call, this| {
                let key = call.argument(0).clone();
                match this.place(&key)? {
                    Some(at) => Ok(this.entries.borrow()[at].as_ref().map(|(_, value)| value.clone()).unwrap_or_default()),
                    None => {
                        // Reading a key that is not there adds it.
                        this.insert(key, Value::Empty)?;
                        Ok(Value::Empty)
                    }
                }
            })
            .is_default()
            .set("Item(Key, Value)", |call, this| {
                let value = call.plain(1)?;
                this.store(call.argument(0).clone(), value)
            })
            .set_object("Item(Key, Value)", |call, this| this.store(call.argument(0).clone(), call.argument(1).clone()))
            .method("Add(Key, Item)", |call, this| {
                let key = call.argument(0).clone();
                if this.place(&key)?.is_some() {
                    return Err(Fault::error(457));
                }
                this.insert(key, call.argument(1).clone())
            })
            .get("CompareMode As VbCompareMethod", |_, this| Ok(Value::Long(i32::from(this.ignores_case.get()))))
            .set("CompareMode(Value As VbCompareMethod)", |call, this| {
                if !this.places.borrow().is_empty() {
                    return Err(Fault::argument());
                }
                this.ignores_case.set(call.long(0)? != 0);
                Ok(())
            })
            .get("Count As Long", |_, this| Ok(Value::Long(this.places.borrow().len() as i32)))
            .function("Exists(Key) As Boolean", |call, this| Ok(Value::Boolean(this.place(call.argument(0))?.is_some())))
            .function("Items", |_, this| Ok(Value::list(Type::Variant, this.list(|(_, value)| value))))
            .function("Keys", |_, this| Ok(Value::list(Type::Variant, this.list(|(key, _)| key))))
            .set("Key(Key, NewKey)", |call, this| {
                let (old, new) = (call.argument(0).clone(), call.argument(1).clone());
                if this.place(&new)?.is_some() {
                    return Err(Fault::error(457));
                }
                let at = this.place(&old)?.ok_or_else(|| Fault::error(32_811))?;
                let (old, own) = (this.key(&old)?, this.key(&new)?);
                let mut places = this.places.borrow_mut();
                places.remove(&old);
                places.insert(own, at);
                if let Some(Some((key, _))) = this.entries.borrow_mut().get_mut(at) {
                    *key = new;
                }
                Ok(())
            })
            .method("Remove(Key)", |call, this| {
                let key = call.argument(0).clone();
                let removed = this.remove(&key)?;
                removed.map(drop).ok_or_else(|| Fault::error(32_811))
            })
            .method("RemoveAll", |_, this| {
                this.places.borrow_mut().clear();
                let removed = std::mem::take(&mut *this.entries.borrow_mut());
                drop(removed);
                Ok(())
            })
            .items(|_, this| {
                let mut keys = this.list(|(key, _)| key).into_iter();
                Ok(Box::new(move |_| Ok(keys.next())))
            });
    });
}

fn file_system(library: &mut Library) {
    library.class::<FileSystemObject>("FileSystemObject", |class| {
        class
            .create(|_| Ok(Object::new(FileSystemObject)))
            .function("BuildPath(Path As String, Name As String) As String", |call, _| {
                let (path, name) = (call.string(0)?, call.string(1)?);
                let separator = call.machine.environment.files().map_or('\\', |files| files.separator());
                let has_room = path.is_empty() || path.ends_with(['/', '\\', ':']);
                text(if has_room { format!("{path}{name}") } else { format!("{path}{separator}{name}") })
            })
            .method("CopyFile(Source As String, Destination As String, [OverWriteFiles As Boolean])", |call, _| {
                let (from, to, overwrites) = (call.string(0)?, call.string(1)?, call.flag_or(2, true)?);
                let files = files_of(call.machine)?;
                let to = goal(&*files, &from, &to);
                if !overwrites && files.info(&to).is_ok() {
                    return Err(Fault::error(58));
                }
                files.write(&to, &files.read(&from)?)
            })
            .method("CopyFolder(Source As String, Destination As String, [OverWriteFiles As Boolean])", |call, _| {
                let (from, to) = (call.string(0)?, call.string(1)?);
                let files = files_of(call.machine)?;
                let to = if to.ends_with(['/', '\\']) { joined(&*files, &to, cut(&from).1) } else { to };
                copy_folder(&*files, &from, &to, LEVELS)
            })
            .function("CreateFolder(Path As String) As Folder", |call, _| {
                let path = call.string(0)?;
                let files = files_of(call.machine)?;
                if files.info(&path).is_ok() {
                    return Err(Fault::error(58));
                }
                files.create_folder(&path)?;
                entry(call.machine, &path, true).map(Value::from)
            })
            .function(
                "CreateTextFile(FileName As String, [Overwrite As Boolean], [Unicode As Boolean]) As TextStream",
                |call, _| {
                    let (path, overwrites, unicode) = (call.string(0)?, call.flag_or(1, true)?, call.flag_or(2, false)?);
                    if !overwrites && files_of(call.machine)?.info(&path).is_ok() {
                        return Err(Fault::error(58));
                    }
                    stream(call.machine, &path, 2, true, -i32::from(unicode))
                },
            )
            .method("DeleteFile(FileSpec As String, [Force As Boolean])", |call, _| {
                let path = call.string(0)?;
                files_of(call.machine)?.delete(&path)
            })
            .method("DeleteFolder(FolderSpec As String, [Force As Boolean])", |call, _| {
                let path = call.string(0)?;
                delete_folder(&*files_of(call.machine)?, &path, LEVELS)
            })
            .function("DriveExists(DriveSpec As String) As Boolean", |call, _| {
                let path = call.string(0)?;
                Ok(Value::Boolean(files_of(call.machine)?.info(&path).is_ok()))
            })
            .function("FileExists(FileSpec As String) As Boolean", |call, _| {
                let path = call.string(0)?;
                Ok(Value::Boolean(files_of(call.machine)?.info(&path).is_ok_and(|info| !info.is_folder)))
            })
            .function("FolderExists(FolderSpec As String) As Boolean", |call, _| {
                let path = call.string(0)?;
                Ok(Value::Boolean(files_of(call.machine)?.info(&path).is_ok_and(|info| info.is_folder)))
            })
            .function("GetAbsolutePathName(Path As String) As String", |call, _| {
                let path = call.string(0)?;
                let is_absolute = path.starts_with(['/', '\\']) || path.get(1..2) == Some(":");
                if is_absolute {
                    return text(path);
                }
                let files = files_of(call.machine)?;
                text(joined(&*files, &files.current_folder(), &path))
            })
            .function("GetBaseName(Path As String) As String", |call, _| text(base_name(cut(&call.string(0)?).1)))
            .function("GetExtensionName(Path As String) As String", |call, _| {
                let path = call.string(0)?;
                let name = cut(&path).1;
                text(name.rfind('.').map_or("", |at| &name[at + 1..]))
            })
            .function("GetFile(FilePath As String) As File", |call, _| {
                let path = call.string(0)?;
                entry(call.machine, &path, false).map(Value::from)
            })
            .function("GetFileName(Path As String) As String", |call, _| text(cut(&call.string(0)?).1))
            .function("GetFolder(FolderPath As String) As Folder", |call, _| {
                let path = call.string(0)?;
                entry(call.machine, &path, true).map(Value::from)
            })
            .function("GetParentFolderName(Path As String) As String", |call, _| text(cut(&call.string(0)?).0))
            .function("GetTempName As String", |call, _| {
                let seed = call.machine.environment.now().to_bits() & 0xF_FFFF;
                text(format!("rad{seed:05X}.tmp"))
            })
            .method("MoveFile(Source As String, Destination As String)", |call, _| {
                let (from, to) = (call.string(0)?, call.string(1)?);
                let files = files_of(call.machine)?;
                files.rename(&from, &goal(&*files, &from, &to))
            })
            .method("MoveFolder(Source As String, Destination As String)", |call, _| {
                let (from, to) = (call.string(0)?, call.string(1)?);
                let files = files_of(call.machine)?;
                files.rename(&from, &goal(&*files, &from, &to))
            })
            .function(
                "OpenTextFile(FileName As String, [IOMode As IOMode], [Create As Boolean], [Format As Tristate]) As TextStream",
                |call, _| {
                    let (path, mode, creates) = (call.string(0)?, call.long_or(1, 1)?, call.flag_or(2, false)?);
                    let format = call.long_or(3, 0)?;
                    stream(call.machine, &path, mode, creates, format)
                },
            );
    });
}

fn entries(library: &mut Library) {
    for (name, is_folder) in [("File", false), ("Folder", true)] {
        library.class::<Entry>(name, |class| {
            class
                .get("Path As String", |_, this| text(&*this.path))
                .is_default()
                .get("Name As String", |_, this| text(cut(&this.path).1))
                .set("Name(Value As String)", |call, this| {
                    let name = call.string(0)?;
                    let files = files_of(call.machine)?;
                    files.rename(&this.path, &joined(&*files, cut(&this.path).0, &name))
                })
                .get("Attributes As Long", |call, this| {
                    files_of(call.machine)?.info(&this.path).map(|info| Value::Long(info.attributes))
                })
                .get("DateLastModified As Date", |call, this| {
                    files_of(call.machine)?.info(&this.path).map(|info| Value::Date(info.changed))
                })
                .get("ParentFolder As Folder", |call, this| entry(call.machine, cut(&this.path).0, true).map(Value::from))
                .get("Size", |call, this| {
                    fn size(files: &dyn FileSystem, path: &str, levels: u32) -> Outcome<u64> {
                        let info = files.info(path)?;
                        if !info.is_folder || levels == 0 {
                            return Ok(info.length);
                        }
                        files.list(path)?.iter().map(|inner| size(files, &joined(files, path, &inner.name), levels - 1)).sum()
                    }
                    let size = size(&*files_of(call.machine)?, &this.path, LEVELS)?;
                    Ok(i32::try_from(size).map_or(Value::Double(size as f64), Value::Long))
                })
                .method("Copy(Destination As String, [OverWriteFiles As Boolean])", |call, this| change_entry(call, this, false))
                .method("Move(Destination As String)", |call, this| change_entry(call, this, true))
                .method("Delete([Force As Boolean])", |call, this| {
                    let files = files_of(call.machine)?;
                    if this.is_folder {
                        delete_folder(&*files, &this.path, LEVELS)
                    } else {
                        files.delete(&this.path)
                    }
                });
            if is_folder {
                class
                    .get("Files As Files", |_, this| {
                        Ok(Object::new(Entries { folder: this.path.clone(), are_folders: false }).into())
                    })
                    .get("SubFolders As Folders", |_, this| {
                        Ok(Object::new(Entries { folder: this.path.clone(), are_folders: true }).into())
                    })
                    .get("IsRootFolder As Boolean", |_, this| Ok(Value::Boolean(cut(&this.path).0.is_empty())))
                    .function(
                        "CreateTextFile(FileName As String, [Overwrite As Boolean], [Unicode As Boolean]) As TextStream",
                        |call, this| {
                            let (name, unicode) = (call.string(0)?, call.flag_or(2, false)?);
                            let path = joined(&*files_of(call.machine)?, &this.path, &name);
                            stream(call.machine, &path, 2, true, -i32::from(unicode))
                        },
                    );
            } else {
                class
                    .get("Type As String", |_, this| {
                        let name = cut(&this.path).1;
                        let kind = name.rfind('.').map_or(String::new(), |at| name[at + 1..].to_uppercase() + " ");
                        text(format!("{kind}File"))
                    })
                    .function("OpenAsTextStream([IOMode As IOMode], [Format As Tristate]) As TextStream", |call, this| {
                        let (mode, format) = (call.long_or(0, 1)?, call.long_or(1, 0)?);
                        stream(call.machine, &this.path, mode, false, format)
                    });
            }
        });
    }
    for (name, item) in [("Files", "Item(Key) As File"), ("Folders", "Item(Key) As Folder")] {
        library.class::<Entries>(name, |class| {
            class
                .get(item, |call, this| {
                    let name = call.string(0)?;
                    let path = joined(&*files_of(call.machine)?, &this.folder, &name);
                    entry(call.machine, &path, this.are_folders).map(Value::from)
                })
                .is_default()
                .get("Count As Long", |call, this| Ok(Value::Long(this.paths(call.machine)?.len() as i32)))
                .items(|machine, this| {
                    let is_folder = this.are_folders;
                    let mut paths = this.paths(machine)?.into_iter();
                    Ok(Box::new(move |_| Ok(paths.next().map(|path| Object::new(Entry { path, is_folder }).into()))))
                });
        });
    }
}

fn streams(library: &mut Library) {
    library.class::<TextStream>("TextStream", |class| {
        class
            .get("AtEndOfLine As Boolean", |_, this| {
                let content = this.content.borrow();
                let rest = &content[this.place.get()..];
                Ok(Value::Boolean(rest.first().is_none_or(|unit| matches!(unit, 10 | 13))))
            })
            .get("AtEndOfStream As Boolean", |_, this| {
                this.check(false)?;
                Ok(Value::Boolean(this.place.get() >= this.content.borrow().len()))
            })
            .get("Line As Long", |_, this| {
                let content = this.content.borrow();
                let until = if this.writes { content.len() } else { this.place.get() };
                Ok(Value::Long(content[..until].iter().filter(|unit| **unit == 10).count() as i32 + 1))
            })
            .get("Column As Long", |_, this| {
                let content = this.content.borrow();
                let until = if this.writes { content.len() } else { this.place.get() };
                Ok(Value::Long(content[..until].iter().rev().take_while(|unit| **unit != 10).count() as i32 + 1))
            })
            .method("Close", |_, this| this.store())
            .function("Read(Characters As Long) As String", |call, this| {
                let count = usize::try_from(call.long(0)?).map_err(|_| Fault::argument())?;
                this.take(Some(count)).map(Value::String)
            })
            .function("ReadAll As String", |_, this| this.take(Some(usize::MAX)).map(Value::String))
            .function("ReadLine As String", |_, this| this.take(None).map(Value::String))
            .method("Skip(Characters As Long)", |call, this| {
                let count = usize::try_from(call.long(0)?).map_err(|_| Fault::argument())?;
                this.take(Some(count)).map(|_| ())
            })
            .method("SkipLine", |_, this| this.take(None).map(|_| ()))
            .method("Write(Text As String)", |call, this| this.put(call.text(0)?.units()))
            .method("WriteBlankLines(Lines As Long)", |call, this| {
                let count = usize::try_from(call.long(0)?).map_err(|_| Fault::argument())?;
                this.put(&[13, 10].repeat(count.min(1 << 20)))
            })
            .method("WriteLine([Text As String])", |call, this| {
                let line = call.optional_text(0)?.unwrap_or_default();
                this.put(line.units())?;
                this.put(&[13, 10])
            });
    });
}

pub(super) fn library() -> Library {
    let mut library = Library::new("Scripting", "Microsoft Scripting Runtime");
    dictionary(&mut library);
    file_system(&mut library);
    entries(&mut library);
    streams(&mut library);
    library.enumeration("IOMode", &[("ForReading", 1), ("ForWriting", 2), ("ForAppending", 8)]);
    library.enumeration(
        "Tristate",
        &[("TristateUseDefault", -2), ("TristateTrue", -1), ("TristateFalse", 0), ("TristateMixed", -2)],
    );
    library.enumeration("CompareMethod", &[("BinaryCompare", 0), ("TextCompare", 1), ("DatabaseCompare", 2)]);
    library
}
