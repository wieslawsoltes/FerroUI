//! What is different in the forms and controls of Visual Basic 6.
//!
//! They keep their values as their files and programs have them. What shows and uses all controls
//! asks with the names and numbers of Microsoft Forms, and [`FormItem::seen`] answers for these.
//! Only places and sizes are kept in points, as the units of a container can change at any time.

use super::action::{after, loaded_forms};
use super::canvas::Canvas;
use super::values::Raised;
use super::{Change, FormItem, Stage};
use crate::schema::ItemClass;
use ferroui_visualbasic_runtime::{Connections, Fault, Finished, HostObject, Machine, Object, Outcome, Planned, Value};
use std::any::Any;
use std::rc::Rc;

/// The edges and the title of a window, in points.
const WINDOW: (f64, f64) = (6.0, 20.25);
/// The bar with the menus.
const MENU_BAR: f64 = 14.25;
/// Twips of a point.
const TWIPS: f64 = 20.0;

/// The units of a surface: how many there are in a point, and the number at its corner.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scale {
    pub x: f64,
    pub y: f64,
    pub left: f64,
    pub top: f64,
}

impl Scale {
    const TWIPS: Self = Self { x: TWIPS, y: TWIPS, left: 0.0, top: 0.0 };

    /// The units of a `ScaleMode`.
    pub fn of(mode: i32) -> Option<Self> {
        let (x, y) = match mode {
            1 => (TWIPS, TWIPS),
            2 => (1.0, 1.0),
            3 => (4.0 / 3.0, 4.0 / 3.0),
            4 => (1.0 / 6.0, 1.0 / 12.0),
            5 => (1.0 / 72.0, 1.0 / 72.0),
            6 => (25.4 / 72.0, 25.4 / 72.0),
            7 => (2.54 / 72.0, 2.54 / 72.0),
            8 => (2540.0 / 72.0, 2540.0 / 72.0),
            _ => return None,
        };
        Some(Self { x, y, left: 0.0, top: 0.0 })
    }
}

/// A number for a program, without the traces of its conversion.
fn single(number: f64) -> Value {
    Value::Single(((number * 10_000.0).round() / 10_000.0) as f32)
}

fn cannot_now(name: &str) -> Fault {
    Fault::described(382, format!("'{name}' property cannot be set at run time").as_str())
}

/// The caption of a control without the signs for its key, and that key.
fn caption_of(text: &str) -> (String, Option<char>) {
    let (mut shown, mut key) = (String::new(), None);
    let mut rest = text.chars();
    while let Some(character) = rest.next() {
        if character != '&' {
            shown.push(character);
        } else if let Some(next) = rest.next() {
            if next != '&' {
                key = Some(next);
            }
            shown.push(next);
        }
    }
    (shown, key)
}

impl FormItem {
    /// Whether the control is one of Visual Basic 6, and not of Microsoft Forms.
    pub fn is_classic(&self) -> bool {
        self.0.class.is_classic()
    }

