//! The native menu item that mirrors an [`INativeMenuItemModel`].

use crate::ferro_native_menu_exporter::FerroNativeMenuExporter;
use crate::frn_menu::{native_title, FrnMenu, IMenuFactory};
use crate::frn_string::to_c_string;
use crate::helpers::ComResultExt;
use crate::interop::*;
use crate::menu_action_callback::MenuActionCallback;
use crate::predicate_callback::PredicateCallback;
use ferroui_microcom::ComPtr;
use ferroui_platform_core::IDisposable;
use ferroui_windowing_contracts::input::KeyGesture;
use ferroui_windowing_contracts::menu::{INativeMenuItemModel, MenuItemToggleType};
use std::cell::RefCell;
use std::ffi::c_void;
use std::rc::{Rc, Weak};

/// The native key and modifiers of a gesture; no gesture is "no key".
pub(crate) fn to_native_gesture(gesture: Option<&KeyGesture>) -> (FrnKey, FrnInputModifiers) {
    match gesture {
        None => (FrnKey::FrnKeyNone, FrnInputModifiers::FrnInputModifiersNone),
        Some(gesture) => (FrnKey(gesture.key().value()), FrnInputModifiers(gesture.key_modifiers().bits())),
    }
}

pub(crate) fn to_native_toggle_type(toggle_type: MenuItemToggleType) -> FrnMenuItemToggleType {
    FrnMenuItemToggleType(toggle_type as i32)
}

/// Whether native code may activate `item`: it has something to run (a
/// command or click handlers) and is enabled.
pub(crate) fn can_activate(item: Option<&dyn INativeMenuItemModel>) -> bool {
    match item {
        Some(item) if !item.is_separator() && item.has_click_handler() => item.is_enabled(),
        _ => false,
    }
}

/// A native menu item and the [`INativeMenuItemModel`] it mirrors.
pub(crate) struct FrnMenuItem {
    weak_self: Weak<FrnMenuItem>,
    native: ComPtr<IFrnMenuItem>,
    sub_menu: RefCell<Option<Rc<FrnMenu>>>,
    changed_subscription: RefCell<Option<Rc<dyn IDisposable>>>,
    /// The callbacks of the current action; kept alive until replaced.
    current_action: RefCell<Option<(ComPtr<IFrnPredicateCallback>, ComPtr<IFrnActionCallback>)>>,
    managed_menu_item: Rc<dyn INativeMenuItemModel>,
}

impl FrnMenuItem {
    pub(crate) fn new(
        native: ComPtr<IFrnMenuItem>,
        managed_menu_item: Rc<dyn INativeMenuItemModel>,
    ) -> Rc<FrnMenuItem> {
        Rc::new_cyclic(|weak_self| FrnMenuItem {
            weak_self: weak_self.clone(),
            native,
            sub_menu: RefCell::new(None),
            changed_subscription: RefCell::new(None),
            current_action: RefCell::new(None),
            managed_menu_item,
        })
    }

    pub(crate) fn native(&self) -> &ComPtr<IFrnMenuItem> {
        &self.native
    }

    pub(crate) fn managed_menu_item(&self) -> &Rc<dyn INativeMenuItemModel> {
        &self.managed_menu_item
    }

    fn update_title(&self, title: Option<&str>) {
        self.native.set_title(Some(&to_c_string(&native_title(title)))).check();
    }

    fn update_tool_tip(&self, tool_tip: Option<&str>) {
        self.native.set_tool_tip(Some(&to_c_string(tool_tip.unwrap_or("")))).check();
    }

    fn update_is_visible(&self, is_visible: bool) {
        self.native.set_is_visible(is_visible).check();
    }

    fn update_is_checked(&self, is_checked: bool) {
        self.native.set_is_checked(is_checked).check();
    }

    fn update_toggle_type(&self, toggle_type: MenuItemToggleType) {
        self.native.set_toggle_type(to_native_toggle_type(toggle_type)).check();
    }

