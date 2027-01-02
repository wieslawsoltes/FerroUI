//! Objects around controls: lists of them, and what events give and take.

use super::{FormItem, Kind, Setting};
use crate::schema::Schema;
use ferroui_visualbasic_runtime::{Fault, HostObject, Object, Outcome, Value};
use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

/// What a list of parts has.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CollectionKind {
    Controls,
    Pages,
    Tabs,
}

/// `Controls`, `Pages` and `Tabs`.
pub(crate) struct Collection {
    pub owner: FormItem,
    pub kind: CollectionKind,
}

impl HostObject for Collection {
    fn class(&self) -> (&'static str, &'static str) {
        let name = match self.kind {
            CollectionKind::Controls => "Controls",
            CollectionKind::Pages => "Pages",
            CollectionKind::Tabs => "Tabs",
        };
        ("MSForms", name)
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn Any).downcast_ref::<Self>().is_some_and(|other| self.owner == other.owner && self.kind == other.kind)
    }
}

impl Collection {
    pub fn object(owner: &FormItem, kind: CollectionKind) -> Object {
        Object::new(Self { owner: owner.clone(), kind })
    }

    pub fn items(&self) -> Vec<FormItem> {
        if self.kind == CollectionKind::Controls {
            self.owner.controls()
        } else {
            self.owner.children().clone()
        }
    }

    pub fn item(&self, which: &Value) -> Outcome<FormItem> {
        let missing = || Fault::described(-2_147_024_809, "Could not find the specified object.");
        let items = self.items();
        if let Value::String(name) = which {
            let name = name.to_str();
            return items.into_iter().find(|own| own.name().eq_ignore_ascii_case(&name)).ok_or_else(missing);
        }
        let at = usize::try_from(which.to_i32()?).map_err(|_| missing())?;
        items.into_iter().nth(at).ok_or_else(missing)
    }

    /// `Add`. What is added is in front of the others.
    pub fn add(&self, class: Option<&str>, name: Option<&str>, is_visible: bool) -> Outcome<FormItem> {
        let class = match (self.kind, class) {
            (CollectionKind::Pages, _) => "Page",
            (CollectionKind::Tabs, _) => "Tab",
            (CollectionKind::Controls, class) => {
                // `Forms.TextBox.1`
                let mut parts = class.unwrap_or_default().split('.');
                match (parts.next(), parts.next()) {
                    (Some(library), Some(class)) if library.eq_ignore_ascii_case("Forms") => class,
                    _ => return Err(Fault::described(-2_147_221_005, "Invalid class string")),
                }
            }
        };
        let class = Schema::office().class(class).filter(|class| !class.is_form() && class.name != "Control");
        let class = class.ok_or_else(|| Fault::described(-2_147_221_005, "Invalid class string"))?;
        let form = self.owner.form();
        let name = match name.filter(|name| !name.is_empty()) {
            Some(name) if self.items().iter().any(|own| own.name().eq_ignore_ascii_case(name)) => {
                return Err(Fault::described(-2_147_024_809, "Could not add the control. The name is already in use."));
            }
            Some(name) => name.to_owned(),
            None => form.free_name(class.name),
        };
        let item = FormItem::new(class, &name);
        if !is_visible {
            item.put("Visible", Value::FALSE);
        }
        self.owner.add(&item);
        Ok(item)
    }

    /// `Remove`
    pub fn remove(&self, which: &Value) -> Outcome<FormItem> {
        let item = self.item(which)?;
        if let Some(parent) = item.parent() {
            parent.remove(&item);
        }
        self.keep_choice();
        Ok(item)
    }

    /// `Clear`
    pub fn clear(&self) {
        let children = self.owner.children().clone();
        for child in &children {
            self.owner.remove(child);
        }
        self.keep_choice();
    }

    /// Shows another page where the one that was shown is gone.
    fn keep_choice(&self) {
        if self.kind != CollectionKind::Controls {
            let count = self.owner.children().len() as i32;
            if self.owner.whole("Value") >= count {
                self.owner.put("Value", Value::Long(count - 1));
            }
        }
    }
}

impl FormItem {
    /// A name for a new control: that of its class with a number.
    pub fn free_name(&self, class: &str) -> String {
        let names: Vec<Rc<str>> = self.controls().iter().map(Self::name).collect();
        let is_free = |name: &String| !names.iter().any(|own| own.eq_ignore_ascii_case(name));
        (1..).map(|number| format!("{class}{number}")).find(is_free).unwrap_or_default()
    }

