//! What properties give and take.

use super::{Change, Collection, CollectionKind, FontObject, FontStyle, FormItem, PictureObject, Question, Stage};
use crate::schema::{Kind, PropertyInfo};
use ferroui_visualbasic_runtime::{Fault, Machine, Outcome, Value};
use std::rc::Rc;

/// An event that a change raises.
pub(crate) struct Raised {
    pub item: FormItem,
    pub event: &'static str,
    pub arguments: Vec<Value>,
}

impl Raised {
    pub fn new(item: &FormItem, event: &'static str) -> Self {
        Self { item: item.clone(), event, arguments: Vec::new() }
    }
}

type Events = Vec<Raised>;

fn refused(name: &str) -> Fault {
    Fault::described(380, format!("Could not set the {name} property. Invalid property value.").as_str())
}

/// Gives a value the type of a property.
fn fitting(property: &PropertyInfo, value: &Value) -> Outcome {
    let name = property.name;
    let mismatch = |_| Fault::described(-2_147_352_571, format!("Could not set the {name} property. Type mismatch.").as_str());
    Ok(match property.kind {
        Kind::Flag => Value::Boolean(value.to_bool().map_err(mismatch)?),
        Kind::Text => match value {
            Value::Null => Value::text(""),
            value => Value::String(value.to_text().map_err(mismatch)?),
        },
        Kind::Color | Kind::Long => Value::Long(value.to_i32().map_err(mismatch)?),
        Kind::Choice => {
            let number = value.to_i32().map_err(mismatch)?;
            if !property.choices.iter().any(|(own, _)| *own == number) {
                return Err(refused(name));
            }
            Value::Long(number)
        }
        Kind::Short => Value::Integer(value.to_i16().map_err(mismatch)?),
        Kind::Number => Value::Single(value.to_f32().map_err(mismatch)?),
        Kind::Money => Value::Currency(value.to_currency().map_err(mismatch)?),
        Kind::Any | Kind::Object => value.clone(),
        Kind::Picture => match value {
            Value::Object(None) => Value::NOTHING,
            Value::Object(Some(object)) if object.downcast::<PictureObject>().is_some() => value.clone(),
            _ => return Err(Fault::mismatch()),
        },
        Kind::Font => value.clone(),
    })
}

impl FormItem {
    /// The value that is stored for a property, in the way of Microsoft Forms.
    pub(super) fn stored(&self, name: &str) -> Value {
        if self.is_classic() {
            if let Some(value) = self.seen(name) {
                return value;
            }
        }
        self.own(name)
    }

    /// The value that is stored under the name that the class of the control has for it.
    pub(crate) fn own(&self, name: &str) -> Value {
        self.class().find(name).map_or(Value::Empty, |at| self.0.values.borrow()[at].clone())
    }

    /// Stores a value as it is, and tells the window.
    pub(super) fn put(&self, name: &str, value: Value) {
        let class = self.class();
        // What a field of Visual Basic 6 shows has another name.
        let other = || match class.name {
            "TextBox" | "ComboBox" if class.is_classic() && name == "Value" => class.find("Text").map(|at| (at, "Value")),
            _ => None,
        };
        let Some((at, told)) = class.find(name).map(|at| (at, class.properties[at].name)).or_else(other) else { return };
        let value = match (class.properties[at].kind, value) {
            (Kind::Short, Value::Long(number)) => Value::Integer(number as i16),
            (_, value) => value,
        };
        let old = std::mem::replace(&mut self.0.values.borrow_mut()[at], value);
        drop(old);
        self.tell(Change::Property(told));
    }

    /// The state of a box that is checked or not; `None` stands for the third one.
    pub fn is_checked(&self) -> Option<bool> {
        match self.stored("Value") {
            Value::Null => None,
            value => Some(value.to_bool().unwrap_or_default()),
        }
    }

    /// The number of a property; 0 if there is none.
    pub fn number(&self, name: &str) -> f64 {
        self.stored(name).to_f64().unwrap_or_default()
    }

