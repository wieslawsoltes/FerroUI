//! Forms of Visual Basic 6 as they are in `.frm` files: places have the units of the container, and
//! choices have their names behind them.

use super::node::{font_of, group_of, value_of};
use super::{picture_of, FontObject, FontStyle, FormItem};
use crate::office::{is_usual, real, Shelf};
use crate::schema::{Kind, PropertyInfo, Schema};
use ferroui_visualbasic_project::{Designer, DesignerNode, Property, PropertyValue, Resources};
use ferroui_visualbasic_runtime::Value;
use std::cmp::Ordering;
use std::rc::Rc;

/// Where the inside of a window begins, in points.
const INSIDE: (f64, f64) = (3.0, 17.25);
/// The places and sizes, which every file has.
const SIDES: [&str; 4] = ["Left", "Top", "Width", "Height"];

/// The font of controls that say nothing else.
fn usual_font() -> FontStyle {
    FontStyle { name: "MS Sans Serif".into(), ..FontStyle::default() }
}

fn class_of(node: &DesignerNode) -> Option<&'static crate::schema::ItemClass> {
    Schema::classic().class(node.class.strip_prefix("VB.")?)
}

/// A number with as few digits as files have.
fn short(number: f64) -> PropertyValue {
    real((number * 1000.0).round() / 1000.0)
}

impl FormItem {
    pub(super) fn read_classic(designer: &Designer, resources: &Resources<'_>) -> Self {
        let form = Self::read_part(&designer.root, resources, None);
        if let Some(state) = &form.0.form {
            *state.design.borrow_mut() = Some(Rc::new(designer.clone()));
        }
        form
    }

    fn read_part(node: &DesignerNode, resources: &Resources<'_>, parent: Option<&Self>) -> Self {
        let schema = Schema::classic();
        let known = class_of(node);
        // A control of another library is only kept.
        let other = || schema.class("Control").unwrap_or(&schema.classes[0]);
        let foreign = known.is_none().then(|| node.class.clone());
        let item = Self::foreign(known.unwrap_or_else(other), &node.name, foreign, |own| own.usual);
        let usual = parent.map_or_else(usual_font, |parent| parent.form().font());
        item.keep("Font", FontObject::object(node.property("Font").map_or(usual, font_of_group)).into());
        // The numbers of the rows stand before the rows in the file.
        let is_late = |own: &&Property| own.name.eq_ignore_ascii_case("ItemData");
        let late = node.properties.iter().filter(is_late);
        for property in node.properties.iter().filter(|own| !is_late(own)).chain(late) {
            let name = property.name.as_str();
            if matches!(name, "Font" | "ClientLeft" | "ClientTop" | "ClientWidth" | "ClientHeight") {
                continue;
            }
            if name == "Index" {
                item.set_index(property.value.number().map(|own| own as i16));
                continue;
            }
            let at = item.class().find(name);
            if let (Some(at), PropertyValue::Resource { place, .. }) = (at, &property.value) {
                if item.class().properties[at].has_arguments() {
                    item.read_list(name, resources.list(*place).unwrap_or_default());
                    continue;
                }
            }
            match at.and_then(|at| value_of(item.class().properties[at].kind, &property.value, resources)) {
                Some(value) => item.keep(name, value),
                None => item.0.others.borrow_mut().push(property.clone()),
            }
        }
        item.own_fonts();
        let menus = |own: &&DesignerNode| own.class == "VB.Menu";
        for child in node.children.iter().filter(menus) {
            item.add(&Self::read_part(child, resources, Some(&item)));
        }
        match parent {
            Some(parent) => item.use_units(parent),
            None => item.read_window(node),
        }
        // The first control in the file is in front of the others.
        for child in node.children.iter().rev().filter(|own| !menus(own)) {
            let child = Self::read_part(child, resources, Some(&item));
            item.add(&child);
        }
        item
    }

    /// `List` or `ItemData`
    fn read_list(&self, name: &str, entries: Vec<String>) {
        if name.eq_ignore_ascii_case("List") {
            let rows = entries.into_iter().map(|own| vec![Value::text(own), Value::Null]).collect();
            self.set_rows(rows, false);
            return;
        }
        for (at, number) in entries.iter().enumerate() {
            let _ = self.set_item_data(&Value::Long(at as i32), number.trim().parse().unwrap_or_default());
        }
    }

    /// Takes the place of a control from the units of what it is in.
    fn use_units(&self, parent: &Self) {
        let scale = parent.scale();
        for (names, per, first) in [
            (["Left", "X1", "X2"], scale.x, scale.left),
            (["Top", "Y1", "Y2"], scale.y, scale.top),
            (["Width", "", ""], scale.x, 0.0),
            (["Height", "", ""], scale.y, 0.0),
        ] {
            for name in names.into_iter().filter(|name| self.class().find(name).is_some()) {
                self.keep(name, Value::Single(((self.own_number(name) - first) / per) as f32));
            }
        }
    }

    /// The place and the size of a form, whose file has those of its inside in twips.
    fn read_window(&self, node: &DesignerNode) {
        let (across, down) = self.edges();
        let client = |name: &str| node.property(name).and_then(PropertyValue::number).map(|own| own / 20.0);
        let sides = [
            ("Left", client("ClientLeft").map(|own| own - INSIDE.0)),
            ("Top", client("ClientTop").map(|own| own - INSIDE.1)),
            ("Width", client("ClientWidth").map(|own| own + across)),
            ("Height", client("ClientHeight").map(|own| own + down)),
        ];
        for (name, inside) in sides {
            let points = inside.unwrap_or_else(|| self.own_number(name) / 20.0);
            self.keep(name, Value::Single(points as f32));
        }
    }

