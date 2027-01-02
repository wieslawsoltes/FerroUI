//! Form controls. Four parts speak of one: the worksheet names it, a part of its own has its values,
//! the drawing part has a hidden shape with its text, and the drawing for older versions has all of
//! that once more. Its number is the same in all of them. Files of Excel 2007 only have the last.

use crate::comments::{empty_shapes, write_cells};
use crate::drawings::{find_local, read_marker, update_properties, write_marker, DrawingObject};
use crate::embedded::{entry_of, number_of, read_client, read_place, shape_number};
use crate::sheet::SheetSource;
use crate::text::{encode_text, hex_color, parse_flag, read_formula, Attributes, Build};
use ferroui_openxml::compatibility::alternate;
use ferroui_openxml::xml::Node;
use ferroui_openxml::{rel, Element, Ns, Package, SmallStr};
use ferroui_spreadsheet_core::control::{CheckState, ControlKind, FormControl, ListSelection};
use ferroui_spreadsheet_core::drawing::{Anchor, AnchorBehavior, Drawing, DrawingContent, Marker};
use ferroui_spreadsheet_core::formula::Expression;
use ferroui_spreadsheet_core::style::{Font, Underline};
use ferroui_spreadsheet_core::{Color, Worksheet};
use std::sync::Arc;

/// The kind in the part of a control, and in the drawing for older versions.
const KINDS: [(ControlKind, &str, &str); 9] = [
    (ControlKind::Button, "Button", "Button"),
    (ControlKind::CheckBox, "CheckBox", "Checkbox"),
    (ControlKind::DropDown, "Drop", "Drop"),
    (ControlKind::GroupBox, "GBox", "GBox"),
    (ControlKind::Label, "Label", "Label"),
    (ControlKind::ListBox, "List", "List"),
    (ControlKind::OptionButton, "Radio", "Radio"),
    (ControlKind::ScrollBar, "Scroll", "Scroll"),
    (ControlKind::SpinButton, "Spin", "Spin"),
];

/// The names of the values in the part of a control, and in the drawing for older versions.
const NAMES: [(&str, &str); 17] = [
    ("checked", "Checked"),
    ("dropLines", "DropLines"),
    ("firstButton", "FirstButton"),
    ("fmlaLink", "FmlaLink"),
    ("fmlaRange", "FmlaRange"),
    ("fmlaTxbx", "FmlaTxbx"),
    ("horiz", "Horiz"),
    ("inc", "Inc"),
    ("max", "Max"),
    ("min", "Min"),
    ("multiSel", "MultiSel"),
    ("noThreeD", "NoThreeD"),
    ("noThreeD2", "NoThreeD2"),
    ("page", "Page"),
    ("sel", "Sel"),
    ("seltype", "SelType"),
    ("val", "Val"),
];

/// Those that are there or not in the drawing for older versions.
const FLAGS: [&str; 4] = ["firstButton", "horiz", "noThreeD", "noThreeD2"];

/// The shape of a control in the drawing for older versions.
const SHAPE_TYPE: &str = "_x0000_t201";

/// A form control as it was in a file.
#[derive(Clone, Debug)]
pub(crate) struct ControlEntry {
    /// The number of its drawing.
    pub id: u32,
    control: Arc<FormControl>,
    /// The hidden shape in the drawing part.
    place: Option<Arc<DrawingObject>>,
    /// What the worksheet part has of it.
    item: Option<Element>,
    properties: Option<Element>,
    shape: Option<Element>,
}

/// A form control as it is written.
pub(crate) struct WrittenControl {
    /// The number of its drawing in the model. That in the file can be another one.
    pub id: u32,
    /// What the worksheet part has of it, whose relationship is not there yet.
    item: Element,
    pub properties: Element,
    pub shape: Element,
    /// The hidden shape in the drawing part.
    pub place: Element,
}

fn data_of(shape: &Element) -> Option<&Element> {
    shape.child_local("ClientData")
}

/// What the files have of a control: the part of its own, or the drawing for older versions.
#[derive(Clone, Copy)]
struct Values<'a> {
    properties: Option<&'a Element>,
    data: Option<&'a Element>,
}

impl Values<'_> {
    fn kind(self) -> Option<ControlKind> {
        let (name, is_new) = match (self.properties, self.data) {
            (Some(properties), _) => (properties.attr("objectType")?, true),
            (None, data) => (data?.attr("ObjectType")?, false),
        };
        KINDS.iter().find(|(_, new, old)| name == if is_new { *new } else { *old }).map(|(kind, ..)| *kind)
    }

    fn text(self, name: &str) -> Option<String> {
        if let Some(properties) = self.properties {
            return properties.attr(name).map(|text| crate::text::decode_text(text).into_owned());
        }
        let (_, old) = NAMES.iter().find(|(known, _)| *known == name)?;
        self.data?.child_local(old).map(|child| child.text().trim().to_owned())
    }

    fn number(self, name: &str) -> Option<u32> {
        self.text(name)?.trim().parse::<u32>().ok()
    }

    fn flag(self, name: &str) -> bool {
        // An element without a text says that it is so.
        self.text(name).is_some_and(|text| text.is_empty() || parse_flag(&text.to_ascii_lowercase()) || text == "t")
    }

    fn formula(self, name: &str) -> Option<Arc<Expression>> {
        self.text(name).filter(|text| !text.trim().is_empty()).map(|text| Arc::new(read_formula(text.trim())))
    }

    fn read(self, kind: ControlKind) -> FormControl {
        let mut control = FormControl::new(kind);
        let limit = |number: u32| number.min(FormControl::LARGEST);
        control.link = self.formula("fmlaLink").filter(|_| kind.has_link());
        control.source = match kind {
            ControlKind::Label => self.formula("fmlaTxbx"),
            kind if kind.has_items() => self.formula("fmlaRange"),
            _ => None,
        };
        control.state = match self.text("checked").as_deref() {
            Some("Checked" | "1") => CheckState::On,
            Some("Mixed" | "2") => CheckState::Mixed,
            _ => CheckState::Off,
        };
        control.minimum = limit(self.number("min").unwrap_or(0));
        control.maximum = limit(self.number("max").unwrap_or(100));
        control.step = limit(self.number("inc").unwrap_or(1));
        control.page = limit(self.number("page").unwrap_or(10));
        control.is_horizontal = self.flag("horiz");
        control.lines = self.number("dropLines").unwrap_or(8).clamp(1, FormControl::LARGEST);
        let value = self.number("val").unwrap_or(0);
        if kind.has_items() {
            control.first_item = value;
        } else {
            control.value = limit(value);
        }
        control.selection = match self.text("seltype").as_deref() {
            Some("multi" | "Multi") => ListSelection::Multiple,
            Some("extended" | "Extend") => ListSelection::Extended,
            _ => ListSelection::Single,
        };
        let several = self.text("multiSel").filter(|_| control.selection != ListSelection::Single);
        control.selected = match several {
            Some(several) => several.split(',').filter_map(|item| item.trim().parse::<u32>().ok()?.checked_sub(1)).collect(),
            None => self.number("sel").and_then(|item| item.checked_sub(1)).into_iter().collect(),
        };
        control.has_depth = kind.has_depth() && !self.flag("noThreeD") && !self.flag("noThreeD2");
        let items = self.properties.and_then(|properties| properties.child_local("itemLst"));
        control.items = items.into_iter().flat_map(Element::elements).filter_map(|item| item.shared("val")).collect();
        control
    }
}

