//! The metadata of an assembly of .NET (ECMA-335, partition II), read where the runtime has it in memory: nothing is copied, and
//! nothing of .NET runs. Here are its tables, its texts and its blobs; what they are for markup is in [`crate::markup_types`].

use std::collections::HashMap;
use std::ops::Range;
use std::sync::OnceLock;

// The tables that are read, by their numbers.
pub const MODULE: usize = 0x00;
pub const TYPE_REF: usize = 0x01;
pub const TYPE_DEF: usize = 0x02;
pub const FIELD: usize = 0x04;
pub const METHOD: usize = 0x06;
pub const PARAM: usize = 0x08;
pub const INTERFACE_IMPL: usize = 0x09;
pub const MEMBER_REF: usize = 0x0A;
pub const CONSTANT: usize = 0x0B;
pub const ATTRIBUTE: usize = 0x0C;
pub const EVENT_MAP: usize = 0x12;
pub const EVENT: usize = 0x14;
pub const PROPERTY_MAP: usize = 0x15;
pub const PROPERTY: usize = 0x17;
pub const SEMANTICS: usize = 0x18;
pub const MODULE_REF: usize = 0x1A;
pub const TYPE_SPEC: usize = 0x1B;
pub const ASSEMBLY: usize = 0x20;
pub const ASSEMBLY_REF: usize = 0x23;
pub const EXPORTED_TYPE: usize = 0x27;
pub const NESTED_CLASS: usize = 0x29;
pub const GENERIC_PARAM: usize = 0x2A;

/// The tables after the last one that is read say nothing about the places of those before them.
const TABLES: usize = GENERIC_PARAM + 1;
/// The place of a table that an index never says.
const UNUSED: usize = 0x3F;

/// An index into one of several tables: its lowest bits say which.
struct Coded {
    bits: u32,
    tables: &'static [usize],
}

static TYPE: Coded = Coded { bits: 2, tables: &[TYPE_DEF, TYPE_REF, TYPE_SPEC] };
static HAS_CONSTANT: Coded = Coded { bits: 2, tables: &[FIELD, PARAM, PROPERTY] };
static HAS_ATTRIBUTE: Coded = Coded {
    bits: 5,
    tables: &[
        METHOD, FIELD, TYPE_REF, TYPE_DEF, PARAM, INTERFACE_IMPL, MEMBER_REF, MODULE, 0x0E, PROPERTY, EVENT, 0x11, MODULE_REF, TYPE_SPEC, ASSEMBLY,
        ASSEMBLY_REF, 0x26, EXPORTED_TYPE, 0x28, GENERIC_PARAM, 0x2C, 0x2B,
    ],
};
static HAS_MARSHAL: Coded = Coded { bits: 1, tables: &[FIELD, PARAM] };
static HAS_SECURITY: Coded = Coded { bits: 2, tables: &[TYPE_DEF, METHOD, ASSEMBLY] };
static MEMBER_PARENT: Coded = Coded { bits: 3, tables: &[TYPE_DEF, TYPE_REF, MODULE_REF, METHOD, TYPE_SPEC] };
static HAS_SEMANTICS: Coded = Coded { bits: 1, tables: &[EVENT, PROPERTY] };
static METHOD_OR_REF: Coded = Coded { bits: 1, tables: &[METHOD, MEMBER_REF] };
static FORWARDED: Coded = Coded { bits: 1, tables: &[FIELD, METHOD] };
static IMPLEMENTATION: Coded = Coded { bits: 2, tables: &[0x26, ASSEMBLY_REF, EXPORTED_TYPE] };
static ATTRIBUTE_TYPE: Coded = Coded { bits: 3, tables: &[UNUSED, UNUSED, METHOD, MEMBER_REF, UNUSED] };
static SCOPE: Coded = Coded { bits: 2, tables: &[MODULE, MODULE_REF, ASSEMBLY_REF, TYPE_REF] };
static TYPE_OR_METHOD: Coded = Coded { bits: 1, tables: &[TYPE_DEF, METHOD] };

