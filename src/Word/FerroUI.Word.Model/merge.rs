//! Mail merge: the table with the data, and what a document knows about it.

use crate::content::*;
use crate::edit::cell_text;
use crate::{DateTime, Document, Settings, Str};
use ferroui_openxml::{rel, Element, Ns, Relationships};
use std::fmt::Write;
use std::ops::Range;

const W: Ns = Ns::W;

/// What a merge makes of each record.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MergeKind {
    /// A letter that starts on a page of its own.
    #[default]
    Letters,
    /// A message.
    Email,
    Envelopes,
    /// A part of a page; the next one goes on with the next record.
    Labels,
    /// An entry of a list, without a break before the next one.
    Directory,
}

impl MergeKind {
    pub const ALL: [Self; 5] = [
        Self::Letters,
        Self::Email,
        Self::Envelopes,
        Self::Labels,
        Self::Directory,
    ];

    pub fn title(self) -> &'static str {
        match self {
            Self::Letters => "Letters",
            Self::Email => "E-mail Messages",
            Self::Envelopes => "Envelopes",
            Self::Labels => "Labels",
            Self::Directory => "Directory",
        }
    }

    fn name(self) -> &'static str {
        match self {
            Self::Letters => "formLetters",
            Self::Email => "email",
            Self::Envelopes => "envelopes",
            Self::Labels => "mailingLabels",
            Self::Directory => "catalog",
        }
    }

    fn parse(text: &str) -> Self {
        let mut all = Self::ALL.into_iter();
        all.find(|kind| kind.name() == text).unwrap_or_default()
    }
}

/// A table of records, one for each letter.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergeData {
    /// The names of the columns.
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
}

/// The names of columns are the same when only the signs between the words differ, because fields
/// write a line in the place of a space.
fn is_same_name(one: &str, two: &str) -> bool {
    let signs = |text: &str| -> Vec<char> {
        let plain = |char: char| {
            if char.is_alphanumeric() {
                char
            } else {
                '_'
            }
        };
        text.trim()
            .chars()
            .map(plain)
            .flat_map(char::to_lowercase)
            .collect()
    };
    signs(one) == signs(two)
}

impl MergeData {
    /// A table whose first row has the names. Rows without text are left out.
    pub fn from_rows(rows: impl IntoIterator<Item = Vec<String>>) -> Self {
        let mut rows = rows
            .into_iter()
            .filter(|row| row.iter().any(|cell| !cell.trim().is_empty()));
        let mut names = rows.next().unwrap_or_default();
        let mut rows: Vec<Vec<String>> = rows.collect();
        let width = rows.iter().map(Vec::len).max().unwrap_or(0);
        names.resize(names.len().max(width), String::new());
        let mut columns: Vec<String> = Vec::new();
        for (index, name) in names.iter().enumerate() {
            let name = match name.trim() {
                "" => format!("Column {}", index + 1),
                name => name.to_owned(),
            };
            let is_taken = |name: &str| columns.iter().any(|other| is_same_name(other, name));
            let free = if is_taken(&name) {
                (1..)
                    .map(|number| format!("{name} {number}"))
                    .find(|name| !is_taken(name))
            } else {
                None
            };
            columns.push(free.unwrap_or(name));
        }
        for row in &mut rows {
            row.resize(columns.len(), String::new());
        }
        Self { columns, rows }
    }