/// The text of a shape in lines. Spaces that only lay out the file do not count.
fn old_text(element: &Element) -> String {
    fn collect(element: &Element, lines: &mut Vec<String>) {
        for child in &element.children {
            match child {
                Node::Text(text) => match lines.last_mut() {
                    Some(line) => line.push_str(text),
                    None => lines.push(text.to_string()),
                },
                Node::Element(child) => {
                    if child.local == "br" || (child.local == "div" && !lines.is_empty()) {
                        lines.push(String::new());
                    }
                    collect(child, lines);
                }
            }
        }
    }
    let mut lines = Vec::new();
    collect(element, &mut lines);
    lines
        .iter()
        .map(|line| line.split_whitespace().collect::<Vec<_>>().join(" "))
        .collect::<Vec<_>>()
        .join("\n")
        .trim()
        .to_owned()
}

/// The text of a shape in the drawing part, and the font it begins with.
fn read_body(place: &Element, font: &mut Font) -> Option<String> {
    let body = place.child_local("txBody")?;
    let line = |paragraph: &Element| {
        let runs = paragraph.elements().filter(|run| matches!(&*run.local, "r" | "fld" | "br"));
        runs.map(
            |run| if run.local == "br" { "\n".to_owned() } else { run.child_local("t").map(Element::text).unwrap_or_default() },
        )
        .collect::<String>()
    };
    let text = body.elements().filter(|child| child.local == "p").map(line).collect::<Vec<_>>().join("\n");
    if let Some(run) = find_local(body, "rPr") {
        if let Some(size) = run.parsed::<u32>("sz").filter(|size| (100..=40_900).contains(size)) {
            font.size = (f64::from(size) / 100.0).into();
        }
        font.bold = run.flag("b", false);
        font.italic = run.flag("i", false);
        font.strikethrough = run.attr("strike").is_some_and(|strike| strike != "noStrike");
        font.underline = if run.attr("u").is_some_and(|line| line != "none") { Underline::Single } else { Underline::None };
        // A name with a plus sign stands for a font of the theme.
        if let Some(name) =
            run.child_local("latin").and_then(|latin| latin.shared("typeface")).filter(|name| !name.starts_with('+'))
        {
            font.name = name;
        }
        let color = run.child_local("solidFill").and_then(|fill| fill.child_local("srgbClr")?.attr("val").and_then(hex_color));
        font.color = color.map_or(Color::BLACK, |color| Color::Argb(color | 0xFF00_0000));
    }
    Some(text)
}

/// Shows the form controls of a worksheet. `shapes` is its drawing for older versions, from which
/// their shapes are taken out.
pub(crate) fn read_controls(
    package: &Package,
    sheet: (&SheetSource, &str),
    shapes: &mut Option<Element>,
    drawings: &mut Vec<Drawing>,
) -> Vec<ControlEntry> {
    let (source, sheet_uri) = sheet;
    let mut found: Vec<(u32, Option<&Element>, Option<Element>)> = Vec::new();
    for item in source.child("controls").into_iter().flat_map(Element::elements) {
        let Some((id, entry)) = number_of(item).zip(entry_of(item)) else { continue };
        let relationship = entry.attr_ns(Ns::R, "id").and_then(|id| package.rels(sheet_uri).get(id));
        let Some(relationship) = relationship.filter(|item| item.rel_type == rel::CONTROL_PROPERTIES) else { continue };
        let part = package.resolve(sheet_uri, &relationship.id).and_then(|uri| package.part(&uri));
        let Some(properties) = part.and_then(|part| part.element().ok()) else { continue };
        found.push((id, Some(item), Some(properties)));
    }
    for shape in shapes.iter().flat_map(Element::elements) {
        let Some(id) = shape_number(shape) else { continue };
        let is_control = Values { properties: None, data: data_of(shape) }.kind().is_some();
        if is_control && !found.iter().any(|(known, ..)| *known == id) {
            found.push((id, None, None));
        }
    }
    let mut entries = Vec::new();
    for (id, item, properties) in found {
        let shape = shapes.iter().flat_map(Element::elements).find(|shape| shape_number(shape) == Some(id)).cloned();
        let data = shape.as_ref().and_then(data_of);
        let values = Values { properties: properties.as_ref(), data };
        let Some(kind) = values.kind() else { continue };
        let about = item.and_then(entry_of).and_then(|entry| entry.child_local("controlPr"));
        let known = drawings.iter_mut().find(|drawing| drawing.id == id);
        let place = known.as_ref().and_then(|drawing| {
            let DrawingContent::Other(payload) = &drawing.content else { return None };
            payload.as_any().downcast_ref::<DrawingObject>().filter(|_| drawing.is_hidden).cloned().map(Arc::new)
        });
        let mut control = values.read(kind);
        let text = place.as_ref().and_then(|place| read_body(place.content(), &mut control.font));
        let text = text.or_else(|| shape.as_ref()?.child_local("textbox").map(old_text));
        control.text = text.filter(|_| kind.has_text()).unwrap_or_default().into();
        let macro_name = about.and_then(|about| about.shared("macro"));
        let old_macro = || data?.child_local("FmlaMacro").map(|name| name.text().trim().into());
        control.macro_name = macro_name.or_else(old_macro).unwrap_or_else(|| "".into());
        let control = Arc::new(control);
        let content = DrawingContent::Control(control.clone());
        let is_printed = match about {
            Some(about) => about.flag("print", true),
            None => data.and_then(|data| data.child_local("PrintObject")).is_none_or(|flag| !flag.text().starts_with(['F', 'f'])),
        };
        match known {
            Some(drawing) if place.is_some() => {
                drawing.content = content;
                // The shape is only hidden from what shows controls itself.
                drawing.is_hidden = about.is_some_and(|about| about.flag("hidden", false));
                drawing.is_printed = is_printed;
            }
            Some(_) => continue,
            None => {
                let anchor = about.and_then(read_place).or_else(|| read_client(shape.as_ref()?));
                let Some(anchor) = anchor else { continue };
                let name = item.and_then(entry_of).and_then(|entry| entry.shared("name"));
                let name = name.unwrap_or_else(|| format!("{} {}", kind.name(), id % 1_024).into());
                let mut drawing = Drawing { id, is_printed, ..Drawing::new(name, anchor, content) };
                drawing.is_locked = about.is_none_or(|about| about.flag("locked", true));
                drawings.push(drawing);
            }
        }
        if let Some(shapes) = shapes {
            shapes.children.retain(|child| !matches!(child, Node::Element(child) if shape_number(child) == Some(id)));
        }
        entries.push(ControlEntry { id, control, place, item: item.cloned(), properties, shape });
    }
    entries
}

