//! UI-agnostic native OS menu model and exporter contracts.
//!
//! Platform backends (D-Bus AppMenu/StatusNotifier, macOS NSMenu, iOS UIMenu,
//! Win32 managed fallback) consume [`INativeMenuModel`] and
//! [`INativeMenuItemModel`] without depending on `ferroui-controls`.

use crate::input::KeyGesture;
use ferroui_geometry::PixelSize;
use ferroui_platform_core::utilities::HandlerList;
use ferroui_platform_core::{Disposable, IDisposable};
use ferroui_rendering_contracts::media::imaging::Bitmap;
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// Defines how a menu item can be toggled.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
#[repr(i32)]
pub enum MenuItemToggleType {
    /// The item is not toggleable.
    #[default]
    None = 0,
    /// The item toggles independently like a check box.
    CheckBox = 1,
    /// The item toggles exclusively within a group like a radio button.
    Radio = 2,
}

/// Alias matching native menu terminology.
pub type NativeMenuItemToggleType = MenuItemToggleType;

/// UI-agnostic read/event model of a native OS menu.
pub trait INativeMenuModel: Any {
    /// Stable identity of this menu for platform exporter maps (e.g. D-Bus IDs).
    fn id(&self) -> usize;

    /// Snapshot of the menu's items in display order.
    fn items(&self) -> Vec<Rc<dyn INativeMenuItemModel>>;

    /// Subscribes to changes in the item list (add/remove/reorder/reset).
    fn subscribe_items_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable>;

    /// Notifies the menu model that the platform is about to query or display it.
    fn raise_needs_update(&self);

    /// Notifies the menu model that the platform menu is opening.
    fn raise_opening(&self);

    /// Notifies the menu model that the platform menu has closed.
    fn raise_closed(&self);

    /// Whether this menu is marked as the macOS Services submenu.
    fn is_services_submenu(&self) -> bool {
        false
    }

    /// Recovers the concrete menu model implementation, if needed by an adapter.
    fn as_any(&self) -> &dyn Any;
}

/// Removes the first single `_` access-key mnemonic marker and unescapes `__` to `_`.
pub fn remove_access_key_marker(text: Option<&str>) -> Option<String> {
    let text = text?;
    let mut out = text.to_owned();
    if !out.is_empty() {
        let bytes = out.as_bytes();
        let mut i = 0;
        let mut marker_index = None;
        while i < bytes.len() {
            if bytes[i] == b'_' {
                if i + 1 < bytes.len() && bytes[i + 1] == b'_' {
                    i += 2;
                    continue;
                }
                marker_index = Some(i);
                break;
            }
            i += 1;
        }
        if let Some(index) = marker_index {
            if index < out.len() - 1 {
                out.remove(index);
            }
        }
        out = out.replace("__", "_");
    }
    Some(out)
}

/// UI-agnostic read/event model of a single native OS menu item (or separator).
pub trait INativeMenuItemModel: Any {
    /// Stable identity of this menu item for platform exporter maps.
    fn id(&self) -> usize;

    /// Whether this item is a visual separator.
    fn is_separator(&self) -> bool;

    /// The display label of the item.
    fn header(&self) -> Option<String>;

    /// Optional tooltip shown for the item (used on macOS NSMenu / Dock jump lists).
    fn tool_tip(&self) -> Option<String> {
        None
    }

    /// Optional bitmap icon of the item.
    fn icon_bitmap(&self) -> Option<Rc<Bitmap>> {
        None
    }

    /// Optional PNG-encoded icon bytes (for backends such as D-Bus / AppKit).
    fn icon_png(&self) -> Option<Vec<u8>> {
        use ferroui_rendering_contracts::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
        self.icon_bitmap().and_then(|bmp| {
            let mut buf = Vec::new();
            bmp.save(&mut buf, &BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default()))
                .ok()?;
            Some(buf)
        })
    }

    /// Optional pixel dimensions of the item's icon.
    fn icon_size(&self) -> Option<PixelSize> {
        self.icon_bitmap().map(|bmp| bmp.pixel_size())
    }

    /// Optional keyboard shortcut gesture displayed alongside the item.
    fn gesture(&self) -> Option<KeyGesture>;

    /// Whether the item can currently be invoked.
    fn is_enabled(&self) -> bool;

    /// Whether the item is visible.
    fn is_visible(&self) -> bool;

    /// Whether the item is currently checked.
    fn is_checked(&self) -> bool;

    /// The toggle style of the item.
    fn toggle_type(&self) -> MenuItemToggleType;

    /// Whether the item has an attached click/command handler.
    fn has_click_handler(&self) -> bool;

    /// Optional submenu owned by this item.
    fn submenu(&self) -> Option<Rc<dyn INativeMenuModel>>;

    /// Invokes the item as activated by the user.
    fn raise_clicked(&self);

    /// Subscribes to changes in the item's properties (header, enabled, checked, submenu, etc.).
    fn subscribe_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable>;

    /// Recovers the concrete item model implementation, if needed by an adapter.
    fn as_any(&self) -> &dyn Any;
}

