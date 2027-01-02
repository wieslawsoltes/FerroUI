//! The values of records as properties that a program sees, and back.

use super::fields::{Raw, Reader, Record, STANDARD_FONT, TEXT_FONT};
use super::tables::{self, EDITABLE, INPUT_MODE, VARIOUS};
use super::Result;
use crate::schema::{ItemClass, Kind, Setting};
use ferroui_visualbasic_project::{CodePage, DesignerNode, Property, PropertyValue, Resource, Resources};

/// The property with the number of a control in the file.
pub(crate) const ID: &str = "_ID";
/// The bits of a control in a form that no property stands for.
const SITE_FLAGS: &str = "_SiteFlags";
/// The units of files in a point: hundredths of a millimeter.
const UNITS: f64 = 2540.0 / 72.0;
/// The places of a picture beside a title, in the order of `fmPicturePosition`.
const PICTURE_PLACES: [i32; 13] =
    [0x2_0000, 0x5_0003, 0x8_0006, 0x2, 0x3_0005, 0x6_0008, 0x6_0000, 0x7_0001, 0x8_0002, 0x6, 0x1_0007, 0x2_0008, 0x4_0004];
/// What a control of Office has in its site at first: it can be reached, it is visible, it is in
/// the common stream, and it has its own size.
const SITE_USUAL: i32 = 0x33;
/// The controls in it belong to the form as well.
const IS_SHARED: i32 = 1 << 18;

/// The pictures of a form while it is read.
#[derive(Default)]
pub(crate) struct Shelf {
    pub bytes: Vec<u8>,
}

impl Shelf {
    pub fn add(&mut self, data: &[u8]) -> PropertyValue {
        let place = Resource::Picture(data.to_vec()).add_to(&mut self.bytes, CodePage::default());
        PropertyValue::Resource { file: String::new(), place, is_text: false }
    }

    pub fn add_list(&mut self, entries: Vec<String>) -> PropertyValue {
        let place = Resource::List(entries).add_to(&mut self.bytes, CodePage::default());
        PropertyValue::Resource { file: String::new(), place, is_text: false }
    }

    /// Adds a text with several lines.
    pub fn add_text(&mut self, text: &str) -> PropertyValue {
        let place = Resource::Text(text.to_owned()).add_to(&mut self.bytes, CodePage::default());
        PropertyValue::Resource { file: String::new(), place, is_text: true }
    }
}

pub(super) fn number_of(node: &DesignerNode, name: &str) -> Option<f64> {
    node.property(name)?.number()
}

/// Points as Office shows them: to a twentieth.
pub(super) fn rounded(points: f64) -> f64 {
    (points * 20.0).round() / 20.0
}

/// A number in the shortest way.
pub(crate) fn real(number: f64) -> PropertyValue {
    if number.fract() == 0.0 && number.abs() < 1e9 {
        PropertyValue::Whole(number as i32)
    } else {
        PropertyValue::Number(number)
    }
}

fn points(units: i32) -> PropertyValue {
    real(rounded(f64::from(units) / UNITS))
}

fn units(points: f64) -> i32 {
    (points * UNITS).round() as i32
}

/// Whether a value is the one that files leave out.
pub(crate) fn is_usual(class: &ItemClass, name: &str, value: &PropertyValue) -> bool {
    let Some(property) = class.property(name) else { return false };
    match (property.usual, value) {
        (Setting::Nothing, PropertyValue::Text(text)) => text.is_empty(),
        (Setting::Text(usual), PropertyValue::Text(text)) => usual == text,
        (Setting::Flag(usual), value) => value.number().is_some_and(|number| (number != 0.0) == usual),
        (Setting::Whole(usual), PropertyValue::Hexadecimal(number)) => usual as u32 == *number,
        (Setting::Whole(usual), value) => value.number() == Some(f64::from(usual)),
        (Setting::Number(usual), value) => value.number() == Some(usual),
        _ => false,
    }
}