/// Both cells that a control is between, in files that have no other way to say where it is.
fn cells_of(drawing: &Drawing, sheet: &Worksheet) -> (Marker, Marker, AnchorBehavior) {
    match drawing.anchor {
        Anchor::TwoCells { from, to, behavior } => (from, to, behavior),
        Anchor::OneCell { from, width, height } => {
            let (from, to) = write_cells(from, (width, height), sheet);
            (from, to, AnchorBehavior::Move)
        }
        Anchor::Absolute { x, y, width, height } => {
            let corner = Marker { column_offset: x, row_offset: y, ..Marker::default() };
            let (from, to) = write_cells(corner, (width, height), sheet);
            (from, to, AnchorBehavior::Fixed)
        }
    }
}

/// The values of a control under the names of its own part. `None` is what is not written.
fn values_of(control: &FormControl, is_first: bool) -> Vec<(&'static str, Option<String>)> {
    let kind = control.kind;
    let formula = |formula: &Option<Arc<Expression>>| formula.as_ref().map(|formula| formula.to_file_text());
    let number = |number: u32, default: u32| (number != default).then(|| number.to_string());
    let flag = |flag: bool| flag.then(|| "1".to_owned());
    let mut values = Vec::new();
    if matches!(kind, ControlKind::CheckBox | ControlKind::OptionButton) {
        let state = match control.state {
            CheckState::Off => None,
            CheckState::On => Some("Checked".to_owned()),
            CheckState::Mixed => Some("Mixed".to_owned()),
        };
        values.push(("checked", state));
    }
    if kind == ControlKind::OptionButton {
        values.push(("firstButton", flag(is_first)));
    }
    if kind.has_link() {
        values.push(("fmlaLink", formula(&control.link)));
    }
    match kind {
        ControlKind::Label => values.push(("fmlaTxbx", formula(&control.source))),
        kind if kind.has_items() => values.push(("fmlaRange", formula(&control.source))),
        _ => {}
    }
    if kind.has_limits() {
        values.push(("horiz", flag(control.is_horizontal)));
        values.push(("inc", number(control.step, 1)));
        values.push(("max", Some(control.maximum.to_string())));
        values.push(("min", number(control.minimum, 0)));
        values.push(("page", Some(control.page.to_string())));
        values.push(("val", Some(control.value.to_string())));
    }
    if kind.has_items() {
        if kind == ControlKind::DropDown {
            values.push(("dropLines", number(control.lines, 8)));
        }
        let selection = match control.selection {
            ListSelection::Single => None,
            ListSelection::Multiple => Some("multi".to_owned()),
            ListSelection::Extended => Some("extended".to_owned()),
        };
        let places: Vec<String> = control.selected.iter().map(|item| (item + 1).to_string()).collect();
        let several = (selection.is_some() && !places.is_empty()).then(|| places.join(", "));
        values.push(("sel", Some(places.first().cloned().unwrap_or_else(|| "0".to_owned()))));
        values.push(("seltype", selection));
        values.push(("multiSel", several));
        values.push(("val", Some(control.first_item.to_string())));
    }
    if kind.has_depth() {
        // Lists have another name for it, and can have both.
        let (own, other) = if kind.has_items() { ("noThreeD2", "noThreeD") } else { ("noThreeD", "noThreeD2") };
        values.push((own, flag(!control.has_depth)));
        if control.has_depth {
            values.push((other, None));
        }
    }
    values
}

fn write_properties(control: &FormControl, old: Option<&Element>, values: &[(&str, Option<String>)]) -> Element {
    let mut element = old.cloned().unwrap_or_else(|| {
        let mut element = Element::new(Ns::X14, "formControlPr");
        element.declarations = vec![(SmallStr::EMPTY, Ns::X14)];
        element
    });
    let name = KINDS.iter().find(|(kind, ..)| *kind == control.kind).map_or("Button", |(_, name, _)| *name);
    element.set("objectType", name);
    if old.is_none() {
        if control.kind == ControlKind::DropDown {
            element.set("dropStyle", "combo");
        }
        if control.kind.has_items() || control.kind.has_limits() {
            element.set("dx", "16");
        }
        if control.kind.has_text() && control.kind != ControlKind::GroupBox {
            element.set("lockText", "1");
        }
    }
    for (name, value) in values {
        match value {
            Some(value) => element.set(name, encode_text(value).as_ref()),
            None => _ = element.remove_attr(Ns::NONE, name),
        }
    }
    element
}

/// The lines of a text for the drawing of older versions.
fn write_lines(template: Option<&Element>, control: &FormControl) -> Vec<Node> {
    let align = if control.kind == ControlKind::Button { "text-align:center" } else { "text-align:left" };
    let font =
        template.and_then(|template| find_local(template, "font")).map(|font| Element { children: Vec::new(), ..font.clone() });
    let font = font.unwrap_or_else(|| {
        let size = (control.font.size.0 * 20.0).round();
        Element::new(Ns::NONE, "font")
            .with_attr("face", encode_text(&control.font.name).as_ref())
            .with_attr("size", size.to_string())
            .with_attr("color", if control.kind == ControlKind::Button { "#000000" } else { "auto" })
    });
    let lines = control.text.split('\n');
    lines
        .map(|line| {
            let block = Element::new(Ns::NONE, "div").with_attr("style", align);
            Node::Element(block.with_child(font.clone().with_text(encode_text(line).as_ref())))
        })
        .collect()
}