    /// The class of Microsoft Forms that is shown and used like this one. Where there is none it is
    /// the class itself.
    pub fn role(&self) -> &'static str {
        let class = self.0.class;
        if !class.is_classic() {
            return class.name;
        }
        match class.name {
            "Form" | "MDIForm" => "UserForm",
            "HScrollBar" | "VScrollBar" => "ScrollBar",
            "PictureBox" => "Frame",
            "DirListBox" | "FileListBox" => "ListBox",
            "DriveListBox" => "ComboBox",
            "CheckBox" if self.own_whole("Style") == 1 => "ToggleButton",
            other => other,
        }
    }

    /// Whether the control is drawn on the surface itself, behind all others.
    pub fn is_on_surface(&self) -> bool {
        self.is_classic() && matches!(self.0.class.name, "Label" | "Image" | "Line" | "Shape")
    }

    /// Whether the control is something that the user sees in its place on the form.
    pub fn is_shown_in_place(&self) -> bool {
        !matches!(self.0.class.name, "Menu" | "Timer") || !self.is_classic()
    }

    pub(crate) fn own_whole(&self, name: &str) -> i32 {
        self.own(name).to_i32().unwrap_or_default()
    }

    pub(crate) fn own_number(&self, name: &str) -> f64 {
        self.own(name).to_f64().unwrap_or_default()
    }

    fn own_flag(&self, name: &str) -> bool {
        self.own(name).to_bool().unwrap_or_default()
    }

    fn own_text(&self, name: &str) -> String {
        self.own(name).to_str().unwrap_or_default()
    }

    /// The value of a property of Microsoft Forms that the control has under another name, or with
    /// other numbers.
    pub(super) fn seen(&self, name: &str) -> Option<Value> {
        let class = self.0.class.name;
        let has = |name: &str| self.0.class.property(name).is_some();
        let whole = |number: i32| Some(Value::Long(number));
        let flag = |flag: bool| Some(Value::Boolean(flag));
        let is_sunken = || self.own_whole("Appearance") == 1;
        // What has edges in another way than with `BorderStyle`.
        let has_edge = || match class {
            "TextBox" | "Label" | "Image" | "PictureBox" | "Frame" => self.own_whole("BorderStyle") == 1,
            _ => true,
        };
        match name {
            "Caption" if class == "Form" || class == "MDIForm" || !has("Caption") => None,
            "Caption" if class == "Label" && !self.own_flag("UseMnemonic") => None,
            "Caption" => Some(Value::text(caption_of(&self.own_text("Caption")).0)),
            "Accelerator" if !has("Caption") || class == "Form" || class == "MDIForm" => None,
            "Accelerator" if class == "Label" && !self.own_flag("UseMnemonic") => None,
            "Accelerator" => {
                caption_of(&self.own_text("Caption")).1.map(|key| Value::text(key.to_string())).or(Some(Value::text("")))
            }
            "SpecialEffect" => match class {
                "Frame" if has_edge() => whole(if is_sunken() { 3 } else { 0 }),
                "CheckBox" | "OptionButton" => whole(if is_sunken() { 2 } else { 0 }),
                "TextBox" | "Label" | "Image" | "PictureBox" | "ListBox" | "ComboBox" | "DirListBox" | "FileListBox"
                | "DriveListBox" => whole(if is_sunken() && has_edge() { 2 } else { 0 }),
                _ => whole(0),
            },
            "BorderStyle" if matches!(class, "Line" | "Shape") => None,
            "BorderStyle" => whole(i32::from(has_edge() && !is_sunken() && !matches!(class, "Form" | "MDIForm"))),
            "BorderColor" if !has("BorderColor") => whole(0x8000_0006_u32 as i32),
            "TextAlign" => match self.own_whole("Alignment") {
                1 if matches!(class, "TextBox" | "Label") => whole(3),
                2 => whole(2),
                _ => whole(1),
            },
            // The side on which the text is, and not the box.
            "Alignment" if matches!(class, "CheckBox" | "OptionButton") => whole(1 - self.own_whole("Alignment")),
            "BackStyle" if !has("BackStyle") => whole(1),
            "WordWrap" => match class {
                "Label" => flag(!self.own_flag("AutoSize") || self.own_flag("WordWrap")),
                "TextBox" => flag(self.own_flag("MultiLine") && self.own_whole("ScrollBars") & 1 == 0),
                _ => flag(true),
            },
            "EnterKeyBehavior" => {
                let is_default = |own: &Self| own.0.class.name == "CommandButton" && own.own_flag("Default");
                flag(self.own_flag("MultiLine") && !self.form().controls().iter().any(is_default))
            }
            "EnterFieldBehavior" => whole(1),
            "MatchEntry" => whole(if class == "ComboBox" && self.own_whole("Style") != 2 { 2 } else { 0 }),
            "Style" if class == "ComboBox" => whole(if self.own_whole("Style") == 2 { 2 } else { 0 }),
            "Style" if class == "DriveListBox" => whole(2),
            "ListStyle" => whole(i32::from(class == "ListBox" && self.own_whole("Style") == 1)),
            "MultiSelect" if class == "ListBox" && self.own_whole("Style") == 1 => whole(1),
            "ListRows" => whole(8),
            "ShowDropButtonWhen" => whole(if class == "ComboBox" && self.own_whole("Style") == 1 { 0 } else { 2 }),
            "DropButtonStyle" | "ColumnCount" | "BoundColumn" => whole(1),
            "TextColumn" => whole(-1),
            "TakeFocusOnClick" => flag(true),
            "PictureAlignment" => whole(0),
            "PictureSizeMode" => whole(i32::from(self.own_flag("Stretch"))),
            "PicturePosition" => whole(7),
            "Orientation" => whole(i32::from(class == "HScrollBar")),
            "Delay" => whole(50),
            "ControlTipText" => Some(self.own("ToolTipText")),
            "Value" if class == "CheckBox" => match self.own_whole("Value") {
                0 => Some(Value::FALSE),
                1 => Some(Value::TRUE),
                _ => Some(Value::Null),
            },
            "Value" if matches!(class, "TextBox" | "ComboBox") => Some(self.own("Text")),
            "Value" if class == "DriveListBox" => Some(self.own("Drive")),
            "Width" | "Height" if class == "Timer" => Some(Value::Double(super::design::SIGN)),
            "Left" | "Top" | "Width" | "Height" if class == "Line" => {
                let [from_x, from_y, to_x, to_y] = ["X1", "Y1", "X2", "Y2"].map(|name| self.own_number(name));
                Some(Value::Double(match name {
                    "Left" => from_x.min(to_x),
                    "Top" => from_y.min(to_y),
                    "Width" => (from_x - to_x).abs(),
                    _ => (from_y - to_y).abs(),
                }))
            }
            _ => None,
        }
    }

    /// The edges around the inside of a form, and around that of a picture box: the left and right
    /// one together, and the upper and lower one.
    pub fn edges(&self) -> (f64, f64) {
        if !self.is_classic() {
            return if self.0.class.is_form() { crate::office::EDGES } else { (0.0, 0.0) };
        }
        match self.0.class.name {
            "Form" | "MDIForm" => {
                let menu = if self.has_menu_bar() { MENU_BAR } else { 0.0 };
                let (width, height) =
                    if self.0.class.name == "Form" && self.own_whole("BorderStyle") == 0 { (0.0, 0.0) } else { WINDOW };
                (width, height + menu)
            }
            "PictureBox" if self.own_whole("BorderStyle") == 1 => {
                let edge = if self.own_whole("Appearance") == 1 { 3.0 } else { 1.5 };
                (edge, edge)
            }
            _ => (0.0, 0.0),
        }
    }

    /// Whether the window has a bar with menus.
    pub fn has_menu_bar(&self) -> bool {
        self.children().iter().any(|own| own.0.class.name == "Menu" && own.own_flag("Visible")) && !self.own_flag("MDIChild")
    }

    /// The width and the height of a form inside its window, in points.
    pub fn inside_size(&self) -> (f64, f64) {
        if self.is_classic() {
            return self.inside();
        }
        let inside = |name: &str| self.get(name).to_f64().unwrap_or_default();
        (inside("InsideWidth"), inside("InsideHeight"))
    }

    /// Takes away what was drawn on a surface that does not keep it, and lets the program draw it
    /// again, as when a window appears or gets larger.
    pub fn repaint(&self, machine: &mut Machine) -> Outcome {
        let Some(canvas) = self.canvas().filter(|_| !self.own_flag("AutoRedraw")) else { return Ok(Value::Empty) };
        if !canvas.marks().is_empty() {
            canvas.clear();
            self.tell(Change::Marks);
        }
        after(machine, vec![Raised::new(self, "Paint")], |_, _| Ok(Value::Empty))
    }

    /// The user makes the window of a form as large as it can be (2), leaves only its title (1), or
    /// goes back from there (0).
    pub fn use_state(&self, machine: &mut Machine, state: i32) -> Outcome {
        if self.own_whole("WindowState") == state {
            return Ok(Value::Empty);
        }
        self.keep("WindowState", Value::Integer(state as i16));
        after(machine, vec![Raised::new(self, "Resize")], |_, _| Ok(Value::Empty))
    }

    /// The window of a form has another size and perhaps another state.
    pub fn use_size(&self, machine: &mut Machine, [width, height]: [f64; 2], state: i32) -> Outcome {
        let was = self.inside();
        let is_other = self.own_whole("WindowState") != state;
        self.keep("WindowState", Value::Integer(state as i16));
        let mut events = self.place_at(&[("Width", width), ("Height", height)]);
        if events.is_empty() && is_other {
            events.push(Raised::new(self, "Resize"));
        }
        let now = self.inside();
        // Only what was not seen before has to be drawn.
        let is_larger = now.0 > was.0 || now.1 > was.1;
        let own = self.clone();
        after(machine, events, move |machine, _| if is_larger { own.repaint(machine) } else { Ok(Value::Empty) })
    }

    /// Tells a form that a window shows it now, and lets it and its picture boxes be drawn.
    pub fn appear(&self, machine: &mut Machine) -> Outcome {
        let mut events = vec![Raised::new(self, "Resize"), Raised::new(self, "Activate")];
        for item in std::iter::once(self.clone()).chain(self.controls()) {
            if let Some(canvas) = item.canvas().filter(|_| !item.own_flag("AutoRedraw")) {
                canvas.clear();
                events.push(Raised::new(&item, "Paint"));
            }
        }
        self.tell(Change::Marks);
        after(machine, events, |_, _| Ok(Value::Empty))
    }

    /// The width and the height inside the edges, in points.
    pub(crate) fn inside(&self) -> (f64, f64) {
        let (width, height) = self.edges();
        ((self.own_number("Width") - width).max(0.0), (self.own_number("Height") - height).max(0.0))
    }

    /// The units that places on the surface have, or those around a control that is none.
    pub(crate) fn scale(&self) -> Scale {
        if self.0.class.property("ScaleMode").is_none() {
            return Scale::TWIPS;
        }
        let mode = self.own_whole("ScaleMode");
        if let Some(scale) = Scale::of(mode) {
            return scale;
        }
        let (width, height) = self.inside();
        let per = |units: f64, points: f64| if points > 0.0 && units != 0.0 { units / points } else { TWIPS };
        Scale {
            x: per(self.own_number("ScaleWidth"), width),
            y: per(self.own_number("ScaleHeight"), height),
            left: self.own_number("ScaleLeft"),
            top: self.own_number("ScaleTop"),
        }
    }

    /// The units of the place of the control: those of what it is in, and twips for a form.
    pub(crate) fn outer_scale(&self) -> Scale {
        self.parent().map_or(Scale::TWIPS, |parent| parent.scale())
    }

    /// The units in which the events of the mouse have their places.
    fn mouse_scale(&self) -> Scale {
        if self.0.class.property("ScaleMode").is_some() {
            self.scale()
        } else {
            Scale { left: 0.0, top: 0.0, ..self.outer_scale() }
        }
    }

    /// The value of a property as a program has it, where it is not the one that is kept.
    pub(super) fn classic_get(&self, name: &str) -> Option<Value> {
        let whole = |number: usize| Value::Integer(i16::try_from(number).unwrap_or(i16::MAX));
        Some(match name {
            "Left" | "X1" | "X2" => {
                let scale = self.outer_scale();
                single(self.own_number(name) * scale.x + scale.left)
            }
            "Top" | "Y1" | "Y2" => {
                let scale = self.outer_scale();
                single(self.own_number(name) * scale.y + scale.top)
            }
            "Width" => single(self.own_number(name) * self.outer_scale().x),
            "Height" => single(self.own_number(name) * self.outer_scale().y),
            "ScaleWidth" => single(self.inside().0 * self.scale().x),
            "ScaleHeight" => single(self.inside().1 * self.scale().y),
            "ScaleLeft" => single(self.scale().left),
            "ScaleTop" => single(self.scale().top),
            "CurrentX" => {
                let scale = self.scale();
                single(self.own_number(name) * scale.x + scale.left)
            }
            "CurrentY" => {
                let scale = self.scale();
                single(self.own_number(name) * scale.y + scale.top)
            }
            "Parent" => Value::from(self.form().object()),
            "Container" => Value::Object(self.parent().map(|own| own.object())),
            "Count" => whole(self.controls().len()),
            "hWnd" | "hDC" => Value::Long((self.address() >> 4) as i32 & 0x7FFF_FFFF),
            "Index" => Value::Integer(self.index().unwrap_or(-1)),
            "Image" => self.own("Picture"),
            "ListCount" => whole(self.rows().len()),
            "ListIndex" => Value::Integer(self.rows().current.map_or(-1, |at| at as i16)),
            "TopIndex" => whole(self.rows().top),
            "NewIndex" => Value::Integer(self.rows().newest.map_or(-1, |at| at as i16)),
            "SelCount" => {
                let rows = self.rows();
                whole((0..rows.len()).filter(|at| rows.is_selected(*at)).count())
            }
            "FileName" => Value::text(self.shown_text()),
            _ => return None,
        })
    }

    /// Gives a property a value that it has in another way than a control of Microsoft Forms.
    pub(super) fn classic_assign(&self, name: &'static str, value: &Value) -> Option<Outcome<Vec<Raised>>> {
        let class = self.0.class.name;
        let number = || value.to_f64();
        let done = |work: Outcome<()>| Some(work.map(|()| Vec::new()));
        let refuse = || Fault::described(380, "Invalid property value");
        match name {
            "Left" | "Top" | "Width" | "Height" => {
                let scale = self.outer_scale();
                let points = number().map(|number| match name {
                    "Left" => (number - scale.left) / scale.x,
                    "Top" => (number - scale.top) / scale.y,
                    "Width" => number / scale.x,
                    _ => number / scale.y,
                });
                Some(points.and_then(|points| {
                    if matches!(name, "Width" | "Height") && points < 0.0 {
                        return Err(refuse());
                    }
                    Ok(self.place_at(&[(name, points)]))
                }))
            }
            "X1" | "X2" | "Y1" | "Y2" => {
                let scale = self.outer_scale();
                done(number().map(|number| {
                    let points =
                        if name.starts_with('X') { (number - scale.left) / scale.x } else { (number - scale.top) / scale.y };
                    self.put(name, Value::Single(points as f32));
                }))
            }
            "CurrentX" | "CurrentY" => {
                let scale = self.scale();
                done(number().map(|number| {
                    let points =
                        if name == "CurrentX" { (number - scale.left) / scale.x } else { (number - scale.top) / scale.y };
                    self.keep(name, Value::Single(points as f32));
                }))
            }
            "ScaleMode" => {
                // Without a name of its own the scale keeps what the units were.
                if value.to_i32().is_ok_and(|mode| mode == 0) {
                    self.keep_scale();
                }
                self.put(name, value.clone());
                done(Ok(()))
            }
            "ScaleLeft" | "ScaleTop" | "ScaleWidth" | "ScaleHeight" => done(number().and_then(|number| {
                if number == 0.0 && matches!(name, "ScaleWidth" | "ScaleHeight") {
                    return Err(refuse());
                }
                self.keep_scale();
                self.put(name, Value::Single(number as f32));
                self.put("ScaleMode", Value::Long(0));
                Ok(())
            })),
            "Value" if class == "CheckBox" => Some(value.to_i32().and_then(|number| {
                if !(0..=2).contains(&number) {
                    return Err(refuse());
                }
                if number == self.own_whole("Value") {
                    return Ok(Vec::new());
                }
                self.put("Value", Value::Long(number));
                Ok(vec![Raised::new(self, "Click")])
            })),
            "Text" if matches!(class, "TextBox" | "ComboBox") => Some(value.to_str().and_then(|text| self.set_text(&text))),
            "Caption" => {
                let is_same = self.own(name) == *value;
                self.put(name, value.clone());
                Some(Ok(if is_same { Vec::new() } else { vec![Raised::new(self, "Change")] }))
            }
            "Index" => done(Err(cannot_now(name))),
            "Picture" if class == "PictureBox" => {
                self.put(name, value.clone());
                if let Some(canvas) = self.canvas() {
                    canvas.clear();
                }
                Some(Ok(vec![Raised::new(self, "Change")]))
            }
            "WindowState" if self.0.class.is_form() => {
                let is_same = self.own(name) == *value;
                self.put(name, value.clone());
                Some(Ok(if is_same { Vec::new() } else { vec![Raised::new(self, "Resize")] }))
            }
            "Visible" if self.0.class.is_form() => done(Err(Fault::error(445))),
            _ => None,
        }
    }

    /// Gives a line another place: its ends stay on the same sides.
    pub(super) fn place_line(&self, sides: &[(&'static str, f64)]) {
        let was = ["Left", "Top", "Width", "Height"].map(|name| self.number(name));
        let mut new = was;
        for (name, value) in sides {
            if let Some(at) = ["Left", "Top", "Width", "Height"].iter().position(|own| own == name) {
                new[at] = *value;
            }
        }
        for (one, two, at) in [("X1", "X2", 0), ("Y1", "Y2", 1)] {
            let is_turned = self.own_number(one) > self.own_number(two);
            let (low, high) = (new[at], new[at] + new[at + 2].max(0.0));
            for (name, value) in [(one, if is_turned { high } else { low }), (two, if is_turned { low } else { high })] {
                self.put(name, Value::Single(value as f32));
            }
        }
    }

    /// Keeps the scale that the surface has now as one of its own.
    fn keep_scale(&self) {
        let scale = self.scale();
        let (width, height) = self.inside();
        for (name, number) in [
            ("ScaleLeft", scale.left),
            ("ScaleTop", scale.top),
            ("ScaleWidth", width * scale.x),
            ("ScaleHeight", height * scale.y),
        ] {
            self.keep(name, Value::Single(number as f32));
        }
    }

    /// `Scale (x1, y1)-(x2, y2)`, or the usual units without places.
    pub(crate) fn set_scale(&self, corners: Option<[f64; 4]>) {
        match corners {
            Some([left, top, right, bottom]) => {
                let sides = [("ScaleLeft", left), ("ScaleTop", top), ("ScaleWidth", right - left), ("ScaleHeight", bottom - top)];
                for (name, number) in sides {
                    self.keep(name, Value::Single(number as f32));
                }
                self.put("ScaleMode", Value::Long(0));
            }
            None => self.put("ScaleMode", Value::Long(1)),
        }
    }

    /// Takes the focus to the control: what has it can refuse with `Validate`.
    pub(super) fn take_classic_focus(&self, machine: &mut Machine) -> Outcome {
        let form = self.form();
        let from = form.active();
        if from.as_ref() == Some(self) {
            form.tell(Change::Focus);
            return Ok(Value::Empty);
        }
        let own = self.clone();
        let go = move |machine: &mut Machine, from: Option<Self>| {
            let form = own.form();
            form.set_active(Some(&own));
            form.tell(Change::Focus);
            let left = from.map(|from| Raised::new(&from, "LostFocus"));
            after(machine, left.into_iter().chain([Raised::new(&own, "GotFocus")]).collect(), |_, _| Ok(Value::Empty))
        };
        match from {
            Some(from) if self.own_flag("CausesValidation") => {
                let validate = Raised { arguments: vec![Value::FALSE], ..Raised::new(&from, "Validate") };
                after(machine, vec![validate], move |machine, finished| {
                    if is_refused(&finished, &from) {
                        from.form().tell(Change::Focus);
                        return Ok(Value::Empty);
                    }
                    go(machine, Some(from))
                })
            }
            from => go(machine, from),
        }
    }

    /// Raises an event of the keyboard. With `KeyPreview` the form gets it first.
    pub(super) fn classic_key(&self, machine: &mut Machine, event: &'static str, code: i32, shift: Option<i16>) -> Outcome {
        let form = self.form();
        let arguments = move |code: i32| -> Vec<Value> {
            std::iter::once(Value::Integer(code as i16)).chain(shift.map(Value::Integer)).collect()
        };
        let raise = move |machine: &mut Machine, item: Self, code: i32| {
            let at = usize::from(item.index().is_some());
            let raised = Raised { arguments: arguments(code), ..Raised::new(&item, event) };
            after(machine, vec![raised], move |_, finished| {
                let left = finished.last().and_then(|own| own.arguments.get(at)).and_then(|own| own.to_i32().ok());
                Ok(Value::Integer(left.unwrap_or(code) as i16))
            })
        };
        if form == *self || !form.own_flag("KeyPreview") {
            return raise(machine, self.clone(), code);
        }
        let own = self.clone();
        let raised = Raised { arguments: arguments(code), ..Raised::new(&form, event) };
        after(machine, vec![raised], move |machine, finished| {
            let left = finished.last().and_then(|own| own.arguments.first()).and_then(|own| own.to_i32().ok()).unwrap_or(code);
            if left == 0 {
                return Ok(Value::Integer(0));
            }
            raise(machine, own, left)
        })
    }

    /// The places of the mouse in the units of the program.
    pub(super) fn classic_arguments(&self, event: &str, arguments: &mut [Value]) {
        if let ("MouseDown" | "MouseMove" | "MouseUp", [_, _, x, y]) = (event, arguments) {
            let scale = self.mouse_scale();
            *x = single(x.to_f64().unwrap_or_default() * scale.x + scale.left);
            *y = single(y.to_f64().unwrap_or_default() * scale.y + scale.top);
        }
    }

    /// What a program draws on. `None` for a control without that.
    pub fn canvas(&self) -> Option<&Canvas> {
        self.0.canvas.as_deref()
    }
}

/// Whether the procedure for an event left its argument `Cancel` as something else than zero.
fn is_refused(finished: &[Finished], item: &FormItem) -> bool {
    let at = usize::from(item.index().is_some());
    finished.iter().any(|own| own.arguments.get(at).is_some_and(|own| own.to_i32().is_ok_and(|own| own != 0)))
}

/// The controls of a form that have a name together, and a number each.
pub(crate) struct ControlArray {
    form: std::rc::Weak<super::Body>,
    class: &'static ItemClass,
    name: Rc<str>,
    pub connections: Connections,
}

impl HostObject for ControlArray {
    fn class(&self) -> (&'static str, &'static str) {
        (self.class.library, &self.class.array)
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn Any).downcast_ref::<Self>().is_some_and(|other| std::ptr::eq(self, other))
    }

    fn connections(&self) -> Option<&Connections> {
        Some(&self.connections)
    }
}

