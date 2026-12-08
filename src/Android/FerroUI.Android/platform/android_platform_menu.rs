//! The menus of Android for `MenuFlyout` and `ContextMenu` (#1860, docs/porting/
//! native-os-integration.md, section 3.8): a `PopupMenu` anchored to a transparent view placed
//! over the anchor of the menu inside the FerroUI view (`org.ferroui.android.FerroMenu`), with
//! sub-menus, dividers between the groups a separator starts (API 28), check marks, exclusive radio
//! groups, the icons the framework draws on the GPU and the keyboard accelerators as the shortcuts
//! of the items (API 26). And the keyboard shortcuts helper of the system (Meta+/): the activity
//! lists the hot keys of the top level (`keyboard_shortcuts`). Created on first use.

use ferroui_base::input::{Key, KeyGesture, KeyModifiers};
use ferroui_base::platform::{
    IPlatformMenuIcon, IPlatformMenuImpl, PlatformMenuEntry, PlatformMenuImage, PlatformMenuRequest,
    PlatformMenuToggleType,
};
use ferroui_base::Rect;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

/// The flags of an item, as `FerroMenu` reads them.
pub(crate) const FLAG_ENABLED: i32 = 1;
pub(crate) const FLAG_CHECKABLE: i32 = 2;
pub(crate) const FLAG_CHECKED: i32 = 4;
pub(crate) const FLAG_RADIO: i32 = 8;

/// `KeyEvent.META_SHIFT_ON`.
const META_SHIFT_ON: i32 = 0x1;
/// `KeyEvent.META_ALT_ON`.
const META_ALT_ON: i32 = 0x2;
/// `KeyEvent.META_CTRL_ON`.
const META_CTRL_ON: i32 = 0x1000;
/// `KeyEvent.META_META_ON`.
const META_META_ON: i32 = 0x10000;

/// The meta state of Android for the modifiers of a gesture.
pub(crate) fn meta_state(modifiers: KeyModifiers) -> i32 {
    let mut state = 0;
    for (modifier, meta) in [
        (KeyModifiers::SHIFT, META_SHIFT_ON),
        (KeyModifiers::ALT, META_ALT_ON),
        (KeyModifiers::CONTROL, META_CTRL_ON),
        (KeyModifiers::META, META_META_ON),
    ] {
        if modifiers.contains(modifier) {
            state |= meta;
        }
    }
    state
}

/// The character a menu item takes as its shortcut (`MenuItem.setAlphabeticShortcut`) for a key;
/// `None` for a key without one (a function key, an arrow).
pub(crate) fn shortcut_char(key: Key) -> Option<char> {
    let index = key as i32;
    if (Key::A as i32..=Key::Z as i32).contains(&index) {
        return char::from_u32(u32::from(b'a') + (index - Key::A as i32) as u32);
    }
    if (Key::D0 as i32..=Key::D9 as i32).contains(&index) {
        return char::from_u32(u32::from(b'0') + (index - Key::D0 as i32) as u32);
    }
    match key {
        Key::Space => Some(' '),
        Key::OemPlus => Some('='),
        Key::OemMinus => Some('-'),
        Key::OemComma => Some(','),
        Key::OemPeriod => Some('.'),
        Key::OemQuestion => Some('/'),
        _ => None,
    }
}