/// What a column of a table has.
#[derive(Clone, Copy)]
enum Column {
    Short,
    Long,
    Text,
    Guid,
    Blob,
    Row(usize),
    One(&'static Coded),
}

use Column::{Blob as B, Guid as G, Long as L, One, Row, Short as S, Text as T};

static LAYOUT: [&[Column]; TABLES] = [
    &[S, T, G, G, G],
    &[One(&SCOPE), T, T],
    &[L, T, T, One(&TYPE), Row(FIELD), Row(METHOD)],
    &[Row(FIELD)],
    &[S, T, B],
    &[Row(METHOD)],
    &[L, S, S, T, B, Row(PARAM)],
    &[Row(PARAM)],
    &[S, S, T],
    &[Row(TYPE_DEF), One(&TYPE)],
    &[One(&MEMBER_PARENT), T, B],
    &[S, One(&HAS_CONSTANT), B],
    &[One(&HAS_ATTRIBUTE), One(&ATTRIBUTE_TYPE), B],
    &[One(&HAS_MARSHAL), B],
    &[S, One(&HAS_SECURITY), B],
    &[S, L, Row(TYPE_DEF)],
    &[L, Row(FIELD)],
    &[B],
    &[Row(TYPE_DEF), Row(EVENT)],
    &[Row(EVENT)],
    &[S, T, One(&TYPE)],
    &[Row(TYPE_DEF), Row(PROPERTY)],
    &[Row(PROPERTY)],
    &[S, T, B],
    &[S, Row(METHOD), One(&HAS_SEMANTICS)],
    &[Row(TYPE_DEF), One(&METHOD_OR_REF), One(&METHOD_OR_REF)],
    &[T],
    &[B],
    &[S, One(&FORWARDED), T, Row(MODULE_REF)],
    &[L, Row(FIELD)],
    &[L, L],
    &[L],
    &[L, S, S, S, S, L, B, T, T],
    &[L],
    &[L, L, L],
    &[S, S, S, S, L, B, T, T, B],
    &[L, Row(ASSEMBLY_REF)],
    &[L, L, L, Row(ASSEMBLY_REF)],
    &[L, T, B],
    &[L, L, T, T, One(&IMPLEMENTATION)],
    &[L, L, T, One(&IMPLEMENTATION)],
    &[Row(TYPE_DEF), Row(TYPE_DEF)],
    &[S, S, One(&TYPE_OR_METHOD), T],
];

/// Where a table is, and where its columns are in a row: their places and their sizes.
#[derive(Default)]
struct Table {
    at: usize,
    size: usize,
    rows: u32,
    columns: [(usize, usize); 9],
}

/// Where a type of a name is.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Named {
    /// The row of its definition.
    Here(u32),
    /// The row of the reference to the assembly that has it now.
    Moved(u32),
}

/// The metadata of an assembly. Rows count from 1, as in the format; what is not there is 0, or empty.
pub struct Image {
    rows: &'static [u8],
    texts: &'static [u8],
    blobs: &'static [u8],
    tables: [Table; TABLES],
    /// The types that are in no other one: the hash of the name of each above its row, sorted.
    names: OnceLock<Vec<u64>>,
    nested: OnceLock<HashMap<u32, Vec<u32>>>,
    /// The rows of `PROPERTY_MAP` and `EVENT_MAP` by the types they are of.
    members: [OnceLock<HashMap<u32, u32>>; 2],
}

fn number(data: &[u8], at: usize, size: usize) -> Option<u32> {
    Some(data.get(at..at.checked_add(size)?)?.iter().rev().fold(0, |value, byte| value << 8 | u32::from(*byte)))
}