/// `Text1(7)` where there is none with this number: only `Load` can use it.
pub(crate) struct MissingElement {
    array: Object,
    class: &'static ItemClass,
    index: i16,
}

impl HostObject for MissingElement {
    fn class(&self) -> (&'static str, &'static str) {
        (self.class.library, self.class.name)
    }
}

impl MissingElement {
    pub fn fault(&self) -> Fault {
        Fault::described(340, format!("Control array element '{}' doesn't exist", self.index).as_str())
    }

    /// `Load`: another control like the first one of its array, which the user does not see yet.
    pub fn load(&self) -> Outcome<()> {
        let array = self.array.downcast::<ControlArray>().ok_or_else(|| self.fault())?;
        let items = array.items();
        let first = items.first().ok_or_else(|| self.fault())?;
        let last = items.last().unwrap_or(first);
        let parent = first.parent().ok_or_else(|| self.fault())?;
        let item = first.copy();
        item.0.index.set(Some(self.index));
        item.0.is_added.set(true);
        item.put("Visible", Value::FALSE);
        if let Some(at) = item.class().find("TabIndex") {
            item.0.values.borrow_mut()[at] = Value::Integer(i16::try_from(parent.form().controls().len()).unwrap_or(i16::MAX));
        }
        let place = last.place().map_or(usize::MAX, |at| at + 1);
        parent.insert(if item.class().name == "Menu" { place } else { usize::MAX }, &item);
        Ok(())
    }
}

