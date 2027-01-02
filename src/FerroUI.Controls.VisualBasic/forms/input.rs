//! What the user does with the controls of a form: the pointer, the keys and the focus.

use super::bar::{Bar, BarPart};
use super::control::FormControl;
use super::list::RowStep;
use super::{repeat, FormHost};
use ferroui_base::input::{
    InputElement, Key, KeyEventArgs, KeyModifiers, MouseButton, PointerEventArgs, PointerPressedEventArgs,
    PointerReleasedEventArgs, PointerWheelEventArgs, TextInputEventArgs,
};
use ferroui_base::interactivity::{Interactive, RoutedEventArgs, RoutingStrategies};
use ferroui_base::{Point, Rect, Ref, Vector, Visual};
use ferroui_controls::Control;
use ferroui_visualbasic_forms::FormItem;
use ferroui_visualbasic_runtime::{Machine, Outcome, Value};
use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

/// The state of Shift, Ctrl and Alt for the procedures of a form.
fn shift_of(keys: KeyModifiers) -> i16 {
    i16::from(keys.contains(KeyModifiers::SHIFT))
        | i16::from(keys.contains(KeyModifiers::CONTROL)) << 1
        | i16::from(keys.contains(KeyModifiers::ALT)) << 2
}

const LETTERS: [Key; 26] = [
    Key::A,
    Key::B,
    Key::C,
    Key::D,
    Key::E,
    Key::F,
    Key::G,
    Key::H,
    Key::I,
    Key::J,
    Key::K,
    Key::L,
    Key::M,
    Key::N,
    Key::O,
    Key::P,
    Key::Q,
    Key::R,
    Key::S,
    Key::T,
    Key::U,
    Key::V,
    Key::W,
    Key::X,
    Key::Y,
    Key::Z,
];
const DIGITS: [Key; 10] = [Key::D0, Key::D1, Key::D2, Key::D3, Key::D4, Key::D5, Key::D6, Key::D7, Key::D8, Key::D9];
const PAD: [Key; 10] = [
    Key::NumPad0,
    Key::NumPad1,
    Key::NumPad2,
    Key::NumPad3,
    Key::NumPad4,
    Key::NumPad5,
    Key::NumPad6,
    Key::NumPad7,
    Key::NumPad8,
    Key::NumPad9,
];
const FUNCTIONS: [Key; 16] = [
    Key::F1,
    Key::F2,
    Key::F3,
    Key::F4,
    Key::F5,
    Key::F6,
    Key::F7,
    Key::F8,
    Key::F9,
    Key::F10,
    Key::F11,
    Key::F12,
    Key::F13,
    Key::F14,
    Key::F15,
    Key::F16,
];

/// The keys in a row that have codes one after the other, and the first of these.
const ROWS: [(&[Key], i32); 4] = [(&LETTERS, 65), (&DIGITS, 48), (&PAD, 96), (&FUNCTIONS, 112)];

/// The key of a letter, a digit or a function with a code of Windows.
pub(super) fn key_of(code: i32) -> Option<Key> {
    ROWS.iter().find_map(|(keys, first)| keys.get(usize::try_from(code - first).ok()?).copied())
}

/// The number of a key as Windows has it.
fn code_of(key: Key) -> i32 {
    for (keys, first) in ROWS {
        if let Some(at) = keys.iter().position(|own| *own == key) {
            return first + at as i32;
        }
    }
    match key {
        Key::Cancel => 3,
        Key::Back => 8,
        Key::Tab => 9,
        Key::Enter => 13,
        Key::LeftShift | Key::RightShift => 16,
        Key::LeftCtrl | Key::RightCtrl => 17,
        Key::LeftAlt | Key::RightAlt => 18,
        Key::Pause => 19,
        Key::CapsLock => 20,
        Key::Escape => 27,
        Key::Space => 32,
        Key::PageUp => 33,
        Key::PageDown => 34,
        Key::End => 35,
        Key::Home => 36,
        Key::Left => 37,
        Key::Up => 38,
        Key::Right => 39,
        Key::Down => 40,
        Key::Insert => 45,
        Key::Delete => 46,
        Key::Multiply => 106,
        Key::Add => 107,
        Key::Subtract => 109,
        Key::Decimal => 110,
        Key::Divide => 111,
        Key::NumLock => 144,
        Key::Scroll => 145,
        Key::OemSemicolon => 186,
        Key::OemPlus => 187,
        Key::OemComma => 188,
        Key::OemMinus => 189,
        Key::OemPeriod => 190,
        Key::OemQuestion => 191,
        Key::OemTilde => 192,
        Key::OemOpenBrackets => 219,
        Key::OemPipe => 220,
        Key::OemCloseBrackets => 221,
        Key::OemQuotes => 222,
        _ => 0,
    }
}