/// The class of a control that shows texts, by the number in its record.
pub(super) fn class_of_display(style: Option<i32>) -> &'static str {
    match style.unwrap_or(1) {
        2 => "ListBox",
        3 | 7 => "ComboBox",
        4 => "CheckBox",
        5 => "OptionButton",
        6 => "ToggleButton",
        _ => "TextBox",
    }
}

fn is_choice(class: &ItemClass) -> bool {
    matches!(class.name, "CheckBox" | "OptionButton" | "ToggleButton")
}

fn is_surface(class: &ItemClass) -> bool {
    class.is_container()
}

/// The bits of `VariousPropertyBits` that a class has when the record has none.
fn usual_bits(class: &ItemClass) -> u32 {
    match class.name {
        "Label" => 0x0080_001B,
        "CommandButton" | "Image" | "ScrollBar" | "SpinButton" | "TabStrip" | "MultiPage" => 0x0000_001B,
        _ => 0x2C80_081B,
    }
}

/// Gives a control the properties of its record.
pub(super) fn take(node: &mut DesignerNode, class: &ItemClass, record: &Record, shelf: &mut Shelf) {
    for (name, raw) in &record.0 {
        let value = match (*name, raw) {
            ("VariousPropertyBits", Raw::Number(bits)) => {
                take_bits(node, class, *bits as u32);
                continue;
            }
            ("Size" | "DisplayedSize", Raw::Pair(width, height)) => {
                node.set("Width", Some(points(*width)));
                node.set("Height", Some(points(*height)));
                continue;
            }
            ("LogicalSize", Raw::Pair(width, height)) => {
                let shown = record.pair("DisplayedSize").unwrap_or((4000, 3000));
                for (name, size, shown) in [("ScrollWidth", *width, shown.0), ("ScrollHeight", *height, shown.1)] {
                    if size != 0 && size != shown {
                        node.set(name, Some(points(size)));
                    }
                }
                continue;
            }
            ("ScrollPosition", Raw::Pair(left, top)) => {
                node.set("ScrollLeft", Some(points(*left)));
                node.set("ScrollTop", Some(points(*top)));
                continue;
            }
            ("ScrollBars", Raw::Number(bits)) if is_surface(class) => {
                node.set("ScrollBars", (bits & 3 != 0).then_some(PropertyValue::Whole(bits & 3)));
                node.set("KeepScrollBarsVisible", (bits >> 2 & 3 != 3).then_some(PropertyValue::Whole(bits >> 2 & 3)));
                node.set("VerticalScrollBarSide", (bits & 16 != 0).then_some(PropertyValue::Whole(1)));
                continue;
            }
            ("BooleanProperties", Raw::Number(bits)) => {
                node.set("Enabled", (bits & 4 == 0).then_some(PropertyValue::Boolean(false)));
                continue;
            }
            ("PrevEnabled", Raw::Number(0)) => {
                node.set("Enabled", Some(PropertyValue::Boolean(false)));
                continue;
            }
            ("Accelerator" | "PasswordChar", Raw::Number(number)) => {
                let character = u32::try_from(*number).ok().and_then(char::from_u32).filter(|character| *character != '\0');
                (*name, PropertyValue::Text(character.map(String::from).unwrap_or_default()))
            }
            ("PicturePosition", Raw::Number(number)) => {
                let place = PICTURE_PLACES.iter().position(|own| own == number).unwrap_or(7);
                (*name, PropertyValue::Whole(place as i32))
            }
            ("Position" | "ListIndex", Raw::Number(number)) => ("Value", PropertyValue::Whole(*number)),
            ("TabStyle", Raw::Number(number)) => ("Style", PropertyValue::Whole(*number)),
            ("ListWidth" | "TabFixedWidth" | "TabFixedHeight", Raw::Number(number)) => (*name, points(*number)),
            ("DisplayStyle", Raw::Number(7)) => ("Style", PropertyValue::Whole(2)),
            ("MultiSelect", Raw::Number(number)) if is_choice(class) => ("TripleState", PropertyValue::Boolean(*number != 0)),
            ("Value", Raw::Text(text)) if is_choice(class) => match text.as_str() {
                "0" => ("Value", PropertyValue::Boolean(false)),
                "1" => ("Value", PropertyValue::Boolean(true)),
                _ => continue,
            },
            ("TakeFocusOnClick", Raw::Flag) => (*name, PropertyValue::Boolean(false)),
            (_, Raw::Flag) => (*name, PropertyValue::Boolean(true)),
            ("Font", Raw::Blob(kind, data)) => {
                let Some(font) = (if *kind == STANDARD_FONT { standard_font(data) } else { text_font(data) }) else { continue };
                ("Font", font)
            }
            (_, Raw::Blob(_, data)) => (*name, shelf.add(data)),
            ("ShapeCookie", Raw::Number(number)) => ("_ShapeCookie", PropertyValue::Whole(*number)),
            (_, Raw::Number(number)) => match class.property(name).map(|own| own.kind) {
                Some(Kind::Color) => (*name, PropertyValue::Hexadecimal(*number as u32)),
                Some(Kind::Flag) => (*name, PropertyValue::Boolean(*number != 0)),
                Some(_) => (*name, PropertyValue::Whole(*number)),
                None => continue,
            },
            (_, Raw::Text(text)) => (*name, PropertyValue::Text(text.clone())),
            _ => continue,
        };
        if class.property(value.0).is_some() || value.0.starts_with('_') {
            node.set(value.0, Some(value.1));
        }
    }
}

