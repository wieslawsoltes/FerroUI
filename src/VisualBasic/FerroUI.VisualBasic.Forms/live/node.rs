//! Forms as they are in files.

use super::{FontObject, FontStyle, FormItem, PictureObject};
use crate::office::{real, Shelf};
use crate::schema::{Kind, Schema};
use ferroui_visualbasic_project::{CodePage, Designer, DesignerNode, Property, PropertyValue, Resources};
use ferroui_visualbasic_runtime::{Object, Value};

/// The value of a property in a file as the program sees it.
pub(super) fn value_of(kind: Kind, value: &PropertyValue, resources: &Resources<'_>) -> Option<Value> {
    let number = value.number();
    Some(match kind {
        Kind::Flag => Value::Boolean(number? != 0.0),
        Kind::Color | Kind::Choice | Kind::Long => Value::Long(match value {
            PropertyValue::Hexadecimal(number) => *number as i32,
            _ => number? as i64 as i32,
        }),
        Kind::Short => Value::Integer(number? as i16),
        Kind::Number => Value::Single(number? as f32),
        Kind::Money => Value::Currency((number? * 10_000.0).round() as i64),
        Kind::Text | Kind::Any => match value {
            PropertyValue::Text(text) => Value::text(text.as_str()),
            PropertyValue::Resource { place, .. } => Value::text(resources.text(*place)?),
            PropertyValue::Other(text) => Value::text(text.as_str()),
            PropertyValue::Boolean(flag) => Value::Boolean(*flag),
            PropertyValue::Whole(number) => Value::Long(*number),
            _ => Value::Double(number?),
        },
        Kind::Picture => match value {
            PropertyValue::Resource { place, .. } => Object::new(PictureObject(resources.picture(*place)?.into())).into(),
            _ => return None,
        },
        Kind::Font => match value {
            PropertyValue::Group { properties, .. } => FontObject::object(font_of(properties)).into(),
            _ => return None,
        },
        Kind::Object => return None,
    })
}

pub(super) fn font_of(properties: &[Property]) -> FontStyle {
    let mut font = FontStyle::default();
    for property in properties {
        let number = property.value.number().unwrap_or_default();
        match (property.name.as_str(), &property.value) {
            ("Name", PropertyValue::Text(name)) => font.name.clone_from(name),
            ("Size", _) => font.size = number,
            ("Charset", _) => font.character_set = number as i32,
            ("Weight", _) => font.weight = number as i32,
            ("Italic", _) => font.is_italic = number != 0.0,
            ("Underline", _) => font.is_underlined = number != 0.0,
            ("Strikethrough", _) => font.is_struck = number != 0.0,
            _ => {}
        }
    }
    font
}

pub(super) fn group_of(font: &FontStyle) -> PropertyValue {
    let properties = vec![
        Property::new("Name", PropertyValue::Text(font.name.clone())),
        Property::new("Size", real(font.size)),
        Property::new("Charset", PropertyValue::Whole(font.character_set)),
        Property::new("Weight", PropertyValue::Whole(font.weight)),
        Property::new("Underline", PropertyValue::Boolean(font.is_underlined)),
        Property::new("Italic", PropertyValue::Boolean(font.is_italic)),
        Property::new("Strikethrough", PropertyValue::Boolean(font.is_struck)),
    ];
    PropertyValue::Group { class: None, properties }
}

impl FormItem {
    /// The form that a tree of controls describes, such as the one that [`crate::office::open`]
    /// gives.
    pub fn read(designer: &Designer) -> Self {
        let resources = Resources { bytes: &designer.resources, page: CodePage::default() };
        if is_classic(designer) {
            return Self::read_classic(designer, &resources);
        }
        Self::read_node(&designer.root, &resources)
    }