/// The control of the form that an event comes from.
pub(super) fn control_of(e: &RoutedEventArgs) -> Option<Ref<FormControl>> {
    let source = e.source()?.cast::<Visual>()?;
    source.get_self_and_visual_ancestors().find_map(|own| own.cast::<FormControl>())
}

impl FormHost {
    /// Listens to the whole form.
    pub(super) fn listen(self: &Rc<Self>, root: &Ref<FormControl>) {
        let element: Ref<Interactive> = root.clone().upcast();
        macro_rules! on {
            ($event:expr, $args:ty, $handler:expr) => {{
                let own = Rc::downgrade(self);
                element.add_handler_with(
                    $event,
                    move |_, e: &$args| {
                        if let Some(this) = own.upgrade() {
                            let handler: fn(&Rc<FormHost>, &$args) = $handler;
                            handler(&this, e);
                        }
                    },
                    RoutingStrategies::TUNNEL,
                    true,
                );
            }};
        }
        on!(InputElement::pointer_pressed_event(), PointerPressedEventArgs, Self::mouse_down);
        on!(InputElement::pointer_moved_event(), PointerEventArgs, Self::mouse_move);
        on!(InputElement::pointer_released_event(), PointerReleasedEventArgs, Self::mouse_up);
        on!(InputElement::key_down_event(), KeyEventArgs, Self::key_down);
        on!(InputElement::key_up_event(), KeyEventArgs, Self::key_up);
        on!(InputElement::text_input_event(), TextInputEventArgs, Self::text_input);
        let own = Rc::downgrade(self);
        element.add_handler(InputElement::got_focus_event(), move |_, e| {
            let (Some(this), Some(control)) = (own.upgrade(), control_of(e)) else { return };
            if let Some(item) = control.item() {
                this.focus_came(&item);
            }
        });
    }

    /// The arguments of an event of the mouse.
    fn place_for(&self, control: &FormControl, e: &PointerEventArgs, button: i16) -> Vec<Value> {
        let mut point = e.get_position(Some(control));
        let item = control.item();
        let scale = item.as_ref().map_or(super::look::PIXELS, |item| self.scale_of(item));
        if item.is_some_and(|item| item.canvas().is_some()) {
            // What a program draws on has its places inside the edges.
            let inside = control.content_place();
            point = Point::new(point.x - inside.x, point.y - inside.y);
        }
        let keys = shift_of(e.key_modifiers());
        let number = |own: f64| Value::Single((own / scale) as f32);
        vec![Value::Integer(button), Value::Integer(keys), number(point.x), number(point.y)]
    }

    fn mouse_down(self: &Rc<Self>, e: &PointerPressedEventArgs) {
        let Some(control) = control_of(e).filter(|_| !self.is_design()) else { return };
        let Some(item) = control.item().filter(|item| self.is_enabled(item)) else { return };
        // The focus goes first, and the procedures of the control that loses it can keep it.
        let keeps = item.role() == "CommandButton" && !item.flag("TakeFocusOnClick");
        self.keeps_focus.set(keeps);
        if item.is_focusable() && !keeps {
            self.focus(&item);
            if self.form.active().as_ref() != Some(&item) {
                e.set_handled(true);
                return;
            }
        }
        let point = e.get_current_point(Some(&*control)).properties;
        let button = match () {
            () if point.is_right_button_pressed => 2,
            () if point.is_middle_button_pressed => 4,
            () => 1,
        };
        control.state.is_second.set(e.click_count() % 2 == 0 && button == 1);
        if control.state.is_second.get() && self.raises(&item, "DblClick") {
            let own = item.clone();
            let is_refused = self.act_now(move |machine| own.double_click(machine));
            if !matches!(is_refused, Some(Value::Boolean(false))) {
                e.set_handled(true);
            }
            return;
        }
        if self.raises(&item, "MouseDown") {
            let arguments = self.place_for(&control, e, button);
            self.act(move |machine| item.raise(machine, "MouseDown", arguments));
        }
    }