fn take_bits(node: &mut DesignerNode, class: &ItemClass, bits: u32) {
    let usual = usual_bits(class);
    for (bit, name) in VARIOUS {
        let Some(property) = class.property(name).filter(|_| (bits ^ usual) >> bit & 1 == 1) else { continue };
        let is_set = (bits >> bit & 1 == 1) != (*name == "Alignment");
        let value =
            if property.kind == Kind::Flag { PropertyValue::Boolean(is_set) } else { PropertyValue::Whole(i32::from(is_set)) };
        node.set(name, Some(value));
    }
    let mode = bits >> INPUT_MODE & 15;
    if mode != 0 && class.property("IMEMode").is_some() {
        node.set("IMEMode", Some(PropertyValue::Whole(mode as i32)));
    }
}

/// What a font is made of, in the order of files.
fn font(name: &str, size: f64, character_set: i32, weight: i32, effects: u32) -> PropertyValue {
    let flag = |bit: u32| PropertyValue::Boolean(effects >> bit & 1 == 1);
    let properties = vec![
        Property::new("Name", PropertyValue::Text(name.to_owned())),
        Property::new("Size", real(size)),
        Property::new("Charset", PropertyValue::Whole(character_set)),
        Property::new("Weight", PropertyValue::Whole(weight)),
        Property::new("Underline", flag(2)),
        Property::new("Italic", flag(1)),
        Property::new("Strikethrough", flag(3)),
    ];
    PropertyValue::Group { class: None, properties }
}

fn standard_font(data: &[u8]) -> Option<PropertyValue> {
    let (head, name) = data.split_at_checked(11)?;
    let word = |at: usize| i32::from(i16::from_le_bytes([head[at], head[at + 1]]));
    let height = u32::from_le_bytes([head[6], head[7], head[8], head[9]]);
    let size = (f64::from(height) / 2500.0).round() / 4.0;
    Some(font(&CodePage::default().decode(name), size, word(1), word(4), u32::from(head[3])))
}

fn text_font(data: &[u8]) -> Option<PropertyValue> {
    let record = Reader::new(data).record(tables::TEXT_PROPERTIES, false).ok()?;
    Some(font_of(&record))
}