    fn read_node(node: &DesignerNode, resources: &Resources<'_>) -> Self {
        let schema = Schema::office();
        let known = crate::office::class_of(node);
        // A control of another library is only kept.
        let other = || schema.class("Control").unwrap_or(&schema.classes[0]);
        let foreign = known.is_none().then(|| node.class.clone());
        let item = Self::foreign(known.unwrap_or_else(other), &node.name, foreign, |own| own.usual);
        for property in &node.properties {
            let at = item.class().find(&property.name);
            let value = at.and_then(|at| value_of(item.class().properties[at].kind, &property.value, resources));
            match (at, value) {
                (Some(at), Some(value)) => item.0.values.borrow_mut()[at] = value,
                _ => item.0.others.borrow_mut().push(property.clone()),
            }
        }
        item.own_fonts();
        for child in &node.children {
            item.add(&Self::read_node(child, resources));
        }
        item
    }

    /// The form as a tree of controls, for [`crate::office::save`]. The rest of the description is
    /// that of the form before.
    pub fn to_designer(&self, old: &Designer) -> Designer {
        let mut shelf = Shelf::default();
        let resources = Resources { bytes: &old.resources, page: CodePage::default() };
        let root =
            if self.is_classic() { self.to_classic_node(&resources, &mut shelf) } else { self.to_node(&resources, &mut shelf) };
        Designer { root, objects: old.objects.clone(), streams: Vec::new(), resources: shelf.bytes }
    }

    fn to_node(&self, old: &Resources<'_>, shelf: &mut Shelf) -> DesignerNode {
        let class = self.class();
        let mut node = DesignerNode { class: self.class_name(), name: self.name().to_string(), ..DesignerNode::default() };
        for (property, value) in class.properties.iter().zip(&*self.0.values.borrow()) {
            if property.is_for_programs || property.is_read_only {
                continue;
            }
            let value = match (property.kind, value) {
                (Kind::Font, Value::Object(Some(font))) => match font.downcast::<FontObject>() {
                    Some(font) => group_of(&font.style()),
                    None => continue,
                },
                (Kind::Picture, value) => match super::picture_of(value) {
                    Some(picture) => shelf.add(&picture),
                    None => continue,
                },
                (Kind::Color, Value::Long(color)) => PropertyValue::Hexadecimal(*color as u32),
                (_, Value::Boolean(flag)) => PropertyValue::Boolean(*flag),
                (_, Value::String(text)) => PropertyValue::Text(text.to_str()),
                (_, Value::Null | Value::Empty | Value::Object(_)) => continue,
                (_, value) => match value.to_f64() {
                    // The shortest text of a `Single`, and not that of the `Double` with its value.
                    Ok(number) => real((number * 10_000.0).round() / 10_000.0),
                    Err(_) => continue,
                },
            };
            if !crate::office::is_usual(class, property.name, &value) {
                node.properties.push(Property::new(property.name, value));
            }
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
        node.children = self.children().iter().map(|child| child.to_node(old, shelf)).collect();
        node
    }

    /// A copy of the control and of those in it, without the numbers that files know them by.
    pub fn copy(&self) -> Self {
        let item = Self::foreign(self.class(), &self.name(), self.0.foreign.clone(), |own| own.usual);
        *item.0.values.borrow_mut() = self.0.values.borrow().iter().map(copy_of).collect();
        let others = self.0.others.borrow().iter().filter(|own| own.name != crate::office::ID).cloned().collect();
        *item.0.others.borrow_mut() = others;
        item.own_fonts();
        item.0.index.set(self.index());
        *item.0.rows.borrow_mut() = if self.is_classic() { self.rows().clone() } else { super::Rows::default() };
        for child in &*self.children() {
            item.add(&child.copy());
        }
        item
    }
}

/// Whether a form is one of Visual Basic 6.
pub fn is_classic(designer: &Designer) -> bool {
    designer.root.class.starts_with("VB.")
}

/// A value of its own: a font is not shared.
fn copy_of(value: &Value) -> Value {
    match value {
        Value::Object(Some(object)) => match object.downcast::<FontObject>() {
            Some(font) => FontObject::object(font.style().clone()).into(),
            None => value.clone(),
        },
        value => value.clone(),
    }
}