    pub fn whole(&self, name: &str) -> i32 {
        self.stored(name).to_i32().unwrap_or_default()
    }

    pub fn flag(&self, name: &str) -> bool {
        self.stored(name).to_bool().unwrap_or_default()
    }

    pub fn text(&self, name: &str) -> String {
        match self.stored(name) {
            Value::Null | Value::Empty => String::new(),
            value => value.to_str().unwrap_or_default(),
        }
    }

    /// The font of the control.
    pub fn font(&self) -> FontStyle {
        match self.stored("Font") {
            Value::Object(Some(font)) => font.downcast::<FontObject>().map(|font| font.style().clone()).unwrap_or_default(),
            _ => FontStyle::default(),
        }
    }

    pub(super) fn change_font(&self, change: impl FnOnce(&mut FontStyle)) {
        if let Value::Object(Some(font)) = self.stored("Font") {
            if let Some(font) = font.downcast::<FontObject>() {
                font.change(change);
            }
        }
    }

    /// The bytes of the picture that a property has.
    pub fn picture(&self, name: &str) -> Option<Rc<[u8]>> {
        super::picture_of(&self.stored(name))
    }

    /// Whether the control shows a list.
    pub fn has_rows(&self) -> bool {
        self.class().property("ListCount").is_some()
    }

    /// The pages of a control that has some, or its tabs, and the one that is shown.
    pub fn shown_part(&self) -> Option<Self> {
        let at = usize::try_from(self.whole("Value")).ok()?;
        self.children().get(at).cloned()
    }

    /// The place of a page or a tab among the others.
    pub fn place(&self) -> Option<usize> {
        self.parent()?.children().iter().position(|own| own == self)
    }

    fn answer(&self, question: Question, at: usize) -> f64 {
        self.ask(question).map_or(0.0, |answer| answer[at])
    }

    /// The value of a property that needs no arguments, as a program gets it.
    pub fn get(&self, name: &str) -> Value {
        let single = |number: f64| Value::Single(number as f32);
        let object = |item: Option<Self>| Value::Object(item.map(|item| item.object()));
        let flag = |question: Question| Value::Boolean(self.answer(question, 0) != 0.0);
        let class = self.class();
        let list = |kind: CollectionKind| Collection::object(self, kind).into();
        let name = class.property(name).map_or("", |own| own.name);
        if class.is_classic() {
            if let Some(value) = self.classic_get(name) {
                return value;
            }
        }
        match name {
            "Name" => Value::text(&*self.name()),
            "Parent" => object(self.parent()),
            "Object" => self.object().into(),
            "ActiveControl" => object(self.form().active().filter(|active| active.is_in(self))),
            "Controls" => list(CollectionKind::Controls),
            "Pages" => list(CollectionKind::Pages),
            "Tabs" => list(CollectionKind::Tabs),
            "SelectedItem" => object(self.shown_part()),
            "Index" => match self.index() {
                Some(index) => Value::Integer(index),
                None => Value::Long(self.place().map_or(0, |at| at as i32)),
            },
            "InsideWidth" => single((self.number("Width") - self.edges().0).max(0.0)),
            "InsideHeight" => single((self.number("Height") - self.edges().1).max(0.0)),
            "ClientLeft" => single(self.answer(Question::ClientArea, 0)),
            "ClientTop" => single(self.answer(Question::ClientArea, 1)),
            "ClientWidth" => single(self.answer(Question::ClientArea, 2)),
            "ClientHeight" => single(self.answer(Question::ClientArea, 3)),
            "ListCount" => Value::Long(self.rows().len() as i32),
            "ListIndex" => Value::Long(self.rows().current.map_or(-1, |at| at as i32)),
            "TopIndex" => Value::Long(if self.rows().is_empty() { -1 } else { self.rows().top as i32 }),
            "LineCount" => Value::Long(self.ask(Question::LineCount).map_or(1, |answer| answer[0] as i32)),
            "CurLine" => Value::Long(self.answer(Question::CurrentLine, 0) as i32),
            "CurX" | "CurTargetX" => Value::Long(self.answer(Question::CaretX, 0) as i32),
            "CanUndo" => flag(Question::CanUndo),
            "CanRedo" => flag(Question::CanRedo),
            "CanPaste" => flag(Question::CanPaste),
            "TextLength" => Value::Long(self.shown_text().encode_utf16().count() as i32),
            "SelText" => {
                let units: Vec<u16> = self.shown_text().encode_utf16().collect();
                let (start, end) = self.selection();
                Value::text(String::from_utf16_lossy(&units[start..end]))
            }
            "MatchFound" => Value::Boolean(self.rows().current.is_some()),
            "Visible" if class.is_form() => Value::Boolean(self.stage() == Stage::Shown),
            "Text" => Value::text(self.shown_text()),
            "Value" => match class.name {
                "TextBox" => Value::text(self.shown_text()),
                "ListBox" => match self.rows().current {
                    Some(row) if self.whole("MultiSelect") == 0 => self.bound_value(row),
                    _ => Value::Null,
                },
                "ComboBox" => match self.rows().current {
                    Some(row) => self.bound_value(row),
                    None => Value::text(self.shown_text()),
                },
                "CommandButton" => Value::FALSE,
                _ => self.own(name),
            },
            "FontName" => Value::text(self.font().name),
            "FontSize" => Value::Currency((self.font().size * 10_000.0).round() as i64),
            "FontBold" => Value::Boolean(self.font().is_bold()),
            "FontItalic" => Value::Boolean(self.font().is_italic),
            "FontUnderline" => Value::Boolean(self.font().is_underlined),
            "FontStrikethru" => Value::Boolean(self.font().is_struck),
            "FontWeight" => Value::Integer(self.font().weight as i16),
            _ => self.own(name),
        }
    }