    fn mouse_move(self: &Rc<Self>, e: &PointerEventArgs) {
        let Some(control) = control_of(e).filter(|_| !self.is_design()) else { return };
        let Some(item) = control.item().filter(|item| self.is_enabled(item) && self.raises(item, "MouseMove")) else { return };
        let point = e.get_current_point(Some(&*control)).properties;
        let button = i16::from(point.is_left_button_pressed)
            | i16::from(point.is_right_button_pressed) << 1
            | i16::from(point.is_middle_button_pressed) << 2;
        let arguments = self.place_for(&control, e, button);
        self.act_last("MouseMove", move |machine| item.raise(machine, "MouseMove", arguments));
    }

    fn mouse_up(self: &Rc<Self>, e: &PointerReleasedEventArgs) {
        let Some(control) = control_of(e).filter(|_| !self.is_design()) else { return };
        let Some(item) = control.item().filter(|item| self.is_enabled(item) && self.raises(item, "MouseUp")) else { return };
        let button = match e.initial_press_mouse_button() {
            MouseButton::Right => 2,
            MouseButton::Middle => 4,
            _ => 1,
        };
        let arguments = self.place_for(&control, e, button);
        self.act(move |machine| item.raise(machine, "MouseUp", arguments));
    }

    /// Gives a key to the procedure for it. `None` if nothing else shall happen with it.
    fn give_key(self: &Rc<Self>, item: &FormItem, event: &'static str, code: i32, shift: Option<i16>) -> Option<i32> {
        if code == 0 || !self.raises(item, event) {
            return Some(code);
        }
        let own = item.clone();
        let left = self.act_now(move |machine| own.key(machine, event, code, shift))?;
        left.to_i32().ok().map(|code| code & 0xFFFF).filter(|code| *code != 0)
    }

    fn key_down(self: &Rc<Self>, e: &KeyEventArgs) {
        if self.is_design() || e.handled() {
            return;
        }
        let keys = e.key_modifiers;
        if matches!(e.key, Key::Cancel) || (e.key == Key::Pause && keys.contains(KeyModifiers::CONTROL)) {
            self.interrupt();
            e.set_handled(true);
            return;
        }
        let Some(control) = self.focused_control() else { return };
        let Some(item) = control.item() else { return };
        // An input method has the keys while it composes a text.
        if control.input().is_some_and(|input| input.is_composing_text()) {
            return;
        }
        let code = code_of(e.key);
        let Some(left) = self.give_key(&item, "KeyDown", code, Some(shift_of(keys))) else {
            e.set_handled(true);
            return;
        };
        if left != code {
            // The procedure has chosen another key, such as Tab for Enter.
            match left {
                9 => self.move_focus(!keys.contains(KeyModifiers::SHIFT)),
                13 => self.press_default(&item),
                27 => self.press_cancel(),
                _ => {}
            }
            e.set_handled(true);
            return;
        }
        let character = match e.key {
            Key::Enter => 13,
            Key::Escape => 27,
            Key::Back => 8,
            _ if keys == KeyModifiers::CONTROL && (65..=90).contains(&code) => code - 64,
            _ => 0,
        };
        if self.press_shortcut(e.key, keys) {
            e.set_handled(true);
            return;
        }
        if character != 0 && self.give_key(&item, "KeyPress", character, None).is_none() {
            e.set_handled(true);
            return;
        }
        if self.use_key(&control, &item, e.key, keys) {
            e.set_handled(true);
        }
    }

    fn key_up(self: &Rc<Self>, e: &KeyEventArgs) {
        let Some(control) = self.focused_control().filter(|_| !self.is_design()) else { return };
        let Some(item) = control.item() else { return };
        if e.key == Key::Space && control.state.is_pressed.replace(false) {
            control.invalidate_visual();
            self.click(&item);
            e.set_handled(true);
        }
        let (code, shift) = (code_of(e.key), shift_of(e.key_modifiers));
        if code != 0 && self.raises(&item, "KeyUp") {
            self.act(move |machine| item.key(machine, "KeyUp", code, Some(shift)));
        }
    }