impl ControlArray {
    /// The controls in the order of their numbers.
    pub fn items(&self) -> Vec<FormItem> {
        let Some(form) = self.form.upgrade().map(FormItem) else { return Vec::new() };
        let mut items = form.controls();
        items.retain(|own| own.index().is_some() && own.name().eq_ignore_ascii_case(&self.name));
        items.sort_by_key(FormItem::index);
        items
    }

    pub fn item(array: &Object, index: i32) -> Outcome<Object> {
        let own = array.downcast::<Self>().ok_or_else(|| Fault::error(438))?;
        let index = i16::try_from(index).map_err(|_| Fault::error(6))?;
        let found = own.items().into_iter().find(|own| own.index() == Some(index));
        Ok(found
            .map_or_else(|| Object::new(MissingElement { array: array.clone(), class: own.class, index }), |own| own.object()))
    }
}

impl FormItem {
    /// Gives a control a place in the array with its name, or takes it out.
    pub fn set_index(&self, index: Option<i16>) {
        self.0.index.set(index);
    }

    /// The object of the array with a name, if there is one.
    pub(crate) fn array_named(&self, name: &str) -> Option<Object> {
        let state = self.0.form.as_ref()?;
        let known = state.arrays.borrow().iter().find(|own| own.0.eq_ignore_ascii_case(name)).map(|own| own.1.clone());
        if known.is_some() {
            return known;
        }
        let first = self.controls().into_iter().find(|own| own.index().is_some() && own.name().eq_ignore_ascii_case(name))?;
        let array = Object::new(ControlArray {
            form: Rc::downgrade(&self.0),
            class: first.0.class,
            name: first.name(),
            connections: Connections::default(),
        });
        state.arrays.borrow_mut().push((first.name(), array.clone()));
        Some(array)
    }

