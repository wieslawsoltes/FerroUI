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

/// The side of the sign that a designer shows for a timer, in points.
pub(super) const SIGN: f64 = 21.0;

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
        let has_index = self.is_classic() && !self.class().is_form();
        let is_shown = move |own: &&PropertyInfo| own.is_designed() && own.name != "Name" || has_index && own.name == "Index";
        self.class().properties.iter().filter(is_shown)
    }

    /// Whether it is a control that a designer puts somewhere, and not a form, a page or a menu.
    pub fn is_control(&self) -> bool {
        !self.class().is_form() && !matches!(self.class().name, "Page" | "Tab" | "Menu")
    }

    /// Whether the user gives the control its size. A timer has always the same.
    pub fn has_size(&self) -> bool {
        self.role() != "Timer"
    }

    /// The value of a property as a property window shows it.
    pub fn text_of(&self, property: &PropertyInfo) -> String {
        if property.has_arguments() {
            return "(List)".to_owned();
        }
        if property.name == "Index" && self.is_classic() {
            return self.index().map(|own| own.to_string()).unwrap_or_default();
        }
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
        if property.name == "Index" && self.is_classic() {
            return self.design_index(trimmed);
        }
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

    /// The place in an array of controls, or none if the text is empty.
    fn design_index(&self, text: &str) -> Result<(), String> {
        let index = match text {
            "" => None,
            _ => Some(text.parse::<i16>().ok().filter(|own| *own >= 0).ok_or_else(refused)?),
        };
        let name = self.name();
        let is_other = |own: &Self| own != self && own.name().eq_ignore_ascii_case(&name);
        let others: Vec<Self> = self.form().controls().into_iter().filter(is_other).collect();
        if index.is_none() && !others.is_empty() {
            return Err(format!("The control '{name}' is part of an array and must have an index."));
        }
        if index.is_some() && others.iter().any(|own| own.index() == index) {
            return Err(format!("Control array already has an element at index '{text}'."));
        }
        self.set_index(index);
        self.tell(super::Change::Property("Index"));
        Ok(())
    }

    /// The texts or the numbers of the rows that a list has from the beginning.
    pub fn lines_of(&self, name: &str) -> Vec<String> {
        let rows = self.rows();
        let is_number = name == "ItemData";
        let number = |at: usize| self.item_data(&Value::Long(at as i32)).unwrap_or_default().to_string();
        (0..rows.len()).map(|at| if is_number { number(at) } else { rows.text(at, 0) }).collect()
    }

    /// Gives a list the rows that it has from the beginning, or the rows their numbers.
    pub fn design_lines(&self, name: &str, lines: &[String]) -> Result<(), String> {
        if name == "ItemData" {
            let numbers: Option<Vec<i32>> = lines.iter().map(|own| whole_of(own)).collect();
            let count = self.rows().len();
            for (at, number) in numbers.ok_or_else(refused)?.into_iter().enumerate().take(count) {
                self.set_item_data(&Value::Long(at as i32), number).map_err(|fault| text_of(&fault))?;
            }
            return Ok(());
        }
        let numbers: Vec<i32> =
            (0..self.rows().len()).map(|at| self.item_data(&Value::Long(at as i32)).unwrap_or_default()).collect();
        let row = |(at, text): (usize, &String)| match numbers.get(at) {
            Some(number) if *number != 0 => vec![Value::text(text.as_str()), Value::Long(*number)],
            _ => vec![Value::text(text.as_str())],
        };
        self.set_rows(lines.iter().enumerate().map(row).collect(), false);
        Ok(())
    }

    /// The two ends of a line, in points from the corner of what it is on.
    pub fn ends(&self) -> Option<[[f64; 2]; 2]> {
        let at = |name: &str| self.own_number(name);
        (self.role() == "Line").then(|| [[at("X1"), at("Y1")], [at("X2"), at("Y2")]])
    }

    /// Gives a line its ends.
    pub fn set_ends(&self, [from, to]: [[f64; 2]; 2]) {
        if self.role() == "Line" {
            for (name, place) in [("X1", from[0]), ("Y1", from[1]), ("X2", to[0]), ("Y2", to[1])] {
                self.put(name, Value::Single(place as f32));
            }
        }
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

    /// The controls that are in this one, in the order of the tabulator. In Visual Basic 6 the
    /// whole form has one order.
    pub fn tab_order(&self) -> Vec<Self> {
        let mut order = if self.is_classic() { self.form().controls() } else { self.children().clone() };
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