/// The `KeyEvent` key code of Android for a key, as the keyboard shortcuts helper lists it;
/// `None` for a key it has no code for here.
pub(crate) fn android_key_code(key: Key) -> Option<i32> {
    let index = key as i32;
    if (Key::A as i32..=Key::Z as i32).contains(&index) {
        // KEYCODE_A is 29.
        return Some(29 + index - Key::A as i32);
    }
    if (Key::D0 as i32..=Key::D9 as i32).contains(&index) {
        // KEYCODE_0 is 7.
        return Some(7 + index - Key::D0 as i32);
    }
    if (Key::F1 as i32..=Key::F12 as i32).contains(&index) {
        // KEYCODE_F1 is 131.
        return Some(131 + index - Key::F1 as i32);
    }
    Some(match key {
        Key::Return => 66,
        Key::Escape => 111,
        Key::Back => 67,
        Key::Delete => 112,
        Key::Tab => 61,
        Key::Space => 62,
        Key::Up => 19,
        Key::Down => 20,
        Key::Left => 21,
        Key::Right => 22,
        Key::Home => 122,
        Key::End => 123,
        Key::PageUp => 92,
        Key::PageDown => 93,
        Key::Insert => 124,
        Key::OemPlus => 70,
        Key::OemMinus => 69,
        Key::OemComma => 55,
        Key::OemPeriod => 56,
        Key::OemQuestion => 76,
        _ => return None,
    })
}

/// The flags of an item of the model.
fn item_flags(is_enabled: bool, toggle_type: PlatformMenuToggleType, is_checked: bool) -> i32 {
    let mut flags = 0;
    if is_enabled {
        flags |= FLAG_ENABLED;
    }
    match toggle_type {
        PlatformMenuToggleType::None => {}
        PlatformMenuToggleType::CheckBox => flags |= FLAG_CHECKABLE,
        PlatformMenuToggleType::Radio => flags |= FLAG_RADIO,
    }
    if is_checked && toggle_type != PlatformMenuToggleType::None {
        flags |= FLAG_CHECKED;
    }
    flags
}

/// What `FerroMenu` reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MenuResult {
    Invoked(u32),
    Closed,
}

impl MenuResult {
    /// Reads the kind and the value of a `NativeCallback.invoke` of `FerroMenu`.
    pub(crate) fn from_callback(kind: i32, value: i32) -> Option<MenuResult> {
        match kind {
            1 => u32::try_from(value).ok().map(Self::Invoked),
            2 => Some(Self::Closed),
            _ => None,
        }
    }
}

/// The receiver of the results of a shown menu.
pub(crate) type MenuResultHandler = Rc<dyn Fn(MenuResult)>;

/// What the menu asks of the Java side. Menus are numbered as the host answers: 0 is the root.
pub(crate) trait IMenuHost {
    /// Starts a menu over `anchor` (device-independent pixels of the view); `false` without a
    /// window.
    fn begin(&self, anchor: Rect, dark: bool, on_result: MenuResultHandler) -> bool;
    fn add_item(&self, menu: i32, id: u32, text: &str, flags: i32, shortcut: Option<(char, i32)>);
    /// Adds a sub-menu; answers its number.
    fn add_sub_menu(&self, menu: i32, id: u32, text: &str, flags: i32) -> i32;
    fn add_separator(&self, menu: i32);
    fn show(&self) -> bool;
    fn set_icon(&self, id: u32, image: &PlatformMenuImage, template: bool);
    /// Closes the menu. Its results are no longer read.
    fn dismiss(&self);
}

/// Adds `entries` to the menu `menu` of the host; collects the icons to ask for.
fn add_entries(
    host: &dyn IMenuHost,
    menu: i32,
    entries: &[PlatformMenuEntry],
    icons: &mut Vec<(u32, Rc<dyn IPlatformMenuIcon>)>,
) {
    let mut pending_separator = false;
    let mut has_items = false;
    for entry in entries {
        match entry {
            PlatformMenuEntry::Separator => pending_separator = has_items,
            PlatformMenuEntry::Item(item) => {
                // A separator between items starts a group: no divider at the ends or twice.
                if pending_separator {
                    host.add_separator(menu);
                    pending_separator = false;
                }
                has_items = true;
                let flags = item_flags(item.is_enabled, item.toggle_type, item.is_checked);
                if let Some(icon) = &item.icon {
                    icons.push((item.id, icon.clone()));
                }
                if item.has_sub_menu() {
                    let sub_menu = host.add_sub_menu(menu, item.id, &item.text, flags);
                    add_entries(host, sub_menu, &item.items, icons);
                } else {
                    let shortcut = item.keyboard_accelerator.and_then(|gesture| {
                        Some((shortcut_char(gesture.key())?, meta_state(gesture.key_modifiers())))
                    });
                    host.add_item(menu, item.id, &item.text, flags, shortcut);
                }
            }
        }
    }
}