/// Exports a [`INativeMenuModel`] as the native menu of the platform.
pub trait INativeMenuExporter {
    /// Sets the menu to export; `None` removes the exported menu.
    fn set_native_menu(&self, menu: Option<Rc<dyn INativeMenuModel>>);
}

/// Exports the native menu of a top-level window.
pub trait ITopLevelNativeMenuExporter: INativeMenuExporter {
    /// Whether the menu is currently exported to the platform.
    fn is_native_menu_exported(&self) -> bool;

    /// Raised when [`is_native_menu_exported`](Self::is_native_menu_exported) changes.
    ///
    /// Disposing the returned value removes the handler.
    fn on_is_native_menu_exported_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable>;
}

/// Standalone concrete menu model for applications using `ferroui-window`
/// without `ferroui-controls`.
pub struct NativeMenuModel {
    items: RefCell<Vec<Rc<dyn INativeMenuItemModel>>>,
    items_changed: Rc<HandlerList<dyn Fn()>>,
    needs_update: Rc<HandlerList<dyn Fn()>>,
    opening: Rc<HandlerList<dyn Fn()>>,
    closed: Rc<HandlerList<dyn Fn()>>,
    is_services_submenu: Cell<bool>,
}

impl Default for NativeMenuModel {
    fn default() -> Self {
        Self::new()
    }
}

impl NativeMenuModel {
    pub fn new() -> Self {
        Self {
            items: RefCell::new(Vec::new()),
            items_changed: Rc::new(HandlerList::new()),
            needs_update: Rc::new(HandlerList::new()),
            opening: Rc::new(HandlerList::new()),
            closed: Rc::new(HandlerList::new()),
            is_services_submenu: Cell::new(false),
        }
    }

    pub fn set_is_services_submenu(&self, value: bool) {
        self.is_services_submenu.set(value);
    }

    pub fn add_item(&self, item: Rc<dyn INativeMenuItemModel>) {
        self.items.borrow_mut().push(item);
        for (_, h) in self.items_changed.snapshot().iter() {
            h();
        }
    }

    pub fn clear(&self) {
        self.items.borrow_mut().clear();
        for (_, h) in self.items_changed.snapshot().iter() {
            h();
        }
    }

    pub fn on_needs_update(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.needs_update.add(handler);
        let list = self.needs_update.clone();
        Disposable::create(move || {
            list.remove(token);
        })
    }

    pub fn on_opening(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.opening.add(handler);
        let list = self.opening.clone();
        Disposable::create(move || {
            list.remove(token);
        })
    }

    pub fn on_closed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.closed.add(handler);
        let list = self.closed.clone();
        Disposable::create(move || {
            list.remove(token);
        })
    }
}

impl INativeMenuModel for NativeMenuModel {
    fn id(&self) -> usize {
        self as *const Self as usize
    }

    fn items(&self) -> Vec<Rc<dyn INativeMenuItemModel>> {
        self.items.borrow().clone()
    }