fn font_of(record: &Record) -> PropertyValue {
    let number = |name: &str, usual: i32| record.number(name).unwrap_or(usual);
    let effects = number("FontEffects", 0) as u32;
    let weight = number("FontWeight", if effects & 1 == 1 { 700 } else { 400 });
    // Sizes are written in twentieths of a point, and are quarters of one.
    let size = (f64::from(number("FontHeight", 160)) / 5.0).round() / 4.0;
    font(record.text("FontName").unwrap_or("MS Sans Serif"), size, number("FontCharSet", 1), weight, effects)
}

fn has_text(class: &ItemClass) -> bool {
    class.property("Font").is_some() && !is_surface(class)
}

/// Reads what is behind the record of a control: its font, and the widths of its columns.
pub(super) fn take_behind(node: &mut DesignerNode, class: &ItemClass, record: &Record, reader: &mut Reader<'_>) -> Result<()> {
    if !has_text(class) || reader.rest().is_empty() {
        return Ok(());
    }
    let text = reader.record(tables::TEXT_PROPERTIES, false)?;
    node.set("Font", Some(font_of(&text)));
    if class.property("TextAlign").is_some() {
        let align = match text.number("ParagraphAlign") {
            Some(2) => 3,
            Some(3) => 2,
            _ => 1,
        };
        node.set("TextAlign", (align != 1).then_some(PropertyValue::Whole(align)));
    }
    let count = record.number("cColumnInfo").unwrap_or_default();
    let mut widths = Vec::new();
    for _ in 0..count {
        let width = reader.record(tables::COLUMN, false)?.number("Width");
        widths.push(
            width
                .filter(|width| *width >= 0)
                .map_or_else(String::new, |width| format!("{} pt", rounded(f64::from(width) / UNITS))),
        );
    }
    if !widths.is_empty() {
        node.set("ColumnWidths", Some(PropertyValue::Text(widths.join(";"))));
    }
    Ok(())
}

/// Gives a control what the form says of it.
pub(super) fn take_site(node: &mut DesignerNode, record: &Record) {
    for (name, raw) in &record.0 {
        let value = match raw {
            Raw::Pair(left, top) => {
                node.set("Left", Some(points(*left)));
                node.set("Top", Some(points(*top)));
                continue;
            }
            Raw::Text(text) => PropertyValue::Text(text.clone()),
            Raw::Number(number) => PropertyValue::Whole(*number),
            _ => continue,
        };
        match *name {
            "Tag" | "ControlTipText" | "ControlSource" | "RowSource" | "HelpContextID" | "TabIndex" => {
                node.set(name, Some(value))
            }
            "ID" => node.set(ID, Some(value)),
            "GroupID" => node.set("_GroupID", Some(value)),
            "RuntimeLicKey" => node.set("_License", Some(value)),
            _ => {}
        }
    }
    let bits = record.number("BitFlags").unwrap_or(SITE_USUAL);
    let class = super::class_of(node);
    let has = |name: &str| class.is_none_or(|class| class.property(name).is_some());
    for (bit, name, usual) in [(0, "TabStop", true), (1, "Visible", true), (2, "Default", false), (3, "Cancel", false)] {
        let is_set = bits >> bit & 1 == 1;
        if is_set != usual && has(name) {
            node.set(name, Some(PropertyValue::Boolean(is_set)));
        }
    }
    let others = bits & !(0xF | 16 | 32 | IS_SHARED);
    node.set(SITE_FLAGS, (others != 0).then_some(PropertyValue::Whole(others)));
}

/// The flags of the tabs, behind everything else of a control with tabs.
pub(super) fn tab_flags(record: &Record, reader: &mut Reader<'_>) -> Vec<u32> {
    (0..record.number("TabData").unwrap_or_default()).map_while(|_| reader.long().ok()).collect()
}

