//! The menus of `MenuFlyout` and `ContextMenu` as `NSMenu`s (#1858, docs/porting/
//! native-os-integration.md, section 3.8): the model of the request (items, separators and
//! sub-menus, with their key equivalents, check and radio states and icons) built in the native
//! menu of the top level (`IFrnPlatformMenu`, FrnPlatformMenu.mm) and shown over its view, at the
//! point of a pointer or below the rectangle of the target. The opening and the key equivalents
//! are shared with the text menu and the application menu (FrnMenuPresenter.mm). The icons are
//! drawn by the framework on the GPU when the menu asks for them; the menu opens once they are
//! there.

use crate::frn_menu_item::to_native_gesture;
use crate::frn_string::to_c_string;
use crate::helpers::to_frn_rect;
use crate::interop::*;
use ferroui_windowing_contracts::platform::{
    IPlatformMenuIcon, IPlatformMenuImpl, PlatformMenuEntry, PlatformMenuImage, PlatformMenuItem,
    PlatformMenuRequest, PlatformMenuToggleType,
};
use ferroui_geometry::{Rect, Size};
use ferroui_microcom::ComPtr;
use std::cell::{Cell, RefCell};
use std::ffi::c_void;
use std::rc::{Rc, Weak};

/// The parent of an entry of the menu itself.
pub(crate) const ROOT: i32 = -1;

/// An entry of the native model, in the order it is added.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum NativeEntry {
    Item { parent: i32, id: i32, title: String, flags: i32, key: i32, modifiers: i32 },
    Separator { parent: i32 },
}

/// The state of an item as the native menu reads it.
pub(crate) fn item_flags(item: &PlatformMenuItem) -> i32 {
    let mut flags = FrnPlatformMenuItemFlags::FrnPlatformMenuItemFlagsNone.0;
    if item.is_enabled {
        flags |= FrnPlatformMenuItemFlags::FrnPlatformMenuItemFlagsEnabled.0;
    }
    match item.toggle_type {
        PlatformMenuToggleType::None => {}
        PlatformMenuToggleType::CheckBox => flags |= FrnPlatformMenuItemFlags::FrnPlatformMenuItemFlagsCheckBox.0,
        PlatformMenuToggleType::Radio => flags |= FrnPlatformMenuItemFlags::FrnPlatformMenuItemFlagsRadio.0,
    }
    if item.is_checked && item.toggle_type != PlatformMenuToggleType::None {
        flags |= FrnPlatformMenuItemFlags::FrnPlatformMenuItemFlagsChecked.0;
    }
    flags
}

/// The native model of `entries` under `parent`, depth first: an item before the entries of its
/// sub-menu. A separator at the start or the end of a menu, or after another, is left out, as
/// AppKit's menus have none there. Ids that do not fit the native model are left out.
pub(crate) fn native_entries(entries: &[PlatformMenuEntry], parent: i32, out: &mut Vec<NativeEntry>) {
    let mut pending_separator = false;
    let mut has_item = false;
    for entry in entries {
        match entry {
            PlatformMenuEntry::Separator => pending_separator = has_item,
            PlatformMenuEntry::Item(item) => {
                let Ok(id) = i32::try_from(item.id) else { continue };
                if pending_separator {
                    out.push(NativeEntry::Separator { parent });
                    pending_separator = false;
                }
                let (key, modifiers) = to_native_gesture(item.keyboard_accelerator.as_ref());
                out.push(NativeEntry::Item {
                    parent,
                    id,
                    title: item.text.clone(),
                    flags: item_flags(item),
                    key: key.0,
                    modifiers: modifiers.0,
                });
                has_item = true;
                native_entries(&item.items, id, out);
            }
        }
    }
}

/// The icons of `entries` and of their sub-menus, with the ids of their items.
fn icons(entries: &[PlatformMenuEntry], out: &mut Vec<(i32, Rc<dyn IPlatformMenuIcon>)>) {
    for entry in entries {
        if let PlatformMenuEntry::Item(item) = entry {
            if let (Some(icon), Ok(id)) = (&item.icon, i32::try_from(item.id)) {
                out.push((id, icon.clone()));
            }
            icons(&item.items, out);
        }
    }
}

