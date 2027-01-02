//! Forms as text: what a `.frm` file has before its code, and the stream `VBFrame` of a form of
//! Office.

/// A form or a control with its properties and the controls in it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct DesignerNode {
    /// The library and the class, such as `VB.CommandButton`, or a GUID.
    pub class: String,
    pub name: String,
    pub properties: Vec<Property>,
    pub children: Vec<DesignerNode>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Property {
    pub name: String,
    pub value: PropertyValue,
    /// What the file says of the value behind it, such as `'True`.
    pub note: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub enum PropertyValue {
    Text(String),
    Whole(i32),
    Number(f64),
    Boolean(bool),
    /// Such as `&H8000000F&`.
    Hexadecimal(u32),
    /// A place in a `.frx` file. A long text has a dollar sign before it.
    Resource {
        file: String,
        place: u32,
        is_text: bool,
    },
    /// The properties of an object, such as a font, with the GUID of its class where it has one.
    Group {
        class: Option<String>,
        properties: Vec<Property>,
    },
    /// Anything else, as it is written, such as `^N` for a shortcut.
    Other(String),
}

/// `Object = "{831FDD16-0C5C-11D2-A9FC-0000F8754DA1}#2.0#0"; "MSCOMCTL.OCX"`
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObjectReference {
    /// The GUID and the version.
    pub library: String,
    pub file: String,
}

/// How deep controls can be in each other.
const MOST_LEVELS: usize = 50;

impl ObjectReference {
    /// Reads what is behind `Object=`.
    pub(crate) fn parse(text: &str) -> Option<Self> {
        let (library, file) = text.split_once(';')?;
        let clean = |text: &str| text.trim().trim_matches('"').to_owned();
        Some(Self { library: clean(library), file: clean(file) })
    }
}

impl Property {
    pub fn new(name: &str, value: PropertyValue) -> Self {
        let note = match &value {
            PropertyValue::Boolean(value) => Some(if *value { "True" } else { "False" }.to_owned()),
            _ => None,
        };
        Self { name: name.to_owned(), value, note }
    }
}

/// The text between quotation marks, and what is behind it.
fn quoted(text: &str) -> Option<(String, &str)> {
    let mut rest = text.strip_prefix('"')?;
    let mut content = String::new();
    loop {
        let (before, behind) = rest.split_once('"')?;
        content.push_str(before);
        match behind.strip_prefix('"') {
            Some(behind) => {
                content.push('"');
                rest = behind;
            }
            None => return Some((content, behind)),
        }
    }
}

impl PropertyValue {
    fn parse(text: &str) -> (Self, Option<String>) {
        let text = text.trim();
        let (is_text, start) = text.strip_prefix('$').map_or((false, text), |rest| (true, rest));
        if let Some((content, rest)) = quoted(start) {
            let place = rest.strip_prefix(':').map(|place| place.split('\'').next().unwrap_or_default().trim());
            if let Some(place) = place.and_then(|place| u32::from_str_radix(place, 16).ok()) {
                return (Self::Resource { file: content, place, is_text }, None);
            }
            return (Self::Text(content), rest.split_once('\'').map(|(_, note)| note.to_owned()));
        }
        let (value, note) = match text.split_once('\'') {
            Some((value, note)) => (value.trim(), Some(note.to_owned())),
            None => (text, None),
        };
        let parsed = match note.as_deref() {
            Some("True") if value == "-1" => Self::Boolean(true),
            Some("False") if value == "0" => Self::Boolean(false),
            _ => match value.strip_prefix("&H") {
                Some(digits) => match u32::from_str_radix(digits.trim_end_matches('&'), 16) {
                    Ok(number) => Self::Hexadecimal(number),
                    Err(_) => Self::Other(value.to_owned()),
                },
                None => match (value.parse::<i32>(), value.parse::<f64>()) {
                    (Ok(number), _) => Self::Whole(number),
                    (_, Ok(number))
                        if value.starts_with(['-', '.']) || value.starts_with(|first: char| first.is_ascii_digit()) =>
                    {
                        Self::Number(number)
                    }
                    _ => Self::Other(value.to_owned()),
                },
            },
        };
        (parsed, note)
    }

    fn to_text(&self) -> String {
        match self {
            Self::Text(text) => format!("\"{}\"", text.replace('"', "\"\"")),
            Self::Whole(number) => number.to_string(),
            Self::Number(number) => number.to_string(),
            Self::Boolean(value) => if *value { "-1" } else { "0" }.to_owned(),
            Self::Hexadecimal(number) => format!("&H{number:08X}&"),
            Self::Resource { file, place, is_text } => format!("{}\"{file}\":{place:04X}", if *is_text { "$" } else { "" }),
            Self::Group { .. } => String::new(),
            Self::Other(text) => text.clone(),
        }
    }

    /// The value as a number: a boolean is -1 or 0.
    pub fn number(&self) -> Option<f64> {
        match self {
            Self::Whole(number) => Some(f64::from(*number)),
            Self::Number(number) => Some(*number),
            Self::Boolean(value) => Some(f64::from(-i8::from(*value))),
            Self::Hexadecimal(number) => Some(f64::from(*number)),
            Self::Text(text) => text.trim().parse().ok(),
            _ => None,
        }
    }
}

/// The lines of a file, and the places of those that are not read yet.
struct Reader<'a> {
    text: &'a str,
    at: usize,
}

