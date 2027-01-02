//! The fields of forms in the older way: text, check boxes and lists that are fields with data of
//! their own (`w:ffData`).

use crate::content::{Content, FieldMark, Object, Paragraph};
use ferroui_openxml::units::on_off;
use ferroui_openxml::{Element, Ns};
use std::sync::Arc;

named! {
    /// What can be typed into a text field of a form.
    pub enum FormTextKind {
        Regular = "regular",
        Number = "number",
        Date = "date",
        CurrentDate = "currentDate",
        CurrentTime = "currentTime",
        /// The result of a formula.
        Calculated = "calculated",
    }
}

/// A text field of a form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormText {
    pub kind: FormTextKind,
    /// The text that it starts with, or the formula.
    pub default: String,
    /// The most characters it takes.
    pub length: Option<u32>,
    /// A picture of a number or a date, or how capitals are written.
    pub format: String,
}

impl Default for FormText {
    fn default() -> Self {
        Self {
            kind: FormTextKind::Regular,
            default: String::new(),
            length: None,
            format: String::new(),
        }
    }
}

/// A check box of a form.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormCheck {
    /// Its size in half points; absent when it is as large as the text.
    pub size: Option<i32>,
    pub default: bool,
    /// Absent as long as it is at its default.
    pub checked: Option<bool>,
}

impl FormCheck {
    pub fn is_checked(&self) -> bool {
        self.checked.unwrap_or(self.default)
    }
}

/// A list of a form, of which one item is chosen.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FormList {
    pub items: Vec<String>,
    pub default: Option<usize>,
    pub chosen: Option<usize>,
}

impl FormList {
    /// The most items that Word takes.
    pub const MOST: usize = 25;

    /// The index of the item that is shown.
    pub fn index(&self) -> usize {
        self.chosen.or(self.default).unwrap_or(0)
    }

    /// The item that is shown.
    pub fn shown(&self) -> &str {
        self.items.get(self.index()).map_or("", String::as_str)
    }
}

/// What a field of a form is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FormKind {
    Text(FormText),
    Check(FormCheck),
    List(FormList),
}

impl FormKind {
    /// The code of the field.
    pub fn code(&self) -> &'static str {
        match self {
            Self::Text(_) => "FORMTEXT",
            Self::Check(_) => "FORMCHECKBOX",
            Self::List(_) => "FORMDROPDOWN",
        }
    }

    /// What the names of such fields begin with.
    pub(crate) fn stem(&self) -> &'static str {
        match self {
            Self::Text(_) => "Text",
            Self::Check(_) => "Check",
            Self::List(_) => "Dropdown",
        }
    }
}

/// The data of a field of a form.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FormData {
    /// The name of the bookmark around the field, by which formulas find it.
    pub name: String,
    /// It can be filled in.
    pub is_enabled: bool,
    /// Formulas are computed again when the field is left.
    pub calculates: bool,
    /// What the status bar says about it, and what is shown with F1.
    pub status: String,
    pub help: String,
    pub kind: FormKind,
}

/// The value of a child, without one of its own namespace.
fn value<'e>(element: &'e Element, name: &str) -> Option<&'e str> {
    element.child(Ns::W, name)?.attr_ns(Ns::W, "val")
}

/// A child that turns something on, if it is there.
fn switch(element: &Element, name: &str) -> Option<bool> {
    let child = element.child(Ns::W, name)?;
    Some(on_off(child.attr_ns(Ns::W, "val")))
}

fn number<T: std::str::FromStr>(element: &Element, name: &str) -> Option<T> {
    value(element, name)?.parse().ok()
}

fn element(name: &str) -> Element {
    Element::new(Ns::W, name)
}

fn with_value(name: &str, value: &str) -> Element {
    element(name).with_attr_ns(Ns::W, "val", value)
}

fn with_switch(name: &str, is_on: bool) -> Element {
    with_value(name, if is_on { "1" } else { "0" })
}

impl FormData {
    /// What a check box or a list shows, as a sign or a text.
    pub fn shown(&self) -> Option<String> {
        match &self.kind {
            FormKind::Check(check) => {
                let sign = if check.is_checked() {
                    '\u{2612}'
                } else {
                    '\u{2610}'
                };
                Some(sign.into())
            }
            FormKind::List(list) => Some(list.shown().to_owned()),
            FormKind::Text(_) => None,
        }
    }

    pub fn new(kind: FormKind) -> Self {
        Self {
            name: String::new(),
            is_enabled: true,
            calculates: false,
            status: String::new(),
            help: String::new(),
            kind,
        }
    }