    /// The text that a field or a list shows.
    pub fn shown_text(&self) -> String {
        match (self.role(), self.rows().current) {
            ("ListBox" | "ComboBox", Some(row)) => self.row_text(row),
            ("ListBox", None) => String::new(),
            _ => self.text("Value"),
        }
    }

    /// The selected part of the text, in units of UTF-16.
    pub fn selection(&self) -> (usize, usize) {
        let length = self.shown_text().encode_utf16().count();
        let start = usize::try_from(self.whole("SelStart")).unwrap_or(0).min(length);
        let count = usize::try_from(self.whole("SelLength")).unwrap_or(0);
        (start, (start + count).min(length))
    }

    /// Scrolls what is in a surface, as the user does: `ScrollLeft` or `ScrollTop`.
    pub fn place_scroll(&self, name: &'static str, value: f64) {
        let value = Value::Single(value as f32);
        if self.stored(name) != value {
            self.put(name, value);
        }
    }

    /// Keeps where the window of the form is now.
    pub fn keep_place(&self, left: f64, top: f64) {
        for (name, value) in [("Left", left), ("Top", top)] {
            if let Some(at) = self.class().find(name) {
                self.0.values.borrow_mut()[at] = Value::Single(value as f32);
            }
        }
    }

    /// Keeps which part of the text the user selected, in units of UTF-16.
    pub fn keep_selection(&self, start: usize, length: usize) {
        for (name, value) in [("SelStart", start), ("SelLength", length)] {
            if let Some(at) = self.class().find(name) {
                self.0.values.borrow_mut()[at] = Value::Long(value as i32);
            }
        }
    }

    /// Gives a property a value as a program does, and tells which events that raises.
    pub(crate) fn set(&self, name: &str, value: Value) -> Outcome<Events> {
        let events = self.assign(name, value)?;
        const SIDES: [&str; 2] = ["Left", "Top"];
        if !SIDES.iter().any(|side| side.eq_ignore_ascii_case(name)) {
            self.fit();
        }
        Ok(events)
    }

    /// Makes a control with `AutoSize` as large as its content.
    pub fn fit(&self) {
        if self.class().property("AutoSize").is_some() && self.flag("AutoSize") {
            self.size_to_fit();
        }
    }