/// Whether a request has an item to show.
fn has_items(entries: &[PlatformMenuEntry]) -> bool {
    entries.iter().any(|entry| matches!(entry, PlatformMenuEntry::Item(_)))
}

/// The menus of an Android top level.
pub(crate) struct AndroidPlatformMenu {
    host: Box<dyn IMenuHost>,
    /// Whether the application shows a dark theme now.
    is_dark: Box<dyn Fn() -> bool>,
    /// The physical pixels per device-independent pixel, for the icons.
    scale: Box<dyn Fn() -> f64>,
    request: RefCell<Option<PlatformMenuRequest>>,
    /// The number of the shown menu: results and icons of an earlier one are not used.
    generation: Cell<u64>,
    this: Weak<AndroidPlatformMenu>,
}

impl AndroidPlatformMenu {
    pub(crate) fn new(
        host: Box<dyn IMenuHost>,
        is_dark: Box<dyn Fn() -> bool>,
        scale: Box<dyn Fn() -> f64>,
    ) -> Rc<Self> {
        Rc::new_cyclic(|this| Self {
            host,
            is_dark,
            scale,
            request: RefCell::new(None),
            generation: Cell::new(0),
            this: this.clone(),
        })
    }

    /// A result of the menu numbered `generation`.
    pub(crate) fn on_result(&self, generation: u64, result: MenuResult) {
        if generation != self.generation.get() {
            return;
        }
        match result {
            MenuResult::Invoked(id) => {
                let invoked = self.request.borrow().as_ref().map(|request| request.invoked.clone());
                if let Some(invoked) = invoked {
                    invoked(id);
                }
            }
            MenuResult::Closed => self.close(),
        }
    }

    /// The menu closed: its `closed` runs once.
    fn close(&self) {
        self.generation.set(self.generation.get() + 1);
        let request = self.request.borrow_mut().take();
        if let Some(request) = request {
            (request.closed)();
        }
    }

    /// Asks for the pixels of the icons; each is set when it is drawn, while the menu is open.
    fn request_icons(&self, generation: u64, icons: Vec<(u32, Rc<dyn IPlatformMenuIcon>)>) {
        let scale = (self.scale)();
        for (id, icon) in icons {
            let template = icon.is_template();
            let this = self.this.clone();
            icon.request_image(
                scale,
                Box::new(move |image| {
                    let (Some(this), Some(image)) = (this.upgrade(), image) else { return };
                    if this.generation.get() == generation {
                        this.host.set_icon(id, &image, template);
                    }
                }),
            );
        }
    }
}

impl IPlatformMenuImpl for AndroidPlatformMenu {
    fn show(&self, request: PlatformMenuRequest) -> bool {
        if !has_items(&request.items) {
            return false;
        }
        // A new menu replaces the open one, which is told it closed.
        self.hide();
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        let this = self.this.clone();
        let handler: MenuResultHandler = Rc::new(move |result| {
            if let Some(this) = this.upgrade() {
                this.on_result(generation, result);
            }
        });
        if !self.host.begin(request.anchor, (self.is_dark)(), handler) {
            return false;
        }
        let mut icons = Vec::new();
        add_entries(&*self.host, 0, &request.items, &mut icons);
        *self.request.borrow_mut() = Some(request);
        if !self.host.show() {
            self.generation.set(generation + 1);
            drop(self.request.borrow_mut().take());
            self.host.dismiss();
            return false;
        }
        self.request_icons(generation, icons);
        true
    }

    fn hide(&self) {
        if self.request.borrow().is_some() {
            self.generation.set(self.generation.get() + 1);
            self.host.dismiss();
            self.close();
        }
    }

    fn is_open(&self) -> bool {
        self.request.borrow().is_some()
    }
}