    fn subscribe_items_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.items_changed.add(handler);
        let list = self.items_changed.clone();
        Disposable::create(move || {
            list.remove(token);
        })
    }

    fn raise_needs_update(&self) {
        for (_, h) in self.needs_update.snapshot().iter() {
            h();
        }
    }

    fn raise_opening(&self) {
        for (_, h) in self.opening.snapshot().iter() {
            h();
        }
    }

    fn raise_closed(&self) {
        for (_, h) in self.closed.snapshot().iter() {
            h();
        }
    }

    fn is_services_submenu(&self) -> bool {
        self.is_services_submenu.get()
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// Standalone concrete menu item model for applications using `ferroui-window`
/// without `ferroui-controls`.
pub struct NativeMenuItemModel {
    is_separator: bool,
    header: RefCell<Option<String>>,
    tool_tip: RefCell<Option<String>>,
    icon: RefCell<Option<Rc<Bitmap>>>,
    gesture: Cell<Option<KeyGesture>>,
    is_enabled: Cell<bool>,
    is_visible: Cell<bool>,
    is_checked: Cell<bool>,
    toggle_type: Cell<MenuItemToggleType>,
    submenu: RefCell<Option<Rc<dyn INativeMenuModel>>>,
    on_click: RefCell<Option<Rc<dyn Fn()>>>,
    changed: Rc<HandlerList<dyn Fn()>>,
}

impl NativeMenuItemModel {
    pub fn new(header: impl Into<String>) -> Self {
        Self {
            is_separator: false,
            header: RefCell::new(Some(header.into())),
            tool_tip: RefCell::new(None),
            icon: RefCell::new(None),
            gesture: Cell::new(None),
            is_enabled: Cell::new(true),
            is_visible: Cell::new(true),
            is_checked: Cell::new(false),
            toggle_type: Cell::new(MenuItemToggleType::None),
            submenu: RefCell::new(None),
            on_click: RefCell::new(None),
            changed: Rc::new(HandlerList::new()),
        }
    }

    pub fn separator() -> Self {
        Self {
            is_separator: true,
            header: RefCell::new(Some("-".to_owned())),
            tool_tip: RefCell::new(None),
            icon: RefCell::new(None),
            gesture: Cell::new(None),
            is_enabled: Cell::new(true),
            is_visible: Cell::new(true),
            is_checked: Cell::new(false),
            toggle_type: Cell::new(MenuItemToggleType::None),
            submenu: RefCell::new(None),
            on_click: RefCell::new(None),
            changed: Rc::new(HandlerList::new()),
        }
    }

    fn notify_changed(&self) {
        for (_, h) in self.changed.snapshot().iter() {
            h();
        }
    }

    pub fn set_header(&self, header: Option<String>) {
        *self.header.borrow_mut() = header;
        self.notify_changed();
    }

    pub fn set_tool_tip(&self, tool_tip: Option<String>) {
        *self.tool_tip.borrow_mut() = tool_tip;
        self.notify_changed();
    }

    pub fn set_icon(&self, icon: Option<Rc<Bitmap>>) {
        *self.icon.borrow_mut() = icon;
        self.notify_changed();
    }

    pub fn set_gesture(&self, gesture: Option<KeyGesture>) {
        self.gesture.set(gesture);
        self.notify_changed();
    }

    pub fn set_is_enabled(&self, enabled: bool) {
        self.is_enabled.set(enabled);
        self.notify_changed();
    }

    pub fn set_is_visible(&self, visible: bool) {
        self.is_visible.set(visible);
        self.notify_changed();
    }

    pub fn set_is_checked(&self, checked: bool) {
        self.is_checked.set(checked);
        self.notify_changed();
    }

    pub fn set_toggle_type(&self, toggle_type: MenuItemToggleType) {
        self.toggle_type.set(toggle_type);
        self.notify_changed();
    }

    pub fn set_submenu(&self, submenu: Option<Rc<dyn INativeMenuModel>>) {
        *self.submenu.borrow_mut() = submenu;
        self.notify_changed();
    }

    pub fn set_on_click(&self, handler: Option<Rc<dyn Fn()>>) {
        *self.on_click.borrow_mut() = handler;
        self.notify_changed();
    }
}

impl INativeMenuItemModel for NativeMenuItemModel {
    fn id(&self) -> usize {
        self as *const Self as usize
    }

    fn is_separator(&self) -> bool {
        self.is_separator
    }

    fn header(&self) -> Option<String> {
        self.header.borrow().clone()
    }

    fn tool_tip(&self) -> Option<String> {
        self.tool_tip.borrow().clone()
    }

    fn icon_bitmap(&self) -> Option<Rc<Bitmap>> {
        self.icon.borrow().clone()
    }

    fn gesture(&self) -> Option<KeyGesture> {
        self.gesture.get()
    }

    fn is_enabled(&self) -> bool {
        self.is_enabled.get()
    }

    fn is_visible(&self) -> bool {
        self.is_visible.get()
    }

    fn is_checked(&self) -> bool {
        self.is_checked.get()
    }

    fn toggle_type(&self) -> MenuItemToggleType {
        self.toggle_type.get()
    }

    fn has_click_handler(&self) -> bool {
        self.on_click.borrow().is_some()
    }

    fn submenu(&self) -> Option<Rc<dyn INativeMenuModel>> {
        self.submenu.borrow().clone()
    }

    fn raise_clicked(&self) {
        if let Some(handler) = self.on_click.borrow().clone() {
            handler();
        }
    }

    fn subscribe_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
        let token = self.changed.add(handler);
        let list = self.changed.clone();
        Disposable::create(move || {
            list.remove(token);
        })
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}
