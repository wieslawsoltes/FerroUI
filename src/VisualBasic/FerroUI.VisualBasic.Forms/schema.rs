//! What forms and controls have: their properties with the values they have at first, their methods
//! and their events. Everything else of the crate, the libraries of the program and the property
//! window of an editor come from these descriptions.

use std::cmp::Ordering;
use std::sync::OnceLock;

/// The type of a property.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Flag,
    Text,
    /// A color, or the number of one of the system with the first bit set.
    Color,
    /// A member of an enumeration.
    Choice,
    /// `Integer`
    Short,
    /// `Long`
    Long,
    /// `Single`
    Number,
    /// `Currency`
    Money,
    /// `Variant`
    Any,
    Picture,
    Font,
    Object,
}

/// A value of a property in a description.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Setting {
    /// An empty text, no picture, or no value.
    Nothing,
    Flag(bool),
    Whole(i32),
    Number(f64),
    Text(&'static str),
}

/// A property of a class.
#[derive(Clone, Debug, PartialEq)]
pub struct PropertyInfo {
    pub name: &'static str,
    /// Such as `Caption As String`.
    pub signature: &'static str,
    pub kind: Kind,
    /// The value that is not written to files.
    pub usual: Setting,
    /// The value of a control that comes from the toolbox, where it is another one.
    pub at_first: Option<Setting>,
    /// What the property belongs to in a list by categories.
    pub category: &'static str,
    /// The values that it can have, with their names.
    pub choices: Vec<(i32, String)>,
    pub is_read_only: bool,
    /// Only a running program has it.
    pub is_for_programs: bool,
    /// Lists of members leave it out.
    pub is_hidden: bool,
    /// Only a designer can change it.
    pub is_fixed: bool,
}

/// A class of forms, controls or parts of them.
#[derive(Clone, Debug, PartialEq)]
pub struct ItemClass {
    /// The library that has the class.
    pub library: &'static str,
    pub name: &'static str,
    /// The name of the class of several controls with one name, in Visual Basic 6.
    pub array: String,
    /// The number of the class in the files of Office.
    pub number: u16,
    pub guid: &'static str,
    /// The member that stands for the object.
    pub default: Option<&'static str>,
    /// In the order of their names.
    pub properties: Vec<PropertyInfo>,
    /// The signatures.
    pub methods: Vec<&'static str>,
    pub events: Vec<&'static str>,
}

/// The classes of a library.
#[derive(Debug)]
pub struct Schema {
    pub name: &'static str,
    pub title: &'static str,
    pub classes: Vec<ItemClass>,
    /// The enumerations with the names and numbers of their members.
    pub enumerations: Vec<(&'static str, Vec<(String, i32)>)>,
}

/// The library of the controls of Visual Basic 6.
const CLASSIC: &str = "VB";

/// The order of names in which upper and lower case are the same.
fn order(one: &str, two: &str) -> Ordering {
    one.bytes().map(|byte| byte.to_ascii_lowercase()).cmp(two.bytes().map(|byte| byte.to_ascii_lowercase()))
}

impl PropertyInfo {
    /// The value of a new control.
    pub fn first(&self) -> Setting {
        self.at_first.unwrap_or(self.usual)
    }

    /// Whether a property window shows it.
    pub fn is_designed(&self) -> bool {
        !self.is_for_programs && !self.is_hidden && (!self.is_read_only || self.kind == Kind::Font)
    }

    /// Whether it is a list, whose elements have numbers.
    pub fn has_arguments(&self) -> bool {
        self.signature.as_bytes().get(self.name.len()) == Some(&b'(')
    }
}

impl ItemClass {
    pub fn find(&self, name: &str) -> Option<usize> {
        self.properties.binary_search_by(|own| order(own.name, name)).ok()
    }

    pub fn property(&self, name: &str) -> Option<&PropertyInfo> {
        self.find(name).map(|at| &self.properties[at])
    }

    pub fn has_event(&self, name: &str) -> bool {
        self.events.iter().any(|own| own.split('(').next().is_some_and(|own| own.eq_ignore_ascii_case(name)))
    }

    /// Whether controls can be in it.
    pub fn is_container(&self) -> bool {
        self.property("Controls").is_some() || (self.is_classic() && matches!(self.name, "Frame" | "PictureBox"))
    }

    /// What the names of new controls begin with.
    pub fn first_name(&self) -> &'static str {
        if !self.is_classic() {
            return self.name;
        }
        match self.name {
            "CommandButton" => "Command",
            "OptionButton" => "Option",
            "HScrollBar" => "HScroll",
            "VScrollBar" => "VScroll",
            name => {
                name.strip_suffix("ListBox").filter(|own| !own.is_empty()).or_else(|| name.strip_suffix("Box")).unwrap_or(name)
            }
        }
    }