    /// Reads a text with a record in each line and a comma, a semicolon or a tab between the
    /// columns.
    pub fn from_text(text: &str) -> Self {
        let text = text.trim_start_matches('\u{FEFF}');
        let line = text.lines().next().unwrap_or_default();
        let count = |sign: char| {
            let mut is_quoted = false;
            let signs = line.chars().filter(|char| {
                is_quoted ^= *char == '"';
                *char == sign && !is_quoted
            });
            signs.count()
        };
        let separator = ['\t', ';', ',']
            .into_iter()
            .max_by_key(|sign| count(*sign))
            .filter(|sign| count(*sign) > 0)
            .unwrap_or(',');
        let mut rows = vec![vec![String::new()]];
        let mut chars = text.chars().peekable();
        let mut is_quoted = false;
        while let Some(char) = chars.next() {
            let Some(row) = rows.last_mut() else { break };
            let Some(cell) = row.last_mut() else { break };
            match char {
                '"' if is_quoted => {
                    // Two of them stand for one.
                    if chars.next_if_eq(&'"').is_some() {
                        cell.push('"');
                    } else {
                        is_quoted = false;
                    }
                }
                '"' if cell.is_empty() => is_quoted = true,
                '\r' => {}
                '\n' if !is_quoted => rows.push(vec![String::new()]),
                char if char == separator && !is_quoted => row.push(String::new()),
                char => cell.push(char),
            }
        }
        Self::from_rows(rows)
    }

    /// [`from_text`](Self::from_text) for the data of a file: UTF-8, UTF-16 with a mark at its
    /// start, or the western signs of older programs.
    pub fn from_bytes(data: &[u8]) -> Self {
        let wide = |data: &[u8], read: fn([u8; 2]) -> u16| {
            let units = data.as_chunks().0.iter().map(|pair| read(*pair));
            String::from_utf16_lossy(&units.collect::<Vec<u16>>())
        };
        let text = match data {
            [0xFF, 0xFE, rest @ ..] => wide(rest, u16::from_le_bytes),
            [0xFE, 0xFF, rest @ ..] => wide(rest, u16::from_be_bytes),
            _ => match std::str::from_utf8(data) {
                Ok(text) => text.to_owned(),
                Err(_) => {
                    let units = data.iter().map(|byte| match byte {
                        0x80..0xA0 => crate::rtf::western_unit(*byte),
                        byte => u16::from(*byte),
                    });
                    String::from_utf16_lossy(&units.collect::<Vec<u16>>())
                }
            },
        };
        Self::from_text(&text)
    }

    /// Reads the first table of a document.
    pub fn from_document(document: &Document) -> Option<Self> {
        let blocks = &document.body().blocks;
        let table = blocks.iter().find_map(|block| match &**block {
            Block::Table(table) => Some(table),
            _ => None,
        })?;
        let text = |row: &std::sync::Arc<Row>| {
            let cells = row.cells.iter().map(|cell| cell_text(cell));
            cells.collect::<Vec<String>>()
        };
        Some(Self::from_rows(table.rows.iter().map(text)))
    }

    /// The table as a text with commas.
    pub fn to_csv(&self) -> String {
        let mut text = String::new();
        for row in std::iter::once(&self.columns).chain(&self.rows) {
            for (index, cell) in row.iter().enumerate() {
                if index > 0 {
                    text.push(',');
                }
                if cell.contains([',', '"', '\n', '\r', ';', '\t']) {
                    let _ = write!(text, "\"{}\"", cell.replace('"', "\"\""));
                } else {
                    text.push_str(cell);
                }
            }
            text.push_str("\r\n");
        }
        text
    }

    pub fn column(&self, name: &str) -> Option<usize> {
        self.columns
            .iter()
            .position(|column| is_same_name(column, name))
    }

    /// What a record has in a column; nothing in a column that there is not.
    pub fn cell(&self, row: usize, column: usize) -> &str {
        let row = self.rows.get(row);
        row.and_then(|row| row.get(column))
            .map_or("", String::as_str)
    }
}

macro_rules! parts {
    ($($(#[$meta:meta])* $part:ident, $title:literal, $sign:literal, [$($name:literal),*];)*) => {
        /// A part of an address, which a column of the data stands for.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum AddressPart { $($(#[$meta])* $part,)* }

        impl AddressPart {
            /// In the order of files, which know them by their place.
            pub const ALL: &'static [Self] = &[$(Self::$part,)*];

            pub fn title(self) -> &'static str {
                match self { $(Self::$part => $title,)* }
            }

            /// The name in the patterns of fields.
            fn sign(self) -> &'static str {
                match self { $(Self::$part => $sign,)* }
            }

            /// Other names that columns for it have.
            fn names(self) -> &'static [&'static str] {
                match self { $(Self::$part => &[$($name,)*],)* }
            }
        }
    };
}