impl Image {
    /// Reads where everything is; `None` for what is no metadata.
    pub fn read(data: &'static [u8]) -> Option<Self> {
        const SIGNATURE: u32 = 0x424A_5342;
        if number(data, 0, 4)? != SIGNATURE {
            return None;
        }
        let mut at = 16 + number(data, 12, 4)? as usize;
        let streams = number(data, at + 2, 2)?;
        at += 4;
        let (mut rows, mut texts, mut blobs): (&'static [u8], &'static [u8], &'static [u8]) = (&[], &[], &[]);
        for _ in 0..streams {
            let start = number(data, at, 4)? as usize;
            let stream = data.get(start..start.checked_add(number(data, at + 4, 4)? as usize)?)?;
            let name = data.get(at + 8..)?;
            let name = &name[..name.iter().position(|byte| *byte == 0)?];
            match name {
                b"#~" | b"#-" => rows = stream,
                b"#Strings" => texts = stream,
                b"#Blob" => blobs = stream,
                _ => {}
            }
            at += 8 + (name.len() / 4 + 1) * 4;
        }
        let wide = *rows.get(6)?;
        let present = u64::from(number(rows, 8, 4)?) | u64::from(number(rows, 12, 4)?) << 32;
        let mut counts = [0u32; 64];
        at = 24;
        for (_, count) in counts.iter_mut().enumerate().filter(|(table, _)| present >> table & 1 != 0) {
            *count = number(rows, at, 4)?;
            at += 4;
        }
        if wide & 0x40 != 0 {
            at += 4;
        }
        let index = |is_wide: bool| if is_wide { 4 } else { 2 };
        let width = |column: &Column| match column {
            S => 2,
            L => 4,
            T => index(wide & 1 != 0),
            G => index(wide & 2 != 0),
            B => index(wide & 4 != 0),
            Row(table) => index(counts[*table] >= 1 << 16),
            One(coded) => index(coded.tables.iter().any(|table| counts[*table] >= 1 << (16 - coded.bits))),
        };
        let mut tables: [Table; TABLES] = std::array::from_fn(|_| Table::default());
        for (number, table) in tables.iter_mut().enumerate() {
            (table.at, table.rows) = (at, counts[number]);
            for (slot, column) in table.columns.iter_mut().zip(LAYOUT[number]) {
                *slot = (table.size, width(column));
                table.size += slot.1;
            }
            at += table.size * table.rows as usize;
        }
        (at <= rows.len()).then(|| Self { rows, texts, blobs, tables, names: OnceLock::new(), nested: OnceLock::new(), members: Default::default() })
    }

    /// What an assembly without metadata has.
    pub fn none() -> Self {
        let tables = std::array::from_fn(|_| Table::default());
        Self { rows: &[], texts: &[], blobs: &[], tables, names: OnceLock::new(), nested: OnceLock::new(), members: Default::default() }
    }

    /// How many rows a table has.
    pub fn count(&self, table: usize) -> u32 {
        self.tables[table].rows
    }

    /// The number in a column of a row, 0 for a row that is none.
    pub fn cell(&self, table: usize, row: u32, column: usize) -> u32 {
        let table = &self.tables[table];
        if row == 0 || row > table.rows {
            return 0;
        }
        let (place, size) = table.columns[column];
        number(self.rows, table.at + (row as usize - 1) * table.size + place, size).unwrap_or_default()
    }

    /// The text a column says the place of.
    pub fn text(&self, table: usize, row: u32, column: usize) -> &'static str {
        let from = self.texts.get(self.cell(table, row, column) as usize..).unwrap_or_default();
        std::str::from_utf8(&from[..from.iter().position(|byte| *byte == 0).unwrap_or_default()]).unwrap_or_default()
    }

    /// The bytes a column says the place of.
    pub fn blob(&self, table: usize, row: u32, column: usize) -> Blob {
        let mut from = Blob(self.blobs.get(self.cell(table, row, column) as usize..).unwrap_or_default());
        let length = from.number() as usize;
        Blob(from.take(length))
    }

    /// The table and the row an index into one of several says.
    pub fn link(&self, table: usize, row: u32, column: usize) -> (usize, u32) {
        match LAYOUT[table][column] {
            One(coded) => split(coded, self.cell(table, row, column)),
            _ => (UNUSED, 0),
        }
    }

    /// The rows of `target` a row has: from the one its column says to the one the next row says.
    fn list(&self, table: usize, row: u32, column: usize, target: usize) -> Range<u32> {
        let end = if row < self.count(table) { self.cell(table, row + 1, column) } else { self.count(target) + 1 };
        let start = self.cell(table, row, column);
        if start == 0 { 0..0 } else { start..end.max(start) }
    }