    /// The event whose procedure a double click in a designer shows. `None` for what has no events.
    pub fn usual_event(&self) -> Option<&'static str> {
        const USUAL: [&str; 4] = ["Timer", "Load", "Change", "Click"];
        // These are clicked, although some of them have an event for changes as well.
        const CLICKED: [&str; 6] = ["Label", "CheckBox", "OptionButton", "ToggleButton", "ListBox", "PictureBox"];
        let is_clicked = CLICKED.contains(&self.name);
        USUAL.into_iter().find(|own| self.has_event(own) && !(is_clicked && *own == "Change"))
    }

    /// Whether it belongs to Visual Basic 6.
    pub fn is_classic(&self) -> bool {
        self.library == CLASSIC
    }

    /// Whether it is a form.
    pub fn is_form(&self) -> bool {
        self.methods.iter().any(|own| own.starts_with("Show("))
    }
}

impl Schema {
    /// The controls of Office.
    pub fn office() -> &'static Self {
        static SCHEMA: OnceLock<Schema> = OnceLock::new();
        SCHEMA.get_or_init(|| Self::parse(include_str!("schema/msforms.txt")))
    }

    /// The controls of Visual Basic 6.
    pub fn classic() -> &'static Self {
        static SCHEMA: OnceLock<Schema> = OnceLock::new();
        SCHEMA.get_or_init(|| Self::parse(include_str!("schema/vb.txt")))
    }

    pub fn class(&self, name: &str) -> Option<&ItemClass> {
        self.classes.iter().find(|own| own.name.eq_ignore_ascii_case(name))
    }

    fn parse(text: &'static str) -> Self {
        let mut schema = Self { name: "", title: "", classes: Vec::new(), enumerations: Vec::new() };
        let mut groups: Vec<Part> = Vec::new();
        let lines = || text.lines().filter(|line| !line.trim_start().starts_with('#') && !line.trim().is_empty());
        for line in lines() {
            let Some((word, rest)) = line.split_once(' ').filter(|(word, _)| !word.is_empty()) else {
                if let Some(part) = groups.last_mut() {
                    part.add(line.trim());
                }
                continue;
            };
            match word {
                "library" => (schema.name, schema.title) = rest.split_once(' ').unwrap_or((rest, rest)),
                "enum" => {
                    let Some((name, members)) = rest.split_once(" = ") else { continue };
                    let member = |text: &str| {
                        let (member, number) = text.trim().rsplit_once(' ')?;
                        let is_whole = member.starts_with("vb");
                        Some((if is_whole { member.to_owned() } else { format!("{name}{member}") }, number.parse().ok()?))
                    };
                    schema.enumerations.push((name, members.split(',').filter_map(member).collect()));
                }
                _ => groups.push(Part { is_class: word == "class", head: rest, ..Part::default() }),
            }
        }
        for part in groups.iter().filter(|part| part.is_class) {
            let mut words = part.head.split(' ');
            let name = words.next().unwrap_or_default();
            let mut class = ItemClass {
                library: schema.name,
                name,
                array: format!("{name}Array"),
                number: words.next().and_then(|number| number.parse().ok()).unwrap_or_default(),
                guid: words.next().unwrap_or_default(),
                default: words.next().filter(|name| !name.is_empty()),
                properties: Vec::new(),
                methods: Vec::new(),
                events: Vec::new(),
            };
            part.fill(&groups, &schema.enumerations, &mut class);
            class.properties.sort_by(|one, two| order(one.name, two.name));
            schema.classes.push(class);
        }
        schema
    }
}

/// A group or a class as it is written.
#[derive(Default)]
struct Part {
    is_class: bool,
    head: &'static str,
    with: Vec<&'static str>,
    properties: Vec<&'static str>,
    methods: Vec<&'static str>,
    events: Vec<&'static str>,
}

