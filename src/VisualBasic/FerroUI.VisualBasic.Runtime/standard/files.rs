//! The module `FileSystem`, and the statements that read and write files.

use super::text;
use crate::convert::{date_parts, parse_number};
use crate::environment::FileSystem;
use crate::value::Record;
use crate::{unit_of_ansi, Call, Fault, Library, Machine, Outcome, Text, Type, Value};
use ferroui_visualbasic_syntax::parse_date;
use std::collections::BTreeMap;
use std::rc::Rc;

/// The width of a zone of `Print`.
const ZONE: usize = 14;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Mode {
    Input,
    Output,
    Random,
    Append,
    Binary,
}

/// A file that `Open` opened. Its content is in memory until `Close`.
struct OpenFile {
    files: Rc<dyn FileSystem>,
    path: String,
    mode: Mode,
    content: Vec<u8>,
    place: usize,
    is_changed: bool,
    can_read: bool,
    can_write: bool,
    /// The length of a record.
    length: usize,
    /// How many characters the line has already.
    column: usize,
    width: usize,
}

impl OpenFile {
    fn store(&mut self) -> Outcome<()> {
        if std::mem::take(&mut self.is_changed) {
            self.files.write(&self.path, &self.content)?;
        }
        Ok(())
    }

    fn write(&mut self, bytes: &[u8]) {
        if self.content.len() < self.place {
            self.content.resize(self.place, 0);
        }
        let over = bytes.len().min(self.content.len() - self.place);
        self.content[self.place..self.place + over].copy_from_slice(&bytes[..over]);
        self.content.extend_from_slice(&bytes[over..]);
        self.place += bytes.len();
        self.is_changed = true;
    }

    fn is_at_end(&self) -> bool {
        // An old sign for the end of a text counts as well.
        self.place >= self.content.len() || self.mode == Mode::Input && self.content[self.place] == 26
    }
}

/// The open files of a program. Those that the program forgets are closed at its end.
#[derive(Default)]
struct OpenFiles {
    files: BTreeMap<i32, OpenFile>,
    /// What `Dir` still has to give.
    found: std::vec::IntoIter<String>,
    /// The part of a line of the window for immediate results that has no end yet.
    line: String,
}

impl Drop for OpenFiles {
    fn drop(&mut self) {
        for file in self.files.values_mut() {
            let _ = file.store();
        }
    }
}

fn files(call: &Call<'_>) -> Outcome<Rc<dyn FileSystem>> {
    call.machine.environment.files().ok_or_else(|| Fault::error(70))
}

fn file<'a>(call: &'a mut Call<'_>, at: usize) -> Outcome<&'a mut OpenFile> {
    let number = call.long(at)?;
    call.machine.state::<OpenFiles>().files.get_mut(&number).ok_or_else(|| Fault::error(52))
}

fn open(call: &mut Call<'_>) -> Outcome {
    let path = call.string(0)?;
    let mode = match call.long(1)? {
        1 => Mode::Input,
        2 => Mode::Output,
        4 => Mode::Random,
        8 => Mode::Append,
        _ => Mode::Binary,
    };
    let access = call.long(2)?;
    let number = call.long(3)?;
    let length = call.long_or(4, 128)?;
    if !(1..=511).contains(&number) {
        return Err(Fault::error(52));
    }
    if length < 1 || length > 32_767 && mode == Mode::Random {
        return Err(Fault::error(59));
    }
    let files = files(call)?;
    let is_open = |own: &OpenFile| own.path == path && (own.mode != Mode::Input || mode != Mode::Input);
    let open = &call.machine.state::<OpenFiles>().files;
    if open.contains_key(&number) || open.values().any(is_open) {
        return Err(Fault::error(55));
    }
    let content = match mode {
        Mode::Input => files.read(&path)?,
        Mode::Output => Vec::new(),
        Mode::Append | Mode::Binary | Mode::Random => match files.info(&path) {
            Ok(info) if info.is_folder => return Err(Fault::error(75)),
            Ok(_) => files.read(&path)?,
            Err(_) => Vec::new(),
        },
    };
    // A file that is opened to write is there from then on.
    if mode != Mode::Input && (mode == Mode::Output || files.info(&path).is_err()) {
        files.write(&path, &[])?;
    }
    let file = OpenFile {
        place: if mode == Mode::Append { content.len() } else { 0 },
        files,
        path,
        mode,
        content,
        is_changed: false,
        can_read: access & 1 != 0,
        can_write: access & 2 != 0,
        length: length as usize,
        column: 0,
        width: 0,
    };
    call.machine.state::<OpenFiles>().files.insert(number, file);
    Ok(Value::Empty)
}