/// Gives a tab or a page what the arrays of the control say of it.
pub(super) fn take_tab(node: &mut DesignerNode, tabs: &Record, flags: &[u32], at: usize) {
    for (array, name) in
        [("Items", "Caption"), ("TipStrings", "ControlTipText"), ("Tags", "Tag"), ("Accelerators", "Accelerator")]
    {
        if let Some(text) = tabs.texts(array).get(at).filter(|text| !text.is_empty()) {
            node.set(name, Some(PropertyValue::Text(text.clone())));
        }
    }
    let flags = flags.get(at).copied().unwrap_or(3);
    for (bit, name) in [(0, "Visible"), (1, "Enabled")] {
        if flags >> bit & 1 == 0 {
            node.set(name, Some(PropertyValue::Boolean(false)));
        }
    }
}

/// The record of a control with everything that is not as usual.
pub(super) fn give(node: &DesignerNode, class: &ItemClass, table: &[super::fields::Field], resources: &Resources<'_>) -> Record {
    let value = |field: &super::fields::Field| raw_of(node, class, field.2, resources).map(|raw| (field.2, raw));
    Record(table.iter().filter_map(value).collect())
}

/// A value of the record of a control, if it is not the usual one.
pub(super) fn raw_of(node: &DesignerNode, class: &ItemClass, name: &str, resources: &Resources<'_>) -> Option<Raw> {
    let number = |name: &str| number_of(node, name);
    let text = |name: &str| match node.property(name)? {
        PropertyValue::Text(text) => Some(text.clone()),
        PropertyValue::Resource { place, is_text: true, .. } => resources.text(*place),
        other => other.number().map(|number| number.to_string()),
    };
    let is = |name: &str, usual: bool| number(name).map_or(usual, |number| number != 0.0);
    let pair = |one: &str, two: &str| Raw::Pair(units(number(one).unwrap_or(0.0)), units(number(two).unwrap_or(0.0)));
    let unusual = |value: i32, usual: i32| (value != usual).then_some(Raw::Number(value));
    match name {
        "VariousPropertyBits" => unusual(bits_of(node, class) as i32, usual_bits(class) as i32),
        "Size" | "DisplayedSize" => Some(pair("Width", "Height")),
        "LogicalSize" => {
            let own = |name: &str, shown: &str| number(name).filter(|size| *size > 0.0).or_else(|| number(shown)).unwrap_or(0.0);
            Some(Raw::Pair(units(own("ScrollWidth", "Width")), units(own("ScrollHeight", "Height"))))
        }
        "ScrollPosition" => Some(pair("ScrollLeft", "ScrollTop")).filter(|raw| *raw != Raw::Pair(0, 0)),
        "ScrollBars" if is_surface(class) => {
            let kept = number("KeepScrollBarsVisible").unwrap_or(3.0) as i32 & 3;
            let bits = number("ScrollBars").unwrap_or(0.0) as i32 & 3 | kept << 2;
            unusual(bits | if is("VerticalScrollBarSide", false) { 16 } else { 0 }, 12)
        }
        "BooleanProperties" => (!is("Enabled", true)).then_some(Raw::Number(0)),
        "PrevEnabled" | "NextEnabled" => (!is("Enabled", true)).then_some(Raw::Number(0)),
        "Accelerator" | "PasswordChar" => {
            let character = text(name)?.encode_utf16().next()?;
            Some(Raw::Number(i32::from(character)))
        }
        "PicturePosition" => unusual(*PICTURE_PLACES.get(number(name)? as usize)?, PICTURE_PLACES[7]),
        "Position" => unusual(number("Value")? as i32, 0),
        "ListIndex" => unusual(number("Value")? as i32, -1),
        "TabStyle" => unusual(number("Style")? as i32, 0),
        "ListWidth" | "TabFixedWidth" | "TabFixedHeight" => unusual(units(measure(node.property(name)?)?), 0),
        "DisplayStyle" => {
            let style = match class.name {
                "ListBox" => 2,
                "ComboBox" if number("Style") == Some(2.0) => 7,
                "ComboBox" => 3,
                "CheckBox" => 4,
                "OptionButton" => 5,
                "ToggleButton" => 6,
                _ => 1,
            };
            unusual(style, 1)
        }
        "ScrollBars" if class.name == "ListBox" => Some(Raw::Number(3)),
        "MultiSelect" if is_choice(class) => is("TripleState", false).then_some(Raw::Number(1)),
        "Value" if is_choice(class) => match node.property(name)? {
            PropertyValue::Text(text) => match text.to_ascii_lowercase().as_str() {
                "true" | "1" | "-1" => Some(Raw::Text("1".into())),
                "false" | "0" => Some(Raw::Text("0".into())),
                _ => None,
            },
            value => Some(Raw::Text(if value.number()? == 0.0 { "0" } else { "1" }.into())),
        },
        "Value" => text("Value").or_else(|| text("Text")).filter(|text| !text.is_empty()).map(Raw::Text),
        "cColumnInfo" => unusual(columns(node).len() as i32, 0),
        "TakeFocusOnClick" => (!is(name, true)).then_some(Raw::Flag),
        "AutoSize" | "MultiRow" | "PictureTiling" => is(name, false).then_some(Raw::Flag),
        "ProportionalThumb" => (!is(name, true)).then_some(Raw::Number(0)),
        "Font" => give_font(node),
        "Picture" | "MouseIcon" => match node.property(name)? {
            PropertyValue::Resource { place, .. } => Some(Raw::Blob(super::fields::PICTURE, resources.picture(*place)?)),
            _ => None,
        },
        "DrawBuffer" => Some(Raw::Number(number(name).unwrap_or(32000.0).clamp(16_000.0, 1_048_576.0) as i32)),
        "ShapeCookie" => unusual(number("_ShapeCookie")? as i32, 0),
        "GroupCnt" => {
            let of = |child: &DesignerNode| number_of(child, "_GroupID").unwrap_or(0.0) as i32;
            unusual(node.children.iter().map(of).max()?, 0)
        }
        "NewVersion" => Some(Raw::Flag),
        // The tabs of a control, or its pages.
        "Items" => give_tabs(node, "Caption", true),
        "TipStrings" => give_tabs(node, "ControlTipText", false),
        "Tags" => give_tabs(node, "Tag", false),
        "Accelerators" => give_tabs(node, "Accelerator", false),
        "TabNames" => Some(Raw::Texts(node.children.iter().map(|tab| tab.name.clone()).collect())),
        "TabsAllocated" | "TabData" => unusual(node.children.len() as i32, 0),
        // A form has its title elsewhere.
        "Caption" if class.is_form() => None,
        _ => {
            let (property, value) = (class.property(name)?, node.property(name)?);
            if is_usual(class, name, value) {
                return None;
            }
            match property.kind {
                Kind::Text => text(name).filter(|text| !text.is_empty()).map(Raw::Text),
                Kind::Color => match value {
                    PropertyValue::Hexadecimal(color) => Some(Raw::Number(*color as i32)),
                    value => Some(Raw::Number(value.number()? as i64 as i32)),
                },
                Kind::Flag => Some(Raw::Number(i32::from(value.number()? != 0.0))),
                _ => Some(Raw::Number(value.number()? as i32)),
            }
        }
    }
}