    /// Adds a page or a tab to a control that has some.
    pub fn add_part(&self, name: Option<&str>, caption: Option<&str>) -> Option<Self> {
        let class = Schema::office().class(if self.class().name == "TabStrip" { "Tab" } else { "Page" })?;
        let names: Vec<Rc<str>> = self.children().iter().map(Self::name).collect();
        let is_free = |name: &String| !names.iter().any(|own| own.eq_ignore_ascii_case(name));
        let free = || (1..).map(|number| format!("{}{number}", class.name)).find(is_free).unwrap_or_default();
        let name = name.map_or_else(free, str::to_owned);
        let item = Self::with(class, &name, |own| own.first());
        item.put("Caption", Value::text(caption.unwrap_or(&name)));
        self.add(&item);
        Some(item)
    }

    /// The value that a property has in a new control, for a list of properties.
    pub fn is_usual(&self, name: &str) -> bool {
        let Some(property) = self.class().property(name) else { return true };
        match (property.kind, property.usual, self.stored(name)) {
            (Kind::Font, ..) => false,
            (_, Setting::Nothing, Value::Null | Value::Empty | Value::Object(None)) => true,
            (_, Setting::Nothing, value) => value.to_str().is_ok_and(|text| text.is_empty()),
            (_, usual, value) => value == super::value_of(property, usual),
        }
    }
}

/// `ReturnBoolean` and its kin: a value that the procedure for an event can change.
#[derive(Clone)]
pub struct ReturnValue {
    class: &'static str,
    value: Rc<RefCell<Value>>,
}

impl ReturnValue {
    pub fn new(class: &'static str, value: Value) -> Self {
        Self { class, value: Rc::new(RefCell::new(value)) }
    }

    /// The object for an argument.
    pub fn object(&self) -> Value {
        Object::new(self.clone()).into()
    }

    pub fn get(&self) -> Value {
        self.value.borrow().clone()
    }

    pub(crate) fn set(&self, value: &Value) -> Outcome<()> {
        let value = match self.class {
            "ReturnBoolean" => Value::Boolean(value.to_bool()?),
            "ReturnInteger" => Value::Integer(value.to_i16()?),
            "ReturnSingle" => Value::Single(value.to_f32()?),
            "ReturnString" => Value::String(value.to_text()?),
            _ => Value::Long(value.to_i32()?),
        };
        *self.value.borrow_mut() = value;
        Ok(())
    }
}

impl HostObject for ReturnValue {
    fn class(&self) -> (&'static str, &'static str) {
        ("MSForms", self.class)
    }
}

/// `DataObject`: texts for the clipboard, each with its format.
#[derive(Clone, Default)]
pub struct DataObject(Rc<RefCell<Vec<(Value, String)>>>);

impl DataObject {
    /// The text in the usual format, which is that of the clipboard.
    pub fn text(&self) -> Option<String> {
        self.text_of(&Value::Long(1))
    }

    /// Replaces everything with a text, such as that of the clipboard.
    pub fn set_text(&self, text: Option<&str>) {
        *self.0.borrow_mut() = text.map(|text| (Value::Long(1), text.to_owned())).into_iter().collect();
    }

    pub(crate) fn text_of(&self, format: &Value) -> Option<String> {
        self.0.borrow().iter().find(|own| is_same(&own.0, format)).map(|own| own.1.clone())
    }

    pub(crate) fn put(&self, format: Value, text: String) {
        let mut all = self.0.borrow_mut();
        all.retain(|own| !is_same(&own.0, &format));
        all.push((format, text));
    }

    pub(crate) fn clear(&self) {
        self.0.borrow_mut().clear();
    }
}

fn is_same(one: &Value, two: &Value) -> bool {
    match (one.to_str(), two.to_str()) {
        (Ok(one), Ok(two)) => one.eq_ignore_ascii_case(&two),
        _ => false,
    }
}

impl HostObject for DataObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("MSForms", "DataObject")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn Any).downcast_ref::<Self>().is_some_and(|other| Rc::ptr_eq(&self.0, &other.0))
    }
}

/// A program asks for the clipboard with [`ferroui_visualbasic_runtime::Request::Host`].
#[derive(Clone)]
pub enum ClipboardRequest {
    /// The text of the object belongs on the clipboard.
    Write(DataObject),
    /// The object gets the text of the clipboard.
    Read(DataObject),
}