/// A keyboard shortcut for the shortcuts helper of the system.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct KeyboardShortcut {
    pub label: String,
    pub key_code: i32,
    pub meta_state: i32,
}

impl KeyboardShortcut {
    /// The shortcut of `gesture` with `label`; `None` for a key Android has no code for here.
    pub(crate) fn new(label: String, gesture: KeyGesture) -> Option<Self> {
        let key_code = android_key_code(gesture.key())?;
        Some(Self { label, key_code, meta_state: meta_state(gesture.key_modifiers()) })
    }

    /// The line `FerroActivity.onProvideKeyboardShortcuts` reads: the key code, the meta state and
    /// the label, separated by tabs.
    pub(crate) fn encode(&self) -> String {
        format!("{}\t{}\t{}", self.key_code, self.meta_state, self.label.replace(['\t', '\n'], " "))
    }
}

/// The label of a shortcut of an element: its automation name, else the text of its header or its
/// content, without the access key marker.
fn shortcut_label(element: &ferroui_base::Ref<ferroui_base::StyledElement>) -> Option<String> {
    use ferroui_controls::automation::AutomationProperties;
    use ferroui_controls::primitives::AccessText;
    use ferroui_controls::{ContentControl, MenuItem};

    if let Some(name) = AutomationProperties::get_name(element).filter(|name| !name.trim().is_empty()) {
        return Some(name);
    }
    let text = if let Some(item) = element.cast::<MenuItem>() {
        item.header().and_then(|header| header.downcast_ref::<String>().cloned())
    } else if let Some(control) = element.cast::<ContentControl>() {
        control.content().and_then(|content| content.downcast_ref::<String>().cloned())
    } else {
        None
    };
    AccessText::remove_access_key_marker(text.as_deref()).filter(|text| !text.trim().is_empty())
}

/// The keyboard shortcuts of a top level for the shortcuts helper: the hot keys of its enabled
/// elements (`HotKey` of buttons, menu items and any element) and the input gestures of its menu
/// items, each gesture once, in the order of the logical tree. An element without a label is left
/// out.
pub(crate) fn keyboard_shortcuts(top_level: &ferroui_controls::TopLevel) -> Vec<KeyboardShortcut> {
    use ferroui_base::input::InputElement;
    use ferroui_controls::{HotKeyManager, MenuItem};

    let mut shortcuts: Vec<KeyboardShortcut> = Vec::new();
    let mut seen: Vec<KeyGesture> = Vec::new();
    for element in top_level.get_logical_descendants() {
        let Some(input) = element.cast::<InputElement>() else { continue };
        if !input.is_effectively_enabled() {
            continue;
        }
        let menu_item = element.cast::<MenuItem>();
        // Items of a closed menu are not shown, but their accelerators work.
        if menu_item.is_none() && !input.is_effectively_visible() {
            continue;
        }
        let gesture = HotKeyManager::get_hot_key(&element)
            .or_else(|| menu_item.as_ref().and_then(|item| item.input_gesture()));
        let Some(gesture) = gesture else { continue };
        if seen.contains(&gesture) {
            continue;
        }
        let Some(label) = shortcut_label(&element) else { continue };
        if let Some(shortcut) = KeyboardShortcut::new(label, gesture) {
            seen.push(gesture);
            shortcuts.push(shortcut);
        }
    }
    shortcuts
}

#[cfg(target_os = "android")]
pub(crate) use imp::ViewMenuHost;

#[cfg(target_os = "android")]
mod imp {
    use super::{IMenuHost, MenuResult, MenuResultHandler};
    use crate::interop::java::{
        call_int, call_static_object, call_void, new_byte_array, JavaClass, JavaObject, JavaValue,
    };
    use crate::interop::java_callback::JavaCallback;
    use ferroui_base::platform::PlatformMenuImage;
    use ferroui_base::Rect;
    use std::cell::RefCell;

    const FERRO_MENU: &str = "org/ferroui/android/FerroMenu";