fn close(call: &mut Call<'_>) -> Outcome {
    let numbers = call.list(0).iter().map(Value::to_i32).collect::<Outcome<Vec<_>>>()?;
    let state = call.machine.state::<OpenFiles>();
    let numbers = if numbers.is_empty() { state.files.keys().copied().collect() } else { numbers };
    for number in numbers {
        if let Some(mut file) = state.files.remove(&number) {
            file.store()?;
        }
    }
    Ok(Value::Empty)
}

/// A value as `Print` writes it.
fn printed(machine: &mut Machine, value: &Value) -> Outcome<String> {
    let value = match value {
        Value::Object(None) => return Err(Fault::error(91)),
        other => machine.plain(other)?,
    };
    Ok(match &value {
        Value::Null => "Null".into(),
        Value::Missing => "Error 448".into(),
        Value::Boolean(_) | Value::Date(_) | Value::String(_) | Value::Empty | Value::Error(_) => value.to_str()?,
        number if number.is_number() => {
            let text = number.to_str()?;
            if text.starts_with('-') {
                format!("{text} ")
            } else {
                format!(" {text} ")
            }
        }
        other => other.to_str()?,
    })
}

/// Makes the text of a list of `Print`. `line` is what the line has already; the result has the
/// lines and the rest without an end.
fn print_list(machine: &mut Machine, list: &[Value], column: usize, width: usize) -> Outcome<(String, usize)> {
    let mut text = String::new();
    let mut column = column;
    let mut is_open = false;
    let put = |text: &mut String, column: &mut usize, own: &str| {
        if width > 0 && *column > 0 && *column + own.chars().count() > width {
            text.push_str("\r\n");
            *column = 0;
        }
        text.push_str(own);
        *column = match own.rfind('\n') {
            Some(at) => own[at + 1..].chars().count(),
            None => *column + own.chars().count(),
        };
    };
    for pair in list.chunks(2) {
        let (code, value) = (pair[0].to_i32()?, pair.get(1).cloned().unwrap_or_default());
        is_open = false;
        match code {
            0 => {
                let own = printed(machine, &value)?;
                put(&mut text, &mut column, &own);
            }
            1 => {
                let next = (column / ZONE + 1) * ZONE;
                let blanks = " ".repeat(next - column);
                put(&mut text, &mut column, &blanks);
                is_open = true;
            }
            2 => {
                let count = machine.plain(&value)?.to_i32()?.clamp(0, 32_767) as usize;
                put(&mut text, &mut column, &" ".repeat(if width > 0 { count % width } else { count }));
                is_open = true;
            }
            3 => {
                let wanted = machine.plain(&value)?.to_i32()?.clamp(1, 32_767) as usize - 1;
                let wanted = if width > 0 { wanted % width } else { wanted };
                if wanted < column {
                    text.push_str("\r\n");
                    column = 0;
                }
                text.push_str(&" ".repeat(wanted - column));
                column = wanted;
                is_open = true;
            }
            _ => is_open = true,
        }
    }
    if !is_open {
        text.push_str("\r\n");
        column = 0;
    }
    Ok((text, column))
}

fn ansi(text: &str) -> Vec<u8> {
    Text::from(text).to_ansi()
}

fn print(call: &mut Call<'_>) -> Outcome {
    let number = call.long(0)?;
    let list = call.list(1);
    if number < 0 {
        return print_list(call.machine, &list, 0, 0).map(|(text, _)| text.into());
    }
    if number == 0 {
        let line = std::mem::take(&mut call.machine.state::<OpenFiles>().line);
        let (text, _) = print_list(call.machine, &list, line.chars().count(), 0)?;
        let all = line + &text;
        let (lines, rest) = all.rsplit_once("\r\n").map_or((None, all.as_str()), |(lines, rest)| (Some(lines), rest));
        if let Some(lines) = lines {
            call.machine.environment.print(lines);
        }
        call.machine.state::<OpenFiles>().line = rest.to_string();
        return Ok(Value::Empty);
    }
    let (column, width) = {
        let file = file(call, 0)?;
        if !matches!(file.mode, Mode::Output | Mode::Append) {
            return Err(Fault::error(54));
        }
        (file.column, file.width)
    };
    let (text, column) = print_list(call.machine, &list, column, width)?;
    let file = file(call, 0)?;
    file.write(&ansi(&text));
    file.column = column;
    Ok(Value::Empty)
}