    /// The rows with a number in a column their table is sorted by.
    fn sorted(&self, table: usize, column: usize, wanted: u32) -> Range<u32> {
        let first = |is_before: &dyn Fn(u32) -> bool| {
            let (mut low, mut high) = (1, self.count(table) + 1);
            while low < high {
                let middle = low + (high - low) / 2;
                if is_before(self.cell(table, middle, column)) { low = middle + 1 } else { high = middle }
            }
            low
        };
        first(&|value| value < wanted)..first(&|value| value <= wanted)
    }

    /// The type with a name, without the types it is in.
    pub fn named(&self, namespace: &str, name: &str) -> Option<Named> {
        /// In a row of `names`: it is one of [`EXPORTED_TYPE`], for a type another assembly has now.
        const MOVED: u32 = 1 << 31;
        let hash = |namespace: &str, name: &str| {
            let bytes = namespace.bytes().chain([b'.']).chain(name.bytes());
            u64::from(bytes.fold(0x811C_9DC5_u32, |hash, byte| (hash ^ u32::from(byte)).wrapping_mul(0x0100_0193))) << 32
        };
        let names = self.names.get_or_init(|| {
            let outer = (1..=self.count(TYPE_DEF)).filter(|row| self.cell(TYPE_DEF, *row, 0) & 7 < 2);
            let here = outer.map(|row| hash(self.text(TYPE_DEF, row, 2), self.text(TYPE_DEF, row, 1)) | u64::from(row));
            let moved = (1..=self.count(EXPORTED_TYPE)).filter(|row| self.link(EXPORTED_TYPE, *row, 4).0 == ASSEMBLY_REF);
            let moved = moved.map(|row| hash(self.text(EXPORTED_TYPE, row, 3), self.text(EXPORTED_TYPE, row, 2)) | u64::from(row | MOVED));
            let mut names: Vec<u64> = here.chain(moved).collect();
            names.sort_unstable();
            names
        });
        let wanted = hash(namespace, name);
        let start = names.partition_point(|entry| *entry < wanted);
        // What the assembly has itself is before what it had.
        names[start..].iter().take_while(|entry| **entry >> 32 == wanted >> 32).find_map(|entry| {
            let (row, is_moved) = (*entry as u32 & !MOVED, *entry as u32 & MOVED != 0);
            let (table, first) = if is_moved { (EXPORTED_TYPE, 2) } else { (TYPE_DEF, 1) };
            let is_it = self.text(table, row, first) == name && self.text(table, row, first + 1) == namespace;
            is_it.then(|| if is_moved { Named::Moved(self.link(EXPORTED_TYPE, row, 4).1) } else { Named::Here(row) })
        })
    }

    /// The type of a name that is in another one.
    pub fn nested(&self, outer: u32, name: &str) -> Option<u32> {
        let nested = self.nested.get_or_init(|| {
            let mut nested = HashMap::<u32, Vec<u32>>::new();
            for row in 1..=self.count(NESTED_CLASS) {
                nested.entry(self.cell(NESTED_CLASS, row, 1)).or_default().push(self.cell(NESTED_CLASS, row, 0));
            }
            nested
        });
        nested.get(&outer)?.iter().copied().find(|row| self.text(TYPE_DEF, *row, 1) == name)
    }

    /// The type another one is in, or 0.
    pub fn outer(&self, type_: u32) -> u32 {
        let found = self.sorted(NESTED_CLASS, 0, type_);
        if found.is_empty() { 0 } else { self.cell(NESTED_CLASS, found.start, 1) }
    }

    pub fn fields(&self, type_: u32) -> Range<u32> {
        self.list(TYPE_DEF, type_, 4, FIELD)
    }

    pub fn methods(&self, type_: u32) -> Range<u32> {
        self.list(TYPE_DEF, type_, 5, METHOD)
    }

    /// The type a method is in.
    pub fn type_of_method(&self, method: u32) -> u32 {
        let (mut low, mut high) = (1, self.count(TYPE_DEF) + 1);
        while low < high {
            let middle = low + (high - low) / 2;
            if self.cell(TYPE_DEF, middle, 5) <= method { low = middle + 1 } else { high = middle }
        }
        low - 1
    }

    pub fn properties(&self, type_: u32) -> Range<u32> {
        self.mapped(0, PROPERTY_MAP, PROPERTY, type_)
    }

    pub fn events(&self, type_: u32) -> Range<u32> {
        self.mapped(1, EVENT_MAP, EVENT, type_)
    }