    fn update_icon(&self, icon_png: Option<Vec<u8>>) {
        // An icon that cannot be encoded is no icon: a panic here would end a host that sets the
        // icon through the C ABI.
        let mut image_data = icon_png.unwrap_or_default();
        let (data, length) = if !image_data.is_empty() {
            (image_data.as_mut_ptr() as *mut c_void, image_data.len())
        } else {
            (std::ptr::null_mut(), 0)
        };

        // SAFETY: the native side copies the image data during the call; a null pointer with a
        // zero length clears the icon.
        unsafe { self.native.set_icon(data, length) }.check();
    }

    fn update_gesture(&self, gesture: Option<&KeyGesture>) {
        let (key, modifiers) = to_native_gesture(gesture);
        self.native.set_gesture(key, modifiers).check();
    }

    fn update_action(&self) {
        let predicate_item = self.managed_menu_item.clone();
        let action = IFrnPredicateCallback::from_impl(PredicateCallback::new(move || {
            can_activate(Some(&*predicate_item))
        }));

        let click_item = self.managed_menu_item.clone();
        let callback = IFrnActionCallback::from_impl(MenuActionCallback::new(move || {
            click_item.raise_clicked();
        }));

        self.native.set_action(Some(&action), Some(&callback)).check();

        // The previous callbacks are released once native code has the new ones.
        let previous = self.current_action.replace(Some((action, callback)));
        drop(previous);
    }

    fn sync_properties(&self) {
        if self.managed_menu_item.is_separator() {
            return;
        }
        self.update_title(self.managed_menu_item.header().as_deref());
        self.update_tool_tip(self.managed_menu_item.tool_tip().as_deref());
        self.update_gesture(self.managed_menu_item.gesture().as_ref());
        self.update_action();
        self.update_toggle_type(self.managed_menu_item.toggle_type());
        self.update_icon(self.managed_menu_item.icon_png());
        self.update_is_checked(self.managed_menu_item.is_checked());
        self.update_is_visible(self.managed_menu_item.is_visible());
    }

    pub(crate) fn initialize(&self) {
        if self.managed_menu_item.is_separator() {
            return;
        }

        self.sync_properties();

        let this = self.weak_self.clone();
        let sub = self.managed_menu_item.subscribe_changed(Rc::new(move || {
            if let Some(this) = this.upgrade() {
                this.sync_properties();
            }
        }));
        *self.changed_subscription.borrow_mut() = Some(sub);
    }

    pub(crate) fn deinitialize(&self) {
        let sub_menu = self.sub_menu.borrow_mut().take();
        if let Some(sub_menu) = sub_menu {
            self.native.set_sub_menu(None).check();
            sub_menu.deinitialise();
        }

        if let Some(sub) = self.changed_subscription.borrow_mut().take() {
            sub.dispose();
        }
        let current_action = self.current_action.borrow_mut().take();
        drop(current_action);
    }

    /// Creates, updates, replaces or removes the native submenu to match the
    /// submenu of `item`: a menu that replaced the submenu gets a native menu of
    /// its own, and the native menu of the previous one is detached from it.
    pub(crate) fn update(
        &self,
        exporter: &Rc<FerroNativeMenuExporter>,
        factory: &dyn IMenuFactory,
        item: &Rc<dyn INativeMenuItemModel>,
    ) {
        debug_assert!(
            self.managed_menu_item.id() == item.id(),
            "the item being updated is not the mirrored item"
        );
        if self.managed_menu_item.id() != item.id() {
            return;
        }

        match item.submenu() {
            Some(menu) => {
                let current = self.sub_menu.borrow().clone();
                let sub_menu = match current {
                    Some(sub_menu) if sub_menu.mirrors(&menu) => sub_menu,
                    stale => {
                        if let Some(stale) = stale {
                            stale.deinitialise();
                        }

                        let sub_menu = FrnMenu::create(factory);

                        if menu.is_services_submenu() {
                            factory.set_services_menu(sub_menu.native());
                        }

                        sub_menu.initialize(exporter, &menu, item.header().as_deref());

                        self.native.set_sub_menu(Some(sub_menu.native())).check();
                        *self.sub_menu.borrow_mut() = Some(sub_menu.clone());
                        sub_menu
                    }
                };

                sub_menu.update(factory, &menu);
            }
            None => {
                let sub_menu = self.sub_menu.borrow_mut().take();
                if let Some(sub_menu) = sub_menu {
                    sub_menu.deinitialise();
                }
                self.native.set_sub_menu(None).check();
            }
        }
    }
}