parts! {
    Identifier, "Unique Identifier", "ID", ["id", "number", "customer id"];
    Title, "Courtesy Title", "TITLE0", ["title", "salutation", "prefix", "mr mrs"];
    FirstName, "First Name", "FIRST0", ["first", "firstname", "given name", "forename"];
    MiddleName, "Middle Name", "MIDDLE0", ["middle", "middlename", "second name"];
    LastName, "Last Name", "LAST0", ["last", "lastname", "surname", "family name", "name"];
    Suffix, "Suffix", "SUFFIX0", ["name suffix"];
    Nickname, "Nickname", "NICK0", ["nick"];
    JobTitle, "Job Title", "JOB", ["job", "position", "role"];
    Company, "Company", "COMPANY", ["company name", "organization", "organisation", "business"];
    Address1, "Address 1", "STREET1",
        ["address", "address line 1", "street", "street address", "business street"];
    Address2, "Address 2", "STREET2", ["address line 2", "street 2", "business street 2"];
    City, "City", "CITY", ["town", "business city", "place"];
    State, "State", "STATE", ["province", "county", "region", "business state"];
    PostalCode, "Postal Code", "POSTAL",
        ["zip", "zip code", "postcode", "post code", "business postal code"];
    Country, "Country or Region", "COUNTRY", ["country", "country region", "business country"];
    BusinessPhone, "Business Phone", "PHONE", ["phone", "telephone", "work phone", "mobile"];
    BusinessFax, "Business Fax", "FAX", ["fax"];
    HomePhone, "Home Phone", "HOMEPHONE", [];
    HomeFax, "Home Fax", "HOMEFAX", [];
    Email, "E-mail Address", "EMAIL", ["email", "e mail", "mail", "email address"];
    WebPage, "Web Page", "WEB", ["web", "website", "web site", "url"];
    SpouseTitle, "Spouse Courtesy Title", "TITLE1", ["spouse title", "partner title"];
    SpouseFirstName, "Spouse First Name", "FIRST1", ["spouse", "partner first name"];
    SpouseMiddleName, "Spouse Middle Name", "MIDDLE1", ["partner middle name"];
    SpouseLastName, "Spouse Last Name", "LAST1", ["partner last name"];
    SpouseNickname, "Spouse Nickname", "NICK1", ["partner nickname"];
    PhoneticFirstName, "Phonetic Guide for First Name", "FURIGANA_FIRST", [];
    PhoneticLastName, "Phonetic Guide for Last Name", "FURIGANA_LAST", [];
    Address3, "Address 3", "STREET3", ["address line 3", "street 3"];
    Department, "Department", "DEPARTMENT", ["division"];
}

/// What the columns of the data stand for: for each part of an address its column.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddressParts(Vec<Option<usize>>);

impl AddressParts {
    /// Finds the columns by their names.
    pub fn of(data: &MergeData) -> Self {
        let mut taken: Vec<usize> = Vec::new();
        let mut parts = vec![None; AddressPart::ALL.len()];
        // First those with the very name, so that no other part takes them.
        for known in [false, true] {
            for part in AddressPart::ALL {
                if parts[*part as usize].is_some() {
                    continue;
                }
                let names: &[&str] = if known { part.names() } else { &[part.title()] };
                let found = names
                    .iter()
                    .filter_map(|name| data.column(name))
                    .find(|column| !taken.contains(column));
                taken.extend(found);
                parts[*part as usize] = found;
            }
        }
        Self(parts)
    }

    pub fn column(&self, part: AddressPart) -> Option<usize> {
        self.0.get(part as usize).copied().flatten()
    }

    pub fn set_column(&mut self, part: AddressPart, column: Option<usize>) {
        self.0.resize(AddressPart::ALL.len(), None);
        self.0[part as usize] = column;
    }
}

/// What a merge asks before it starts, for a field with a question.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MergeQuestion {
    /// The name that other fields have for the answer.
    pub name: Option<String>,
    pub text: String,
    /// The usual answer.
    pub usual: String,
}