    /// The procedures for an event of the control.
    pub fn handlers(&self, machine: &Machine, event: &str, arguments: &[Value]) -> Vec<Planned> {
        if !self.0.class.has_event(event) {
            return Vec::new();
        }
        let Some(index) = self.index() else { return machine.handlers(self.connections(), event, arguments) };
        let Some(array) = self.form().array_named(&self.name()) else { return Vec::new() };
        let Some(array) = array.downcast::<ControlArray>() else { return Vec::new() };
        let arguments: Vec<Value> = std::iter::once(Value::Integer(index)).chain(arguments.iter().cloned()).collect();
        machine.handlers(&array.connections, event, &arguments)
    }

    /// Whether the form is loaded. Those of Microsoft Forms always are.
    pub fn is_loaded(&self) -> bool {
        self.0.form.as_ref().is_none_or(|state| !self.is_classic() || state.is_loaded.get())
    }

    /// Loads the form of a control that a program uses, and then does what the program wants.
    pub(crate) fn when_loaded(
        &self,
        machine: &mut Machine,
        then: impl FnOnce(&mut Machine) -> Outcome + 'static,
    ) -> Option<Outcome> {
        let form = self.form();
        let state = form.0.form.as_ref().filter(|state| form.is_classic() && !state.is_loaded.get())?;
        state.is_loaded.set(true);
        let object = form.object();
        let forms = loaded_forms(machine);
        if !forms.iter().any(|own| own.is(&object)) {
            forms.push(object);
        }
        super::files::fill(machine, &form);
        Some(after(machine, vec![Raised::new(&form, "Load")], move |machine, _| then(machine)))
    }