    fn mapped(&self, which: usize, map: usize, target: usize, type_: u32) -> Range<u32> {
        let rows = self.members[which].get_or_init(|| (1..=self.count(map)).map(|row| (self.cell(map, row, 0), row)).collect());
        rows.get(&type_).map_or(0..0, |row| self.list(map, *row, 1, target))
    }

    /// The method with a part in a property or an event: 1 sets, 2 gets, 8 adds, 16 removes. 0 for none.
    pub fn accessor(&self, table: usize, row: u32, part: u32) -> u32 {
        let found = self.sorted(SEMANTICS, 2, joined(&HAS_SEMANTICS, table, row)).find(|found| self.cell(SEMANTICS, *found, 0) & part != 0);
        found.map_or(0, |found| self.cell(SEMANTICS, found, 1))
    }

    /// The rows of the interfaces a type says it has.
    pub fn interfaces(&self, type_: u32) -> Range<u32> {
        self.sorted(INTERFACE_IMPL, 0, type_)
    }

    /// The rows of the attributes of something.
    pub fn attributes(&self, table: usize, row: u32) -> Range<u32> {
        self.sorted(ATTRIBUTE, 0, joined(&HAS_ATTRIBUTE, table, row))
    }

    /// The rows of the generic parameters of a type or a method.
    pub fn generics(&self, table: usize, row: u32) -> Range<u32> {
        self.sorted(GENERIC_PARAM, 2, joined(&TYPE_OR_METHOD, table, row))
    }

    /// The parameters of a method by their numbers, from 1.
    pub fn parameter(&self, method: u32, number: u32) -> u32 {
        self.list(METHOD, method, 5, PARAM).find(|row| self.cell(PARAM, *row, 1) == number).unwrap_or_default()
    }

    /// The row of the constant of a field.
    pub fn constant(&self, field: u32) -> u32 {
        let found = self.sorted(CONSTANT, 1, joined(&HAS_CONSTANT, FIELD, field));
        if found.is_empty() { 0 } else { found.start }
    }
}

fn split(coded: &Coded, value: u32) -> (usize, u32) {
    let table = coded.tables.get(value as usize & ((1 << coded.bits) - 1)).copied().unwrap_or(UNUSED);
    (table, value >> coded.bits)
}

fn joined(coded: &Coded, table: usize, row: u32) -> u32 {
    let which = coded.tables.iter().position(|one| *one == table).unwrap_or_default();
    row << coded.bits | which as u32
}