/// The data of a merge with the records that are used.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Merge {
    pub data: MergeData,
    /// The rows that get a letter, in the order of the letters.
    pub chosen: Vec<usize>,
    pub parts: AddressParts,
    /// The answers to questions, by the text of the question.
    pub answers: Vec<(String, String)>,
    /// Lines that are empty because the data is are kept.
    pub keeps_blank_lines: bool,
}

impl Merge {
    /// A merge with all records.
    pub fn new(data: MergeData) -> Self {
        Self {
            chosen: (0..data.rows.len()).collect(),
            parts: AddressParts::of(&data),
            data,
            ..Self::default()
        }
    }

    /// The number of letters.
    pub fn len(&self) -> usize {
        self.chosen.len()
    }

    pub fn is_empty(&self) -> bool {
        self.chosen.is_empty()
    }

    /// What a letter has for a name, or nothing when no column has it.
    pub fn value(&self, letter: usize, name: &str) -> Option<&str> {
        let column = self.data.column(name).or_else(|| {
            // The name of a part of an address stands for its column.
            let mut parts = AddressPart::ALL.iter();
            let part = parts.find(|part| is_same_name(part.title(), name))?;
            self.parts.column(*part)
        })?;
        Some(self.cell(letter, column))
    }

    fn cell(&self, letter: usize, column: usize) -> &str {
        let row = self.chosen.get(letter);
        row.map_or("", |row| self.data.cell(*row, column))
    }

    pub fn part(&self, letter: usize, part: AddressPart) -> &str {
        let column = self.parts.column(part);
        column.map_or("", |column| self.cell(letter, column).trim())
    }

    /// Fills a pattern such as `<<_FIRST0_>><< _LAST0_>>`. A piece without its part is left out
    /// together with the text around the part.
    pub(crate) fn fill(
        &self,
        letter: usize,
        pattern: &str,
        without_country: bool,
    ) -> Option<String> {
        let mut text = String::new();
        let mut is_filled = false;
        let (mut before, mut after) = ("", "");
        let mut needs_line = false;
        for piece in pattern.split("<<").skip(1) {
            let (piece, behind) = piece.split_once(">>").unwrap_or((piece, ""));
            if std::mem::take(&mut needs_line) && !text.is_empty() && !text.ends_with(LINE_ENDS) {
                text.push('\n');
            }
            needs_line = behind.contains(LINE_ENDS);
            let Some((sign, around)) = part_in(piece) else {
                continue;
            };
            match sign {
                "BEFORE" => before = piece[around.end..].strip_prefix(' ').unwrap_or_default(),
                "AFTER" => after = piece[around.end..].strip_prefix(' ').unwrap_or_default(),
                sign => {
                    let mut parts = AddressPart::ALL.iter();
                    let Some(part) = parts.find(|part| part.sign() == sign) else {
                        continue;
                    };
                    let value = self.part(letter, *part);
                    if value.is_empty() || (*part == AddressPart::Country && without_country) {
                        continue;
                    }
                    is_filled = true;
                    // No space or comma at the start of a line.
                    let start = &piece[..around.start];
                    let is_start = text.is_empty() || text.ends_with(LINE_ENDS);
                    text.push_str(if is_start {
                        start.trim_start_matches([' ', ',', '\n', '\u{B}', '\r'])
                    } else {
                        start
                    });
                    text.push_str(value);
                    text.push_str(&piece[around.end..]);
                }
            }
        }
        let text = text.trim().trim_end_matches(LINE_ENDS);
        is_filled.then(|| format!("{before}{text}{after}").replace(LINE_ENDS, "\n"))
    }

    /// What is written for the block of the address, with a line for each of its lines.
    pub fn address(&self, letter: usize, format: &AddressFormat) -> String {
        self.fill(
            letter,
            &format.pattern(),
            self.leaves_country(letter, format),
        )
        .unwrap_or_default()
    }