fn bits_of(node: &DesignerNode, class: &ItemClass) -> u32 {
    let mut bits = usual_bits(class);
    let mut put = |bit: u8, is_set: bool| bits = bits & !(1 << bit) | u32::from(is_set) << bit;
    for (bit, name) in VARIOUS {
        if class.property(name).is_none() || (*name == "AutoSize" && class.name == "Image") {
            continue;
        }
        if let Some(number) = number_of(node, name) {
            put(*bit, (number != 0.0) != (*name == "Alignment"));
        }
    }
    let can_write = class.name == "TextBox" || (class.name == "ComboBox" && number_of(node, "Style") != Some(2.0));
    put(EDITABLE, can_write);
    let mode = number_of(node, "IMEMode").map_or(0, |mode| mode as u32 & 15);
    bits & !(15 << INPUT_MODE) | mode << INPUT_MODE
}

fn give_tabs(node: &DesignerNode, name: &str, always: bool) -> Option<Raw> {
    let text = |tab: &DesignerNode| match tab.property(name) {
        Some(PropertyValue::Text(text)) => text.clone(),
        _ => String::new(),
    };
    let texts: Vec<String> = node.children.iter().map(text).collect();
    (always || texts.iter().any(|text| !text.is_empty())).then_some(Raw::Texts(texts))
}