/// Everything about the control that `values` does not have, in the drawing for older versions.
fn new_shape(control: &FormControl) -> Element {
    let v = |local: &str| Element::new(Ns::V, local);
    let lock = |name: &str| Element::new(Ns::O, "lock").with_attr_ns(Ns::V, "ext", "edit").with_attr(name, "t");
    let mut shape = v("shape");
    shape.set("type", format!("#{SHAPE_TYPE}"));
    if control.kind == ControlKind::Button {
        shape.set_attr(Ns::O, "button", "t");
        shape.set("fillcolor", "buttonFace [67]");
        shape.set("strokecolor", "windowText [64]");
        shape.set_attr(Ns::O, "insetmode", "auto");
        shape.push(v("fill").with_attr("color2", "buttonFace [67]").with_attr_ns(Ns::O, "detectmouseclick", "t"));
    } else {
        shape.set("filled", "f");
        shape.set("fillcolor", "window [65]");
        shape.set("stroked", "f");
        shape.set("strokecolor", "windowText [64]");
        shape.set_attr(Ns::O, "insetmode", "auto");
        shape.push(v("path").with_attr("shadowok", "t").with_attr("strokeok", "t").with_attr("fillok", "t"));
    }
    shape.push(lock("rotation"));
    shape
}

fn write_shape(written: &Written, old: Option<&Element>, values: &[(&str, Option<String>)]) -> Element {
    let Written { control, drawing, number, old_text, .. } = written;
    let x = |local: &str| Element::new(Ns::XVML, local);
    let mut shape = old.cloned().unwrap_or_else(|| new_shape(control));
    if shape_number(&shape) != Some(*number) {
        shape.set("id", format!("_x0000_s{number}"));
        shape.remove_attr(Ns::O, "spid");
    }
    if old.is_none() {
        let style = "position:absolute;margin-left:0;margin-top:0;width:72pt;height:18pt;z-index:1;mso-wrap-style:tight";
        shape.set("style", style);
    }
    let mut data = None;
    shape.children.retain(|child| match child {
        Node::Element(child) if child.local == "ClientData" => {
            data = Some(child.clone());
            false
        }
        _ => true,
    });
    if control.kind.has_text() && *old_text != Some(&*control.text) {
        let old = shape.child_local("textbox").cloned();
        let lines = write_lines(old.as_ref(), control);
        match shape.child_mut(Ns::V, "textbox") {
            Some(text) => text.children = lines,
            None => {
                let mut text = Element::new(Ns::V, "textbox").with_attr("style", "mso-direction-alt:auto");
                text.set_attr(Ns::O, "singleclick", "f");
                text.children = lines;
                shape.push(text);
            }
        }
    }
    let mut data = data.unwrap_or_else(|| {
        let mut data = x("ClientData").with_child(x("AutoFill").with_text("False"));
        if control.kind == ControlKind::Button {
            data.push(x("TextHAlign").with_text("Center"));
            data.push(x("TextVAlign").with_text("Center"));
        } else {
            data.push(x("AutoLine").with_text("False"));
            if matches!(control.kind, ControlKind::CheckBox | ControlKind::OptionButton) {
                data.push(x("TextVAlign").with_text("Center"));
            }
        }
        if control.kind == ControlKind::DropDown {
            data.push(x("DropStyle").with_text("Combo"));
        }
        if control.kind.has_items() || control.kind.has_limits() {
            data.push(x("Dx").with_text("16"));
        }
        data
    });
    let kind = KINDS.iter().find(|(kind, ..)| *kind == control.kind).map_or("Button", |(.., name)| *name);
    data.set("ObjectType", kind);
    let (from, to, behavior) = written.cells;
    let place = [from, to].map(|marker| {
        let pixels = |offset: i64| (offset as f64 / 9_525.0).round() as i64;
        let (row, column) = (marker.cell.row, marker.cell.column);
        format!("{column}, {}, {row}, {}", pixels(marker.column_offset), pixels(marker.row_offset))
    });
    let mut all: Vec<(&str, Option<String>)> = vec![
        ("Anchor", Some(place.join(", "))),
        // Both say what does not happen.
        ("MoveWithCells", (behavior == AnchorBehavior::Fixed).then(String::new)),
        ("SizeWithCells", (behavior != AnchorBehavior::MoveAndSize).then(String::new)),
        ("Locked", (!drawing.is_locked).then(|| "False".to_owned())),
        ("PrintObject", (!drawing.is_printed).then(|| "False".to_owned())),
        ("FmlaMacro", (!control.macro_name.is_empty()).then(|| encode_text(&control.macro_name).into_owned())),
    ];
    for (name, value) in values {
        let Some((_, old)) = NAMES.iter().find(|(known, _)| known == name) else { continue };
        let value = value.as_ref().map(|value| match &**value {
            _ if FLAGS.contains(name) => String::new(),
            "Checked" => "1".to_owned(),
            "Mixed" => "2".to_owned(),
            "multi" => "Multi".to_owned(),
            "extended" => "Extend".to_owned(),
            value => value.to_owned(),
        });
        all.push((old, value));
    }
    for (name, value) in all {
        let at = data.children.iter().position(|child| matches!(child, Node::Element(child) if child.local == *name));
        match (at, value) {
            (Some(at), None) => _ = data.children.remove(at),
            (Some(at), Some(value)) => {
                if let Node::Element(child) = &mut data.children[at] {
                    child.children = if value.is_empty() { Vec::new() } else { vec![Node::Text(value.into())] };
                }
            }
            (None, Some(value)) if value.is_empty() => data.push(x(name)),
            (None, Some(value)) => data.push(x(name).with_text(value)),
            (None, None) => {}
        }
    }
    shape.push(data);
    shape
}

/// The hidden shape of a control in the drawing part.
fn write_place(written: &Written, old: Option<&DrawingObject>) -> Element {
    let Written { control, drawing, number, old_text, .. } = written;
    let (xdr, a) = (|local: &str| Element::new(Ns::XDR, local), |local: &str| Element::new(Ns::A, local));
    let mut element = match old {
        Some(old) => Element::clone(old.content()),
        None => {
            let mark = Element::new(Ns::A14, "compatExt").with_declaration(Ns::A14);
            let extension = a("ext").with_attr("uri", "{63B3BB69-23CF-44E3-9099-C40C66FF867C}").with_child(mark);
            let name = xdr("cNvPr").with_attr("id", "0").with_attr("name", "").with_child(a("extLst").with_child(extension));
            let pair = |local: &str, x: &str, y: &str| a(local).with_attr(x, "0").with_attr(y, "0");
            let transform = a("xfrm").with_child(pair("off", "x", "y")).with_child(pair("ext", "cx", "cy"));
            let form = a("prstGeom").with_attr("prst", "rect").with_child(a("avLst"));
            let properties = xdr("spPr").with_attr("bwMode", "auto").with_child(transform).with_child(form);
            let properties = properties.with_child(a("noFill")).with_child(a("ln").with_child(a("noFill")));
            xdr("sp")
                .with_attr("macro", "")
                .with_attr("textlink", "")
                .with_child(xdr("nvSpPr").with_child(name).with_child(xdr("cNvSpPr")))
                .with_child(properties)
        }
    };
    element.set("macro", encode_text(&control.macro_name).as_ref());
    element.visit_mut(&mut |element| {
        if element.ns == Ns::A14 && element.local == "compatExt" {
            element.set("spid", format!("_x0000_s{number}"));
        }
    });
    if control.kind.has_text() && *old_text != Some(&*control.text) {
        write_body(&mut element, control);
    }
    update_properties(&mut element, &Drawing { id: *number, is_hidden: true, ..Drawing::clone(drawing) });
    element
}