    fn text_input(self: &Rc<Self>, e: &TextInputEventArgs) {
        let Some(control) = self.focused_control().filter(|_| !self.is_design()) else { return };
        let (Some(item), Some(text)) = (control.item(), e.text.clone()) else { return };
        let is_field = control.input().is_some_and(|input| input.focusable());
        if !self.raises(&item, "KeyPress") {
            if !is_field {
                e.set_handled(true);
                self.find_row(&control, &item, &text);
            } else if control.completes() {
                e.set_handled(true);
                control.write(&text);
            }
            return;
        }
        // The procedure gets each character first, and what it leaves is written then.
        e.set_handled(true);
        for character in text.chars() {
            let (own, control, this) = (item.clone(), control.downgrade(), Rc::downgrade(self));
            let written = move |code: Option<Value>| {
                let (Some(control), Some(this)) = (control.upgrade(), this.upgrade()) else { return };
                let code = code.and_then(|code| code.to_i32().ok()).unwrap_or(0) as u32 & 0xFFFF;
                // Characters above the first plane do not fit into the event.
                let given = if code == character as u32 & 0xFFFF { Some(character) } else { char::from_u32(code) };
                let Some(text) = given.filter(|_| code != 0).map(String::from) else { return };
                if control.input().is_some_and(|own| own.focusable()) {
                    control.write(&text);
                } else if let Some(item) = control.item() {
                    this.find_row(&control, &item, &text);
                }
            };
            self.act_then(move |machine| own.key(machine, "KeyPress", character as i32, None), written);
        }
    }

    /// Runs the entry of a menu that has these keys.
    fn press_shortcut(self: &Rc<Self>, key: Key, keys: KeyModifiers) -> bool {
        if !self.form.is_classic() {
            return false;
        }
        let is_it = |own: &FormItem| own.role() == "Menu" && super::menu::keys_of(&own.text("Shortcut")) == Some((key, keys));
        let Some(item) = self.form.controls().into_iter().find(|own| is_it(own) && self.is_enabled(own)) else { return false };
        self.click(&item);
        true
    }

    /// The row after the chosen one that begins with a letter.
    fn find_row(self: &Rc<Self>, control: &FormControl, item: &FormItem, text: &str) {
        if !item.has_rows() || text.starts_with(' ') || item.whole("MatchEntry") == 2 || item.flag("Locked") {
            return;
        }
        let count = item.rows().len();
        let first = item.rows().current().map_or(0, |at| at + 1);
        let text = text.to_lowercase();
        let found = (0..count).map(|at| (first + at) % count).find(|row| item.row_text(*row).to_lowercase().starts_with(&text));
        if let Some(row) = found {
            self.choose_row(control, item, row, KeyModifiers::NONE);
        }
    }

    fn choose_row(self: &Rc<Self>, control: &FormControl, item: &FormItem, row: usize, keys: KeyModifiers) {
        if let Some(list) = control.list() {
            list.choose(row, keys, true);
        } else if let Some(list) = self.open_list() {
            list.mark(Some(row));
        } else if !item.flag("Locked") {
            let item = item.clone();
            self.act(move |machine| item.use_row(machine, Some(row), true));
        }
    }