    /// Reads `w:ffData`; nothing when it is of no kind of field.
    pub fn read(data: &Element) -> Option<Self> {
        let kind = if let Some(check) = data.child(Ns::W, "checkBox") {
            FormKind::Check(FormCheck {
                size: number(check, "size"),
                default: switch(check, "default").unwrap_or(false),
                checked: switch(check, "checked"),
            })
        } else if let Some(list) = data.child(Ns::W, "ddList") {
            let items = list.children_named(Ns::W, "listEntry");
            let item = |item: &Element| item.attr_ns(Ns::W, "val").unwrap_or_default().to_owned();
            FormKind::List(FormList {
                items: items.map(item).collect(),
                default: number(list, "default"),
                chosen: number(list, "result"),
            })
        } else {
            let text = data.child(Ns::W, "textInput")?;
            let own = |name: &str| value(text, name).unwrap_or_default().to_owned();
            FormKind::Text(FormText {
                kind: value(text, "type")
                    .and_then(FormTextKind::parse)
                    .unwrap_or(FormTextKind::Regular),
                default: own("default"),
                length: number(text, "maxLength").filter(|length| *length > 0),
                format: own("format"),
            })
        };
        let own = |name: &str| value(data, name).unwrap_or_default().to_owned();
        Some(Self {
            name: own("name"),
            is_enabled: switch(data, "enabled").unwrap_or(true),
            calculates: switch(data, "calcOnExit").unwrap_or(false),
            status: own("statusText"),
            help: own("helpText"),
            kind,
        })
    }

    /// Writes `w:ffData`. What is not known here, like the names of macros, is taken from `old`.
    pub fn to_element(&self, old: Option<&Element>) -> Element {
        let mut data = element("ffData")
            .with_child(with_value("name", &self.name))
            .with_child(with_switch("enabled", self.is_enabled))
            .with_child(with_switch("calcOnExit", self.calculates));
        let others = old.into_iter().flat_map(Element::elements);
        let known = [
            "name",
            "enabled",
            "calcOnExit",
            "helpText",
            "statusText",
            "checkBox",
            "ddList",
            "textInput",
        ];
        for other in others.filter(|other| !known.contains(&&*other.local)) {
            data.push(other.clone());
        }
        for (name, text) in [("helpText", &self.help), ("statusText", &self.status)] {
            if !text.is_empty() {
                let kind = element(name).with_attr_ns(Ns::W, "type", "text");
                data.push(kind.with_attr_ns(Ns::W, "val", text.as_str()));
            }
        }
        data.push(match &self.kind {
            FormKind::Check(check) => {
                let mut own = element("checkBox");
                own.push(match check.size {
                    Some(size) => with_value("size", &size.to_string()),
                    None => element("sizeAuto"),
                });
                own.push(with_switch("default", check.default));
                if let Some(checked) = check.checked {
                    own.push(with_switch("checked", checked));
                }
                own
            }
            FormKind::List(list) => {
                let mut own = element("ddList");
                for (name, index) in [("result", list.chosen), ("default", list.default)] {
                    if let Some(index) = index {
                        own.push(with_value(name, &index.to_string()));
                    }
                }
                for item in &list.items {
                    own.push(with_value("listEntry", item));
                }
                own
            }
            FormKind::Text(text) => {
                let mut own = element("textInput");
                if text.kind != FormTextKind::Regular {
                    own.push(with_value("type", text.kind.name()));
                }
                if !text.default.is_empty() {
                    own.push(with_value("default", &text.default));
                }
                if let Some(length) = text.length {
                    own.push(with_value("maxLength", &length.to_string()));
                }
                if !text.format.is_empty() {
                    own.push(with_value("format", &text.format));
                }
                own
            }
        });
        data
    }
}

impl FieldMark {
    fn form_element(&self) -> Option<&Arc<Element>> {
        self.data.iter().find(|data| &*data.local == "ffData")
    }

    /// What it says about a field of a form.
    pub fn form(&self) -> Option<FormData> {
        FormData::read(self.form_element()?)
    }

    pub(crate) fn set_form(&mut self, form: &FormData) {
        let new = Arc::new(form.to_element(self.form_element().map(|old| &**old)));
        match self.data.iter_mut().find(|data| &*data.local == "ffData") {
            Some(old) => *old = new,
            None => self.data.push(new),
        }
    }
}

impl Paragraph {
    /// What a check box or a list of a form shows, whose field ends with a run of the paragraph
    /// and starts in it. They have no text of their own in the document.
    pub fn form_text(&self, end: usize) -> Option<String> {
        let mut inner = 0;
        for run in self.runs[..end].iter().rev() {
            match run.content.object().map(|object| &**object) {
                Some(Object::FieldEnd) => inner += 1,
                Some(Object::FieldBegin(_)) if inner > 0 => inner -= 1,
                Some(Object::FieldBegin(mark)) => return mark.form()?.shown(),
                None if matches!(run.content, Content::Text) && inner == 0 => return None,
                _ => {}
            }
        }
        None
    }
}