impl<'a> Reader<'a> {
    fn line(&mut self) -> Option<&'a str> {
        let rest = self.text.get(self.at..).filter(|rest| !rest.is_empty())?;
        let line = rest.split_inclusive('\n').next()?;
        self.at += line.len();
        Some(line.trim())
    }

    /// The lines up to `EndProperty` or `End`.
    fn properties(&mut self, level: usize) -> Vec<Property> {
        let mut properties = Vec::new();
        while let Some(line) = self.line() {
            if is_word(line, "EndProperty") {
                break;
            }
            self.property(line, &mut properties, level);
        }
        properties
    }

    fn property(&mut self, line: &str, properties: &mut Vec<Property>, level: usize) {
        if let Some(rest) = behind_word(line, "BeginProperty") {
            let (name, class) = rest.split_once('{').map_or((rest, None), |(name, class)| (name, Some(format!("{{{class}"))));
            let group = if level < MOST_LEVELS { self.properties(level + 1) } else { Vec::new() };
            let value = PropertyValue::Group { class: class.map(|class| class.trim().to_owned()), properties: group };
            properties.push(Property { name: name.trim().to_owned(), value, note: None });
        } else if let Some((name, value)) = line.split_once('=') {
            let (value, note) = PropertyValue::parse(value);
            properties.push(Property { name: name.trim().to_owned(), value, note });
        }
    }

    fn node(&mut self, head: &str, level: usize) -> DesignerNode {
        let (class, name) = head.trim().split_once(' ').unwrap_or((head.trim(), ""));
        let mut node = DesignerNode { class: class.to_owned(), name: name.trim().to_owned(), ..DesignerNode::default() };
        while let Some(line) = self.line() {
            if is_word(line, "End") {
                break;
            }
            match behind_word(line, "Begin") {
                Some(head) if level < MOST_LEVELS => node.children.push(self.node(head, level + 1)),
                _ => self.property(line, &mut node.properties, level),
            }
        }
        node
    }
}

fn is_word(line: &str, word: &str) -> bool {
    line.eq_ignore_ascii_case(word)
}

/// What is behind the first word of a line, if it is this one.
fn behind_word<'a>(line: &'a str, word: &str) -> Option<&'a str> {
    let (first, rest) = line.split_at_checked(word.len())?;
    (first.eq_ignore_ascii_case(word) && (rest.is_empty() || rest.starts_with(char::is_whitespace))).then_some(rest)
}

/// What a file has before its code.
#[derive(Default)]
pub(crate) struct Head {
    pub root: Option<DesignerNode>,
    pub objects: Vec<ObjectReference>,
    /// Where the code begins.
    pub end: usize,
}

/// Reads the head of a `.frm`, `.ctl` or `.cls` file.
pub(crate) fn read_head(text: &str) -> Head {
    let mut reader = Reader { text, at: 0 };
    let mut head = Head::default();
    loop {
        let start = reader.at;
        let Some(line) = reader.line() else { break };
        if line.is_empty() || behind_word(line, "VERSION").is_some() {
            continue;
        }
        if let Some(object) = behind_word(line, "Object").and_then(|rest| rest.trim_start().strip_prefix('=')) {
            head.objects.extend(ObjectReference::parse(object));
            continue;
        }
        match behind_word(line, "Begin") {
            Some(name) if head.root.is_none() => head.root = Some(reader.node(name, 0)),
            _ => {
                reader.at = start;
                break;
            }
        }
    }
    head.end = reader.at;
    head
}

impl DesignerNode {
    /// Reads the description of a form, with the objects that it uses.
    pub fn parse(text: &str) -> (Option<Self>, Vec<ObjectReference>) {
        let head = read_head(text);
        (head.root, head.objects)
    }

    /// The description as a file has it. Its lines end with `\r\n`.
    pub fn to_text(&self) -> String {
        let mut text = String::new();
        self.write(&mut text, 0);
        text
    }

    fn write(&self, text: &mut String, level: usize) {
        let space = "   ".repeat(level);
        text.push_str(&format!("{space}Begin {} {} \r\n", self.class, self.name));
        write_properties(&self.properties, text, level + 1);
        self.children.iter().for_each(|child| child.write(text, level + 1));
        text.push_str(&format!("{space}End\r\n"));
    }

    pub fn property(&self, name: &str) -> Option<&PropertyValue> {
        self.properties.iter().find(|own| own.name.eq_ignore_ascii_case(name)).map(|own| &own.value)
    }

    /// Sets a property, or removes it.
    pub fn set(&mut self, name: &str, value: Option<PropertyValue>) {
        let at = self.properties.iter().position(|own| own.name.eq_ignore_ascii_case(name));
        match (at, value) {
            (Some(at), Some(value)) => self.properties[at] = Property::new(&self.properties[at].name.clone(), value),
            (Some(at), None) => drop(self.properties.remove(at)),
            (None, Some(value)) => self.properties.push(Property::new(name, value)),
            (None, None) => {}
        }
    }
}

pub(crate) fn write_properties(properties: &[Property], text: &mut String, level: usize) {
    let space = "   ".repeat(level);
    for property in properties {
        if let PropertyValue::Group { class, properties } = &property.value {
            let class = class.as_ref().map_or_else(String::new, |class| format!("{class} "));
            text.push_str(&format!("{space}BeginProperty {} {class}\r\n", property.name));
            write_properties(properties, text, level + 1);
            text.push_str(&format!("{space}EndProperty\r\n"));
            continue;
        }
        let value = property.value.to_text();
        match &property.note {
            Some(note) => {
                let width = if matches!(property.value, PropertyValue::Boolean(_)) { 2 } else { 0 };
                text.push_str(&format!("{space}{:<15} =   {value:<width$}  '{note}\r\n", property.name));
            }
            None => text.push_str(&format!("{space}{:<15} =   {value}\r\n", property.name)),
        }
    }
}