    /// What a key does in a control, when no procedure of the program had it. Says whether it did
    /// something.
    fn use_key(self: &Rc<Self>, control: &Ref<FormControl>, item: &FormItem, key: Key, keys: KeyModifiers) -> bool {
        let class = item.role();
        let is_plain = keys == KeyModifiers::NONE;
        let (is_shifted, has_control) = (keys.contains(KeyModifiers::SHIFT), keys.contains(KeyModifiers::CONTROL));
        if keys.contains(KeyModifiers::ALT) {
            if class == "ComboBox" && matches!(key, Key::Down | Key::Up) {
                self.toggle_list(control, item);
                return true;
            }
            let letter = code_of(key);
            let letter = u8::try_from(letter).ok().filter(|_| (48..=90).contains(&letter)).map(char::from);
            return letter.is_some_and(|letter| self.press_letter(letter) || self.menus.open(&self.form, letter));
        }
        if let Some(list) = self.open_list() {
            match key {
                Key::Escape => self.close_list(None),
                Key::Enter | Key::Tab | Key::F4 => self.close_list(list.marked()),
                _ => {
                    let Some(row) = step_of(key).and_then(|step| list.moved(step)) else { return false };
                    list.mark(Some(row));
                }
            }
            return key != Key::Tab;
        }
        let has_lines = class == "TextBox" && item.flag("MultiLine");
        match key {
            Key::Tab if has_lines && item.flag("TabKeyBehavior") && !has_control => {
                if let Some(input) = control.input().filter(|own| !own.is_read_only()) {
                    input.set_selected_text(Some("\t"));
                }
                return true;
            }
            Key::Tab if has_control => return self.move_page(!is_shifted),
            Key::Tab => {
                self.move_focus(!is_shifted);
                return true;
            }
            Key::Escape => {
                self.press_cancel();
                return true;
            }
            // With Ctrl a line always ends.
            Key::Enter if has_lines && (has_control || item.flag("EnterKeyBehavior")) => {
                if let Some(input) = control.input().filter(|own| has_control && !own.is_read_only()) {
                    input.set_selected_text(Some("\r\n"));
                }
                return has_control;
            }
            Key::Enter => {
                if item.class().name == "DirListBox" {
                    let (item, row) = (item.clone(), item.rows().current());
                    self.act(move |machine| row.map_or(Ok(Value::Empty), |row| item.open_folder(machine, row)));
                    return true;
                }
                self.press_default(item);
                return true;
            }
            _ => {}
        }
        match class {
            "ListBox" | "ComboBox" => {
                if class == "ComboBox" && key == Key::F4 {
                    self.toggle_list(control, item);
                    return true;
                }
                if key == Key::Space && class == "ListBox" {
                    if let Some(list) = control.list() {
                        list.toggle();
                    }
                    return true;
                }
                // The caret moves with some of the keys in a field.
                let is_field = class == "ComboBox" && item.whole("Style") != 2;
                if is_field && matches!(key, Key::Home | Key::End) {
                    return false;
                }
                let Some(step) = step_of(key) else { return false };
                let row = match control.list() {
                    Some(list) => list.moved(step),
                    None => {
                        let count = item.rows().len();
                        let at = item.rows().current();
                        count.checked_sub(1).map(|last| match step {
                            RowStep::First => 0,
                            RowStep::Last => last,
                            RowStep::Previous => at.map_or(0, |at| at.saturating_sub(1)),
                            RowStep::Next => at.map_or(0, |at| (at + 1).min(last)),
                            RowStep::PageUp => at.unwrap_or(0).saturating_sub(7),
                            RowStep::PageDown => (at.unwrap_or(0) + 7).min(last),
                        })
                    }
                };
                if let Some(row) = row {
                    self.choose_row(control, item, row, keys);
                }
                true
            }
            "CommandButton" | "CheckBox" | "OptionButton" | "ToggleButton" => match key {
                Key::Space if is_plain => {
                    control.state.is_pressed.set(true);
                    control.state.is_hot.set(true);
                    control.invalidate_visual();
                    true
                }
                Key::Right | Key::Down | Key::Left | Key::Up if is_plain => {
                    let is_forward = matches!(key, Key::Right | Key::Down);
                    self.move_in_group(item, is_forward);
                    true
                }
                _ => false,
            },
            "ScrollBar" | "SpinButton" => {
                let (small, large) = (item.whole("SmallChange").max(1), item.whole("LargeChange").max(1));
                let is_spin = class == "SpinButton";
                let step = match key {
                    // Up and right make more of a spin button, and less of a scroll bar that goes down.
                    Key::Up => {
                        if is_spin {
                            small
                        } else {
                            -small
                        }
                    }
                    Key::Down => {
                        if is_spin {
                            -small
                        } else {
                            small
                        }
                    }
                    Key::Right => small,
                    Key::Left => -small,
                    Key::PageUp if !is_spin => -large,
                    Key::PageDown if !is_spin => large,
                    Key::Home if !is_spin => i32::MIN / 2,
                    Key::End if !is_spin => i32::MAX / 2,
                    _ => return false,
                };
                let item = item.clone();
                self.act(move |machine| item.use_step(machine, step));
                true
            }
            "MultiPage" | "TabStrip" => {
                let is_forward = match key {
                    Key::Right | Key::Down => true,
                    Key::Left | Key::Up => false,
                    _ => return false,
                };
                self.next_part(item, is_forward);
                true
            }
            _ => false,
        }
    }

    /// Shows the next page or tab that can be chosen.
    fn next_part(self: &Rc<Self>, item: &FormItem, is_forward: bool) {
        let count = item.children().len() as i32;
        let can = |at: i32| {
            let child = item.children().get(at as usize).cloned();
            child.is_some_and(|own| own.flag("Visible") && own.flag("Enabled"))
        };
        let step = if is_forward { 1 } else { -1 };
        let mut at = item.whole("Value") + step;
        while at >= 0 && at < count && !can(at) {
            at += step;
        }
        if at >= 0 && at < count {
            let item = item.clone();
            self.act(move |machine| item.use_value(machine, Value::Long(at)));
        }
    }

    /// Ctrl+Tab: the next page of the control around the focus.
    fn move_page(self: &Rc<Self>, is_forward: bool) -> bool {
        let Some(active) = self.form.active() else { return false };
        let pages = std::iter::successors(Some(active), FormItem::parent).find(|own| own.role() == "MultiPage");
        let Some(pages) = pages else { return false };
        let count = pages.children().len() as i32;
        let at = pages.whole("Value") + if is_forward { 1 } else { -1 };
        let at = at.rem_euclid(count.max(1));
        self.focus(&pages);
        self.act(move |machine| pages.use_value(machine, Value::Long(at)));
        true
    }

