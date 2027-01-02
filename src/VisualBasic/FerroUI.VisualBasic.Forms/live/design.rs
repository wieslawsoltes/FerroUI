//! What a designer does with forms and controls: no events of a program run.

use super::{FontObject, FontStyle, FormItem, PictureObject};
use crate::schema::{Kind, PropertyInfo, Setting};
use ferroui_visualbasic_runtime::{Fault, Object, Value};
use std::rc::Rc;

/// A number as a property window shows it.
fn short(number: f64) -> String {
    let rounded = (number * 100.0).round() / 100.0;
    if rounded == 0.0 {
        "0".to_owned()
    } else {
        rounded.to_string()
    }
}

/// Reads a whole number, also as `&H8000000F&`.
fn whole_of(text: &str) -> Option<i32> {
    let text = text.trim();
    let digits = text.strip_prefix("&H").or_else(|| text.strip_prefix("&h"));
    match digits {
        Some(digits) => u32::from_str_radix(digits.trim_end_matches('&'), 16).ok().map(|number| number as i32),
        None => text.parse().ok(),
    }
}

fn refused() -> String {
    "Invalid property value.".to_owned()
}

/// What went wrong, for the user.
fn text_of(fault: &Fault) -> String {
    fault.as_error().map_or_else(refused, |error| error.description.to_string())
}

impl PropertyInfo {
    /// The texts that a property window offers.
    pub fn texts(&self) -> Vec<String> {
        match self.kind {
            Kind::Flag => vec!["True".to_owned(), "False".to_owned()],
            Kind::Choice => self.choices.iter().map(|(number, name)| format!("{number} - {name}")).collect(),
            _ => Vec::new(),
        }
    }
}

impl FormItem {
    /// The properties that a property window shows, in the order of their names.
    pub fn designed(&self) -> impl Iterator<Item = &'static PropertyInfo> {
        self.class().properties.iter().filter(|own| own.is_designed() && own.name != "Name")
    }

    /// The value of a property as a property window shows it.
    pub fn text_of(&self, property: &PropertyInfo) -> String {
        let value = self.get(property.name);
        match property.kind {
            Kind::Flag => if value.to_bool().unwrap_or_default() { "True" } else { "False" }.to_owned(),
            Kind::Color => format!("&H{:08X}&", value.to_i32().unwrap_or_default()),
            Kind::Choice => {
                let number = value.to_i32().unwrap_or_default();
                let name = property.choices.iter().find(|own| own.0 == number).map_or("", |own| &own.1);
                format!("{number} - {name}")
            }
            Kind::Number | Kind::Money => short(value.to_f64().unwrap_or_default()),
            Kind::Font => self.font().name,
            Kind::Picture => match super::picture_of(&value) {
                Some(data) => match PictureObject(data).kind() {
                    2 | 4 => "(Metafile)",
                    3 => "(Icon)",
                    _ => "(Bitmap)",
                },
                None => "(None)",
            }
            .to_owned(),
            _ if value.is_null() => String::new(),
            _ => value.to_str().unwrap_or_default(),
        }
    }

    /// Gives a property the value that the user wrote in a property window. Says why it cannot have
    /// it.
    pub fn design_text(&self, name: &str, text: &str) -> Result<(), String> {
        let property = self.class().property(name).ok_or_else(refused)?;
        let trimmed = text.trim();
        let value = match property.kind {
            Kind::Flag => match trimmed.to_lowercase().as_str() {
                "true" | "yes" | "on" => Value::TRUE,
                "false" | "no" | "off" => Value::FALSE,
                other => Value::Boolean(whole_of(other).ok_or_else(refused)? != 0),
            },
            Kind::Choice => {
                let number = trimmed.split(' ').next().and_then(whole_of);
                let named = || property.choices.iter().find(|own| own.1.eq_ignore_ascii_case(trimmed)).map(|own| own.0);
                Value::Long(number.or_else(named).ok_or_else(refused)?)
            }
            Kind::Color | Kind::Long | Kind::Short => Value::Long(whole_of(trimmed).ok_or_else(refused)?),
            Kind::Number | Kind::Money => {
                Value::Double(trimmed.parse::<f64>().ok().filter(|own| own.is_finite()).ok_or_else(refused)?)
            }
            Kind::Any if name == "Value" && trimmed.is_empty() => Value::Null,
            Kind::Any if matches!(property.usual, Setting::Whole(_)) => Value::Long(whole_of(trimmed).ok_or_else(refused)?),
            Kind::Any | Kind::Text => Value::text(text),
            Kind::Font => {
                if trimmed.is_empty() {
                    return Err(refused());
                }
                self.change_font(|font| trimmed.clone_into(&mut font.name));
                return Ok(());
            }
            // A picture can only be taken away with the keyboard.
            Kind::Picture if trimmed.is_empty() || trimmed == "(None)" => Value::NOTHING,
            Kind::Picture | Kind::Object => return Err(refused()),
        };
        self.design(name, value).map_err(|fault| text_of(&fault))
    }

    /// Gives a property a value, without the events that this has in a program.
    pub fn design(&self, name: &str, value: Value) -> Result<(), Fault> {
        if name.eq_ignore_ascii_case("TabIndex") {
            let at = usize::try_from(value.to_i32()?).map_err(|_| Fault::argument())?;
            if let Some(parent) = self.parent() {
                let mut order = parent.tab_order();
                order.retain(|own| own != self);
                order.insert(at.min(order.len()), self.clone());
                parent.set_tab_order(&order);
            }
            return Ok(());
        }
        self.set(name, value)?;
        if matches!(name, "Value" | "Text") {
            self.0.is_changed.set(false);
        }
        Ok(())
    }

    pub fn design_font(&self, font: FontStyle) -> Result<(), Fault> {
        self.design("Font", FontObject::object(font).into())
    }

    /// Gives a property a picture, or takes it away.
    pub fn design_picture(&self, name: &str, data: Option<Rc<[u8]>>) -> Result<(), Fault> {
        self.design(name, data.map_or(Value::NOTHING, |data| Object::new(PictureObject(data)).into()))
    }

    /// Left, top, width and height in the units of the form.
    pub fn area(&self) -> [f64; 4] {
        ["Left", "Top", "Width", "Height"].map(|name| self.number(name))
    }

    pub fn set_area(&self, [left, top, width, height]: [f64; 4]) {
        self.place_at(&[("Left", left), ("Top", top), ("Width", width.max(0.0)), ("Height", height.max(0.0))]);
    }

    /// The controls that are in this one, in the order of the tabulator.
    pub fn tab_order(&self) -> Vec<Self> {
        let mut order = self.children().clone();
        order.retain(|own| own.class().property("TabIndex").is_some());
        order.sort_by_key(|own| own.whole("TabIndex"));
        order
    }

    /// Gives the controls in this one the places in the order of the tabulator that they have here.
    pub fn set_tab_order(&self, order: &[Self]) {
        for (at, item) in order.iter().enumerate() {
            if item.whole("TabIndex") != at as i32 {
                item.put("TabIndex", Value::Integer(at as i16));
            }
        }
    }

    /// Changes the place among the controls that cover each other: from the one at the back to the
    /// one in front, or of a page among the others.
    pub fn move_to(&self, at: usize) {
        if let Some(parent) = self.parent() {
            parent.insert(at, self);
        }
    }
}