/// A length as a program can write it: a number of points, or a text such as `2 cm`.
pub(crate) fn measure(value: &PropertyValue) -> Option<f64> {
    match value {
        PropertyValue::Text(text) => parse_length(text),
        value => value.number(),
    }
}

/// Reads `72`, `72 pt`, `1 in` or `2.54 cm`, in points.
pub(crate) fn parse_length(text: &str) -> Option<f64> {
    let text = text.trim();
    let end = text.find(|character: char| character.is_ascii_alphabetic()).unwrap_or(text.len());
    let number: f64 = text[..end].trim().replace(',', ".").parse().ok()?;
    let unit = match text[end..].trim().to_ascii_lowercase().as_str() {
        "" | "pt" => 1.0,
        "in" => 72.0,
        "cm" => 72.0 / 2.54,
        _ => return None,
    };
    Some(number * unit)
}

/// The widths of the columns of a list, with `None` where the control chooses them.
fn columns(node: &DesignerNode) -> Vec<Option<f64>> {
    match node.property("ColumnWidths") {
        Some(PropertyValue::Text(text)) if !text.trim().is_empty() => text.split(';').map(parse_length).collect(),
        Some(value) => value.number().map(Some).into_iter().collect(),
        None => Vec::new(),
    }
}

/// What a font of a control is made of.
struct Font {
    name: String,
    size: f64,
    character_set: i32,
    weight: i32,
    /// Bold, italic, underlined and struck through, from the first bit on.
    effects: u32,
}

fn read_font(node: &DesignerNode) -> Font {
    let mut font = Font { name: "Tahoma".into(), size: 8.25, character_set: 0, weight: 400, effects: 0 };
    let Some(PropertyValue::Group { properties, .. }) = node.property("Font") else { return font };
    for property in properties {
        let number = property.value.number().unwrap_or_default();
        match (property.name.as_str(), &property.value) {
            ("Name", PropertyValue::Text(name)) => font.name.clone_from(name),
            ("Size", _) => font.size = number,
            ("Charset", _) => font.character_set = number as i32,
            ("Weight", _) => font.weight = number as i32,
            ("Italic", _) => font.effects |= u32::from(number != 0.0) << 1,
            ("Underline", _) => font.effects |= u32::from(number != 0.0) << 2,
            ("Strikethrough", _) => font.effects |= u32::from(number != 0.0) << 3,
            _ => {}
        }
    }
    font.effects |= u32::from(font.weight >= 600);
    font
}

/// The font of a surface.
fn give_font(node: &DesignerNode) -> Option<Raw> {
    node.property("Font")?;
    let font = read_font(node);
    if font.name.is_ascii() && font.name.len() < 32 {
        let mut data = vec![1];
        data.extend((font.character_set as i16).to_le_bytes());
        data.push((font.effects & !1) as u8);
        data.extend((font.weight as i16).to_le_bytes());
        data.extend(((font.size * 10_000.0).round() as u32).to_le_bytes());
        data.push(font.name.len() as u8);
        data.extend(font.name.as_bytes());
        return Some(Raw::Blob(STANDARD_FONT, data));
    }
    let record = text_record(&font, 1).write(tables::TEXT_PROPERTIES, [0, 2], false, 0).ok()?;
    Some(Raw::Blob(TEXT_FONT, record))
}