    /// What Enter does: the button with the focus, the default button, or the next control.
    fn press_default(self: &Rc<Self>, item: &FormItem) {
        let button = if item.role() == "CommandButton" { Some(item.clone()) } else { self.default_button() };
        match button {
            Some(button) => self.click_button(button),
            None => self.move_focus(true),
        }
    }

    /// What Escape does: the button with `Cancel`.
    fn press_cancel(self: &Rc<Self>) {
        let is_it = |own: &FormItem| own.role() == "CommandButton" && own.flag("Cancel") && own.can_take_focus();
        if let Some(button) = self.form.controls().into_iter().find(is_it) {
            self.click_button(button);
        }
    }

    /// Clicks a button from elsewhere: it gets the focus before, so that what the user wrote counts.
    fn click_button(self: &Rc<Self>, button: FormItem) {
        if button.flag("TakeFocusOnClick") {
            self.focus(&button);
            if self.form.active().as_ref() != Some(&button) {
                return;
            }
        }
        self.click(&button);
    }

    pub(super) fn click(self: &Rc<Self>, item: &FormItem) {
        let item = item.clone();
        self.act(move |machine| item.click(machine));
    }

    /// Alt and a letter: the control, the label before a field or the page with this letter.
    fn press_letter(self: &Rc<Self>, letter: char) -> bool {
        let is_it = |own: &FormItem| own.text("Accelerator").chars().next().is_some_and(|own| own.eq_ignore_ascii_case(&letter));
        let order = self.order();
        let all = self.form.controls();
        for item in &all {
            let Some(at) = item.children().iter().position(|own| matches!(own.role(), "Page" | "Tab") && is_it(own)) else {
                continue;
            };
            let item = item.clone();
            self.act(move |machine| item.use_value(machine, Value::Long(at as i32)));
            return true;
        }
        let Some(item) = all.into_iter().find(|own| is_it(own) && self.is_enabled(own)) else { return false };
        match item.role() {
            "Label" => {
                // The first one behind the label. In Visual Basic 6 the whole form has one order.
                let index = (item.parent(), item.whole("TabIndex"));
                let is_near = |own: &FormItem| item.is_classic() || own.parent() == index.0;
                let next = order.iter().find(|own| is_near(own) && own.whole("TabIndex") >= index.1);
                if let Some(next) = next {
                    self.focus(next);
                }
            }
            "CommandButton" => self.click_button(item),
            "CheckBox" | "OptionButton" | "ToggleButton" => {
                self.focus(&item);
                self.click(&item);
            }
            _ => self.focus(&item),
        }
        true
    }

    /// The controls in the order in which Tab goes through them.
    pub(super) fn order(&self) -> Vec<FormItem> {
        fn collect(own: &FormItem, all: &mut Vec<FormItem>) {
            let mut children = own.children().clone();
            if own.role() == "MultiPage" {
                children = own.shown_part().into_iter().collect();
            } else {
                children.sort_by_key(|own| own.whole("TabIndex"));
            }
            for child in children {
                if matches!(child.role(), "Tab" | "Label" | "Image") || !child.is_shown_in_place() {
                    continue;
                }
                if child.class().property("Visible").is_some() && !(child.flag("Visible") && child.flag("Enabled")) {
                    continue;
                }
                if child.is_focusable() {
                    all.push(child.clone());
                }
                collect(&child, all);
            }
        }
        let mut all = Vec::new();
        collect(&self.form, &mut all);
        if self.form.is_classic() {
            all.sort_by_key(|own| own.whole("TabIndex"));
        }
        all
    }

    /// Gives the focus to the next control, or to the one before.
    pub(super) fn move_focus(self: &Rc<Self>, is_forward: bool) {
        let order = self.order();
        let active = self.form.active();
        let at = order.iter().position(|own| Some(own) == active.as_ref());
        let can = |own: &&FormItem| own.flag("TabStop");
        let found = match (at, is_forward) {
            (Some(at), true) => order[at + 1..].iter().chain(&order[..at]).find(can),
            (Some(at), false) => order[..at].iter().rev().chain(order[at + 1..].iter().rev()).find(can),
            (None, true) => order.iter().find(can),
            (None, false) => order.iter().rev().find(can),
        };
        if let Some(next) = found.cloned() {
            self.focus(&next);
            let input = self.control_of(&next).and_then(|own| own.input());
            if let Some(input) = input.filter(|_| next.whole("EnterFieldBehavior") == 0) {
                input.select_all();
            }
        }
    }