/// What the platform menu asks of the native top level.
pub(crate) trait INativePlatformMenu {
    /// Starts a new model, dropping the menu about to open or open; `false` without a window.
    fn begin(&self) -> bool;
    fn add(&self, entry: &NativeEntry) -> bool;
    fn set_image(&self, id: i32, image: &PlatformMenuImage, size: Size, is_template: bool) -> bool;
    /// Opens the model on the next turn of the run loop, for the menu of `generation`.
    fn show(&self, anchor: Rect, generation: u64) -> bool;
    /// Closes the menu without its `Closed`.
    fn hide(&self);
    /// The physical pixels per device-independent pixel of the top level, for the icons.
    fn scaling(&self) -> f64;
}

/// The menus of the platform of a macOS top level.
pub(crate) struct MacPlatformMenu {
    native: Box<dyn INativePlatformMenu>,
    weak_self: Weak<MacPlatformMenu>,
    /// The request of the menu about to open or open.
    request: RefCell<Option<PlatformMenuRequest>>,
    /// The number of the last menu: the events of an older one are dropped.
    generation: Cell<u64>,
    /// The icons the menu of the current generation still waits for, and whether they are being
    /// asked for (an icon can answer at once).
    pending_icons: Cell<usize>,
    requesting_icons: Cell<bool>,
    /// What runs the items of the last menu: an item chosen in it is reported after it closed.
    invoked: RefCell<Option<Rc<dyn Fn(u32)>>>,
}

impl MacPlatformMenu {
    pub(crate) fn new(native: impl FnOnce(Weak<MacPlatformMenu>) -> Box<dyn INativePlatformMenu>) -> Rc<Self> {
        Rc::new_cyclic(|weak_self| Self {
            native: native(weak_self.clone()),
            weak_self: weak_self.clone(),
            request: RefCell::new(None),
            generation: Cell::new(0),
            pending_icons: Cell::new(0),
            requesting_icons: Cell::new(false),
            invoked: RefCell::new(None),
        })
    }

    /// The menus over the native menu of a top level.
    pub(crate) fn for_native(native: ComPtr<IFrnPlatformMenu>, top_level: ComPtr<IFrnTopLevel>) -> Rc<Self> {
        Self::new(|menu| Box::new(NativePlatformMenu { native, top_level, menu }))
    }

    /// The native menu of `generation` closed.
    pub(crate) fn closed(&self, generation: u64) {
        if generation != self.generation.get() {
            return;
        }
        let request = self.request.borrow_mut().take();
        if let Some(request) = request {
            (request.closed)();
        }
    }

    /// The item `id` of the native menu of `generation` was chosen.
    pub(crate) fn item_invoked(&self, generation: u64, id: i32) {
        if generation != self.generation.get() {
            return;
        }
        let Ok(id) = u32::try_from(id) else { return };
        let invoked = self.invoked.borrow().clone();
        if let Some(invoked) = invoked {
            invoked(id);
        }
    }

    /// An icon of the menu of `generation` was drawn (or could not be).
    fn icon_ready(&self, generation: u64, id: i32, image: Option<Rc<PlatformMenuImage>>, size: Size, is_template: bool) {
        if generation != self.generation.get() || self.request.borrow().is_none() {
            return;
        }
        if let Some(image) = image {
            self.native.set_image(id, &image, size, is_template);
        }
        let pending = self.pending_icons.get().saturating_sub(1);
        self.pending_icons.set(pending);
        if pending == 0 && !self.requesting_icons.get() {
            self.open(generation);
        }
    }

    /// Opens the built menu of `generation`; a menu that cannot open now is closed.
    fn open(&self, generation: u64) {
        let anchor = match self.request.borrow().as_ref() {
            Some(request) => request.anchor,
            None => return,
        };
        if !self.native.show(anchor, generation) {
            self.closed(generation);
        }
    }
}