    fn leaves_country(&self, letter: usize, format: &AddressFormat) -> bool {
        match &format.country {
            CountryLine::Never => true,
            CountryLine::Always => false,
            CountryLine::Unless(own) => {
                let country = self.part(letter, AddressPart::Country);
                country.eq_ignore_ascii_case(own.trim())
            }
        }
    }

    pub fn greeting(&self, letter: usize, format: &GreetingFormat) -> String {
        self.fill(letter, &format.pattern(), true)
            .unwrap_or_else(|| format.otherwise.clone())
    }
}

/// The signs that end a line in the code of a field.
const LINE_ENDS: [char; 3] = ['\n', '\u{B}', '\r'];

/// The name of a part between two lines, and its place.
fn part_in(piece: &str) -> Option<(&str, Range<usize>)> {
    let start = piece.find('_')?;
    let rest = &piece[start + 1..];
    let is_name = |char: char| char.is_ascii_uppercase() || char.is_ascii_digit() || char == '_';
    let length = rest.find(|char| !is_name(char)).unwrap_or(rest.len());
    let name = rest[..length].strip_suffix('_')?;
    Some((name, start..start + 1 + length))
}

/// When the country is written in an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum CountryLine {
    Never,
    Always,
    /// Only when it is another one.
    Unless(String),
}

/// How the name of a person is written in an address or a greeting.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum NameForm {
    /// Joshua
    First,
    /// Joshua Randall Jr.
    Full,
    /// Mr. Joshua Randall Jr.
    #[default]
    TitleFull,
    /// Mr. Randall
    TitleLast,
    /// Josh
    Nickname,
}

impl NameForm {
    pub const ALL: [Self; 5] = [
        Self::First,
        Self::Full,
        Self::TitleFull,
        Self::TitleLast,
        Self::Nickname,
    ];

    /// An example of it.
    pub fn example(self) -> &'static str {
        match self {
            Self::First => "Joshua",
            Self::Full => "Joshua Randall Jr.",
            Self::TitleFull => "Mr. Joshua Randall Jr.",
            Self::TitleLast => "Mr. Randall",
            Self::Nickname => "Josh",
        }
    }

    fn pattern(self) -> &'static str {
        match self {
            Self::First => "<<_FIRST0_>>",
            Self::Full => "<<_FIRST0_>><< _LAST0_>><< _SUFFIX0_>>",
            Self::TitleFull => "<<_TITLE0_ >><<_FIRST0_>><< _LAST0_>><< _SUFFIX0_>>",
            Self::TitleLast => "<<_TITLE0_ >><<_LAST0_>>",
            Self::Nickname => "<<_NICK0_>>",
        }
    }
}

/// What a block with an address has.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AddressFormat {
    pub name: Option<NameForm>,
    pub company: bool,
    /// The street, the city and the code.
    pub address: bool,
    pub country: CountryLine,
}

impl Default for AddressFormat {
    fn default() -> Self {
        Self {
            name: Some(NameForm::TitleFull),
            company: true,
            address: true,
            country: CountryLine::Unless(String::new()),
        }
    }
}

impl AddressFormat {
    fn pattern(&self) -> String {
        let mut pattern = String::new();
        if let Some(name) = self.name {
            pattern.push_str(name.pattern());
            pattern.push('\u{B}');
        }
        if self.company {
            pattern.push_str("<<_COMPANY_\u{B}>>");
        }
        if self.address {
            pattern.push_str(
                "<<_STREET1_\u{B}>><<_STREET2_\u{B}>><<_CITY_>><<, _STATE_>><< _POSTAL_>>",
            );
        }
        if self.country != CountryLine::Never {
            pattern.push_str("<<\u{B}_COUNTRY_>>");
        }
        pattern
    }

    /// The code of a field with the address.
    pub fn to_code(&self) -> String {
        let (number, country) = match &self.country {
            CountryLine::Never => (0, ""),
            CountryLine::Always => (1, ""),
            CountryLine::Unless(own) => (2, own.as_str()),
        };
        let country = country.replace('\\', "\\\\").replace('"', "\\\"");
        format!(
            "ADDRESSBLOCK \\f \"{}\" \\l 1033 \\c {number} \\e \"{country}\" \\d",
            self.pattern()
        )
    }
}