    /// The arrows go through the buttons beside each other, and choose option buttons.
    fn move_in_group(self: &Rc<Self>, item: &FormItem, is_forward: bool) {
        let parent = item.parent();
        let mut beside: Vec<FormItem> = self.order().into_iter().filter(|own| own.parent() == parent).collect();
        if item.role() == "OptionButton" {
            let group = item.text("GroupName");
            beside.retain(|own| own.role() == "OptionButton" && own.text("GroupName").eq_ignore_ascii_case(&group));
        }
        let Some(at) = beside.iter().position(|own| own == item) else { return };
        let count = beside.len();
        let next = beside[if is_forward { (at + 1) % count } else { (at + count - 1) % count }].clone();
        self.focus(&next);
        if next.role() == "OptionButton" && !next.flag("Locked") {
            self.act(move |machine| next.use_value(machine, Value::TRUE));
        }
    }

    /// Does something now. Gives its value if it did not have to wait.
    fn act_now(self: &Rc<Self>, work: impl FnOnce(&mut Machine) -> Outcome + 'static) -> Option<Value> {
        let value: Rc<RefCell<Option<Value>>> = Rc::default();
        let own = value.clone();
        self.act_then(work, move |result| *own.borrow_mut() = result);
        let value = value.borrow_mut().take();
        value
    }
}

/// Where a key goes in a list.
fn step_of(key: Key) -> Option<RowStep> {
    Some(match key {
        Key::Up => RowStep::Previous,
        Key::Down => RowStep::Next,
        Key::PageUp => RowStep::PageUp,
        Key::PageDown => RowStep::PageDown,
        Key::Home => RowStep::First,
        Key::End => RowStep::Last,
        _ => return None,
    })
}

impl FormControl {
    pub(super) fn pressed(&self, e: &PointerPressedEventArgs) {
        let (Some(item), Some(host)) = (self.item(), self.host()) else { return };
        if e.handled() || host.is_design() {
            return;
        }
        let point = e.get_current_point(Some(self));
        if !host.is_enabled(&item) {
            e.set_handled(true);
            return;
        }
        if !point.properties.is_left_button_pressed {
            return;
        }
        let at = point.position;
        if self.input().is_some_and(|input| input.bounds().contains(at) && input.is_hit_test_visible()) {
            return;
        }
        e.set_handled(true);
        if let Some(tab) = self.tab_at(at) {
            let can = item.children().get(tab).is_some_and(|own| own.flag("Enabled"));
            if can && item.whole("Value") != tab as i32 {
                let own = item.clone();
                host.act(move |machine| own.use_value(machine, Value::Long(tab as i32)));
            }
        }
        if let Some(part) = self.part_at(at) {
            self.state.pressed.set(Some(part));
            let value = self.bar(part.1).map_or(0.0, |bar| bar.value);
            self.state.from.set((at, value));
            if item.role() == "ComboBox" {
                host.toggle_list(&self.to_ref(), &item);
                self.state.pressed.set(None);
                self.invalidate_visual();
                return;
            }
            if part.0 != BarPart::Thumb {
                self.press_part(part);
                self.hold(item.whole("Delay"));
            }
        } else {
            self.state.is_pressed.set(!self.state.is_second.get() || item.role() != "CommandButton");
        }
        self.state.is_hot.set(true);
        e.pointer().capture(Some(&self.to_ref().upcast()));
        self.invalidate_visual();
    }

    /// What a part of a scroll bar or a spin button does once.
    fn press_part(&self, (part, is_vertical): (BarPart, bool)) {
        let (Some(item), Some(host)) = (self.item(), self.host()) else { return };
        match item.role() {
            "ScrollBar" | "SpinButton" => {
                let (small, large) = (item.whole("SmallChange").max(1), item.whole("LargeChange").max(1));
                let step = match part {
                    BarPart::Less => -small,
                    BarPart::More => small,
                    BarPart::LessPage => -large,
                    BarPart::MorePage => large,
                    BarPart::Thumb => return,
                };
                host.act(move |machine| item.use_step(machine, step));
            }
            _ => {
                let Some(bar) = self.bar(is_vertical) else { return };
                let line = 16.0;
                let by = match part {
                    BarPart::Less => -line,
                    BarPart::More => line,
                    BarPart::LessPage => -bar.page,
                    BarPart::MorePage => bar.page,
                    BarPart::Thumb => return,
                };
                self.scroll_to(is_vertical, bar.value + by);
            }
        }
    }