    pub(super) fn to_classic_node(&self, old: &Resources<'_>, shelf: &mut Shelf) -> DesignerNode {
        let mut node = DesignerNode { class: self.class_name(), name: self.name().to_string(), ..DesignerNode::default() };
        let is_form = self.class().is_form();
        for property in &self.class().properties {
            let is_place = SIDES.contains(&property.name) || property.name == "TabIndex";
            if property.is_for_programs || property.is_read_only || (is_form && is_place) || property.name == "Name" {
                continue;
            }
            let Some(value) = self.file_value(property, shelf) else { continue };
            if !is_place && is_usual(self.class(), property.name, &value) {
                continue;
            }
            let note = match (property.kind, &value) {
                (Kind::Flag, PropertyValue::Boolean(flag)) => Some(if *flag { "True" } else { "False" }.to_owned()),
                (Kind::Choice, value) => {
                    let number = value.number().unwrap_or_default() as i32;
                    property.choices.iter().find(|own| own.0 == number).map(|own| own.1.clone())
                }
                _ => None,
            };
            node.properties.push(Property { note, ..Property::new(property.name, value) });
        }
        if let Some(index) = self.index() {
            node.properties.push(Property::new("Index", PropertyValue::Whole(i32::from(index))));
        }
        if is_form {
            let (width, height) = self.inside();
            let sides = [
                ("ClientLeft", self.own_number("Left") + INSIDE.0),
                ("ClientTop", self.own_number("Top") + INSIDE.1),
                ("ClientWidth", width),
                ("ClientHeight", height),
            ];
            node.properties.extend(sides.map(|(name, points)| Property::new(name, real((points * 20.0).round()))));
        }
        let form = self.form();
        let usual = if is_form { usual_font() } else { form.font() };
        if self.class().property("Font").is_some() && self.font() != usual {
            node.properties.push(Property::new("Font", group_of(&self.font())));
        }
        for property in &*self.0.others.borrow() {
            let value = match &property.value {
                PropertyValue::Resource { place, is_text: false, .. } => match old.picture(*place) {
                    Some(data) => shelf.add(&data),
                    None => continue,
                },
                value => value.clone(),
            };
            node.properties.push(Property { value, ..property.clone() });
        }
        node.properties.sort_by(|one, two| by_name(&one.name, &two.name));
        let children = self.children();
        let (menus, controls): (Vec<&Self>, Vec<&Self>) = children.iter().partition(|own| own.class().name == "Menu");
        node.children = controls.into_iter().rev().chain(menus).map(|child| child.to_classic_node(old, shelf)).collect();
        node
    }

    /// The value of a property for a file.
    fn file_value(&self, property: &PropertyInfo, shelf: &mut Shelf) -> Option<PropertyValue> {
        if property.has_arguments() {
            let rows = self.rows();
            if rows.is_empty() {
                return None;
            }
            let entries: Vec<String> = match property.name {
                "List" => (0..rows.len()).map(|at| rows.text(at, 0)).collect(),
                "ItemData" => {
                    let numbers: Vec<i32> =
                        (0..rows.len()).map(|at| self.item_data(&Value::Long(at as i32)).unwrap_or_default()).collect();
                    if numbers.iter().all(|own| *own == 0) {
                        return None;
                    }
                    numbers.iter().map(i32::to_string).collect()
                }
                _ => return None,
            };
            return Some(shelf.add_list(entries));
        }
        let is_measured = SIDES.contains(&property.name) || matches!(property.name, "X1" | "X2" | "Y1" | "Y2");
        if is_measured || property.category == "Scale" && property.kind == Kind::Number {
            let is_usual = matches!(property.name, "ScaleLeft" | "ScaleTop") && self.own_whole("ScaleMode") != 0;
            return if is_usual { None } else { self.get(property.name).to_f64().ok().map(short) };
        }
        Some(match (property.kind, self.own(property.name)) {
            (Kind::Font, _) => return None,
            (Kind::Picture, value) => shelf.add(&picture_of(&value).filter(|own| !own.is_empty())?),
            (Kind::Color, value) => PropertyValue::Hexadecimal(value.to_i32().ok()? as u32),
            (_, Value::Boolean(flag)) => PropertyValue::Boolean(flag),
            (_, Value::String(text)) => {
                let text = text.to_str();
                if property.name == "Shortcut" {
                    // `^O` and `{F5}` have no quotes.
                    return (!text.is_empty()).then_some(PropertyValue::Other(text));
                }
                if text.contains(['\r', '\n']) {
                    shelf.add_text(&text)
                } else {
                    PropertyValue::Text(text)
                }
            }
            (_, Value::Null | Value::Empty | Value::Object(_)) => return None,
            (_, value) => short(value.to_f64().ok()?),
        })
    }
}

fn font_of_group(value: &PropertyValue) -> FontStyle {
    match value {
        PropertyValue::Group { properties, .. } => font_of(properties),
        _ => usual_font(),
    }
}

/// The order of the properties in a file.
fn by_name(one: &str, two: &str) -> Ordering {
    one.bytes().map(|own| own.to_ascii_lowercase()).cmp(two.bytes().map(|own| own.to_ascii_lowercase()))
}