/// How a letter greets its reader.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GreetingFormat {
    pub word: String,
    pub name: NameForm,
    pub sign: String,
    /// What is written when the data has no name.
    pub otherwise: String,
}

impl Default for GreetingFormat {
    fn default() -> Self {
        Self {
            word: "Dear".into(),
            name: NameForm::TitleLast,
            sign: ",".into(),
            otherwise: "Dear Sir or Madam,".into(),
        }
    }
}

impl GreetingFormat {
    fn pattern(&self) -> String {
        let (word, sign) = (self.word.trim(), self.sign.trim());
        let space = if word.is_empty() { "" } else { " " };
        format!(
            "<<_BEFORE_ {word}{space}>>{}<<_AFTER_ {sign}>>",
            self.name.pattern()
        )
    }

    /// The code of a field with the greeting.
    pub fn to_code(&self) -> String {
        let plain = |text: &str| text.replace('\\', "\\\\").replace('"', "\\\"");
        format!(
            "GREETINGLINE \\f \"{}\" \\l 1033 \\e \"{}\"",
            plain(&self.pattern()),
            plain(&self.otherwise)
        )
    }
}

/// The moment a text of the data names, as people write it: `5/3/2024` has the month first, and
/// `3.5.2024` the day.
pub(crate) fn date_in(text: &str) -> Option<DateTime> {
    let text = text.trim();
    if text.contains('-') {
        return DateTime::parse(text);
    }
    let (date, time) = text.split_once([' ', 'T']).unwrap_or((text, ""));
    let sign = ['/', '.'].into_iter().find(|sign| date.contains(*sign))?;
    let mut numbers = Vec::new();
    for part in date.split(sign).filter(|part| !part.is_empty()) {
        numbers.push(part.parse::<u16>().ok()?);
    }
    let [one, two, year] = numbers[..] else {
        return None;
    };
    let (one, two, year) = if one > 31 {
        // The year first.
        (two, year, one)
    } else {
        (one, two, year)
    };
    let (month, day) = if sign == '.' || one > 12 {
        (two, one)
    } else {
        (one, two)
    };
    let year = match year {
        0..=49 => year + 2000,
        50..=99 => year + 1900,
        year => year,
    };
    let lower = time.to_ascii_lowercase();
    let clock = lower.trim_end_matches(|char: char| !char.is_ascii_digit());
    let moment = DateTime::parse(&format!("{year:04}-{month:02}-{day:02}T{clock}"))?;
    let hour = match moment.hour {
        12 if lower.contains("am") => 0,
        hour @ 1..=11 if lower.contains("pm") => hour + 12,
        hour => hour,
    };
    Some(DateTime { hour, ..moment })
}

/// What a document knows about the merge it is for.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct MergeSettings {
    pub kind: MergeKind,
    /// The path or address of the file with the data.
    pub source: Option<Str>,
    /// What the columns of the data stand for.
    pub parts: AddressParts,
    pub keeps_blank_lines: bool,
    /// The record that was shown last, from 0.
    pub record: usize,
    /// The data of the record is shown in the place of the names.
    pub shows_data: bool,
}

/// The attribute that has the address of the data while the document is open. Files have the
/// number of a relationship in its place.
const TARGET: &str = "target";