    /// Repeats what a button does as long as it is held.
    fn hold(&self, delay: i32) {
        let weak = self.to_ref().downgrade();
        let every = Duration::from_millis(delay.clamp(10, 2_000) as u64);
        repeat(every * 5, every, move || {
            let Some(this) = weak.upgrade() else { return false };
            let Some(part) = this.state.pressed.get() else { return false };
            // Only while the pointer is on it.
            if this.state.hot.get().is_none_or(|hot| hot == part) {
                this.press_part(part);
            }
            true
        });
    }

    pub(super) fn moved(&self, e: &PointerEventArgs) {
        let (Some(item), Some(host)) = (self.item(), self.host()) else { return };
        if host.is_design() {
            return;
        }
        let at = e.get_position(Some(self));
        if let Some((BarPart::Thumb, is_vertical)) = self.state.pressed.get() {
            let (from, value) = self.state.from.get();
            if let Some(bar) = self.bar(is_vertical) {
                let value = Bar { value, ..bar }.dragged(Vector::new(at.x - from.x, at.y - from.y));
                if item.role() == "ScrollBar" {
                    let turn = if item.whole("Min") > item.whole("Max") { -1.0 } else { 1.0 };
                    let value = (value * turn).round() as i32;
                    host.act_last("Scroll", move |machine| item.use_scroll(machine, value));
                } else {
                    self.scroll_to(is_vertical, value);
                }
            }
            e.set_handled(true);
            return;
        }
        let hot = self.part_at(at);
        let is_hot = Rect::from_size(self.bounds().size()).contains(at);
        if self.state.hot.replace(hot) != hot || self.state.is_hot.replace(is_hot) != is_hot {
            self.invalidate_visual();
        }
    }

    pub(super) fn released(&self, e: &PointerReleasedEventArgs) {
        let (Some(item), Some(host)) = (self.item(), self.host()) else { return };
        if host.is_design() || e.initial_press_mouse_button() != MouseButton::Left {
            return;
        }
        let at: Point = e.get_position(Some(self));
        let (pressed, was_pressed) = (self.state.pressed.take(), self.state.is_pressed.replace(false));
        if pressed.is_some() || was_pressed {
            e.pointer().capture(None);
            self.invalidate_visual();
            e.set_handled(true);
        }
        if let Some((BarPart::Thumb, _)) = pressed {
            if item.role() == "ScrollBar" && f64::from(item.whole("Value")).abs() != self.state.from.get().1.abs() {
                host.act(move |machine| item.finish_scroll(machine));
            }
            return;
        }
        let is_inside = Rect::from_size(self.bounds().size()).contains(at);
        if was_pressed && is_inside {
            match item.role() {
                "MultiPage" | "TabStrip" => {
                    if self.tab_at(at).is_some() {
                        host.act(move |machine| item.raise(machine, "Click", Vec::new()));
                    }
                }
                "ListBox" | "TextBox" | "ComboBox" | "ScrollBar" | "SpinButton" | "Line" | "Shape" => {}
                _ => host.click(&item),
            }
        }
    }

    /// Another window or control took the pointer.
    pub(super) fn give_up(&self) {
        if self.state.pressed.take().is_some() | self.state.is_pressed.replace(false) {
            self.invalidate_visual();
        }
    }

    pub(super) fn wheel(&self, e: &PointerWheelEventArgs) {
        let Some(item) = self.item().filter(|own| own.class().property("ScrollTop").is_some()) else { return };
        if e.handled() || self.host().is_none_or(|host| !host.is_enabled(&item)) {
            return;
        }
        let is_sideways = e.key_modifiers().contains(KeyModifiers::SHIFT) || e.delta().y == 0.0;
        let by = if is_sideways && e.delta().y == 0.0 { e.delta().x } else { e.delta().y };
        if let Some(bar) = self.bar(!is_sideways).filter(|bar| bar.high > 0.0) {
            self.scroll_to(!is_sideways, bar.value - by * 48.0);
            e.set_handled(true);
        }
    }
}

/// The focus of the system goes to a control that is a part of the form.
pub(super) fn give_focus(control: &Ref<FormControl>) -> bool {
    match control.input().filter(|own| own.focusable()) {
        Some(input) => input.focus(),
        None => {
            let own: Ref<Control> = super::control::plain(control);
            own.focus()
        }
    }
}
