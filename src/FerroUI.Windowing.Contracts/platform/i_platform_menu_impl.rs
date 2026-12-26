//! The menus of the platform for the menus of the framework: `NSMenu` on macOS, the context menu
//! interaction and menus of iOS and iPadOS, `PopupMenu` on Android (docs/porting/
//! native-os-integration.md, #1857). An optional feature of the platform implementation of a top
//! level; a platform without it keeps the menus the framework draws.

use crate::input::KeyGesture;
use ferroui_geometry::{PixelSize, Rect};
use std::rc::Rc;

/// How a menu was asked for.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlatformMenuKind {
    /// By a pointer's secondary button, a click, the menu key, Shift+F10 or the application: a
    /// menu at the anchor's point or below its rectangle.
    #[default]
    Pointer,
    /// By touch (a long press): the platform's touch menu beside the anchor (on iOS short, without
    /// keyboard shortcuts).
    Touch,
}

/// How a menu item toggles; `MenuItem.ToggleType` of the framework.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum PlatformMenuToggleType {
    #[default]
    None,
    /// A check mark that the item turns on and off.
    CheckBox,
    /// A mark that one item of a group of the same menu has.
    Radio,
}

/// The pixels of an icon: 8-bit RGBA with premultiplied alpha, rows of `4 * width` bytes.
#[derive(Clone, PartialEq, Eq)]
pub struct PlatformMenuImage {
    pub pixel_size: PixelSize,
    pub pixels: Vec<u8>,
}

impl std::fmt::Debug for PlatformMenuImage {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlatformMenuImage").field("pixel_size", &self.pixel_size).field("bytes", &self.pixels.len()).finish()
    }
}

/// The icon of a menu item. The framework draws it on the GPU the first time the platform asks
/// for it at a scale, reads the pixels back once and keeps them for the life of the request.
pub trait IPlatformMenuIcon {
    /// The size of the icon in device-independent pixels.
    fn size(&self) -> ferroui_geometry::Size;
    /// Whether the icon is a template: only its alpha counts, and the platform tints it as its own
    /// menu icons (a glyph, a path or a symbol). `false` for a picture.
    fn is_template(&self) -> bool;
    /// Asks for the pixels of the icon at `scale` physical pixels per device-independent pixel.
    /// `done` runs once on the UI thread, at once when the pixels are known and after the next
    /// frame otherwise; `None` when the icon cannot be drawn (it is no longer shown in a top
    /// level, or the renderer has no GPU readback).
    fn request_image(&self, scale: f64, done: Box<dyn FnOnce(Option<Rc<PlatformMenuImage>>)>);
}

/// A command of a menu, or a sub-menu when `items` is not empty.
#[derive(Clone)]
pub struct PlatformMenuItem {
    /// Names the item in `PlatformMenuRequest::invoked`; unique in the request.
    pub id: u32,
    /// The text, without its access key marker.
    pub text: String,
    /// The access key (the character after the marker `_`), for platforms that underline it.
    pub access_key: Option<char>,
    pub icon: Option<Rc<dyn IPlatformMenuIcon>>,
    pub toggle_type: PlatformMenuToggleType,
    pub is_checked: bool,
    pub is_enabled: bool,
    /// The keyboard accelerator the item shows (`MenuItem.InputGesture`).
    pub keyboard_accelerator: Option<KeyGesture>,
    /// The accelerator in the format of the platform (`Ctrl+S`, `⌘S`), for platforms that show
    /// text.
    pub keyboard_accelerator_text: Option<String>,
    /// The entries of the sub-menu.
    pub items: Vec<PlatformMenuEntry>,
}

impl std::fmt::Debug for PlatformMenuItem {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlatformMenuItem")
            .field("id", &self.id)
            .field("text", &self.text)
            .field("access_key", &self.access_key)
            .field("has_icon", &self.icon.is_some())
            .field("toggle_type", &self.toggle_type)
            .field("is_checked", &self.is_checked)
            .field("is_enabled", &self.is_enabled)
            .field("keyboard_accelerator_text", &self.keyboard_accelerator_text)
            .field("items", &self.items)
            .finish()
    }
}

impl PlatformMenuItem {
    /// Whether the item opens a sub-menu.
    pub fn has_sub_menu(&self) -> bool {
        !self.items.is_empty()
    }
}

/// An entry of a menu.
#[derive(Clone, Debug)]
pub enum PlatformMenuEntry {
    Item(PlatformMenuItem),
    Separator,
}

/// What a menu of the framework asks the platform to show.
#[derive(Clone)]
pub struct PlatformMenuRequest {
    /// Where the menu opens, in device-independent pixels of the top level: a point (a rectangle
    /// of zero size) for a pointer, a long press or the caret, the target's bounds otherwise.
    pub anchor: Rect,
    pub kind: PlatformMenuKind,
    pub items: Vec<PlatformMenuEntry>,
    /// The user chose the item with this id; on the UI thread. The framework runs the item (its
    /// toggle, `Click` and command).
    pub invoked: Rc<dyn Fn(u32)>,
    /// The menu closed, by the user, the platform or `hide`; on the UI thread, once.
    pub closed: Rc<dyn Fn()>,
}

impl std::fmt::Debug for PlatformMenuRequest {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PlatformMenuRequest")
            .field("anchor", &self.anchor)
            .field("kind", &self.kind)
            .field("items", &self.items)
            .finish()
    }
}

/// The menus of the platform, an optional feature of the platform implementation of a top level.
/// One menu is open at a time: a new `show` replaces the open one.
pub trait IPlatformMenuImpl {
    /// Shows the menu; `false` when the platform cannot show it now, and the framework then draws
    /// its own menu.
    fn show(&self, request: PlatformMenuRequest) -> bool;
    /// Closes the open menu; its `closed` runs.
    fn hide(&self);
    fn is_open(&self) -> bool;
}