    /// Takes the form back to what it is in its file. The variables of its module stay.
    fn restore(&self) {
        let Some(state) = &self.0.form else { return };
        state.is_loaded.set(false);
        state.stage.set(Stage::Hidden);
        self.set_active(None);
        if let Some(canvas) = self.canvas() {
            canvas.clear();
        }
        let Some(design) = state.design.borrow().clone() else { return };
        let fresh = Self::read(&design);
        for item in self.controls() {
            if item.0.is_added.get() {
                if let Some(parent) = item.parent() {
                    parent.remove(&item);
                }
            }
        }
        let all = fresh.controls();
        for item in std::iter::once(self.clone()).chain(self.controls()) {
            let same = |own: &&Self| own.name() == item.name() && own.index() == item.index();
            let source = if item == *self { Some(&fresh) } else { all.iter().find(same) };
            let Some(source) = source else { continue };
            *item.0.values.borrow_mut() = source.0.values.borrow().clone();
            *item.0.rows.borrow_mut() = source.0.rows.borrow().clone();
            item.own_fonts();
            if let Some(canvas) = item.canvas() {
                canvas.clear();
            }
        }
    }
}

/// `Unload` for a form: it is asked twice, and its module keeps its variables.
pub(super) fn unload_classic(machine: &mut Machine, form: &Object, reason: i16) -> Outcome {
    let item = form.downcast::<FormItem>().ok_or_else(|| Fault::error(361))?.clone();
    if !item.is_loaded() {
        return Ok(Value::TRUE);
    }
    let form = form.clone();
    let arguments = vec![Value::Integer(0), Value::Integer(reason)];
    let asked = Raised { arguments, ..Raised::new(&item, "QueryUnload") };
    after(machine, vec![asked], move |machine, finished| {
        if is_refused(&finished, &item) {
            return Ok(Value::FALSE);
        }
        let asked = Raised { arguments: vec![Value::Integer(0)], ..Raised::new(&item, "Unload") };
        after(machine, vec![asked], move |machine, finished| {
            if is_refused(&finished, &item) {
                return Ok(Value::FALSE);
            }
            item.tell(Change::Stage(Stage::Unloaded));
            machine.answer_form(&form);
            loaded_forms(machine).retain(|own| !own.is(&form));
            item.restore();
            Ok(Value::TRUE)
        })
    })
}

/// `Unload Text1(3)`: only what `Load` made can go.
pub(crate) fn unload_element(item: &FormItem) -> Outcome<()> {
    if !item.0.is_added.get() {
        return Err(Fault::described(362, "Can't unload controls created at design time"));
    }
    if let Some(parent) = item.parent() {
        parent.remove(item);
    }
    Ok(())
}