impl Settings {
    /// What the document knows about the merge it is for, if it is for one.
    pub fn merge(&self) -> Option<MergeSettings> {
        let element = self.element("mailMerge")?;
        let on = |name: &str| {
            element.child(W, name).is_some_and(|flag| {
                let value = flag.attr("val").unwrap_or("1");
                !matches!(value, "0" | "false" | "off")
            })
        };
        let source = element.child(W, "dataSource");
        let source = source
            .and_then(|source| source.attr(TARGET))
            .map(|target| local_path(target).into());
        let mut parts = AddressParts::default();
        if let Some(office) = element.child(W, "odso") {
            let maps = office.children_named(W, "fieldMapData");
            for (map, part) in maps.zip(AddressPart::ALL) {
                if map.child_val(W, "type") == Some("dbColumn") {
                    let column = map.child_val(W, "column");
                    let column = column.and_then(|column| column.parse().ok());
                    parts.set_column(*part, column.or(Some(0)));
                }
            }
        }
        let record = element.child_val(W, "activeRecord");
        let record = record.and_then(|record| record.parse::<usize>().ok());
        Some(MergeSettings {
            kind: MergeKind::parse(element.child_val(W, "mainDocumentType").unwrap_or_default()),
            source,
            parts,
            keeps_blank_lines: on("doNotSuppressBlankLines"),
            record: record.unwrap_or(1).saturating_sub(1),
            shows_data: on("viewMergedData"),
        })
    }

    /// Makes the document one for a merge with the columns of some data, or a usual one.
    pub fn set_merge(&mut self, merge: Option<&MergeSettings>, data: Option<&MergeData>) {
        let Some(merge) = merge else {
            self.set("mailMerge", None);
            return;
        };
        let value = |name: &str, value: &str| {
            Element::new(W, name).with_attr_ns(W, "val", value.to_owned())
        };
        let mut element = Element::new(W, "mailMerge");
        element.push(value("mainDocumentType", merge.kind.name()));
        element.push(value("dataType", "native"));
        element.push(value("connectString", ""));
        element.push(value("query", ""));
        let target = merge.source.as_deref().map(file_address);
        let source = |name: &str, target: &str| {
            Element::new(W, name).with_attr_ns(Ns::NONE, TARGET, target.to_owned())
        };
        if let Some(target) = &target {
            element.push(source("dataSource", target));
        }
        if merge.keeps_blank_lines {
            element.push(Element::new(W, "doNotSuppressBlankLines"));
        }
        if merge.shows_data {
            element.push(Element::new(W, "viewMergedData"));
        }
        if merge.record > 0 {
            element.push(value("activeRecord", &(merge.record + 1).to_string()));
        }
        if let (Some(target), Some(data)) = (&target, data) {
            let mut office = Element::new(W, "odso");
            office.push(value("udl", ""));
            office.push(value("table", ""));
            office.push(source("src", target));
            office.push(value("colDelim", "44"));
            office.push(value("type", "text"));
            office.push(Element::new(W, "fHdr"));
            for part in AddressPart::ALL {
                let mut map = Element::new(W, "fieldMapData");
                let column = merge.parts.column(*part);
                let name = column.and_then(|column| Some((column, data.columns.get(column)?)));
                if let Some((column, name)) = name {
                    map.push(value("type", "dbColumn"));
                    map.push(value("name", name));
                    map.push(value("mappedName", part.title()));
                    map.push(value("column", &column.to_string()));
                } else {
                    map.push(value("type", "null"));
                    map.push(value("column", "0"));
                }
                map.push(value("lid", "en-US"));
                office.push(map);
            }
            element.push(office);
        }
        self.set("mailMerge", Some(element));
    }
}

/// The path of a file on this computer that an address is for, or the address as it is.
fn local_path(address: &str) -> String {
    let Some(path) = address.strip_prefix("file:///") else {
        return address.to_owned();
    };
    let mut bytes = Vec::with_capacity(path.len());
    let mut rest = path.as_bytes();
    while let Some((first, others)) = rest.split_first() {
        let hex = others
            .get(..2)
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        match hex {
            Some(byte) if *first == b'%' => {
                bytes.push(byte);
                rest = &others[2..];
            }
            _ => {
                bytes.push(*first);
                rest = others;
            }
        }
    }
    let path = String::from_utf8_lossy(&bytes).into_owned();
    let has_drive = path.as_bytes().get(1) == Some(&b':') || path.starts_with('\\');
    if has_drive {
        path
    } else {
        format!("/{path}")
    }
}