/// Puts the text of a control into its shape, in the look of the text before.
fn write_body(element: &mut Element, control: &FormControl) {
    let (xdr, a) = (|local: &str| Element::new(Ns::XDR, local), |local: &str| Element::new(Ns::A, local));
    let is_button = control.kind == ControlKind::Button;
    let old = element.child_local("txBody");
    let (run, paragraph) = (old.and_then(|old| find_local(old, "rPr")), old.and_then(|old| find_local(old, "pPr")));
    let run = run.cloned().unwrap_or_else(|| {
        let font = &control.font;
        let color = if let Color::Argb(color) = font.color { color & 0xFF_FFFF } else { 0 };
        let fill = a("solidFill").with_child(a("srgbClr").with_attr("val", format!("{color:06X}")));
        let mut run = a("rPr").with_attr("lang", "en-US").with_attr("sz", (font.size.0 * 100.0).round().to_string());
        let flag = |flag: bool| if flag { "1" } else { "0" };
        let line = if font.underline == Underline::None { "none" } else { "sng" };
        let strike = if font.strikethrough { "sngStrike" } else { "noStrike" };
        for (name, value) in
            [("b", flag(font.bold)), ("i", flag(font.italic)), ("u", line), ("strike", strike), ("baseline", "0")]
        {
            run.set(name, value);
        }
        let name = encode_text(&control.font.name);
        let face = |local: &str| a(local).with_attr("typeface", name.as_ref());
        run.with_child(fill).with_child(face("latin")).with_child(face("cs"))
    });
    let paragraph = paragraph.cloned().unwrap_or_else(|| {
        let size = a("defRPr").with_attr("sz", "1000");
        a("pPr").with_attr("algn", if is_button { "ctr" } else { "l" }).with_attr("rtl", "0").with_child(size)
    });
    let paragraphs = control.text.split('\n').map(|line| {
        let text = a("t").with_text(encode_text(line).as_ref());
        Node::Element(a("p").with_child(paragraph.clone()).with_child(a("r").with_child(run.clone()).with_child(text)))
    });
    let paragraphs: Vec<Node> = paragraphs.collect();
    if let Some(body) = element.child_mut(Ns::XDR, "txBody") {
        body.children.retain(|child| !matches!(child, Node::Element(child) if child.local == "p"));
        body.children.extend(paragraphs);
        return;
    }
    let mut properties = a("bodyPr").with_attr("vertOverflow", "clip").with_attr("wrap", "square");
    for (name, inset) in [("lIns", "18288"), ("tIns", "18288"), ("rIns", "0"), ("bIns", "18288")] {
        properties.set(name, inset);
    }
    properties.set("anchor", if matches!(control.kind, ControlKind::Label | ControlKind::GroupBox) { "t" } else { "ctr" });
    properties.set("upright", "1");
    let mut body = xdr("txBody").with_child(properties).with_child(a("lstStyle"));
    body.children.extend(paragraphs);
    // It comes before the last child, if that is there.
    let at = element.children.iter().position(|child| matches!(child, Node::Element(child) if child.local == "extLst"));
    element.children.insert(at.unwrap_or(element.children.len()), Node::Element(body));
}

/// What the worksheet part has of a control.
fn write_item(written: &Written, old: Option<&Element>) -> Element {
    let Written { control, drawing, number, .. } = written;
    let mut item = old.cloned().unwrap_or_else(|| {
        let about = Element::x("controlPr").with_attr("defaultSize", "0").with_attr("autoFill", "0");
        let about = if control.kind == ControlKind::Button { about } else { about.with_attr("autoLine", "0") };
        let about = about.with_attr("autoPict", "0").with_child(Element::x("anchor"));
        alternate(Ns::X14, Element::x("control").with_child(about), None)
    });
    let (from, to, behavior) = written.cells;
    item.visit_mut(&mut |element| match &*element.local {
        "control" => {
            element.set("shapeId", number.to_string());
            element.set("name", encode_text(&drawing.name).as_ref());
        }
        "controlPr" => {
            element.set_flag("locked", drawing.is_locked, true);
            element.set_flag("print", drawing.is_printed, true);
            element.set_text("macro", &control.macro_name);
        }
        "anchor" => {
            element.set_flag("moveWithCells", behavior != AnchorBehavior::Fixed, false);
            element.set_flag("sizeWithCells", behavior == AnchorBehavior::MoveAndSize, false);
            let is_same = |local: &str, marker: Marker| element.child_local(local).map(read_marker) == Some(marker);
            if is_same("from", from) && is_same("to", to) {
                return;
            }
            element.children.clear();
            for (local, marker) in [("from", from), ("to", to)] {
                let mut place = write_marker(local, marker).with_declaration(Ns::XDR);
                place.ns = Ns::X;
                element.push(place);
            }
        }
        _ => {}
    });
    item
}

impl WrittenControl {
    /// What the worksheet part has of it, once the part with its values has a relationship.
    pub fn item(&self, relationship: &SmallStr) -> Element {
        let mut item = self.item.clone();
        item.visit_mut(&mut |element| {
            if element.ns == Ns::X && element.local == "control" {
                element.set_attr(Ns::R, "id", relationship.clone());
            }
        });
        item
    }
}

/// A control while its parts are written.
struct Written<'a> {
    control: &'a FormControl,
    drawing: &'a Drawing,
    number: u32,
    cells: (Marker, Marker, AnchorBehavior),
    /// The text that the parts have.
    old_text: Option<&'a str>,
}