fn write(call: &mut Call<'_>) -> Outcome {
    let list = call.list(1);
    let mut parts = Vec::with_capacity(list.len());
    for value in &list {
        let value = call.machine.plain(value)?;
        parts.push(match &value {
            Value::Empty => String::new(),
            Value::Null => "#NULL#".into(),
            Value::Boolean(value) => if *value { "#TRUE#" } else { "#FALSE#" }.into(),
            Value::Error(number) => format!("#ERROR {number}#"),
            Value::Date(date) => {
                let ([year, month, day], [hour, minute, second]) = date_parts(*date);
                let has_time = hour + minute + second > 0;
                match (date.trunc() != 0.0, has_time) {
                    (true, true) => format!("#{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}#"),
                    (true, false) => format!("#{year:04}-{month:02}-{day:02}#"),
                    _ => format!("#{hour:02}:{minute:02}:{second:02}#"),
                }
            }
            Value::String(own) => format!("\"{}\"", own.to_str()),
            other => other.to_str()?,
        });
    }
    let file = file(call, 0)?;
    if !matches!(file.mode, Mode::Output | Mode::Append) {
        return Err(Fault::error(54));
    }
    file.write(&ansi(&format!("{}\r\n", parts.join(","))));
    Ok(Value::Empty)
}

/// One value of `Input #`.
fn input(call: &mut Call<'_>) -> Outcome {
    let year = call.machine.year();
    let is_text = call.flag_or(1, false)?;
    let file = file(call, 0)?;
    if !matches!(file.mode, Mode::Input | Mode::Binary) {
        return Err(Fault::error(54));
    }
    let content = &file.content;
    let mut at = file.place;
    while content.get(at).is_some_and(|byte| matches!(byte, b' ' | b'\t')) {
        at += 1;
    }
    if at >= content.len() {
        return Err(Fault::error(62));
    }
    let (value, mut end) = if content[at] == b'"' {
        let length = content[at + 1..].iter().position(|byte| *byte == b'"').unwrap_or(content.len() - at - 1);
        (Value::String(Text::from_ansi(&content[at + 1..at + 1 + length])), at + length + 2)
    } else {
        let length = content[at..].iter().position(|byte| matches!(byte, b',' | b'\r' | b'\n')).unwrap_or(content.len() - at);
        let own = Text::from_ansi(&content[at..at + length]);
        let text = own.to_str();
        let inner = text.trim().strip_prefix('#').and_then(|rest| rest.strip_suffix('#'));
        let value = match inner {
            _ if is_text => Value::String(own),
            Some("NULL") => Value::Null,
            Some("TRUE") => Value::TRUE,
            Some("FALSE") => Value::FALSE,
            Some(inner) if inner.starts_with("ERROR ") => Value::Error(inner[6..].trim().parse().unwrap_or(0)),
            Some(inner) => parse_date(inner, year).map_or_else(|| Value::String(own.clone()), Value::Date),
            None if text.trim().is_empty() => Value::Empty,
            None => parse_number(text.trim()).map_or_else(|| Value::String(own.clone()), Value::Double),
        };
        (value, at + length)
    };
    // The sign behind a value belongs to it.
    end = end.min(content.len());
    while content.get(end).is_some_and(|byte| matches!(byte, b' ' | b'\t')) {
        end += 1;
    }
    match content.get(end) {
        Some(b',') => end += 1,
        Some(b'\r') => end += 1 + usize::from(content.get(end + 1) == Some(&b'\n')),
        Some(b'\n') => end += 1,
        _ => {}
    }
    file.place = end;
    Ok(value)
}

fn line_input(call: &mut Call<'_>) -> Outcome {
    let file = file(call, 0)?;
    if !matches!(file.mode, Mode::Input | Mode::Binary) {
        return Err(Fault::error(54));
    }
    if file.place >= file.content.len() {
        return Err(Fault::error(62));
    }
    let rest = &file.content[file.place..];
    let length = rest.iter().position(|byte| matches!(byte, b'\r' | b'\n')).unwrap_or(rest.len());
    let line = Text::from_ansi(&rest[..length]);
    let is_pair = rest.get(length) == Some(&b'\r') && rest.get(length + 1) == Some(&b'\n');
    file.place = (file.place + length + 1 + usize::from(is_pair)).min(file.content.len());
    Ok(Value::String(line))
}