/// The address of a path.
fn file_address(path: &str) -> String {
    if path.contains("://") {
        return path.to_owned();
    }
    let mut address = String::from("file:///");
    for char in path.trim_start_matches('/').chars() {
        match char {
            ' ' | '%' | '#' | '?' | '"' | '<' | '>' => {
                let _ = write!(address, "%{:02X}", u32::from(char));
            }
            char => address.push(char),
        }
    }
    address
}

/// Writes the addresses of the data into the settings that were read from a file.
pub(crate) fn read_targets(settings: &mut Element, relationships: &Relationships) {
    settings.visit_mut(&mut |element| {
        if element.is(W, "dataSource") || element.is(W, "src") {
            let id = element.attr_ns(Ns::R, "id").map(str::to_owned);
            let target = id.and_then(|id| Some(relationships.get(&id)?.target.to_string()));
            if let Some(target) = target {
                element.set_attr(Ns::NONE, TARGET, target);
            }
        }
    });
}

/// Turns the addresses of the data into relationships, as files have them.
pub(crate) fn write_targets(settings: &mut Element, relationships: &mut Relationships) {
    relationships.retain(|known| &*known.rel_type != rel::MAIL_MERGE_SOURCE);
    settings.visit_mut(&mut |element| {
        if element.is(W, "dataSource") || element.is(W, "src") {
            let target = element.attr_ns(Ns::NONE, TARGET).map(str::to_owned);
            if let Some(target) = target {
                let id = relationships.get_or_add(rel::MAIL_MERGE_SOURCE, &target, true);
                element
                    .attributes
                    .retain(|attribute| &*attribute.local != TARGET);
                element.set_attr(Ns::R, "id", id.to_string());
            }
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn people() -> MergeData {
        MergeData::from_text(
            "First Name;Surname;Street;City;ZIP;Country\n\
             Ann;Doe;\"1 Long Road; Flat 2\";Cork;T12;Ireland\n\n\
             Ben;\"Roe \"\"B\"\"\";;Oslo;0150;Norway\n",
        )
    }

    #[test]
    fn a_text_is_a_table_of_records() {
        let data = people();
        assert_eq!(data.columns.len(), 6);
        assert_eq!(data.rows.len(), 2);
        assert_eq!(data.cell(0, 2), "1 Long Road; Flat 2");
        assert_eq!(data.cell(1, 1), "Roe \"B\"");
        assert_eq!(MergeData::from_text(&data.to_csv()), data);
        let odd = MergeData::from_text("Name\tName\t\nA\tB\tC\tD\n");
        assert_eq!(odd.columns, ["Name", "Name 1", "Column 3", "Column 4"]);
        assert_eq!(odd.column("name_1"), Some(1));
    }

    #[test]
    fn addresses_have_no_gaps() {
        let merge = Merge::new(people());
        assert_eq!(merge.part(0, AddressPart::LastName), "Doe");
        let format = AddressFormat {
            country: CountryLine::Unless("Norway".into()),
            ..AddressFormat::default()
        };
        assert_eq!(
            merge.address(0, &format),
            "Ann Doe\n1 Long Road; Flat 2\nCork T12\nIreland"
        );
        assert_eq!(merge.address(1, &format), "Ben Roe \"B\"\nOslo 0150");
        let greeting = GreetingFormat::default();
        assert_eq!(merge.greeting(0, &greeting), "Dear Doe,");
        let nobody = Merge::new(MergeData::from_text("City\nCork"));
        assert_eq!(nobody.greeting(0, &greeting), "Dear Sir or Madam,");
    }

    #[test]
    fn dates_are_read_as_people_write_them() {
        let date = |text: &str| {
            let date = date_in(text)?;
            Some((date.year, date.month, date.day, date.hour))
        };
        assert_eq!(date("5/3/2024"), Some((2024, 5, 3, 0)));
        assert_eq!(date("25/3/24 4:30 PM"), Some((2024, 3, 25, 16)));
        assert_eq!(date("3.5.1999"), Some((1999, 5, 3, 0)));
        assert_eq!(date("2024-05-03"), Some((2024, 5, 3, 0)));
        assert_eq!(date("soon"), None);
    }
}