    /// Makes a control that can have `AutoSize` as large as its content.
    pub fn size_to_fit(&self) {
        if self.class().property("AutoSize").is_none() {
            return;
        }
        if let Some([width, height, ..]) = self.ask(Question::ContentSize) {
            self.place_at(&[("Width", width), ("Height", height)]);
        }
    }

    fn assign(&self, name: &str, value: Value) -> Outcome<Events> {
        let class = self.class();
        let property = class.property(name).ok_or_else(|| Fault::error(438))?;
        let name = property.name;
        let value = fitting(property, &value)?;
        let units = |number: i32| number.max(0);
        if class.is_classic() {
            if let Some(events) = self.classic_assign(name, &value) {
                return events;
            }
        }
        match name {
            "Name" => return Err(Fault::described(382, "Could not set the Name property. Cannot set property at run time.")),
            "Value" => return self.set_value(value),
            "Text" => return self.set_text(&value.to_str()?),
            "ListIndex" => {
                let row = match value.to_i32()? {
                    -1 => None,
                    at => Some(usize::try_from(at).ok().filter(|at| *at < self.rows().len()).ok_or_else(|| refused(name))?),
                };
                return Ok(self.choose(row));
            }
            "TopIndex" => {
                let at = usize::try_from(value.to_i32()?).unwrap_or(0).min(self.rows().len().saturating_sub(1));
                self.0.rows.borrow_mut().top = at;
                self.tell(Change::Rows);
            }
            "Index" => {
                let at = usize::try_from(value.to_i32()?).map_err(|_| refused(name))?;
                if let Some(parent) = self.parent() {
                    parent.insert(at, self);
                }
            }
            "SelStart" | "SelLength" => self.put(name, Value::Long(units(value.to_i32()?))),
            "SelText" => {
                let mut text: Vec<u16> = self.shown_text().encode_utf16().collect();
                let (start, end) = self.selection();
                let new: Vec<u16> = value.to_str()?.encode_utf16().collect();
                let caret = start + new.len();
                text.splice(start..end, new);
                let events = self.set_text(&String::from_utf16_lossy(&text))?;
                self.put("SelStart", Value::Long(caret as i32));
                self.put("SelLength", Value::Long(0));
                return Ok(events);
            }
            "Font" => {
                let font = match &value {
                    Value::Object(Some(font)) => font.downcast::<FontObject>().map(|font| font.style().clone()),
                    _ => None,
                };
                let font = font.ok_or_else(Fault::mismatch)?;
                self.change_font(|own| *own = font);
            }
            "FontName" => {
                let new = value.to_str()?;
                self.change_font(|own| own.name = new);
            }
            "FontSize" => {
                let size = value.to_f64()?;
                self.change_font(|own| own.size = size);
            }
            "FontBold" => {
                let weight = if value.to_bool()? { 700 } else { 400 };
                self.change_font(|own| own.weight = weight);
            }
            "FontWeight" => {
                let weight = value.to_i32()?;
                self.change_font(|own| own.weight = weight);
            }
            "FontItalic" => {
                let is = value.to_bool()?;
                self.change_font(|own| own.is_italic = is);
            }
            "FontUnderline" => {
                let is = value.to_bool()?;
                self.change_font(|own| own.is_underlined = is);
            }
            "FontStrikethru" => {
                let is = value.to_bool()?;
                self.change_font(|own| own.is_struck = is);
            }
            "Left" | "Top" | "Width" | "Height" => {
                if matches!(name, "Width" | "Height") && value.to_f64()? < 0.0 {
                    return Err(refused(name));
                }
                return Ok(self.place_at(&[(name, value.to_f64()?)]));
            }
            "Min" | "Max" => {
                self.put(name, value);
                let (low, high) = self.limits();
                let now = self.whole("Value");
                if now != now.clamp(low, high) {
                    self.put("Value", Value::Long(now.clamp(low, high)));
                    return Ok(vec![Raised::new(self, "Change")]);
                }
            }
            "BoundColumn" | "TextColumn" => {
                let column = value.to_i32()?;
                if column < if name == "TextColumn" { -1 } else { 0 } {
                    return Err(refused(name));
                }
                self.put(name, Value::Long(column));
            }
            "ColumnCount" if value.to_i32()? < -1 => return Err(refused(name)),
            "MultiSelect" => {
                self.put(name, value);
                self.0.rows.borrow_mut().selected_none();
                self.tell(Change::Rows);
            }
            "RowSource" | "ControlSource" => {
                self.put(name, value);
                if self.text(name).is_empty() {
                    self.0.rows.borrow_mut().is_bound &= name != "RowSource";
                }
                return self.read_source(name).map_or(Ok(Vec::new()), |value| self.set_value(value));
            }
            "Zoom" => {
                if !(10..=400).contains(&value.to_i32()?) {
                    return Err(refused(name));
                }
                self.put(name, value.clone());
                return Ok(vec![Raised { arguments: vec![value], ..Raised::new(self, "Zoom") }]);
            }
            _ => self.put(name, value),
        }
        Ok(Vec::new())
    }