impl IPlatformMenuImpl for MacPlatformMenu {
    fn show(&self, request: PlatformMenuRequest) -> bool {
        let mut entries = Vec::new();
        native_entries(&request.items, ROOT, &mut entries);
        if entries.is_empty() {
            return false;
        }
        // A new request replaces the open one: the old one is told it closed, and the events of
        // its native menu are dropped.
        let previous = self.request.borrow_mut().take();
        if let Some(previous) = previous {
            self.native.hide();
            (previous.closed)();
        }
        let generation = self.generation.get() + 1;
        self.generation.set(generation);
        *self.invoked.borrow_mut() = None;
        if !self.native.begin() || !entries.iter().all(|entry| self.native.add(entry)) {
            return false;
        }

        let mut item_icons = Vec::new();
        icons(&request.items, &mut item_icons);
        let anchor = request.anchor;
        *self.invoked.borrow_mut() = Some(request.invoked.clone());
        *self.request.borrow_mut() = Some(request);
        if item_icons.is_empty() {
            if self.native.show(anchor, generation) {
                return true;
            }
            self.request.borrow_mut().take();
            *self.invoked.borrow_mut() = None;
            return false;
        }

        // The menu opens once its icons are drawn (at once for icons drawn before).
        let scale = self.native.scaling();
        self.pending_icons.set(item_icons.len());
        self.requesting_icons.set(true);
        for (id, icon) in item_icons {
            let menu = self.weak_self.clone();
            let size = icon.size();
            let is_template = icon.is_template();
            icon.request_image(
                scale,
                Box::new(move |image| {
                    if let Some(menu) = menu.upgrade() {
                        menu.icon_ready(generation, id, image, size, is_template);
                    }
                }),
            );
        }
        self.requesting_icons.set(false);
        if self.pending_icons.get() == 0 && self.generation.get() == generation {
            self.open(generation);
        }
        // Shown unless it could not open at once.
        self.generation.get() == generation && self.request.borrow().is_some()
    }

    fn hide(&self) {
        let request = self.request.borrow_mut().take();
        if let Some(request) = request {
            // The events of the native menu, and the icons still drawn, are dropped.
            self.generation.set(self.generation.get() + 1);
            *self.invoked.borrow_mut() = None;
            self.native.hide();
            (request.closed)();
        }
    }

    fn is_open(&self) -> bool {
        self.request.borrow().is_some()
    }
}

/// The native menu of a top level (`IFrnPlatformMenu`).
struct NativePlatformMenu {
    native: ComPtr<IFrnPlatformMenu>,
    top_level: ComPtr<IFrnTopLevel>,
    menu: Weak<MacPlatformMenu>,
}

impl INativePlatformMenu for NativePlatformMenu {
    fn begin(&self) -> bool {
        self.native.begin_platform_menu().is_ok()
    }

    fn add(&self, entry: &NativeEntry) -> bool {
        match entry {
            NativeEntry::Item { parent, id, title, flags, key, modifiers } => {
                let title = to_c_string(title);
                self.native
                    .add_platform_menu_item(
                        *parent,
                        *id,
                        Some(title.as_c_str()),
                        *flags,
                        FrnKey(*key),
                        FrnInputModifiers(*modifiers),
                    )
                    .is_ok()
            }
            NativeEntry::Separator { parent } => self.native.add_platform_menu_separator(*parent).is_ok(),
        }
    }

    fn set_image(&self, id: i32, image: &PlatformMenuImage, size: Size, is_template: bool) -> bool {
        let (Ok(width), Ok(height), Ok(length)) = (
            i32::try_from(image.pixel_size.width),
            i32::try_from(image.pixel_size.height),
            i32::try_from(image.pixels.len()),
        ) else {
            return false;
        };
        // SAFETY: the native side copies the pixels during the call and only reads them.
        unsafe {
            self.native.set_platform_menu_item_image(
                id,
                width,
                height,
                size.width,
                size.height,
                is_template,
                image.pixels.as_ptr() as *mut c_void,
                length,
            )
        }
        .is_ok()
    }

    fn show(&self, anchor: Rect, generation: u64) -> bool {
        let events = IFrnPlatformMenuEvents::from_impl(PlatformMenuEvents { menu: self.menu.clone(), generation });
        self.native.show_platform_menu(to_frn_rect(anchor), Some(&events)).is_ok()
    }

    fn hide(&self) {
        self.native.hide_platform_menu();
    }

    fn scaling(&self) -> f64 {
        match self.top_level.get_scaling() {
            Ok(scaling) if scaling > 0.0 => scaling,
            _ => 1.0,
        }
    }
}

/// Receives the events of one native menu.
struct PlatformMenuEvents {
    menu: Weak<MacPlatformMenu>,
    generation: u64,
}

impl IFrnPlatformMenuEventsImpl for PlatformMenuEvents {
    fn closed(&self) {
        crate::callback_base::guard((), || {
            if let Some(menu) = self.menu.upgrade() {
                menu.closed(self.generation);
            }
        })
    }

    fn item_invoked(&self, id: i32) {
        crate::callback_base::guard((), || {
            if let Some(menu) = self.menu.upgrade() {
                menu.item_invoked(self.generation, id);
            }
        })
    }
}

#[cfg(test)]
#[path = "mac_os_platform_menu_tests.rs"]
mod tests;