fn text_record(font: &Font, align: i32) -> Record {
    let mut record = Record::default();
    record.push("FontName", Raw::Text(font.name.clone()));
    let mut push = |name: &'static str, value: i32, usual: i32| {
        if value != usual {
            record.push(name, Raw::Number(value));
        }
    };
    push("FontEffects", font.effects as i32, 0);
    push("FontHeight", (font.size * 20.0).round() as i32, 160);
    push("FontCharSet", font.character_set, 1);
    push("FontPitchAndFamily", 2, 0);
    push("ParagraphAlign", align, 1);
    push("FontWeight", font.weight, 400);
    record
}

/// What is behind the record of a control.
pub(super) fn give_behind(node: &DesignerNode, class: &ItemClass) -> Result<Vec<u8>> {
    if !has_text(class) {
        return Ok(Vec::new());
    }
    let align = match number_of(node, "TextAlign").map(|align| align as i32) {
        Some(2) => 3,
        Some(3) => 2,
        // The title of a button is in the middle, and it has no property for that.
        _ if class.name == "CommandButton" => 3,
        _ => 1,
    };
    let mut bytes = text_record(&read_font(node), align).write(tables::TEXT_PROPERTIES, [0, 2], false, 0)?;
    if class.property("ColumnWidths").is_some() {
        for width in columns(node) {
            let mut column = Record::default();
            if let Some(width) = width {
                column.push("Width", Raw::Number(units(width)));
            }
            bytes.extend(column.write(tables::COLUMN, [0, 2], false, 0)?);
        }
    }
    if class.name == "TabStrip" {
        for tab in &node.children {
            let is = |name: &str| u32::from(number_of(tab, name) != Some(0.0));
            bytes.extend((is("Visible") | is("Enabled") << 1).to_le_bytes());
        }
    }
    Ok(bytes)
}

/// What the form says of a control.
pub(super) fn give_site(node: &DesignerNode, class: i32, size: usize, is_streamed: bool) -> Record {
    let mut record = Record::default();
    let number = |name: &str| number_of(node, name).map_or(0, |number| number as i32);
    for (name, property) in [
        ("Name", ""),
        ("Tag", "Tag"),
        ("ControlTipText", "ControlTipText"),
        ("RuntimeLicKey", "_License"),
        ("ControlSource", "ControlSource"),
        ("RowSource", "RowSource"),
    ] {
        let text = match node.property(property) {
            _ if property.is_empty() => node.name.clone(),
            Some(PropertyValue::Text(text)) => text.clone(),
            _ => continue,
        };
        if !text.is_empty() {
            record.push(name, Raw::Text(text));
        }
    }
    let own = super::class_of(node);
    let is = |name: &str, usual: bool| {
        let has = own.is_none_or(|own| own.property(name).is_some());
        i32::from(has && number_of(node, name).map_or(usual, |number| number != 0.0))
    };
    let mut flags = is("TabStop", true) | is("Visible", true) << 1 | is("Default", false) << 2 | is("Cancel", false) << 3;
    flags |= 32 | i32::from(is_streamed) << 4 | number(SITE_FLAGS);
    if own.is_some() && !is_streamed {
        flags |= IS_SHARED;
    }
    let size = if is_streamed { size as i32 } else { 0 };
    for (name, value, usual) in [
        ("ID", number(ID), 0),
        ("HelpContextID", number("HelpContextID"), 0),
        ("BitFlags", flags, SITE_USUAL),
        ("ObjectStreamSize", size, 0),
        ("TabIndex", number_of(node, "TabIndex").map_or(-1, |at| at as i32), -1),
        ("ClsidCacheIndex", class, 0x7FFF),
        ("GroupID", number("_GroupID"), 0),
    ] {
        if value != usual {
            record.push(name, Raw::Number(value));
        }
    }
    let place = |name: &str| units(number_of(node, name).unwrap_or(0.0));
    record.push("Position", Raw::Pair(place("Left"), place("Top")));
    record
}