/// How many bytes a value has in a file, without the length of a string.
pub(crate) fn size_of(value: &Value) -> usize {
    match value {
        Value::Boolean(_) | Value::Integer(_) => 2,
        Value::Byte(_) => 1,
        Value::Long(_) | Value::Single(_) => 4,
        Value::LongLong(_) | Value::Double(_) | Value::Currency(_) | Value::Date(_) => 8,
        Value::String(text) => text.len(),
        Value::Record(record) => record.members.iter().map(size_of).sum(),
        Value::Array(array) => array.iter().map(|value| size_of(&value)).sum(),
        _ => 16,
    }
}

/// Writes a value as `Put` does. A string that has no fixed length has it before its characters in
/// a file of records, in a variant and in a record.
fn put_value(
    value: &Value,
    has_length: bool,
    kind: Option<&Type>,
    records: &[crate::RecordType],
    bytes: &mut Vec<u8>,
) -> Outcome<()> {
    match value {
        Value::Boolean(value) => bytes.extend_from_slice(&(-i16::from(*value)).to_le_bytes()),
        Value::Byte(value) => bytes.push(*value),
        Value::Integer(value) => bytes.extend_from_slice(&value.to_le_bytes()),
        Value::Long(value) => bytes.extend_from_slice(&value.to_le_bytes()),
        Value::LongLong(value) | Value::Currency(value) => bytes.extend_from_slice(&value.to_le_bytes()),
        Value::Single(value) => bytes.extend_from_slice(&value.to_le_bytes()),
        Value::Double(value) | Value::Date(value) => bytes.extend_from_slice(&value.to_le_bytes()),
        Value::String(text) => {
            if has_length && !matches!(kind, Some(Type::Fixed(_))) {
                bytes.extend_from_slice(&(text.len() as u16).to_le_bytes());
            }
            bytes.extend(text.to_ansi());
        }
        Value::Record(record) => {
            let of = records.get(usize::from(record.kind));
            for (at, member) in record.members.iter().enumerate() {
                let kind = of.and_then(|of| of.members.get(at)).map(|member| match &member.kind {
                    Type::Array(element) => &**element,
                    other => other,
                });
                put_value(member, true, kind, records, bytes)?;
            }
        }
        Value::Array(array) => {
            if let Some(list) = array.as_bytes() {
                bytes.extend_from_slice(list);
                return Ok(());
            }
            let has_length = has_length || *array.element() == Type::String;
            for item in array.iter() {
                put_value(&item, has_length, Some(array.element()), records, bytes)?;
            }
        }
        Value::Empty | Value::Null => {}
        _ => return Err(Fault::error(458)),
    }
    Ok(())
}

struct Bytes<'a>(&'a [u8]);