    /// The `FerroMenu` of a `FerroView`.
    pub(crate) struct ViewMenuHost {
        view: JavaObject,
        menu: RefCell<Option<JavaObject>>,
        /// The callback of the shown menu, kept until the next one.
        callback: RefCell<Option<JavaCallback>>,
    }

    impl ViewMenuHost {
        pub(crate) fn new(view: JavaObject) -> Self {
            Self { view, menu: RefCell::new(None), callback: RefCell::new(None) }
        }

        fn menu(&self) -> Option<JavaObject> {
            self.menu.borrow().clone()
        }
    }

    impl IMenuHost for ViewMenuHost {
        fn begin(&self, anchor: Rect, dark: bool, on_result: MenuResultHandler) -> bool {
            let callback = JavaCallback::new(move |args| {
                if let Some(result) = MenuResult::from_callback(args.kind, args.value) {
                    on_result(result);
                }
                true
            });
            let menu = call_static_object(
                &JavaClass::find(FERRO_MENU),
                "create",
                "(Landroid/view/View;JFFFFZ)Lorg/ferroui/android/FerroMenu;",
                &[
                    JavaValue::Object(Some(&self.view)),
                    JavaValue::Long(callback.handle()),
                    JavaValue::Float(anchor.x as f32),
                    JavaValue::Float(anchor.y as f32),
                    JavaValue::Float(anchor.right() as f32),
                    JavaValue::Float(anchor.bottom() as f32),
                    JavaValue::Boolean(dark),
                ],
            )
            .map(|menu| menu.to_global());
            let shown = menu.is_some();
            *self.menu.borrow_mut() = menu;
            // The previous callback is dropped after the borrow ends.
            let previous = self.callback.borrow_mut().replace(callback);
            drop(previous);
            shown
        }

        fn add_item(&self, menu: i32, id: u32, text: &str, flags: i32, shortcut: Option<(char, i32)>) {
            let Some(java) = self.menu() else { return };
            let (shortcut, modifiers) =
                shortcut.map_or((0, 0), |(character, modifiers)| (character as i32, modifiers));
            call_void(
                &java,
                "addItem",
                "(IILjava/lang/String;III)V",
                &[
                    JavaValue::Int(menu),
                    JavaValue::Int(id as i32),
                    JavaValue::String(text),
                    JavaValue::Int(flags),
                    JavaValue::Int(shortcut),
                    JavaValue::Int(modifiers),
                ],
            );
        }

        fn add_sub_menu(&self, menu: i32, id: u32, text: &str, flags: i32) -> i32 {
            let Some(java) = self.menu() else { return 0 };
            call_int(
                &java,
                "addSubMenu",
                "(IILjava/lang/String;I)I",
                &[JavaValue::Int(menu), JavaValue::Int(id as i32), JavaValue::String(text), JavaValue::Int(flags)],
            )
        }

        fn add_separator(&self, menu: i32) {
            if let Some(java) = self.menu() {
                call_void(&java, "addSeparator", "(I)V", &[JavaValue::Int(menu)]);
            }
        }

        fn show(&self) -> bool {
            self.menu().is_some_and(|java| crate::interop::java::call_boolean(&java, "show", "()Z", &[]))
        }

        fn set_icon(&self, id: u32, image: &PlatformMenuImage, template: bool) {
            let Some(java) = self.menu() else { return };
            let pixels = new_byte_array(&image.pixels);
            call_void(
                &java,
                "setIcon",
                "(III[BZ)V",
                &[
                    JavaValue::Int(id as i32),
                    JavaValue::Int(image.pixel_size.width),
                    JavaValue::Int(image.pixel_size.height),
                    JavaValue::Object(Some(&pixels)),
                    JavaValue::Boolean(template),
                ],
            );
        }

