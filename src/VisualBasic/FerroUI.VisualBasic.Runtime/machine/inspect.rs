//! Values as a debugger shows them.

use super::Machine;
use crate::array::Dimension;
use crate::library::CallKind;
use crate::{ClassInfo, Object, Type, Value};

/// A part of a value: an element, a member or a variable of an object.
#[derive(Clone, Debug)]
pub struct Part {
    pub name: String,
    /// The type, as `Variant/String`.
    pub kind: String,
    /// The value, or why there is none.
    pub value: Result<Value, String>,
}

/// The most characters of a text that are shown.
const LONGEST: usize = 250;

impl Machine {
    /// A value in one line, as source would have it. Arrays and objects have none of their own.
    pub fn text_of(&self, value: &Value) -> String {
        match value {
            Value::String(text) => {
                let text = text.to_str();
                let is_long = text.chars().count() > LONGEST;
                let shown: String = text.chars().take(LONGEST).map(|own| if own.is_control() { '□' } else { own }).collect();
                format!("\"{}{}\"", shown.replace('"', "\"\""), if is_long { "…" } else { "" })
            }
            Value::Date(_) => value.to_str().map_or_else(|_| String::new(), |text| format!("#{text}#")),
            Value::Object(None) => "Nothing".to_owned(),
            Value::Empty => "Empty".to_owned(),
            Value::Null => "Null".to_owned(),
            Value::Missing => "Missing".to_owned(),
            Value::Error(number) => format!("Error {number}"),
            Value::Object(Some(_)) | Value::Array(_) | Value::Record(_) => String::new(),
            other => other.to_str().unwrap_or_default(),
        }
    }

    fn name_of_type(&self, kind: &Type) -> String {
        match kind {
            Type::Class(at) => match self.program.classes.get(usize::from(*at)) {
                Some(ClassInfo::Library { class, .. }) => class.to_string(),
                Some(ClassInfo::Module(at)) => self.program.modules[usize::from(*at)].name.to_string(),
                None => "Object".to_owned(),
            },
            Type::Record(at) => {
                self.program.records.get(usize::from(*at)).map_or_else(|| "Type".to_owned(), |own| own.name.to_string())
            }
            Type::Array(element) => format!("{}()", self.name_of_type(element)),
            other => other.name().to_owned(),
        }
    }

    fn type_of_value(&self, value: &Value) -> String {
        match value {
            Value::Array(array) => {
                let bounds = |own: &Dimension| format!("{} to {}", own.lowest, own.highest());
                let bounds: Vec<String> = array.bounds.iter().map(bounds).collect();
                format!("{}({})", self.name_of_type(array.element()), bounds.join(", "))
            }
            Value::Object(None) => "Nothing".to_owned(),
            other => self.type_name(other),
        }
    }

    /// The type of a variable with that of its value, as `Variant/Long`.
    pub fn type_text(&self, kind: &Type, value: &Value) -> String {
        match (kind, value) {
            (Type::Variant, _) => format!("Variant/{}", self.type_of_value(value)),
            (Type::Object | Type::Class(_), Value::Object(Some(object))) => {
                format!("{}/{}", self.name_of_type(kind), object.class_name())
            }
            (Type::Array(_), Value::Array(_)) => self.type_of_value(value),
            _ => self.name_of_type(kind),
        }
    }

    /// Whether the value has parts that [`Self::parts`] gives.
    pub fn has_parts(&self, value: &Value) -> bool {
        match value {
            Value::Array(array) => !array.is_empty(),
            Value::Record(record) => !record.members.is_empty(),
            Value::Object(Some(object)) => match object.instance() {
                Some(instance) => !instance.fields.borrow().is_empty() || instance.inner.is_some(),
                None => true,
            },
            _ => false,
        }
    }

    /// The parts of a value, but not more than `most`. Those of an object of the host are its
    /// properties without arguments; they are asked for now.
    pub fn parts(&mut self, value: &Value, most: usize) -> Vec<Part> {
        match value {
            Value::Array(array) => {
                let count = array.len().min(most);
                let element = array.element();
                let part = |place: usize| {
                    let value = array.at(place)?;
                    Some(Part { name: indexes_of(&array.bounds, place), kind: self.type_text(element, &value), value: Ok(value) })
                };
                (0..count).filter_map(part).collect()
            }
            Value::Record(record) => {
                let members =
                    self.program.records.get(usize::from(record.kind)).map(|own| own.members.clone()).unwrap_or_default();
                let part = |(member, value): (&crate::Member, &Value)| Part {
                    name: member.name.to_string(),
                    kind: self.type_text(&member.kind, value),
                    value: Ok(value.clone()),
                };
                members.iter().zip(&record.members).take(most).map(part).collect()
            }
            Value::Object(Some(object)) => {
                let members = self.members(object).into_iter().take(most);
                let part = |own: super::Variable| Part {
                    name: own.name.to_string(),
                    kind: self.type_text(&own.kind, &own.value),
                    value: Ok(own.value),
                };
                let mut parts: Vec<Part> = members.map(part).collect();
                parts.extend(self.properties(object, most.saturating_sub(parts.len())));
                parts
            }
            _ => Vec::new(),
        }
    }

    /// The elements of a collection, or the properties of an object of the host.
    fn properties(&mut self, object: &Object, most: usize) -> Vec<Part> {
        let Some((library, class)) = self.class_of(object) else { return Vec::new() };
        let library = self.libraries[library].clone();
        let class = &library.classes[class];
        let mut parts = Vec::new();
        let own = class.members.iter().filter(|member| {
            member.kind == CallKind::Get && !member.is_hidden && member.signature().parameters.iter().all(|own| own.is_optional)
        });
        for member in own.take(most) {
            let value = self.look_at(object, &member.name.to_lowercase());
            let kind = value.as_ref().map(|value| self.type_text(&Type::Variant, value)).unwrap_or_default();
            let kind = kind.strip_prefix("Variant/").unwrap_or(&kind).to_owned();
            parts.push(Part { name: member.name.to_string(), kind, value });
        }
        let Some(mut items) = class.items.clone().and_then(|items| items(self, object).ok()) else { return parts };
        for at in 1..=most.saturating_sub(parts.len()) {
            let Ok(Some(value)) = items(self) else { break };
            let kind = self.type_text(&Type::Variant, &value);
            parts.push(Part { name: format!("Item {at}"), kind, value: Ok(value) });
        }
        parts
    }

    fn look_at(&mut self, object: &Object, name: &str) -> Result<Value, String> {
        let state = self.put_aside();
        let value = self.invoke(object, name, CallKind::Get, &[]);
        self.take_back(state);
        value.map_err(|fault| match fault.as_error() {
            Some(error) => format!("<{}>", error.description),
            None => "<No value>".to_owned(),
        })
    }
}

/// The name of an element by its place, such as `(1, 2)`.
fn indexes_of(bounds: &[Dimension], place: usize) -> String {
    let mut rest = place;
    let indexes = bounds.iter().map(|own| {
        let count = (own.count as usize).max(1);
        let at = rest % count;
        rest /= count;
        (i64::from(own.lowest) + at as i64).to_string()
    });
    format!("({})", indexes.collect::<Vec<_>>().join(", "))
}