impl Bytes<'_> {
    fn take<const COUNT: usize>(&mut self) -> [u8; COUNT] {
        let mut taken = [0; COUNT];
        let count = COUNT.min(self.0.len());
        taken[..count].copy_from_slice(&self.0[..count]);
        self.0 = &self.0[count..];
        taken
    }

    fn text(&mut self, length: usize) -> Text {
        let count = length.min(self.0.len());
        let mut units: Vec<u16> = self.0[..count].iter().map(|byte| unit_of_ansi(*byte)).collect();
        units.resize(length, 0);
        self.0 = &self.0[count..];
        Text::new(units)
    }

    /// Reads a value of the type that another one has.
    fn like(&mut self, value: &Value, has_length: bool, kind: Option<&Type>, records: &[crate::RecordType]) -> Outcome {
        Ok(match value {
            Value::Boolean(_) => Value::Boolean(i16::from_le_bytes(self.take()) != 0),
            Value::Byte(_) => Value::Byte(self.take::<1>()[0]),
            Value::Integer(_) => Value::Integer(i16::from_le_bytes(self.take())),
            Value::Long(_) => Value::Long(i32::from_le_bytes(self.take())),
            Value::LongLong(_) => Value::LongLong(i64::from_le_bytes(self.take())),
            Value::Currency(_) => Value::Currency(i64::from_le_bytes(self.take())),
            Value::Single(_) => Value::Single(f32::from_le_bytes(self.take())),
            Value::Double(_) => Value::Double(f64::from_le_bytes(self.take())),
            Value::Date(_) => Value::Date(f64::from_le_bytes(self.take())),
            Value::String(text) => {
                let is_fixed = matches!(kind, Some(Type::Fixed(_)));
                let length = if has_length && !is_fixed { usize::from(u16::from_le_bytes(self.take())) } else { text.len() };
                Value::String(self.text(length))
            }
            Value::Record(record) => {
                let kinds = records.get(usize::from(record.kind));
                let mut members = Vec::with_capacity(record.members.len());
                for (at, member) in record.members.iter().enumerate() {
                    members.push(self.like(member, true, kinds.map(|of| &of.members[at].kind), records)?);
                }
                Value::Record(Rc::new(Record { kind: record.kind, members }))
            }
            Value::Array(array) => {
                let has_length = has_length || *array.element() == Type::String;
                let items = array.iter().map(|item| self.like(&item, has_length, Some(array.element()), records));
                Value::Array(Rc::new(array.with(items.collect::<Outcome<_>>()?)))
            }
            // A variant has the number of its type before it.
            _ => {
                let number = i32::from(i16::from_le_bytes(self.take()));
                match crate::format::type_of_number(number).filter(|kind| *kind != Type::Variant) {
                    Some(kind) => self.like(&kind.first_value(records), true, None, records)?,
                    None if number == 1 => Value::Null,
                    None => Value::Empty,
                }
            }
        })
    }
}

/// Moves to the record of `Get` and `Put`.
fn seek_record(call: &mut Call<'_>) -> Outcome<()> {
    let record = if call.has(1) { Some(call.long(1)?) } else { None };
    let file = file(call, 0)?;
    if !matches!(file.mode, Mode::Random | Mode::Binary) {
        return Err(Fault::error(54));
    }
    if let Some(record) = record {
        let at = usize::try_from(record - 1).map_err(|_| Fault::error(63))?;
        file.place = if file.mode == Mode::Random { at * file.length } else { at };
    }
    Ok(())
}

fn get(call: &mut Call<'_>) -> Outcome {
    seek_record(call)?;
    let like = call.argument(2).clone();
    let program = call.machine.program.clone();
    let file = file(call, 0)?;
    if !file.can_read {
        return Err(Fault::error(75));
    }
    let start = file.place.min(file.content.len());
    let is_random = file.mode == Mode::Random;
    let end = if is_random { (start + file.length).min(file.content.len()) } else { file.content.len() };
    let mut bytes = Bytes(&file.content[start..end]);
    let value = bytes.like(&like, is_random, None, &program.records)?;
    let used = end - start - bytes.0.len();
    file.place += if is_random { file.length } else { used };
    Ok(value)
}

fn put(call: &mut Call<'_>) -> Outcome {
    seek_record(call)?;
    let value = call.argument(2).clone();
    let is_variant = call.flag_or(3, false)?;
    let program = call.machine.program.clone();
    let file = file(call, 0)?;
    if !file.can_write {
        return Err(Fault::error(75));
    }
    let is_random = file.mode == Mode::Random;
    let mut bytes = Vec::new();
    if is_variant {
        bytes.extend_from_slice(&value.var_type().to_le_bytes());
    }
    put_value(&value, is_random || is_variant, None, &program.records, &mut bytes)?;
    if is_random {
        if bytes.len() > file.length {
            return Err(Fault::error(59));
        }
        bytes.resize(file.length, 0);
    }
    file.write(&bytes);
    Ok(Value::Empty)
}

/// Whether the name of a file has the form of a pattern with `*` and `?`.
pub(super) fn fits(name: &str, pattern: &str) -> bool {
    let pattern = if pattern == "*.*" { "*" } else { pattern };
    let (name, pattern): (Vec<char>, Vec<char>) =
        (name.to_lowercase().chars().collect(), pattern.to_lowercase().chars().collect());
    let (mut at, mut piece, mut star) = (0, 0, None);
    while at < name.len() {
        match pattern.get(piece) {
            Some('*') => {
                star = Some((piece, at));
                piece += 1;
            }
            Some(own) if *own == '?' || *own == name[at] => {
                at += 1;
                piece += 1;
            }
            _ => {
                let Some((of, from)) = star else { return false };
                star = Some((of, from + 1));
                piece = of + 1;
                at = from + 1;
            }
        }
    }
    pattern[piece..].iter().all(|piece| *piece == '*')
}