/// A blob, or what is left of it.
#[derive(Clone, Copy)]
pub struct Blob(pub &'static [u8]);

impl Blob {
    pub fn take(&mut self, count: usize) -> &'static [u8] {
        let (head, rest) = self.0.split_at(count.min(self.0.len()));
        self.0 = rest;
        head
    }

    pub fn byte(&mut self) -> u8 {
        self.take(1).first().copied().unwrap_or_default()
    }

    /// A number in as few bytes as it needs, the highest first.
    pub fn number(&mut self) -> u32 {
        let first = u32::from(self.byte());
        let (value, more) = match first {
            0x00..=0x7F => (first, 0),
            0x80..=0xBF => (first & 0x3F, 1),
            _ => (first & 0x1F, 3),
        };
        (0..more).fold(value, |value, _| value << 8 | u32::from(self.byte()))
    }

    /// The type of a signature: a table and a row of it.
    pub fn type_(&mut self) -> (usize, u32) {
        let value = self.number();
        split(&TYPE, value)
    }

    /// A number of a fixed size, the lowest byte first.
    pub fn fixed(&mut self, size: usize) -> u64 {
        self.take(size).iter().rev().fold(0, |value, byte| value << 8 | u64::from(*byte))
    }

    /// A text behind its length, `None` for null.
    pub fn text(&mut self) -> Option<&'static str> {
        if self.0.first() == Some(&0xFF) {
            self.byte();
            return None;
        }
        let length = self.number() as usize;
        Some(std::str::from_utf8(self.take(length)).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Metadata with the types `<Module>`, `A.B` and `A.B+C`, a method in each of the last two and a property with a getter.
    fn image() -> Image {
        let texts = b"\0<Module>\0A\0B\0C\0get_P\0P\0Run\0";
        let place = |text: &[u8]| texts.windows(text.len()).position(|part| part == text).unwrap_or_default() as u16;
        let blobs: &[u8] = &[0, 3, 0x20, 0, 0x08, 3, 0x28, 0, 0x08];
        let mut rows = vec![0, 0, 0, 0, 2, 0, 0, 1];
        let present: u64 = [TYPE_DEF, METHOD, PROPERTY_MAP, PROPERTY, SEMANTICS, NESTED_CLASS].iter().map(|table| 1u64 << table).sum();
        rows.extend(present.to_le_bytes());
        rows.extend([0; 8]);
        for count in [3u32, 2, 1, 1, 1, 1] {
            rows.extend(count.to_le_bytes());
        }
        let mut row = |flags: Option<u32>, cells: &[u16]| {
            rows.extend(flags.iter().flat_map(|flags| flags.to_le_bytes()));
            rows.extend(cells.iter().flat_map(|cell| cell.to_le_bytes()));
        };
        row(Some(0), &[place(b"<Module>\0"), 0, 0, 1, 1]);
        row(Some(1), &[place(b"B\0"), place(b"A\0"), 0, 1, 1]);
        row(Some(2), &[place(b"C\0"), 0, 0, 1, 2]);
        row(Some(0), &[0, 6, place(b"get_P\0"), 1, 1]);
        row(Some(0), &[0, 6, place(b"Run\0"), 1, 1]);
        row(None, &[2, 1]);
        row(None, &[0, place(b"\0P\0") + 1, 5]);
        row(None, &[2, 1, 1 << 1 | 1]);
        row(None, &[3, 2]);
        let mut data = b"BSJB\x01\0\x01\0\0\0\0\0\x04\0\0\0v4\0\0\0\0\x03\0".to_vec();
        let streams: [(&[u8], &[u8]); 3] = [(b"#~\0\0", &rows), (b"#Strings\0\0\0\0", texts), (b"#Blob\0\0\0", blobs)];
        let mut at = data.len() + streams.iter().map(|(name, _)| 8 + name.len()).sum::<usize>();
        for (name, stream) in streams {
            data.extend((at as u32).to_le_bytes());
            data.extend((stream.len() as u32).to_le_bytes());
            data.extend(name);
            at += stream.len();
        }
        streams.iter().for_each(|(_, stream)| data.extend(*stream));
        Image::read(data.leak()).expect("this is metadata")
    }

    #[test]
    fn types_and_members_are_found() {
        let image = image();
        assert_eq!(image.named("A", "B"), Some(Named::Here(2)));
        assert_eq!(image.named("", "C"), None);
        assert_eq!((image.nested(2, "C"), image.outer(3), image.outer(2)), (Some(3), 2, 0));
        assert_eq!((image.methods(1), image.methods(2), image.methods(3)), (1..1, 1..2, 2..3));
        assert_eq!((image.type_of_method(1), image.type_of_method(2)), (2, 3));
        assert_eq!((image.properties(2), image.properties(3)), (1..2, 0..0));
        assert_eq!((image.accessor(PROPERTY, 1, 2), image.accessor(PROPERTY, 1, 1)), (1, 0));
        assert_eq!((image.text(PROPERTY, 1, 1), image.blob(PROPERTY, 1, 2).0), ("P", &[0x28, 0, 0x08][..]));
    }

    #[test]
    fn numbers_and_texts_of_blobs() {
        let mut blob = Blob(&[0x03, 0x80, 0x80, 0xC0, 0x00, 0x40, 0x00, 0xFF, 0x02, b'a', b'b', 0x01, 0x02]);
        assert_eq!((blob.number(), blob.number(), blob.number()), (0x03, 0x80, 0x4000));
        assert_eq!((blob.text(), blob.text(), blob.fixed(2), blob.fixed(4)), (None, Some("ab"), 0x0201, 0));
    }

    #[test]
    fn what_is_no_metadata_is_refused() {
        assert!(Image::read(b"").is_none());
        assert!(Image::read(b"BSJB").is_none());
        assert!(Image::read(&[0; 64]).is_none());
    }
}