/// The form controls of a worksheet for its parts. `number` is that of the worksheet, and `shapes`
/// its drawing for older versions without them.
pub(crate) fn write_controls(
    sheet: &Worksheet,
    entries: &[ControlEntry],
    shapes: Option<&Element>,
    number: u32,
) -> Vec<WrittenControl> {
    let controls = || {
        sheet.drawings.iter().filter_map(|drawing| match &drawing.content {
            DrawingContent::Control(control) => Some((drawing, control)),
            _ => None,
        })
    };
    if controls().next().is_none() {
        return Vec::new();
    }
    let known = |drawing: &Drawing, control: &FormControl| {
        entries.iter().find(|entry| entry.id == drawing.id && entry.control.kind == control.kind)
    };
    // A worksheet has a block of 1024 numbers for its shapes, or several.
    let blocks = shapes.and_then(|shapes| find_local(shapes, "idmap")?.attr("data"));
    let block = blocks.and_then(|blocks| blocks.split(',').next()?.trim().parse::<u32>().ok()).unwrap_or(number);
    let used =
        entries.iter().map(|entry| entry.id).chain(shapes.iter().flat_map(|shapes| shapes.elements()).filter_map(shape_number));
    let used = used.chain(sheet.drawings.iter().map(|drawing| drawing.id)).filter(|id| id / 1_024 == block);
    let mut last = used.max().unwrap_or(block.saturating_mul(1_024));
    let mut written = Vec::new();
    for (drawing, control) in controls() {
        let entry = known(drawing, control);
        let number = entry.map_or_else(
            || {
                last = last.saturating_add(1);
                last
            },
            |entry| entry.id,
        );
        let group = sheet.option_group(drawing.id);
        let values = values_of(control, group.first() == Some(&drawing.id));
        let old_text = entry.map(|entry| &*entry.control.text);
        let parts = Written { control, drawing, number, cells: cells_of(drawing, sheet), old_text };
        // What a part of the file does not have yet gets the text, too.
        let fresh = Written { old_text: None, ..parts };
        let of = |is_there: bool| if is_there { &parts } else { &fresh };
        let old_shape = entry.and_then(|entry| entry.shape.as_ref());
        let old_place = entry.and_then(|entry| entry.place.as_deref());
        written.push(WrittenControl {
            id: drawing.id,
            item: write_item(&parts, entry.and_then(|entry| entry.item.as_ref())),
            properties: write_properties(control, entry.and_then(|entry| entry.properties.as_ref()), &values),
            shape: write_shape(of(old_shape.is_some()), old_shape, &values),
            place: write_place(of(old_place.is_some()), old_place),
        });
    }
    written
}

/// The drawing for older versions with the shapes of form controls. `None` where there is nothing
/// to put in.
pub(crate) fn with_shapes(shapes: Option<Element>, controls: &[WrittenControl], number: u32) -> Option<Element> {
    let has_others = |shapes: &Element| shapes.elements().any(|shape| !matches!(&*shape.local, "shapelayout" | "shapetype"));
    if controls.is_empty() {
        return shapes.filter(has_others);
    }
    let mut shapes = shapes.unwrap_or_else(|| empty_shapes(number));
    if !shapes.elements().any(|shape| shape.local == "shapetype" && shape.attr("id") == Some(SHAPE_TYPE)) {
        let mut kind = Element::new(Ns::V, "shapetype");
        for (name, value) in [("id", SHAPE_TYPE), ("coordsize", "21600,21600"), ("path", "m,l,21600r21600,l21600,xe")] {
            kind.set(name, value);
        }
        kind.set_attr(Ns::O, "spt", "201");
        let mut path = Element::new(Ns::V, "path");
        for name in ["shadowok", "strokeok", "fillok"] {
            path.set(name, "f");
        }
        path.set_attr(Ns::O, "extrusionok", "f");
        path.set_attr(Ns::O, "connecttype", "rect");
        let lock = Element::new(Ns::O, "lock").with_attr_ns(Ns::V, "ext", "edit").with_attr("shapetype", "t");
        let stroke = Element::new(Ns::V, "stroke").with_attr("joinstyle", "miter");
        shapes.push(kind.with_child(stroke).with_child(path).with_child(lock));
    }
    for control in controls {
        shapes.push(control.shape.clone());
    }
    Some(shapes)
}

/// The list of controls of a worksheet part: `old` has those that are no form controls, and `new`
/// are the others.
pub(crate) fn write_control_list(old: Option<Element>, entries: &[ControlEntry], new: Vec<Element>) -> Option<Element> {
    let mut list = old.unwrap_or_else(|| Element::x("controls"));
    list.children.retain(|item| {
        let Node::Element(item) = item else { return true };
        number_of(item).is_none_or(|id| !entries.iter().any(|entry| entry.id == id))
    });
    list.children.extend(new.into_iter().map(Node::Element));
    let has_any = list.elements().next().is_some();
    has_any.then_some(list)
}

/// The list as the worksheet part has it: in an `mc:AlternateContent` of its own where it has form
/// controls, which Excel 2007 does not look for there.
pub(crate) fn wrap_list(list: Element) -> Element {
    let is_new = |item: &Element| item.ns == Ns::MC && item.child(Ns::MC, "Fallback").is_none();
    if list.elements().any(is_new) {
        alternate(Ns::X14, list, None)
    } else {
        list
    }
}