    /// Changes the place or the size, and tells which events that raises.
    pub(crate) fn place_at(&self, sides: &[(&'static str, f64)]) -> Events {
        const OLD: [(&str, &str); 4] = [("Left", "OldLeft"), ("Top", "OldTop"), ("Width", "OldWidth"), ("Height", "OldHeight")];
        let mut is_resized = false;
        if self.role() == "Line" {
            self.place_line(sides);
            return Vec::new();
        }
        for (name, value) in sides {
            let (old, new) = (self.stored(name), Value::Single(*value as f32));
            if old == new {
                continue;
            }
            is_resized |= matches!(*name, "Width" | "Height");
            if let Some(at) = OLD.iter().find(|own| own.0 == *name).and_then(|own| self.class().find(own.1)) {
                self.0.values.borrow_mut()[at] = old;
            }
            self.put(name, new);
        }
        match self.class().name {
            "Form" | "MDIForm" | "PictureBox" if is_resized => vec![Raised::new(self, "Resize")],
            "UserForm" if is_resized => vec![Raised::new(self, "Resize"), Raised::new(self, "Layout")],
            "Frame" if is_resized => vec![Raised::new(self, "Layout")],
            _ => Vec::new(),
        }
    }

    /// The lowest and the highest value of a scroll bar, whichever end they are at.
    pub fn limits(&self) -> (i32, i32) {
        let (min, max) = (self.whole("Min"), self.whole("Max"));
        (min.min(max), min.max(max))
    }

    pub(super) fn choose(&self, row: Option<usize>) -> Events {
        if !self.choose_row(row) {
            return Vec::new();
        }
        if self.role() == "ComboBox" {
            let text = row.map(|row| self.row_text(row)).unwrap_or_default();
            self.put("Value", Value::text(text));
        }
        let click = row.map(|_| Raised::new(self, "Click"));
        if self.is_classic() {
            return click.into_iter().collect();
        }
        std::iter::once(Raised::new(self, "Change")).chain(click).collect()
    }

    /// The buttons of which only one can be chosen, without this one.
    fn others_of_group(&self) -> Vec<Self> {
        let group = self.text("GroupName");
        // A group without a name ends at the edge of its container.
        let within = if group.is_empty() { self.parent() } else { Some(self.form()) };
        let Some(within) = within else { return Vec::new() };
        let all = if group.is_empty() { within.children().clone() } else { within.controls() };
        let fits =
            |own: &Self| own.class().name == "OptionButton" && own != self && own.text("GroupName").eq_ignore_ascii_case(&group);
        all.into_iter().filter(fits).collect()
    }

    pub(super) fn set_value(&self, value: Value) -> Outcome<Events> {
        let class = self.role();
        let refuse = || refused("Value");
        match class {
            "TextBox" => return self.set_text(&if value.is_null() { String::new() } else { value.to_str()? }),
            "CheckBox" | "ToggleButton" | "OptionButton" => {
                let value = if value.is_null() { Value::Null } else { Value::Boolean(value.to_bool().map_err(|_| refuse())?) };
                if self.stored("Value") == value {
                    return Ok(Vec::new());
                }
                let mut events = Vec::new();
                if class == "OptionButton" && value == Value::TRUE {
                    for other in self.others_of_group() {
                        if other.stored("Value") != Value::FALSE {
                            other.put("Value", Value::FALSE);
                            events.push(Raised::new(&other, "Change"));
                        }
                    }
                }
                let is_clicked = class != "OptionButton" || value == Value::TRUE;
                self.put("Value", value);
                events.push(Raised::new(self, "Change"));
                events.extend(is_clicked.then(|| Raised::new(self, "Click")));
                return Ok(events);
            }
            "ListBox" => {
                if value.is_null() {
                    return Ok(self.choose(None));
                }
                let row = self.row_of_value(&value).ok_or_else(refuse)?;
                return Ok(self.choose(Some(row)));
            }
            "ComboBox" => {
                if !value.is_null() {
                    if let Some(row) = self.row_of_value(&value) {
                        return Ok(self.choose(Some(row)));
                    }
                }
                let text = if value.is_null() { String::new() } else { value.to_str()? };
                return self.set_text(&text);
            }
            "ScrollBar" | "SpinButton" => {
                let (low, high) = self.limits();
                let value = value.to_i32()?;
                if !(low..=high).contains(&value) {
                    return Err(refuse());
                }
                if value == self.whole("Value") {
                    return Ok(Vec::new());
                }
                self.put("Value", Value::Long(value));
            }
            "MultiPage" | "TabStrip" => {
                let at = value.to_i32()?;
                if at < -1 || at >= self.children().len() as i32 {
                    return Err(refuse());
                }
                if at == self.whole("Value") {
                    return Ok(Vec::new());
                }
                self.put("Value", Value::Long(at));
            }
            "CommandButton" => {
                let click = value.to_bool()?.then(|| Raised::new(self, "Click"));
                return Ok(click.into_iter().collect());
            }
            _ => self.put("Value", value),
        }
        Ok(vec![Raised::new(self, "Change")])
    }

    /// Changes the text of a field or of a list.
    pub(crate) fn set_text(&self, text: &str) -> Outcome<Events> {
        match self.role() {
            "ListBox" => {
                let row = self.row_of_text(text).ok_or_else(|| refused("Text"))?;
                return Ok(self.choose(Some(row)));
            }
            "ComboBox" => {
                if let Some(row) = self.row_of_text(text) {
                    return Ok(self.choose(Some(row)));
                }
                if self.whole("Style") == 2 && !text.is_empty() {
                    return Err(refused("Text"));
                }
            }
            _ => {}
        }
        if self.shown_text() == text {
            return Ok(Vec::new());
        }
        self.choose_row(None);
        self.put("Value", Value::text(text));
        Ok(vec![Raised::new(self, "Change")])
    }

    /// Reads what the control is bound to: the rows are taken at once, and a value is given back.
    pub(super) fn read_source(&self, name: &str) -> Option<Value> {
        let source = self.class().property(name).map(|_| self.text(name)).filter(|source| !source.is_empty())?;
        let mut rows = self.data()?.read(&source)?;
        if name == "RowSource" {
            let text = |value: &Value| value.to_str().unwrap_or_default();
            let heads = self.data().map(|data| data.heads(&source).iter().map(text).collect()).unwrap_or_default();
            self.0.rows.borrow_mut().heads = heads;
            if !self.rows().are(&rows) {
                self.set_rows(rows, true);
            }
            return None;
        }
        rows.first_mut()?.first_mut().map(std::mem::take)
    }

    /// Gives what the control is bound to its value.
    pub(super) fn write_source(&self, machine: &mut Machine) -> Outcome<()> {
        let source = self.text("ControlSource");
        match self.data() {
            Some(data) if !source.is_empty() => data.write(machine, &source, self.get("Value")),
            _ => Ok(()),
        }
    }
}