/// The name that a signature begins with.
fn name_of(signature: &'static str) -> &'static str {
    signature.split(['(', ' ']).next().unwrap_or(signature)
}

impl Part {
    fn add(&mut self, line: &'static str) {
        match line.split_once(' ') {
            Some(("with", groups)) => self.with.extend(groups.split(',').map(str::trim)),
            Some(("do", signature)) => self.methods.push(signature),
            Some(("on", signature)) => self.events.push(signature),
            _ => self.properties.push(line),
        }
    }

    /// Adds what the part has, with what its groups have. Its own members take the place of theirs.
    fn fill(&self, groups: &[Self], enumerations: &[(&'static str, Vec<(String, i32)>)], class: &mut ItemClass) {
        for name in &self.with {
            if let Some(group) = groups.iter().find(|own| !own.is_class && own.head == *name) {
                group.fill(groups, enumerations, class);
            }
        }
        for property in self.properties.iter().filter_map(|line| property_of(line, enumerations)) {
            class.properties.retain(|own| own.name != property.name);
            class.properties.push(property);
        }
        for (own, all) in [(&self.methods, &mut class.methods), (&self.events, &mut class.events)] {
            for signature in own {
                all.retain(|other| name_of(other) != name_of(signature));
                all.push(signature);
            }
        }
    }
}

fn setting_of(text: &'static str) -> Setting {
    match text {
        "True" => Setting::Flag(true),
        "False" => Setting::Flag(false),
        _ => {
            if let Some(text) = text.strip_prefix('"') {
                return Setting::Text(text.trim_end_matches('"'));
            }
            let hexadecimal = text.strip_prefix("&H").and_then(|digits| u32::from_str_radix(digits, 16).ok());
            match (hexadecimal, text.parse::<i32>(), text.parse::<f64>()) {
                (Some(number), ..) => Setting::Whole(number as i32),
                (_, Ok(number), _) => Setting::Whole(number),
                (_, _, Ok(number)) => Setting::Number(number),
                _ => Setting::Nothing,
            }
        }
    }
}

/// Reads `Name As Type = 1 -> 2 {1 One|2 Two} ; Category letters`.
fn property_of(line: &'static str, enumerations: &[(&'static str, Vec<(String, i32)>)]) -> Option<PropertyInfo> {
    let (declaration, group) = line.rsplit_once(" ; ")?;
    let (category, letters) = group.trim().split_once(' ').unwrap_or((group.trim(), ""));
    let (declaration, captions) = match declaration.split_once(" {") {
        Some((declaration, captions)) => (declaration, captions.trim_end().trim_end_matches('}')),
        None => (declaration, ""),
    };
    let (declaration, at_first) = match declaration.split_once(" -> ") {
        Some((declaration, value)) => (declaration, Some(setting_of(value.trim()))),
        None => (declaration, None),
    };
    let (signature, usual) = match declaration.split_once(" = ") {
        Some((signature, value)) => (signature.trim(), setting_of(value.trim())),
        None => (declaration.trim(), Setting::Nothing),
    };
    let named = |type_name: &str| enumerations.iter().find(|own| own.0 == type_name);
    let type_name = signature.rsplit_once(" As ")?.1;
    let caption = |text: &str| {
        let (number, name) = text.split_once(' ').unwrap_or((text, ""));
        Some((number.parse().ok()?, name.to_owned()))
    };
    let mut choices: Vec<(i32, String)> = captions.split('|').filter_map(caption).collect();
    let kind = match type_name {
        "Boolean" => Kind::Flag,
        "String" => Kind::Text,
        "OLE_COLOR" => Kind::Color,
        "Integer" if choices.is_empty() => Kind::Short,
        "Long" if choices.is_empty() => Kind::Long,
        "Integer" | "Long" => Kind::Choice,
        "Single" => Kind::Number,
        "Currency" => Kind::Money,
        "Variant" => Kind::Any,
        "stdole.StdPicture" => Kind::Picture,
        "stdole.StdFont" => Kind::Font,
        _ => match named(type_name) {
            Some((_, members)) => {
                choices = members.iter().map(|(name, number)| (*number, name.clone())).collect();
                Kind::Choice
            }
            None => Kind::Object,
        },
    };
    Some(PropertyInfo {
        name: name_of(signature),
        signature,
        kind,
        usual,
        at_first,
        category,
        choices,
        is_read_only: letters.contains('o'),
        is_for_programs: letters.contains('r'),
        is_hidden: letters.contains('h'),
        is_fixed: letters.contains('d'),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_class_is_described() {
        let (schema, classic) = (Schema::office(), Schema::classic());
        assert_eq!((schema.name, schema.title), ("MSForms", "Microsoft Forms 2.0 Object Library"));
        assert_eq!((classic.name, classic.title), ("VB", "Visual Basic objects and procedures"));
        for class in schema.classes.iter().chain(&classic.classes) {
            assert!(class.guid.len() == 38 || class.is_classic(), "{}", class.name);
            for property in &class.properties {
                assert_eq!(class.property(&property.name.to_uppercase()).map(|own| own.name), Some(property.name));
                // A type that is not known would be an object.
                let objects = ["Controls", "Control", "Object", "Pages", "Page", "Tabs", "Tab"];
                let type_name = property.signature.rsplit(' ').next().unwrap();
                assert!(property.kind != Kind::Object || objects.contains(&type_name), "{}", property.signature);
                if property.kind == Kind::Choice {
                    let Setting::Whole(usual) = property.usual else { panic!("{}.{}", class.name, property.name) };
                    assert!(property.choices.iter().any(|(number, _)| *number == usual), "{}.{}", class.name, property.name);
                }
            }
            if let Some(name) = class.default {
                assert!(class.property(name).is_some(), "{}.{name}", class.name);
            }
        }
        let text_box = schema.class("textbox").unwrap();
        let effect = text_box.property("SpecialEffect").unwrap();
        assert_eq!((effect.usual, effect.choices[2].1.as_str()), (Setting::Whole(2), "fmSpecialEffectSunken"));
        assert_eq!(text_box.property("BackColor").unwrap().usual, Setting::Whole(0x8000_0005_u32 as i32));
        assert!(text_box.has_event("keypress") && !text_box.is_container() && !text_box.is_form());
        let form = schema.class("UserForm").unwrap();
        assert!(form.is_container() && form.is_form() && form.has_event("QueryClose"));
        let list = schema.class("ComboBox").unwrap();
        assert!(list.property("List").unwrap().has_arguments() && !list.property("Text").unwrap().has_arguments());
        assert_eq!(list.property("ShowDropButtonWhen").unwrap().first(), Setting::Whole(2));
    }
}