        fn dismiss(&self) {
            let menu = self.menu.borrow_mut().take();
            if let Some(java) = menu {
                call_void(&java, "dismiss", "()V", &[]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no menus of the platform.
    use super::*;
    use ferroui_base::platform::{PlatformMenuItem, PlatformMenuKind};
    use ferroui_base::{PixelSize, Size};

    #[derive(Default)]
    struct HostState {
        calls: RefCell<Vec<String>>,
        handler: RefCell<Option<MenuResultHandler>>,
        next_menu: Cell<i32>,
        refuse: Cell<bool>,
    }

    struct Host(Rc<HostState>);

    impl IMenuHost for Host {
        fn begin(&self, anchor: Rect, dark: bool, on_result: MenuResultHandler) -> bool {
            let call = format!("begin {},{} {}x{} dark={dark}", anchor.x, anchor.y, anchor.width, anchor.height);
            self.0.calls.borrow_mut().push(call);
            *self.0.handler.borrow_mut() = Some(on_result);
            !self.0.refuse.get()
        }
        fn add_item(&self, menu: i32, id: u32, text: &str, flags: i32, shortcut: Option<(char, i32)>) {
            self.0.calls.borrow_mut().push(format!("item {menu} {id} {text} {flags} {shortcut:?}"));
        }
        fn add_sub_menu(&self, menu: i32, id: u32, text: &str, flags: i32) -> i32 {
            let number = self.0.next_menu.get() + 1;
            self.0.next_menu.set(number);
            self.0.calls.borrow_mut().push(format!("sub {menu} {id} {text} {flags} -> {number}"));
            number
        }
        fn add_separator(&self, menu: i32) {
            self.0.calls.borrow_mut().push(format!("separator {menu}"));
        }
        fn show(&self) -> bool {
            self.0.calls.borrow_mut().push("show".into());
            true
        }
        fn set_icon(&self, id: u32, image: &PlatformMenuImage, template: bool) {
            let size = image.pixel_size;
            self.0.calls.borrow_mut().push(format!("icon {id} {}x{} {template}", size.width, size.height));
        }
        fn dismiss(&self) {
            self.0.calls.borrow_mut().push("dismiss".into());
        }
    }

    impl HostState {
        fn report(&self, result: MenuResult) {
            let handler = self.handler.borrow().clone().expect("a menu was shown");
            handler(result);
        }
    }

    /// An icon that answers at once, or keeps the answer for later.
    struct Icon {
        template: bool,
        later: RefCell<Option<Box<dyn FnOnce(Option<Rc<PlatformMenuImage>>)>>>,
        at_once: bool,
    }

    impl IPlatformMenuIcon for Icon {
        fn size(&self) -> Size {
            Size::new(16.0, 16.0)
        }
        fn is_template(&self) -> bool {
            self.template
        }
        fn request_image(&self, scale: f64, done: Box<dyn FnOnce(Option<Rc<PlatformMenuImage>>)>) {
            let side = (16.0 * scale) as i32;
            let image = Rc::new(PlatformMenuImage {
                pixel_size: PixelSize::new(side, side),
                pixels: vec![0; (side * side * 4) as usize],
            });
            if self.at_once {
                done(Some(image));
            } else {
                *self.later.borrow_mut() = Some(Box::new(move |_| done(Some(image))));
            }
        }
    }

    fn item(id: u32, text: &str) -> PlatformMenuItem {
        PlatformMenuItem {
            id,
            text: text.to_string(),
            access_key: None,
            icon: None,
            toggle_type: PlatformMenuToggleType::None,
            is_checked: false,
            is_enabled: true,
            keyboard_accelerator: None,
            keyboard_accelerator_text: None,
            items: Vec::new(),
        }
    }

    fn request(
        items: Vec<PlatformMenuEntry>,
        invoked: Rc<RefCell<Vec<u32>>>,
        closed: Rc<Cell<u32>>,
    ) -> PlatformMenuRequest {
        PlatformMenuRequest {
            anchor: Rect::new(40.0, 300.0, 0.0, 0.0),
            kind: PlatformMenuKind::Touch,
            items,
            invoked: Rc::new(move |id| invoked.borrow_mut().push(id)),
            closed: Rc::new(move || closed.set(closed.get() + 1)),
        }
    }

    fn menu(dark: bool) -> (Rc<AndroidPlatformMenu>, Rc<HostState>) {
        let state = Rc::new(HostState::default());
        let menu =
            AndroidPlatformMenu::new(Box::new(Host(state.clone())), Box::new(move || dark), Box::new(|| 2.0));
        (menu, state)
    }

    #[test]
    fn the_model_becomes_items_sub_menus_and_groups() {
        let (menu, state) = menu(true);
        let mut save = item(1, "Save");
        save.keyboard_accelerator = Some(KeyGesture::new(Key::S, KeyModifiers::CONTROL));
        let mut wrap = item(2, "Word wrap");
        wrap.toggle_type = PlatformMenuToggleType::CheckBox;
        wrap.is_checked = true;
        let mut small = item(4, "Small");
        small.toggle_type = PlatformMenuToggleType::Radio;
        let mut large = item(5, "Large");
        large.toggle_type = PlatformMenuToggleType::Radio;
        large.is_checked = true;
        let mut size = item(3, "Size");
        size.items = vec![PlatformMenuEntry::Item(small), PlatformMenuEntry::Item(large)];
        let mut disabled = item(6, "Print");
        disabled.is_enabled = false;
        disabled.keyboard_accelerator = Some(KeyGesture::new(Key::F5, KeyModifiers::NONE));
        let items = vec![
            PlatformMenuEntry::Separator,
            PlatformMenuEntry::Item(save),
            PlatformMenuEntry::Separator,
            PlatformMenuEntry::Separator,
            PlatformMenuEntry::Item(wrap),
            PlatformMenuEntry::Item(size),
            PlatformMenuEntry::Item(disabled),
            PlatformMenuEntry::Separator,
        ];
        assert!(menu.show(request(items, Rc::default(), Rc::default())));
        assert!(menu.is_open());
        assert_eq!(
            *state.calls.borrow(),
            [
                "begin 40,300 0x0 dark=true",
                "item 0 1 Save 1 Some(('s', 4096))",
                "separator 0",
                "item 0 2 Word wrap 7 None",
                "sub 0 3 Size 1 -> 1",
                "item 1 4 Small 9 None",
                "item 1 5 Large 13 None",
                // F5 has no character to show.
                "item 0 6 Print 0 None",
                "show",
            ]
        );
    }

    #[test]
    fn a_chosen_item_is_invoked_and_the_menu_closes_once() {
        let (menu, state) = menu(false);
        let (invoked, closed) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(0)));
        let items = vec![PlatformMenuEntry::Item(item(1, "Cut")), PlatformMenuEntry::Item(item(2, "Copy"))];
        assert!(menu.show(request(items, invoked.clone(), closed.clone())));

        state.report(MenuResult::Invoked(2));
        state.report(MenuResult::Closed);
        state.report(MenuResult::Closed);
        assert_eq!(*invoked.borrow(), [2]);
        assert_eq!(closed.get(), 1);
        assert!(!menu.is_open());
        // A late item of the closed menu reaches nothing.
        state.report(MenuResult::Invoked(1));
        assert_eq!(*invoked.borrow(), [2]);
    }

    #[test]
    fn hide_and_a_new_menu_close_the_open_one() {
        let (menu, state) = menu(false);
        let (invoked, closed) = (Rc::new(RefCell::new(Vec::new())), Rc::new(Cell::new(0)));
        let items = || vec![PlatformMenuEntry::Item(item(1, "Open"))];
        assert!(menu.show(request(items(), invoked.clone(), closed.clone())));
        let first = state.handler.borrow().clone().unwrap();
        assert!(menu.show(request(items(), invoked.clone(), closed.clone())));
        assert_eq!(closed.get(), 1);
        // The dismissal the first menu reports after it was replaced is not counted again.
        first(MenuResult::Closed);
        assert_eq!(closed.get(), 1);
        assert!(menu.is_open());

        menu.hide();
        assert_eq!(closed.get(), 2);
        assert!(!menu.is_open());
        menu.hide();
        assert_eq!(closed.get(), 2);
        assert_eq!(state.calls.borrow().iter().filter(|call| *call == "dismiss").count(), 2);
    }

    #[test]
    fn icons_are_set_when_drawn_while_the_menu_is_open() {
        let (menu, state) = menu(false);
        let later = Rc::new(Icon { template: false, later: RefCell::new(None), at_once: false });
        let mut first = item(1, "Image");
        first.icon = Some(Rc::new(Icon { template: true, later: RefCell::new(None), at_once: true }));
        let mut second = item(2, "Picture");
        second.icon = Some(later.clone());
        let items = vec![PlatformMenuEntry::Item(first), PlatformMenuEntry::Item(second)];
        assert!(menu.show(request(items, Rc::default(), Rc::default())));
        assert!(state.calls.borrow().contains(&"icon 1 32x32 true".to_string()));

        // Drawn after the menu closed: not set.
        menu.hide();
        let done = later.later.borrow_mut().take().unwrap();
        done(None);
        assert!(!state.calls.borrow().iter().any(|call| call.starts_with("icon 2")));
    }

    #[test]
    fn a_menu_without_items_or_a_window_is_not_shown() {
        let (menu, state) = menu(false);
        assert!(!menu.show(request(vec![PlatformMenuEntry::Separator], Rc::default(), Rc::default())));
        assert!(state.calls.borrow().is_empty());

        state.refuse.set(true);
        let closed = Rc::new(Cell::new(0));
        assert!(!menu.show(request(vec![PlatformMenuEntry::Item(item(1, "A"))], Rc::default(), closed.clone())));
        assert!(!menu.is_open());
        assert_eq!(closed.get(), 0);
    }

    #[test]
    fn keys_map_to_the_characters_and_codes_of_android() {
        assert_eq!(shortcut_char(Key::A), Some('a'));
        assert_eq!(shortcut_char(Key::Z), Some('z'));
        assert_eq!(shortcut_char(Key::D0), Some('0'));
        assert_eq!(shortcut_char(Key::D9), Some('9'));
        assert_eq!(shortcut_char(Key::OemPlus), Some('='));
        assert_eq!(shortcut_char(Key::F1), None);

        assert_eq!(android_key_code(Key::A), Some(29));
        assert_eq!(android_key_code(Key::Z), Some(54));
        assert_eq!(android_key_code(Key::D0), Some(7));
        assert_eq!(android_key_code(Key::D9), Some(16));
        assert_eq!(android_key_code(Key::F1), Some(131));
        assert_eq!(android_key_code(Key::F12), Some(142));
        assert_eq!(android_key_code(Key::Delete), Some(112));
        assert_eq!(android_key_code(Key::Back), Some(67));
        assert_eq!(android_key_code(Key::None), None);

        assert_eq!(meta_state(KeyModifiers::CONTROL | KeyModifiers::SHIFT), 0x1001);
        assert_eq!(meta_state(KeyModifiers::ALT | KeyModifiers::META), 0x10002);
        assert_eq!(meta_state(KeyModifiers::NONE), 0);
    }

    #[test]
    fn a_shortcut_is_a_line_of_the_code_the_meta_state_and_the_label() {
        let shortcut =
            KeyboardShortcut::new("Save\tall".to_string(), KeyGesture::new(Key::S, KeyModifiers::CONTROL)).unwrap();
        assert_eq!(shortcut.encode(), "47\t4096\tSave all");
        assert_eq!(KeyboardShortcut::new("Nothing".to_string(), KeyGesture::from_key(Key::None)), None);
    }

    #[test]
    fn the_results_of_the_java_side_are_read() {
        assert_eq!(MenuResult::from_callback(1, 7), Some(MenuResult::Invoked(7)));
        assert_eq!(MenuResult::from_callback(1, -1), None);
        assert_eq!(MenuResult::from_callback(2, 0), Some(MenuResult::Closed));
        assert_eq!(MenuResult::from_callback(3, 0), None);
    }
}
