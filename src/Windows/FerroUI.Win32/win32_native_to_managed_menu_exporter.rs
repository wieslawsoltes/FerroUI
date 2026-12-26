//! Port of `Win32NativeToManagedMenuExporter.cs`: Windows has no native
//! menu to export a menu to, so the exporter keeps the menu it is given,
//! and what shows it (the tray icon) builds a managed menu from it.

use ferroui_windowing_contracts::menu::{INativeMenuExporter, INativeMenuModel};
use std::cell::RefCell;
use std::rc::Rc;

#[derive(Default)]
pub(crate) struct Win32NativeToManagedMenuExporter {
    native_menu: RefCell<Option<Rc<dyn INativeMenuModel>>>,
}

impl Win32NativeToManagedMenuExporter {
    pub(crate) fn new() -> Self {
        Self::default()
    }

    pub(crate) fn get_native_menu(&self) -> Option<Rc<dyn INativeMenuModel>> {
        self.native_menu.borrow().clone()
    }
}

impl INativeMenuExporter for Win32NativeToManagedMenuExporter {
    fn set_native_menu(&self, native_menu: Option<Rc<dyn INativeMenuModel>>) {
        *self.native_menu.borrow_mut() = native_menu;
    }
}