fn dir(call: &mut Call<'_>) -> Outcome {
    if !call.has(0) {
        let next = call.machine.state::<OpenFiles>().found.next();
        return text(next.unwrap_or_default());
    }
    let path = call.string(0)?;
    let attributes = call.long_or(1, 0)?;
    let files = files(call)?;
    let (folder, pattern) = match path.rfind(['\\', '/']) {
        Some(at) => (&path[..=at], &path[at + 1..]),
        None => ("", path.as_str()),
    };
    let pattern = if pattern.is_empty() { "*" } else { pattern };
    let folder = if folder.is_empty() { files.current_folder() } else { folder.to_string() };
    let found = match files.list(&folder) {
        Ok(list) => {
            // Folders and hidden files come only when they are asked for.
            let hidden = 2 | 4 | 16;
            let is_wanted = |attributes_of: i32| attributes_of & hidden & !attributes == 0;
            let wanted = list.into_iter().filter(|info| {
                let own = info.attributes | if info.is_folder { 16 } else { 0 };
                is_wanted(own) && fits(&info.name, pattern)
            });
            let mut names: Vec<String> = wanted.map(|info| info.name).collect();
            names.sort_by_key(|name| name.to_lowercase());
            names
        }
        Err(_) => Vec::new(),
    };
    let state = call.machine.state::<OpenFiles>();
    state.found = found.into_iter();
    text(state.found.next().unwrap_or_default())
}