/// The list of controls inside of such an `mc:AlternateContent`, or the element itself.
pub(crate) fn unwrap_list(element: Element) -> Element {
    if !element.is(Ns::MC, "AlternateContent") {
        return element;
    }
    let Some(choice) = element.child(Ns::MC, "Choice") else { return element };
    let Some(list) = choice.elements().next().filter(|list| list.is(Ns::X, "controls")) else { return element };
    let mut list = list.clone();
    let declared = element.declarations.iter().chain(&choice.declarations);
    for (prefix, ns) in declared {
        if !list.declarations.iter().any(|(known, _)| known == prefix) {
            list.declarations.push((prefix.clone(), *ns));
        }
    }
    list
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{read, write, Source};
    use ferroui_openxml::ct;
    use ferroui_spreadsheet_core::control::ControlInput;
    use ferroui_spreadsheet_core::{parse_formula, CalculationEnvironment, CellRef, CellValue, Workbook};

    const MC: &str = r#"xmlns:mc="http://schemas.openxmlformats.org/markup-compatibility/2006""#;
    const XDR: &str = r#"xmlns:xdr="http://schemas.openxmlformats.org/drawingml/2006/spreadsheetDrawing""#;
    const A: &str = r#"xmlns:a="http://schemas.openxmlformats.org/drawingml/2006/main""#;
    const X14: &str = r#"xmlns:x14="http://schemas.microsoft.com/office/spreadsheetml/2009/9/main""#;

    fn controls(book: &Workbook) -> Vec<(Drawing, FormControl)> {
        let sheet = book.active().expect("a worksheet");
        let all = sheet.drawings.iter().filter_map(|drawing| match &drawing.content {
            DrawingContent::Control(control) => Some((drawing.clone(), FormControl::clone(control))),
            _ => None,
        });
        all.collect()
    }

    fn between(row: u32) -> Anchor {
        let marker = |row: u32, column: u32| Marker { cell: CellRef::new(row, column), column_offset: 9_525, row_offset: 19_050 };
        Anchor::TwoCells { from: marker(row, 3), to: marker(row + 1, 5), behavior: AnchorBehavior::Move }
    }

    #[test]
    fn every_kind_of_control_comes_back() {
        let mut book = Workbook::default();
        let sheet = book.active_sheet;
        let formula = |text: &str| parse_formula(text).ok().map(Arc::new);
        for (row, kind) in ControlKind::ALL.into_iter().enumerate() {
            let mut control = FormControl::new(kind);
            if kind.has_link() {
                control.link = formula(&format!("$A${}", row + 1));
            }
            if kind.has_items() {
                control.source = formula("$B$1:$B$9");
                control.selected = vec![2];
                control.first_item = 1;
            }
            if kind.has_limits() {
                (control.minimum, control.maximum, control.value, control.step, control.page) = (5, 50, 20, 3, 9);
            }
            match kind {
                ControlKind::CheckBox => control.state = CheckState::Mixed,
                ControlKind::OptionButton => (control.state, control.has_depth) = (CheckState::On, true),
                ControlKind::ScrollBar => control.is_horizontal = true,
                ControlKind::DropDown => control.lines = 4,
                ControlKind::ListBox => (control.selection, control.selected) = (ListSelection::Extended, vec![0, 3]),
                ControlKind::Button => control.macro_name = "[0]!Run".into(),
                ControlKind::GroupBox => control.text = "One <two>\nthree".into(),
                _ => {}
            }
            book.insert_control(sheet, control, between(row as u32 * 2)).expect("inserted");
        }
        let file = write(&book, &Source::default()).expect("written");
        let package = Package::open(file.clone()).expect("a package");
        let parts = package.parts().iter().filter(|part| part.content_type() == ct::CONTROL_PROPERTIES).count();
        assert_eq!(parts, ControlKind::ALL.len());
        let (again, source) = read(file).expect("read");
        let (before, after) = (controls(&book), controls(&again));
        assert_eq!(before.len(), after.len());
        for ((old, one), (new, two)) in before.iter().zip(&after) {
            assert_eq!(one, two);
            assert_eq!((&old.name, old.anchor, old.is_printed, new.is_hidden), (&new.name, new.anchor, new.is_printed, false));
            assert_eq!(new.id / 1_024, 1, "numbers of shapes are in the block of the worksheet");
        }
        // A second time nothing is different, whether the worksheet was touched or not.
        let mut touched = again.clone();
        touched.sheet_mut(sheet).expect("the sheet").cells.set_value(CellRef::new(0, 7), &CellValue::Number(1.0));
        let moved: Vec<u32> = after.iter().map(|(drawing, _)| drawing.id).collect();
        let mut renamed = again.clone();
        renamed.change_drawings(sheet, &moved, |drawing| drawing.description = "about".into()).expect("changed");
        for book in [&again, &touched, &renamed] {
            let (third, _) = read(write(book, &source).expect("written")).expect("read");
            let third = controls(&third);
            assert_eq!(third.iter().map(|(drawing, control)| (drawing.id, control)).collect::<Vec<_>>(), {
                after.iter().map(|(drawing, control)| (drawing.id, control)).collect::<Vec<_>>()
            });
        }
    }

    /// A worksheet with two check boxes: one in all four parts as newer versions write it, and one
    /// that only the drawing for older versions has. There is a note, too.
    fn file() -> Vec<u8> {
        let mut book = Workbook::default();
        let sheet = book.active_sheet;
        book.sheet_mut(sheet).expect("the sheet").cells.set_value(CellRef::new(0, 0), &CellValue::Boolean(true));
        let mut package = Package::open(write(&book, &Source::default()).expect("written")).expect("a package");
        let uri = "/xl/worksheets/sheet1.xml";
        let properties = concat!(
            "<formControlPr xmlns=\"http://schemas.microsoft.com/office/spreadsheetml/2009/9/main\" objectType=\"CheckBox\"",
            " checked=\"Checked\" fmlaLink=\"$A$1\" lockText=\"1\" noThreeD=\"1\"/>"
        );
        let properties = package.add_related(
            uri,
            rel::CONTROL_PROPERTIES,
            "/xl/ctrlProps/ctrlProp1.xml",
            ct::CONTROL_PROPERTIES,
            properties.as_bytes().to_vec(),
        );
        let marker = |column: u32, row: u32| {
            format!("<xdr:col>{column}</xdr:col><xdr:colOff>0</xdr:colOff><xdr:row>{row}</xdr:row><xdr:rowOff>9525</xdr:rowOff>")
        };
        let (from, to) = (marker(3, 1), marker(5, 2));
        let drawing = format!(
            "<xdr:wsDr {XDR} {A}><mc:AlternateContent {MC}><mc:Choice \
             xmlns:a14=\"http://schemas.microsoft.com/office/drawing/2010/main\" Requires=\"a14\"><xdr:twoCellAnchor editAs=\"oneCell\">\
             <xdr:from>{from}</xdr:from><xdr:to>{to}</xdr:to><xdr:sp macro=\"\" textlink=\"\"><xdr:nvSpPr>\
             <xdr:cNvPr id=\"1025\" name=\"Check Box 1\" hidden=\"1\"><a:extLst><a:ext uri=\"{{63B3BB69-23CF-44E3-9099-C40C66FF867C}}\">\
             <a14:compatExt spid=\"_x0000_s1025\"/></a:ext></a:extLst></xdr:cNvPr><xdr:cNvSpPr/></xdr:nvSpPr><xdr:spPr bwMode=\"auto\"/>\
             <xdr:txBody><a:bodyPr/><a:lstStyle/><a:p><a:pPr algn=\"l\"/><a:r><a:rPr lang=\"en-US\" sz=\"800\" b=\"1\"><a:solidFill>\
             <a:srgbClr val=\"112233\"/></a:solidFill><a:latin typeface=\"Segoe UI\"/></a:rPr><a:t>Show all</a:t></a:r></a:p></xdr:txBody>\
             </xdr:sp><xdr:clientData/></xdr:twoCellAnchor></mc:Choice><mc:Fallback/></mc:AlternateContent></xdr:wsDr>"
        );
        let drawing = package.add_related(uri, rel::DRAWINGS, "/xl/drawings/drawing1.xml", ct::DRAWINGS, drawing.into_bytes());
        let shape = |id: u32, text: &str, place: &str, more: &str| {
            format!(
                "<v:shape id=\"_x0000_s{id}\" type=\"#_x0000_t201\" style=\"position:absolute\" filled=\"f\"><v:textbox><div \
                 style=\"text-align:left\"><font face=\"Segoe UI\" size=\"160\" color=\"auto\">{text}</font></div></v:textbox>\
                 <x:ClientData ObjectType=\"Checkbox\"><x:SizeWithCells/><x:Anchor>\n {place}</x:Anchor>{more}</x:ClientData></v:shape>"
            )
        };
        let note = "<v:shape id=\"_x0000_s1027\" type=\"#_x0000_t202\"><x:ClientData ObjectType=\"Note\">\
                    <x:Row>4</x:Row><x:Column>1</x:Column></x:ClientData></v:shape>";
        let shapes = format!(
            "<xml xmlns:v=\"urn:schemas-microsoft-com:vml\" xmlns:o=\"urn:schemas-microsoft-com:office:office\" \
             xmlns:x=\"urn:schemas-microsoft-com:office:excel\"><o:shapelayout v:ext=\"edit\"><o:idmap v:ext=\"edit\" data=\"1\"/>\
             </o:shapelayout>{}{}{note}</xml>",
            shape(1025, "Show all", "3, 0, 1, 1, 5, 0, 2, 1", "<x:FmlaLink>$A$1</x:FmlaLink><x:Checked>1</x:Checked><x:NoThreeD/>"),
            shape(1026, "Old\n  one<br/>two", "3, 0, 6, 4, 5, 0, 7, 4", "<x:FmlaLink>$A$2</x:FmlaLink>"),
        );
        let shapes =
            package.add_related(uri, rel::VML_DRAWING, "/xl/drawings/vmlDrawing1.vml", ct::VML_DRAWING, shapes.into_bytes());
        let notes = "<comments xmlns=\"http://schemas.openxmlformats.org/spreadsheetml/2006/main\"><authors><author>Ann</author></authors>\
                     <commentList><comment ref=\"B5\" authorId=\"0\"><text><t>Note</t></text></comment></commentList></comments>";
        package.add_related(uri, rel::WORKSHEET_COMMENTS, "/xl/comments1.xml", ct::WORKSHEET_COMMENTS, notes.as_bytes().to_vec());
        let list = format!(
            "<drawing r:id=\"{drawing}\"/><legacyDrawing r:id=\"{shapes}\"/><mc:AlternateContent {MC}><mc:Choice {X14} Requires=\"x14\">\
             <controls><mc:AlternateContent {MC}><mc:Choice Requires=\"x14\"><control shapeId=\"1025\" r:id=\"{properties}\" \
             name=\"Check Box 1\"><controlPr defaultSize=\"0\" autoFill=\"0\" autoLine=\"0\" autoPict=\"0\"><anchor moveWithCells=\"1\">\
             <from {XDR}>{from}</from><to {XDR}>{to}</to></anchor></controlPr></control></mc:Choice></mc:AlternateContent></controls>\
             </mc:Choice></mc:AlternateContent></worksheet>"
        );
        let part = package.part_mut(uri).expect("the worksheet");
        let text = String::from_utf8(part.data().expect("data").to_vec()).expect("text");
        let text = text.replace("</worksheet>", &list);
        part.set_data(text.into_bytes());
        package.save().expect("saved")
    }

    fn text_of(file: &[u8], uri: &str) -> String {
        let package = Package::open(file.to_vec()).expect("a package");
        let part = package.part(uri).unwrap_or_else(|| panic!("no {uri}"));
        String::from_utf8(part.data().expect("data").to_vec()).expect("text")
    }

    #[test]
    fn controls_of_excel_are_changed_in_all_their_parts() {
        let (mut book, source) = read(file()).expect("read");
        let sheet = book.active_sheet;
        let known = controls(&book);
        let [(first, one), (second, two)] = &known[..] else { panic!("{} controls", known.len()) };
        assert_eq!((first.id, &*one.text, one.state, one.has_depth), (1025, "Show all", CheckState::On, false));
        assert_eq!((one.font.bold, one.font.color), (true, Color::Argb(0xFF11_2233)));
        assert_eq!((second.id, &*two.text, two.state, two.has_depth), (1026, "Old one\ntwo", CheckState::Off, true));
        assert_eq!(second.anchor, {
            let marker = |row: u32, column: u32| Marker { cell: CellRef::new(row, column), column_offset: 0, row_offset: 38_100 };
            Anchor::TwoCells { from: marker(6, 3), to: marker(7, 5), behavior: AnchorBehavior::Move }
        });
        assert_eq!(book.active().map(|sheet| sheet.comments.len()), Some(1));

        let environment = CalculationEnvironment::default();
        book.use_control(sheet, 1025, &ControlInput::Press, &environment).expect("used");
        book.use_control(sheet, 1026, &ControlInput::Press, &environment).expect("used");
        book.change_controls(sheet, &[1025], |control| control.text = "Show & hide".into()).expect("changed");
        book.change_drawings(sheet, &[1025], |drawing| drawing.anchor = between(9)).expect("moved");
        let file = write(&book, &source).expect("written");
        let (again, source) = read(file.clone()).expect("read");
        let after = controls(&again);
        assert_eq!(
            after.iter().map(|(_, control)| control).collect::<Vec<_>>(),
            controls(&book).iter().map(|(_, control)| control).collect::<Vec<_>>()
        );
        assert_eq!(after[0].0.anchor, between(9));
        assert_eq!(again.active().map(|sheet| sheet.comments.len()), Some(1));

        // Each part has the change, and what was not changed is as it was.
        let sheet_part = text_of(&file, "/xl/worksheets/sheet1.xml");
        assert_eq!(sheet_part.matches("<control ").count(), 2, "{sheet_part}");
        assert!(sheet_part.contains("<xdr:row>9</xdr:row>"), "{sheet_part}");
        let places = text_of(&file, "/xl/drawings/drawing1.xml");
        assert!(places.contains("Show &amp; hide") && places.contains("112233") && places.contains("hidden=\"1\""), "{places}");
        let shapes = text_of(&file, "/xl/drawings/vmlDrawing1.vml");
        assert!(shapes.contains("Show &amp; hide") && shapes.contains("3, 1, 9, 2, 5, 1, 10, 2"), "{shapes}");
        assert_eq!(shapes.matches("ObjectType=\"Checkbox\"").count(), 2, "{shapes}");
        assert_eq!(shapes.matches("ObjectType=\"Note\"").count(), 1, "{shapes}");

        // Without them nothing of them is left.
        let mut empty = again.clone();
        empty.remove_drawings(sheet, &[1025, 1026]).expect("removed");
        let file = write(&empty, &source).expect("written");
        let package = Package::open(file.clone()).expect("a package");
        assert!(!package.parts().iter().any(|part| part.content_type() == ct::CONTROL_PROPERTIES));
        assert!(!text_of(&file, "/xl/worksheets/sheet1.xml").contains("control"));
        assert!(!text_of(&file, "/xl/drawings/vmlDrawing1.vml").contains("Checkbox"));
    }
}