pub(super) fn add(library: &mut Library) {
    library.module("FileSystem", |module| {
        module
            .function("ChDir(Path As String)", |call| {
                let path = call.string(0)?;
                files(call)?.change_folder(&path).map(|()| Value::Empty)
            })
            .function("ChDrive(Drive As String)", |_| Ok(Value::Empty))
            .function("CurDir([Drive]) As String", |call| text(files(call)?.current_folder()))
            .function("Dir([PathName], [Attributes As VbFileAttribute]) As String", dir)
            .function("EOF(FileNumber As Integer) As Boolean", |call| {
                let file = file(call, 0)?;
                Ok(Value::Boolean(file.is_at_end() || matches!(file.mode, Mode::Output | Mode::Append)))
            })
            .function("FileAttr(FileNumber As Integer, [ReturnType As Integer]) As Long", |call| {
                Ok(Value::Long(match file(call, 0)?.mode {
                    Mode::Input => 1,
                    Mode::Output => 2,
                    Mode::Random => 4,
                    Mode::Append => 8,
                    Mode::Binary => 32,
                }))
            })
            .function("FileCopy(Source As String, Destination As String)", |call| {
                let (from, to) = (call.string(0)?, call.string(1)?);
                let files = files(call)?;
                let content = files.read(&from)?;
                files.write(&to, &content).map(|()| Value::Empty)
            })
            .function("FileDateTime(PathName As String)", |call| {
                let path = call.string(0)?;
                files(call)?.info(&path).map(|info| Value::Date(info.changed))
            })
            .function("FileLen(PathName As String) As Long", |call| {
                let path = call.string(0)?;
                files(call)?.info(&path).map(|info| Value::Long(i32::try_from(info.length).unwrap_or(i32::MAX)))
            })
            .function("FreeFile([RangeNumber]) As Integer", |call| {
                let first = if call.long_or(0, 0)? == 1 { 256 } else { 1 };
                let open = &call.machine.state::<OpenFiles>().files;
                let free = (first..first + 255).find(|number| !open.contains_key(number));
                free.map(|number| Value::Integer(number as i16)).ok_or_else(|| Fault::error(67))
            })
            .function("GetAttr(PathName As String) As VbFileAttribute", |call| {
                let path = call.string(0)?;
                files(call)?.info(&path).map(|info| Value::Long(info.attributes | if info.is_folder { 16 } else { 0 }))
            })
            .function("Input(Number As Long, FileNumber As Integer) As String", |call| {
                let count = usize::try_from(call.long(0)?).map_err(|_| Fault::argument())?;
                let file = file(call, 1)?;
                let end = file.place.saturating_add(count);
                if end > file.content.len() {
                    return Err(Fault::error(62));
                }
                let own = Text::from_ansi(&file.content[file.place..end]);
                file.place = end;
                Ok(Value::String(own))
            })
            .function("InputB(Number As Long, FileNumber As Integer)", |call| {
                let count = usize::try_from(call.long(0)?).map_err(|_| Fault::argument())?;
                let file = file(call, 1)?;
                let end = file.place.saturating_add(count);
                if end > file.content.len() {
                    return Err(Fault::error(62));
                }
                let bytes = file.content[file.place..end].iter().map(|byte| Value::Byte(*byte)).collect();
                file.place = end;
                Ok(Value::list(Type::Byte, bytes))
            })
            .function("Kill(PathName)", |call| {
                let path = call.string(0)?;
                let files = files(call)?;
                if !path.contains(['*', '?']) {
                    return files.delete(&path).map(|()| Value::Empty);
                }
                let (folder, pattern) = path.rfind(['\\', '/']).map_or(("", path.as_str()), |at| path.split_at(at + 1));
                let in_folder = if folder.is_empty() { files.current_folder() } else { folder.to_string() };
                let mut count = 0;
                for info in files.list(&in_folder)? {
                    if !info.is_folder && fits(&info.name, pattern) {
                        files.delete(&format!("{folder}{}", info.name))?;
                        count += 1;
                    }
                }
                if count == 0 {
                    return Err(Fault::error(53));
                }
                Ok(Value::Empty)
            })
            .function("Loc(FileNumber As Integer) As Long", |call| {
                let file = file(call, 0)?;
                Ok(Value::Long(match file.mode {
                    Mode::Random => file.place / file.length,
                    Mode::Binary => file.place,
                    _ => file.place / 128,
                } as i32))
            })
            .function("LOF(FileNumber As Integer) As Long", |call| Ok(Value::Long(file(call, 0)?.content.len() as i32)))
            .function("MkDir(Path As String)", |call| {
                let path = call.string(0)?;
                files(call)?.create_folder(&path).map(|()| Value::Empty)
            })
            .function("Reset", |call| {
                for file in call.machine.state::<OpenFiles>().files.values_mut() {
                    file.store()?;
                }
                call.machine.state::<OpenFiles>().files.clear();
                Ok(Value::Empty)
            })
            .function("RmDir(Path As String)", |call| {
                let path = call.string(0)?;
                files(call)?.delete_folder(&path).map(|()| Value::Empty)
            })
            .function("Seek(FileNumber As Integer) As Long", |call| {
                let file = file(call, 0)?;
                let place = if file.mode == Mode::Random { file.place / file.length } else { file.place };
                Ok(Value::Long(place as i32 + 1))
            })
            .function("SetAttr(PathName As String, Attributes As VbFileAttribute)", |call| {
                let (path, attributes) = (call.string(0)?, call.long(1)?);
                files(call)?.set_attributes(&path, attributes).map(|()| Value::Empty)
            })
            .function("_Open(Path As String, Mode As Long, Access As Long, FileNumber As Long, [Length As Long])", open)
            .function("_Close(ParamArray FileNumbers)", close)
            .function("_Print(FileNumber As Long, ParamArray List)", print)
            .function("_Write(FileNumber As Long, ParamArray List)", write)
            .function("_Input(FileNumber As Long, [IsText As Boolean])", input)
            .function("_LineInput(FileNumber As Long) As String", line_input)
            .function("_Get(FileNumber As Long, [Record], Like)", get)
            .function("_Put(FileNumber As Long, [Record], Value, [IsVariant As Boolean])", put)
            .function("_Seek(FileNumber As Long, Place As Long)", |call| {
                let place = usize::try_from(call.long(1)? - 1).map_err(|_| Fault::error(63))?;
                let file = file(call, 0)?;
                file.place = if file.mode == Mode::Random { place * file.length } else { place };
                Ok(Value::Empty)
            })
            .function("_Lock(FileNumber As Long)", |call| file(call, 0).map(|_| Value::Empty))
            .function("_Width(FileNumber As Long, Width As Long)", |call| {
                let width = call.long(1)?;
                if !(0..=255).contains(&width) {
                    return Err(Fault::argument());
                }
                file(call, 0)?.width = width as usize;
                Ok(Value::Empty)
            })
            .function("_Name(From As String, To As String)", |call| {
                let (from, to) = (call.string(0)?, call.string(1)?);
                let files = files(call)?;
                if files.info(&to).is_ok() {
                    return Err(Fault::error(58));
                }
                files.rename(&from, &to).map(|()| Value::Empty)
            });
    });
}
