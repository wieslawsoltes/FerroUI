//! The menus of iOS and iPadOS for the menus of the framework (#1859): the
//! context menu interaction of the view for `ContextFlyout` and
//! `ContextMenu`, the edit menu for a menu shown by other means, and the
//! menu bar of the iPad for the `NativeMenu` of a top level.
//!
//! **Context menus.** The view has a `UIContextMenuInteraction`. When UIKit
//! asks it for a menu at a location (a long press, a secondary click on the
//! iPad), the framework is asked for the context menu there: a context
//! request is raised on the element under the location, and the menu its
//! `ContextFlyout` or `ContextMenu` shows (`IPlatformMenuImpl::show`) is
//! taken as the interaction's menu. A menu the framework opened itself by
//! a long press a moment before (its hold comes first) is adopted the same
//! way. The lifted preview is the region of the control in the view,
//! which UIKit snapshots from the layer the GPU drew; nothing is drawn on
//! the CPU. A menu shown in any other way (the keyboard, `ShowAt`) opens as
//! the edit menu of iOS 16 and later at its anchor, and is drawn by the
//! framework before iOS 16.
//!
//! **Menu bar.** The `NativeMenu` of a top level is the iPad's menu bar: the
//! application delegate builds its menus into the main menu system
//! (`buildMenuWithBuilder:`), with a key command for each item that has a
//! gesture, which also lists it in the shortcuts overlay that holding the
//! Command key shows.
//!
//! **Icons.** The icons of the items are drawn by the framework on the GPU
//! and read back once (`IPlatformMenuIcon::request_image`) at the scale of
//! the view; each becomes a `UIImage` (a template image for a glyph, a path
//! or a symbol, which UIKit tints) and the open menu is updated when it
//! arrives (`updateVisibleMenuWithBlock:` of the context menu,
//! `reloadVisibleMenu` of the edit menu).
//!
//! **Key commands.** The view answers `keyCommands` with a key command for
//! each labelled shortcut of the focused element's scope: the key bindings
//! of the focused element and of its ancestors, and the hot keys of the top
//! level (`HotKey` of buttons, menu items and other elements). The shortcuts
//! overlay of the Command key lists them. A key command gives its keys back
//! to the framework as a key press, so the focused element and the key
//! bindings handle them as they would the press.

use ferroui_base::input::{Key, KeyGesture, KeyModifiers};
use ferroui_base::platform::{
    IPlatformMenuIcon, PlatformMenuEntry, PlatformMenuItem, PlatformMenuKind, PlatformMenuRequest,
};
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

/// A key of a key command: a character, or one of the special inputs of
/// UIKit (`UIKeyInputUpArrow` and the others).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum KeyInput {
    Text(String),
    UpArrow,
    DownArrow,
    LeftArrow,
    RightArrow,
    Escape,
    PageUp,
    PageDown,
    Home,
    End,
    /// The forward delete key.
    Delete,
    /// A function key, from 1 to 12.
    Function(u8),
}

/// The input of a key command for `key`; nothing for a key UIKit has no
/// input for.
pub fn key_input(key: Key) -> Option<KeyInput> {
    let code = key as i32;
    let text = |text: &str| Some(KeyInput::Text(text.to_string()));
    match key {
        Key::Up => Some(KeyInput::UpArrow),
        Key::Down => Some(KeyInput::DownArrow),
        Key::Left => Some(KeyInput::LeftArrow),
        Key::Right => Some(KeyInput::RightArrow),
        Key::Escape => Some(KeyInput::Escape),
        Key::PageUp => Some(KeyInput::PageUp),
        Key::PageDown => Some(KeyInput::PageDown),
        Key::Home => Some(KeyInput::Home),
        Key::End => Some(KeyInput::End),
        Key::Delete => Some(KeyInput::Delete),
        Key::Back => text("\u{8}"),
        Key::Tab => text("\t"),
        Key::Return => text("\r"),
        Key::Space => text(" "),
        Key::OemComma => text(","),
        Key::OemPeriod => text("."),
        Key::OemMinus => text("-"),
        Key::OemPlus => text("="),
        Key::OemSemicolon => text(";"),
        Key::OemQuestion => text("/"),
        Key::OemTilde => text("`"),
        Key::OemOpenBrackets => text("["),
        Key::OemCloseBrackets => text("]"),
        Key::OemQuotes => text("'"),
        Key::OemPipe | Key::OemBackslash => text("\\"),
        _ if (Key::D0 as i32..=Key::D9 as i32).contains(&code) => {
            Some(KeyInput::Text(char::from(b'0' + (code - Key::D0 as i32) as u8).to_string()))
        }
        _ if (Key::A as i32..=Key::Z as i32).contains(&code) => {
            Some(KeyInput::Text(char::from(b'a' + (code - Key::A as i32) as u8).to_string()))
        }
        _ if (Key::F1 as i32..=Key::F12 as i32).contains(&code) => {
            Some(KeyInput::Function((code - Key::F1 as i32 + 1) as u8))
        }
        _ => None,
    }
}

/// `UIKeyModifierFlags` of the modifiers of a gesture: Meta is the Command
/// key on Apple systems.
pub fn modifier_flags(modifiers: KeyModifiers) -> isize {
    const SHIFT: isize = 1 << 17;
    const CONTROL: isize = 1 << 18;
    const ALTERNATE: isize = 1 << 19;
    const COMMAND: isize = 1 << 20;
    let mut flags = 0;
    if modifiers.contains(KeyModifiers::SHIFT) {
        flags |= SHIFT;
    }
    if modifiers.contains(KeyModifiers::CONTROL) {
        flags |= CONTROL;
    }
    if modifiers.contains(KeyModifiers::ALT) {
        flags |= ALTERNATE;
    }
    if modifiers.contains(KeyModifiers::META) {
        flags |= COMMAND;
    }
    flags
}

/// Whether a shortcut belongs to a menu of the system on iPadOS (the
/// application, edit, format, find, file and window menus). A second key
/// command with the same input and modifiers in the main menu ends the
/// application, so an item of the framework with such a gesture is shown
/// without it.
pub fn is_reserved_shortcut(input: &KeyInput, modifiers: KeyModifiers) -> bool {
    let KeyInput::Text(text) = input else { return false };
    let command = KeyModifiers::META;
    let command_shift = KeyModifiers::META | KeyModifiers::SHIFT;
    let command_alt = KeyModifiers::META | KeyModifiers::ALT;
    let command_control = KeyModifiers::META | KeyModifiers::CONTROL;
    match text.as_str() {
        "q" | "h" | "c" | "v" | "x" | "a" | "z" | "b" | "i" | "u" | "f" | "g" | "e" | "w" | "n" | "p" | "," => {
            modifiers == command || (text == "z" || text == "g") && modifiers == command_shift
                || (text == "h" || text == "v") && modifiers == command_alt
                || (text == "f" && modifiers == command_control)
                || (text == "n" && modifiers == command_shift)
        }
        _ => false,
    }
}

/// The title of a header: the access key marker `_` is left out, and `__`
/// is one underscore.
pub fn menu_title(header: &str) -> String {
    let mut title = String::with_capacity(header.len());
    let mut chars = header.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '_' {
            if chars.peek() == Some(&'_') {
                title.push('_');
                chars.next();
            }
        } else {
            title.push(c);
        }
    }
    title
}

/// The items of a menu in the groups its separators make; empty groups are
/// left out.
pub fn groups(entries: &[PlatformMenuEntry]) -> Vec<Vec<&PlatformMenuItem>> {
    let mut groups: Vec<Vec<&PlatformMenuItem>> = vec![Vec::new()];
    for entry in entries {
        match entry {
            PlatformMenuEntry::Item(item) => groups.last_mut().expect("one group at least").push(item),
            PlatformMenuEntry::Separator => groups.push(Vec::new()),
        }
    }
    groups.retain(|group| !group.is_empty());
    groups
}

/// The icons of the items of `entries` and of their sub-menus, with the ids
/// of their items.
pub fn menu_icons(entries: &[PlatformMenuEntry]) -> Vec<(u32, Rc<dyn IPlatformMenuIcon>)> {
    let mut icons = Vec::new();
    for entry in entries {
        if let PlatformMenuEntry::Item(item) = entry {
            if let Some(icon) = &item.icon {
                icons.push((item.id, icon.clone()));
            }
            icons.extend(menu_icons(&item.items));
        }
    }
    icons
}

/// The identifier of the action of the item `id`: how an update of the open
/// menu finds the action whose icon arrived.
pub fn action_identifier(id: u32) -> String {
    format!("org.ferroui.menu.item.{id}")
}

/// The item of an action identifier.
pub fn item_of_action_identifier(identifier: &str) -> Option<u32> {
    identifier.strip_prefix("org.ferroui.menu.item.")?.parse().ok()
}

/// A key command of the focused element's scope.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScopeKeyCommand {
    /// What the shortcuts overlay shows.
    pub title: String,
    pub input: KeyInput,
    pub key: Key,
    pub modifiers: KeyModifiers,
}

/// The key commands of labelled shortcuts, in their order: a gesture with
/// Command, Control or Option (a key without them stays with the text input
/// and the framework's own handling), with a key UIKit has an input for, and
/// not a shortcut of a system menu, of the menu bar (`taken`) or of an
/// earlier shortcut: UIKit takes the key of a key command from the responder
/// before the framework sees it.
pub fn scope_key_commands(
    shortcuts: impl IntoIterator<Item = (String, KeyGesture)>,
    taken: &[(KeyInput, KeyModifiers)],
) -> Vec<ScopeKeyCommand> {
    let mut commands: Vec<ScopeKeyCommand> = Vec::new();
    for (title, gesture) in shortcuts {
        let modifiers = gesture.key_modifiers();
        if !modifiers.intersects(KeyModifiers::META | KeyModifiers::CONTROL | KeyModifiers::ALT) {
            continue;
        }
        let title = title.trim();
        if title.is_empty() {
            continue;
        }
        let Some(input) = key_input(gesture.key()) else { continue };
        let is_taken = is_reserved_shortcut(&input, modifiers)
            || taken.iter().any(|(taken_input, taken_modifiers)| *taken_input == input && *taken_modifiers == modifiers)
            || commands.iter().any(|command| command.input == input && command.modifiers == modifiers);
        if !is_taken {
            commands.push(ScopeKeyCommand { title: title.to_string(), input, key: gesture.key(), modifiers });
        }
    }
    commands
}

/// How the open menu is shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Presentation {
    #[default]
    Closed,
    /// A long press opened it before the context menu interaction began:
    /// the interaction takes it, or the edit menu shows it shortly after.
    Awaiting,
    /// The context menu of the interaction.
    ContextMenu,
    /// The edit menu.
    EditMenu,
}

/// What the platform does with a menu the framework shows.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShowAction {
    /// The context menu interaction asked for it: it is its menu.
    Captured,
    /// The context menu is open: the request replaces the one it shows.
    Replaced,
    /// A long press: wait briefly for the context menu interaction.
    Await,
    /// Show it as the edit menu.
    PresentEditMenu,
}

/// The time a context menu that took the menu of a long press keeps it
/// against a close of the framework: the interaction cancels the touches
/// of the press, which ends the press as cancelled.
pub const ADOPTION_GRACE: Duration = Duration::from_millis(750);

/// The open menu and how it is shown.
#[derive(Default)]
pub struct MenuState {
    request: RefCell<Option<PlatformMenuRequest>>,
    presentation: Cell<Presentation>,
    /// Whether the context menu interaction is asking the framework for its
    /// menu now.
    capturing: Cell<bool>,
    /// When the context menu took the menu of a long press.
    adopted_at: Cell<Option<Instant>>,
    /// Counts the shows: a delayed edit menu shows only the one it was for.
    generation: Cell<u64>,
}

impl MenuState {
    pub fn presentation(&self) -> Presentation {
        self.presentation.get()
    }

    pub fn is_open(&self) -> bool {
        self.request.borrow().is_some()
    }

    pub fn generation(&self) -> u64 {
        self.generation.get()
    }

    /// The open request.
    pub fn request(&self) -> Option<PlatformMenuRequest> {
        self.request.borrow().clone()
    }

    /// Runs `ask` with the context menu interaction asking for its menu.
    pub fn capture(&self, ask: impl FnOnce()) {
        self.capturing.set(true);
        ask();
        self.capturing.set(false);
    }

    /// The framework shows `request`; `has_interaction` tells whether the
    /// view has the context menu interaction. The request it replaces is
    /// told it closed.
    pub fn show(&self, request: PlatformMenuRequest, has_interaction: bool) -> ShowAction {
        let kind = request.kind;
        let replaced = self.request.borrow_mut().replace(request);
        self.generation.set(self.generation.get() + 1);
        let action = if self.capturing.get() {
            self.presentation.set(Presentation::ContextMenu);
            self.adopted_at.set(None);
            ShowAction::Captured
        } else if self.presentation.get() == Presentation::ContextMenu {
            ShowAction::Replaced
        } else if kind == PlatformMenuKind::Touch && has_interaction {
            self.presentation.set(Presentation::Awaiting);
            ShowAction::Await
        } else {
            self.presentation.set(Presentation::EditMenu);
            ShowAction::PresentEditMenu
        };
        if let Some(replaced) = replaced {
            (replaced.closed)();
        }
        action
    }

    /// The platform could not show the request: it is dropped without its
    /// `closed`, and the framework draws its menu.
    pub fn abandon(&self) {
        self.request.borrow_mut().take();
        self.presentation.set(Presentation::Closed);
    }

    /// The context menu interaction asks for a menu: it takes the menu of a
    /// long press that waits for it. Whether it took one.
    pub fn adopt(&self) -> bool {
        if self.presentation.get() == Presentation::Awaiting && self.is_open() {
            self.presentation.set(Presentation::ContextMenu);
            self.adopted_at.set(Some(Instant::now()));
            true
        } else {
            false
        }
    }

    /// The delay for the menu of a long press of `generation` is over:
    /// whether it is to be shown as the edit menu now.
    pub fn await_elapsed(&self, generation: u64) -> bool {
        if self.presentation.get() == Presentation::Awaiting && self.generation.get() == generation {
            self.presentation.set(Presentation::EditMenu);
            true
        } else {
            false
        }
    }

    /// The framework closes the menu: how it was shown, for the platform
    /// to dismiss, or nothing when there is none to dismiss. A context menu
    /// that has just taken the menu of a long press stays open.
    pub fn hide(&self) -> Option<Presentation> {
        let presentation = self.presentation.get();
        if presentation == Presentation::ContextMenu
            && self.adopted_at.get().is_some_and(|adopted_at| adopted_at.elapsed() < ADOPTION_GRACE)
        {
            return None;
        }
        self.closed()?;
        Some(presentation)
    }

    /// The menu closed (the user, the platform): its `closed` runs. Nothing
    /// when none was open.
    pub fn closed(&self) -> Option<()> {
        let request = self.request.borrow_mut().take()?;
        self.presentation.set(Presentation::Closed);
        self.adopted_at.set(None);
        (request.closed)();
        Some(())
    }
}

#[cfg(target_os = "ios")]
pub use uikit::{
    build_main_menu, perform_main_menu_command, perform_scope_key_command, scope_key_commands_of,
    IosNativeMenuExporter, IosPlatformMenu,
};

#[cfg(target_os = "ios")]
mod uikit {
    use super::*;
    use crate::extensions::to_cg_rect;
    use crate::ferro_view::FerroView;
    use block2::RcBlock;
    use ferroui_base::input::{ContextRequestedEventArgs, InputElement};
    use ferroui_base::platform::{IPlatformMenuImpl, PlatformMenuToggleType};
    use ferroui_base::reactive::{Disposable, IDisposable};
    use ferroui_base::{Point, Rect, Ref, Visual, WeakRef};
    use ferroui_base::StyledElement;
    use ferroui_controls::automation::AutomationProperties;
    use ferroui_controls::platform::{INativeMenuExporter, ITopLevelNativeMenuExporter};
    use ferroui_controls::primitives::AccessText;
    use ferroui_controls::{
        ContentControl, Control, HotKeyManager, INativeMenuExporterEventsImplBridge,
        INativeMenuItemExporterEventsImplBridge, MenuItem, MenuItemToggleType, NativeMenu, NativeMenuItem,
        NativeMenuItemSeparator, TopLevel,
    };
    use objc2::rc::{Retained, Weak};
    use objc2::runtime::{AnyClass, AnyObject, NSObject, ProtocolObject};
    use objc2::{define_class, msg_send, sel, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSArray, NSCopying, NSNumber, NSObjectProtocol, NSString};
    use objc2_ui_kit::{
        UIAction, UIBezierPath, UICommand, UIContextMenuConfiguration, UIContextMenuInteraction,
        UIContextMenuInteractionAnimating, UIContextMenuInteractionDelegate, UIDevice, UIEditMenuConfiguration,
        UIEditMenuInteraction, UIEditMenuInteractionAnimating, UIEditMenuInteractionDelegate, UIKeyCommand,
        UIKeyInputDownArrow, UIKeyInputEnd, UIKeyInputEscape, UIKeyInputF1, UIKeyInputF10, UIKeyInputF11,
        UIKeyInputF12, UIKeyInputF2, UIKeyInputF3, UIKeyInputF4, UIKeyInputF5, UIKeyInputF6, UIKeyInputF7,
        UIKeyInputF8, UIKeyInputF9, UIKeyInputHome, UIKeyInputLeftArrow, UIKeyInputPageDown, UIKeyInputPageUp,
        UIKeyInputRightArrow, UIKeyInputUpArrow, UIKeyModifierFlags, UIMenu, UIMenuBuilder, UIMenuElement,
        UIMenuElementAttributes, UIMenuElementState, UIMenuOptions, UIMenuSystem, UIMenuWindow,
        UIImage, UIImageOrientation, UIImageRenderingMode, UIPreviewParameters, UITargetedPreview,
        UIUserInterfaceIdiom, UIView,
    };
    use ferroui_base::platform::PlatformMenuImage;
    use std::collections::HashMap;
    use std::ffi::c_void;
    use std::ptr::NonNull;
    use std::rc::Rc;

    /// A Core Graphics image (`CGImageRef`), for the message that makes a
    /// `UIImage` of one: the crate has no bindings of Core Graphics.
    #[repr(C)]
    struct CGImage {
        _private: [u8; 0],
    }

    // SAFETY: the encoding of `struct CGImage`, an opaque structure, as the
    // headers declare it.
    unsafe impl objc2::encode::RefEncode for CGImage {
        const ENCODING_REF: objc2::encode::Encoding =
            objc2::encode::Encoding::Pointer(&objc2::encode::Encoding::Struct("CGImage", &[]));
    }

    #[link(name = "CoreGraphics", kind = "framework")]
    extern "C" {
        fn CGColorSpaceCreateDeviceRGB() -> *mut c_void;
        fn CGColorSpaceRelease(space: *mut c_void);
        fn CGDataProviderCreateWithCFData(data: *const c_void) -> *mut c_void;
        fn CGDataProviderRelease(provider: *mut c_void);
        #[allow(clippy::too_many_arguments)]
        fn CGImageCreate(
            width: usize,
            height: usize,
            bits_per_component: usize,
            bits_per_pixel: usize,
            bytes_per_row: usize,
            space: *mut c_void,
            bitmap_info: u32,
            provider: *mut c_void,
            decode: *const f64,
            should_interpolate: bool,
            intent: i32,
        ) -> *mut CGImage;
        fn CGImageRelease(image: *mut CGImage);
    }

    #[link(name = "CoreFoundation", kind = "framework")]
    extern "C" {
        fn CFDataCreate(allocator: *const c_void, bytes: *const u8, length: isize) -> *const c_void;
        fn CFRelease(object: *const c_void);
    }

    /// `kCGImageAlphaPremultipliedLast`: RGBA with premultiplied alpha, the
    /// pixels of a menu icon.
    const IMAGE_ALPHA_PREMULTIPLIED_LAST: u32 = 1;
    /// `kCGRenderingIntentDefault`.
    const RENDERING_INTENT_DEFAULT: i32 = 0;

    /// The image of the pixels of an icon at `scale`, a template image (tinted
    /// by UIKit) for a glyph, a path or a symbol.
    fn ui_image(image: &PlatformMenuImage, scale: f64, template: bool) -> Option<Retained<UIImage>> {
        let width = usize::try_from(image.pixel_size.width).ok().filter(|width| *width > 0)?;
        let height = usize::try_from(image.pixel_size.height).ok().filter(|height| *height > 0)?;
        if image.pixels.len() < width * height * 4 {
            return None;
        }
        // SAFETY: Core Graphics on copied pixels: the data copies the rows,
        // the provider and the image retain what they use, and every object
        // created here is released once.
        let cg_image = unsafe {
            let data = CFDataCreate(std::ptr::null(), image.pixels.as_ptr(), (width * height * 4) as isize);
            if data.is_null() {
                return None;
            }
            let provider = CGDataProviderCreateWithCFData(data);
            CFRelease(data);
            let space = CGColorSpaceCreateDeviceRGB();
            let cg_image = CGImageCreate(
                width,
                height,
                8,
                32,
                width * 4,
                space,
                IMAGE_ALPHA_PREMULTIPLIED_LAST,
                provider,
                std::ptr::null(),
                true,
                RENDERING_INTENT_DEFAULT,
            );
            CGColorSpaceRelease(space);
            CGDataProviderRelease(provider);
            cg_image
        };
        if cg_image.is_null() {
            return None;
        }
        // SAFETY: `imageWithCGImage:scale:orientation:` of `UIImage`, which
        // retains the image; the reference made here is released after.
        let ui_image: Option<Retained<UIImage>> = unsafe {
            msg_send![
                UIImage::class(),
                imageWithCGImage: cg_image as *const CGImage,
                scale: scale,
                orientation: UIImageOrientation::Up
            ]
        };
        // SAFETY: the image created above, released once.
        unsafe { CGImageRelease(cg_image) };
        let ui_image = ui_image?;
        Some(if template { ui_image.imageWithRenderingMode(UIImageRenderingMode::AlwaysTemplate) } else { ui_image })
    }

    /// The images of the icons of the open menu, by the ids of their items.
    type MenuImages = HashMap<u32, Retained<UIImage>>;

    /// The delay a long press waits for the context menu interaction before
    /// its menu opens as the edit menu, in seconds.
    const AWAIT_DELAY: f64 = 0.35;

    /// The corner radius of a lifted preview, in points.
    const PREVIEW_CORNER_RADIUS: f64 = 8.0;

    /// The input string of a key command.
    fn input_string(input: &KeyInput) -> Retained<NSString> {
        // SAFETY: the special inputs are constant strings of UIKit.
        let special: Option<&NSString> = unsafe {
            match input {
                KeyInput::Text(text) => return NSString::from_str(text),
                KeyInput::UpArrow => Some(UIKeyInputUpArrow),
                KeyInput::DownArrow => Some(UIKeyInputDownArrow),
                KeyInput::LeftArrow => Some(UIKeyInputLeftArrow),
                KeyInput::RightArrow => Some(UIKeyInputRightArrow),
                KeyInput::Escape => Some(UIKeyInputEscape),
                KeyInput::PageUp => Some(UIKeyInputPageUp),
                KeyInput::PageDown => Some(UIKeyInputPageDown),
                KeyInput::Home => Some(UIKeyInputHome),
                KeyInput::End => Some(UIKeyInputEnd),
                // `UIKeyInputDelete` is iOS 15.4 and later; the character
                // of the forward delete key is the same input.
                KeyInput::Delete => None,
                KeyInput::Function(number) => [
                    UIKeyInputF1, UIKeyInputF2, UIKeyInputF3, UIKeyInputF4, UIKeyInputF5, UIKeyInputF6, UIKeyInputF7,
                    UIKeyInputF8, UIKeyInputF9, UIKeyInputF10, UIKeyInputF11, UIKeyInputF12,
                ]
                .get(usize::from(number.saturating_sub(1)))
                .copied(),
            }
        };
        match special {
            Some(special) => special.copy(),
            None => NSString::from_str("\u{7f}"),
        }
    }

    /// The element of a menu item: an action that runs it, or a sub-menu.
    fn element(
        item: &PlatformMenuItem,
        invoked: &Rc<dyn Fn(u32)>,
        images: &MenuImages,
        mtm: MainThreadMarker,
    ) -> Retained<UIMenuElement> {
        let image = images.get(&item.id).map(|image| &**image);
        if item.has_sub_menu() {
            let sub_menu = menu(&item.text, &item.items, invoked, images, mtm);
            let Some(image) = image else { return Retained::into_super(sub_menu) };
            // A sub-menu with the icon of its item.
            return Retained::into_super(UIMenu::menuWithTitle_image_identifier_options_children(
                &NSString::from_str(&item.text),
                Some(image),
                None,
                UIMenuOptions(0),
                &sub_menu.children(),
                mtm,
            ));
        }
        let id = item.id;
        let invoked = invoked.clone();
        let handler = RcBlock::new(move |_action: NonNull<UIAction>| invoked(id));
        // SAFETY: the handler takes the action, the one argument of an
        // action handler; UIKit copies the block.
        let action = unsafe {
            UIAction::actionWithTitle_image_identifier_handler(
                &NSString::from_str(&item.text),
                image,
                Some(&NSString::from_str(&action_identifier(id))),
                RcBlock::as_ptr(&handler),
                mtm,
            )
        };
        if item.toggle_type != PlatformMenuToggleType::None && item.is_checked {
            action.setState(UIMenuElementState::On);
        }
        if !item.is_enabled {
            action.setAttributes(UIMenuElementAttributes::Disabled);
        }
        Retained::into_super(action)
    }

    /// A menu of entries: the groups between separators are inline menus.
    fn menu(
        title: &str,
        entries: &[PlatformMenuEntry],
        invoked: &Rc<dyn Fn(u32)>,
        images: &MenuImages,
        mtm: MainThreadMarker,
    ) -> Retained<UIMenu> {
        let groups = groups(entries);
        let children: Vec<Retained<UIMenuElement>> = if groups.len() <= 1 {
            groups.into_iter().flatten().map(|item| element(item, invoked, images, mtm)).collect()
        } else {
            groups
                .into_iter()
                .map(|group| {
                    let children: Vec<_> =
                        group.into_iter().map(|item| element(item, invoked, images, mtm)).collect();
                    let inline = UIMenu::menuWithTitle_image_identifier_options_children(
                        &NSString::new(),
                        None,
                        None,
                        UIMenuOptions::DisplayInline,
                        &NSArray::from_retained_slice(&children),
                        mtm,
                    );
                    Retained::into_super(inline)
                })
                .collect()
        };
        UIMenu::menuWithTitle_children(&NSString::from_str(title), &NSArray::from_retained_slice(&children), mtm)
    }

    /// `menu` with the images of `images` on its actions and on those of its
    /// inline groups and sub-menus: the visible menu of the context menu
    /// when icons arrive after it opened.
    fn with_images(menu: &UIMenu, images: &MenuImages) -> Retained<UIMenu> {
        let children: Vec<Retained<UIMenuElement>> = menu
            .children()
            .iter()
            .map(|child| {
                if let Some(action) = child.downcast_ref::<UIAction>() {
                    let image = item_of_action_identifier(&action.identifier().to_string()).and_then(|id| images.get(&id));
                    if let Some(image) = image {
                        action.setImage(Some(image));
                    }
                    child
                } else if let Some(group) = child.downcast_ref::<UIMenu>() {
                    Retained::into_super(with_images(group, images))
                } else {
                    child
                }
            })
            .collect();
        menu.menuByReplacingChildren(&NSArray::from_retained_slice(&children))
    }

    /// The instance variables of the delegates of the menus.
    struct MenuDelegateIvars {
        menu: std::rc::Weak<IosPlatformMenu>,
    }

    define_class!(
        // SAFETY: `NSObject` may be subclassed; the class does not
        // implement `Drop`. The methods have the signatures the protocols
        // declare.
        #[unsafe(super(NSObject))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroPlatformMenuDelegate"]
        #[ivars = MenuDelegateIvars]
        struct MenuDelegate;

        impl MenuDelegate {
            /// The delay of the menu of a long press is over.
            #[unsafe(method(ferroAwaitElapsed:))]
            fn await_elapsed(&self, generation: &NSNumber) {
                if let Some(menu) = self.ivars().menu.upgrade() {
                    if menu.state.await_elapsed(generation.unsignedLongLongValue()) && !menu.present_edit_menu() {
                        menu.state.closed();
                    }
                }
            }
        }

        unsafe impl NSObjectProtocol for MenuDelegate {}

        unsafe impl UIContextMenuInteractionDelegate for MenuDelegate {
            #[unsafe(method_id(contextMenuInteraction:configurationForMenuAtLocation:))]
            fn configuration(
                &self,
                _interaction: &UIContextMenuInteraction,
                location: CGPoint,
            ) -> Option<Retained<UIContextMenuConfiguration>> {
                // The body of a method of define_class! returns its value through a conversion, so
                // `?` cannot leave it: the options are chained.
                self.ivars().menu.upgrade().and_then(|menu| menu.configuration(location))
            }

            #[unsafe(method(contextMenuInteraction:willEndForConfiguration:animator:))]
            fn will_end(
                &self,
                _interaction: &UIContextMenuInteraction,
                _configuration: &UIContextMenuConfiguration,
                _animator: Option<&ProtocolObject<dyn UIContextMenuInteractionAnimating>>,
            ) {
                if let Some(menu) = self.ivars().menu.upgrade() {
                    if menu.state.presentation() == Presentation::ContextMenu {
                        menu.state.closed();
                    }
                }
            }

            #[unsafe(method_id(contextMenuInteraction:previewForHighlightingMenuWithConfiguration:))]
            fn highlighting_preview(
                &self,
                _interaction: &UIContextMenuInteraction,
                _configuration: &UIContextMenuConfiguration,
            ) -> Option<Retained<UITargetedPreview>> {
                self.ivars().menu.upgrade().and_then(|menu| menu.preview())
            }

            #[unsafe(method_id(contextMenuInteraction:previewForDismissingMenuWithConfiguration:))]
            fn dismissing_preview(
                &self,
                _interaction: &UIContextMenuInteraction,
                _configuration: &UIContextMenuConfiguration,
            ) -> Option<Retained<UITargetedPreview>> {
                self.ivars().menu.upgrade().and_then(|menu| menu.preview())
            }
        }

        unsafe impl UIEditMenuInteractionDelegate for MenuDelegate {
            #[unsafe(method_id(editMenuInteraction:menuForConfiguration:suggestedActions:))]
            fn edit_menu(
                &self,
                _interaction: &UIEditMenuInteraction,
                _configuration: &UIEditMenuConfiguration,
                _suggested_actions: &NSArray<UIMenuElement>,
            ) -> Option<Retained<UIMenu>> {
                let mtm = MainThreadMarker::from(self);
                self.ivars().menu.upgrade().and_then(|platform| {
                    let request = platform.state.request()?;
                    let images = platform.images.borrow();
                    Some(menu("", &request.items, &request.invoked, &images, mtm))
                })
            }

            #[unsafe(method(editMenuInteraction:targetRectForConfiguration:))]
            fn target_rect(&self, _interaction: &UIEditMenuInteraction, _configuration: &UIEditMenuConfiguration) -> CGRect {
                let anchor = self.ivars().menu.upgrade().and_then(|menu| menu.state.request()).map(|request| request.anchor);
                to_cg_rect(anchor.map_or(Rect::new(0.0, 0.0, 1.0, 1.0), |anchor| {
                    Rect::new(anchor.x, anchor.y, anchor.width.max(1.0), anchor.height.max(1.0))
                }))
            }

            #[unsafe(method(editMenuInteraction:willDismissMenuForConfiguration:animator:))]
            fn will_dismiss(
                &self,
                _interaction: &UIEditMenuInteraction,
                _configuration: &UIEditMenuConfiguration,
                _animator: &ProtocolObject<dyn UIEditMenuInteractionAnimating>,
            ) {
                if let Some(menu) = self.ivars().menu.upgrade() {
                    if menu.state.presentation() == Presentation::EditMenu {
                        menu.state.closed();
                    }
                }
            }
        }
    );

    /// The menus of a view.
    pub struct IosPlatformMenu {
        view: Weak<FerroView>,
        state: MenuState,
        delegate: Retained<MenuDelegate>,
        context_interaction: Retained<UIContextMenuInteraction>,
        edit_interaction: RefCell<Option<Retained<UIEditMenuInteraction>>>,
        /// The region of the control of the context menu, in points of the
        /// view: what the preview lifts.
        target: Cell<Option<CGRect>>,
        /// The images of the icons of the open menu, as they arrive.
        images: RefCell<MenuImages>,
        this: std::rc::Weak<IosPlatformMenu>,
    }

    impl IosPlatformMenu {
        /// The menus of `view`, with its context menu interaction.
        pub fn new(view: &FerroView) -> Rc<Self> {
            let mtm = MainThreadMarker::from(view);
            Rc::new_cyclic(|me| {
                let delegate = mtm.alloc::<MenuDelegate>().set_ivars(MenuDelegateIvars { menu: me.clone() });
                // SAFETY: `init` of `NSObject`, on the object that was just
                // allocated and whose instance variables are set.
                let delegate: Retained<MenuDelegate> = unsafe { msg_send![super(delegate), init] };
                let context_interaction = UIContextMenuInteraction::initWithDelegate(
                    mtm.alloc(),
                    ProtocolObject::from_ref(&*delegate),
                );
                let ui_view: &UIView = view;
                ui_view.addInteraction(ProtocolObject::from_ref(&*context_interaction));
                Self {
                    view: Weak::from_retained(&objc2::Message::retain(view)),
                    state: MenuState::default(),
                    delegate,
                    context_interaction,
                    edit_interaction: RefCell::new(None),
                    target: Cell::new(None),
                    images: RefCell::new(HashMap::new()),
                    this: me.clone(),
                }
            })
        }

        /// The menu of the context menu interaction at `location`.
        fn configuration(&self, location: CGPoint) -> Option<Retained<UIContextMenuConfiguration>> {
            // A text menu or an edit menu is open: the hold showed it.
            if crate::ios_text_menu::is_open() || self.state.presentation() == Presentation::EditMenu {
                return None;
            }
            let view = self.view.load()?;
            let point = Point::new(location.x, location.y);
            let target = context_target(&view, point);
            if !self.state.adopt() {
                // Asks the framework for the context menu at the location.
                if let Some((element, _)) = &target {
                    let top_level = view.top_level();
                    let args = ContextRequestedEventArgs::new();
                    args.set_placement_rect(&top_level, Rect::new(point.x, point.y, 0.0, 0.0));
                    self.state.capture(|| element.raise_event(&args));
                }
                if self.state.presentation() != Presentation::ContextMenu {
                    return None;
                }
            }
            let request = self.state.request()?;
            let fallback = CGRect::new(CGPoint::new(location.x - 22.0, location.y - 22.0), CGSize::new(44.0, 44.0));
            self.target.set(Some(target.and_then(|(_, bounds)| bounds).map_or(fallback, to_cg_rect)));
            let mtm = MainThreadMarker::from(&*view);
            let menu = menu("", &request.items, &request.invoked, &self.images.borrow(), mtm);
            let provider = RcBlock::new(move |_suggested: NonNull<NSArray<UIMenuElement>>| -> *mut UIMenu {
                Retained::as_ptr(&menu).cast_mut()
            });
            // SAFETY: the action provider takes the suggested elements and
            // returns a menu it keeps alive; UIKit copies the block. No
            // identifier and no preview controller.
            Some(unsafe {
                UIContextMenuConfiguration::configurationWithIdentifier_previewProvider_actionProvider(
                    None,
                    std::ptr::null_mut(),
                    RcBlock::as_ptr(&provider),
                    mtm,
                )
            })
        }

        /// Asks the framework for the icons of the request just shown, at the
        /// scale of the view; each is set on the open menu when it arrives.
        fn request_icons(&self, icons: Vec<(u32, Rc<dyn IPlatformMenuIcon>)>) {
            self.images.borrow_mut().clear();
            let Some(view) = self.view.load() else { return };
            let ui_view: &UIView = &view;
            let scale = ui_view.contentScaleFactor();
            let generation = self.state.generation();
            for (id, icon) in icons {
                let template = icon.is_template();
                let this = self.this.clone();
                icon.request_image(
                    scale,
                    Box::new(move |image| {
                        let (Some(this), Some(image)) = (this.upgrade(), image) else { return };
                        if this.state.generation() != generation || !this.state.is_open() {
                            return;
                        }
                        let Some(ui_image) = ui_image(&image, scale, template) else { return };
                        this.images.borrow_mut().insert(id, ui_image);
                        this.show_images();
                    }),
                );
            }
        }

        /// Sets the images that arrived on the open menu.
        fn show_images(&self) {
            match self.state.presentation() {
                Presentation::ContextMenu => {
                    let images = self.images.borrow().clone();
                    let update = RcBlock::new(move |visible: NonNull<UIMenu>| -> NonNull<UIMenu> {
                        // SAFETY: UIKit passes a menu that lives for the call.
                        let visible = unsafe { visible.as_ref() };
                        let updated = with_images(visible, &images);
                        // The menu is returned autoreleased: UIKit retains the one it shows.
                        NonNull::new(Retained::autorelease_ptr(updated)).expect("an autoreleased menu")
                    });
                    // SAFETY: the block takes each visible menu and returns
                    // the menu to show instead; UIKit calls it during the call.
                    unsafe { self.context_interaction.updateVisibleMenuWithBlock(&update) };
                }
                Presentation::EditMenu => {
                    if let Some(interaction) = self.edit_interaction.borrow().clone() {
                        // The delegate builds the menu again, with the images.
                        interaction.reloadVisibleMenu();
                    }
                }
                Presentation::Awaiting | Presentation::Closed => {}
            }
        }

        /// The lifted preview: the region of the control in the view.
        fn preview(&self) -> Option<Retained<UITargetedPreview>> {
            let view = self.view.load()?;
            let mtm = MainThreadMarker::from(&*view);
            let target = self.target.get()?;
            let parameters = UIPreviewParameters::new(mtm);
            parameters.setVisiblePath(Some(&UIBezierPath::bezierPathWithRoundedRect_cornerRadius(
                target,
                PREVIEW_CORNER_RADIUS,
            )));
            Some(UITargetedPreview::initWithView_parameters(mtm.alloc(), &view, &parameters))
        }

        /// Shows the open request as the edit menu (iOS 16 and later);
        /// whether it is shown.
        fn present_edit_menu(&self) -> bool {
            let Some(view) = self.view.load() else { return false };
            let Some(request) = self.state.request() else { return false };
            if AnyClass::get(c"UIEditMenuInteraction").is_none() {
                return false;
            }
            let mtm = MainThreadMarker::from(&*view);
            let interaction = self
                .edit_interaction
                .borrow_mut()
                .get_or_insert_with(|| {
                    let interaction = UIEditMenuInteraction::initWithDelegate(
                        mtm.alloc(),
                        Some(ProtocolObject::from_ref(&*self.delegate)),
                    );
                    let ui_view: &UIView = &view;
                    ui_view.addInteraction(ProtocolObject::from_ref(&*interaction));
                    interaction
                })
                .clone();
            let anchor = request.anchor;
            let point = CGPoint::new(anchor.x + anchor.width / 2.0, anchor.y + anchor.height / 2.0);
            // SAFETY: a configuration without an identifier, on the main thread.
            let configuration = unsafe { UIEditMenuConfiguration::configurationWithIdentifier_sourcePoint(None, point, mtm) };
            interaction.presentEditMenuWithConfiguration(&configuration);
            true
        }
    }

    /// The element under `point` and the bounds, in the view, of the control
    /// whose context menu it would show.
    fn context_target(view: &FerroView, point: Point) -> Option<(Ref<InputElement>, Option<Rect>)> {
        let top_level = view.top_level();
        let element = top_level.input_hit_test(point)?;
        let mut current: Option<Ref<Visual>> = Some(element.clone().upcast::<Visual>());
        let mut bounds = None;
        while let Some(visual) = current {
            if let Some(control) = visual.clone().cast::<Control>() {
                if control.context_flyout().is_some() || control.context_menu().is_some() {
                    let size = control.bounds();
                    bounds = control
                        .transform_to_visual(&top_level)
                        .map(|transform| Rect::new(0.0, 0.0, size.width, size.height).transform_to_aabb(transform));
                    break;
                }
            }
            current = visual.visual_parent();
        }
        Some((element, bounds))
    }

    impl IPlatformMenuImpl for IosPlatformMenu {
        fn show(&self, request: PlatformMenuRequest) -> bool {
            let icons = menu_icons(&request.items);
            let shown = self.show_request(request);
            if shown && !icons.is_empty() {
                self.request_icons(icons);
            }
            shown
        }

        fn hide(&self) {
            self.hide_menu();
        }

        fn is_open(&self) -> bool {
            self.state.is_open()
        }
    }

    impl IosPlatformMenu {
        /// Shows a request of the framework: whether the platform shows it.
        fn show_request(&self, request: PlatformMenuRequest) -> bool {
            match self.state.show(request, true) {
                ShowAction::Captured | ShowAction::Replaced => true,
                ShowAction::Await => {
                    let generation = NSNumber::new_u64(self.state.generation());
                    // SAFETY: the delegate responds to the selector, which
                    // takes a number; the run loop retains the delegate and
                    // the number until it runs.
                    let _: () = unsafe {
                        msg_send![
                            &*self.delegate,
                            performSelector: sel!(ferroAwaitElapsed:),
                            withObject: &*generation,
                            afterDelay: AWAIT_DELAY
                        ]
                    };
                    true
                }
                ShowAction::PresentEditMenu => {
                    if self.present_edit_menu() {
                        true
                    } else {
                        self.state.abandon();
                        false
                    }
                }
            }
        }

        fn hide_menu(&self) {
            match self.state.hide() {
                Some(Presentation::ContextMenu) => self.context_interaction.dismissMenu(),
                Some(Presentation::EditMenu) => {
                    if let Some(interaction) = self.edit_interaction.borrow().clone() {
                        interaction.dismissMenu();
                    }
                }
                _ => {}
            }
        }
    }

    ferroui_base::ferro_thread_local! {
        /// The native menu of the menu bar, and the items its commands run.
        static MAIN_MENU: RefCell<Option<WeakRef<NativeMenu>>> = const { RefCell::new(None) };
        static MAIN_MENU_ITEMS: RefCell<Vec<WeakRef<NativeMenuItem>>> = const { RefCell::new(Vec::new()) };
        /// The shortcuts of the key commands of the menu bar, which the key
        /// commands of the focused element's scope leave out.
        static MAIN_MENU_SHORTCUTS: RefCell<Vec<(KeyInput, KeyModifiers)>> = const { RefCell::new(Vec::new()) };
        /// The keys of the key commands the view answered last, by the number
        /// in their property list.
        static SCOPE_KEYS: RefCell<Vec<(Key, KeyModifiers)>> = const { RefCell::new(Vec::new()) };
    }

    /// The label of a shortcut of an element: its automation name, else the
    /// text of its header or its content, without the access key marker.
    fn shortcut_label(element: &StyledElement) -> Option<String> {
        if let Some(name) = AutomationProperties::get_name(element).filter(|name| !name.trim().is_empty()) {
            return Some(name);
        }
        let text = if let Some(item) = element.downcast_ref::<MenuItem>() {
            item.header().and_then(|header| header.downcast_ref::<String>().cloned())
        } else if let Some(control) = element.downcast_ref::<ContentControl>() {
            control.content().and_then(|content| content.downcast_ref::<String>().cloned())
        } else {
            None
        };
        AccessText::remove_access_key_marker(text.as_deref()).filter(|text| !text.trim().is_empty())
    }

    /// The hot keys of the elements of a top level with their labels: the
    /// labels of the key bindings `HotKey` adds to the top level.
    fn hot_key_labels(top_level: &TopLevel) -> Vec<(KeyGesture, String)> {
        let mut labels = Vec::new();
        for element in top_level.get_logical_descendants() {
            let Some(gesture) = HotKeyManager::get_hot_key(&element) else { continue };
            if let Some(label) = shortcut_label(&element) {
                labels.push((gesture, label));
            }
        }
        labels
    }

    /// The labelled shortcuts of the focused element's scope: the key
    /// bindings of the focused element and of its ancestors whose command
    /// can run, labelled by the element that has them, and the hot keys of
    /// the top level, labelled by their elements.
    fn scope_shortcuts(top_level: &Ref<TopLevel>) -> Vec<(String, KeyGesture)> {
        let top_visual: Ref<Visual> = top_level.clone().upcast();
        let focused: Option<Ref<Visual>> =
            top_level.focus_manager().get_focused_element().map(|element| element.upcast::<Visual>());
        let mut hot_keys: Option<Vec<(KeyGesture, String)>> = None;
        let mut shortcuts = Vec::new();
        let mut current = Some(focused.unwrap_or_else(|| top_visual.clone()));
        while let Some(visual) = current {
            if let Some(element) = visual.downcast_ref::<InputElement>() {
                for binding in element.key_bindings().snapshot().iter() {
                    let (Some(gesture), Some(command)) = (binding.gesture(), binding.command()) else { continue };
                    if !command.can_execute(binding.command_parameter().as_ref()) {
                        continue;
                    }
                    let label = if visual == top_visual {
                        hot_keys
                            .get_or_insert_with(|| hot_key_labels(top_level))
                            .iter()
                            .find(|(hot_key, _)| *hot_key == gesture)
                            .map(|(_, label)| label.clone())
                    } else {
                        shortcut_label(element)
                    };
                    if let Some(label) = label {
                        shortcuts.push((label, gesture));
                    }
                }
            }
            current = visual.visual_parent();
        }
        shortcuts
    }

    /// The key commands of the focused element's scope of `view`: what the
    /// view answers to `keyCommands`. Nothing before the view has a top
    /// level or when the scope has no labelled shortcut.
    pub fn scope_key_commands_of(view: &FerroView) -> Option<Retained<NSArray<UIKeyCommand>>> {
        let mtm = MainThreadMarker::from(view);
        let top_level = view.try_top_level()?;
        let taken = MAIN_MENU_SHORTCUTS.with(|shortcuts| shortcuts.borrow().clone());
        let commands = scope_key_commands(scope_shortcuts(&top_level), &taken);
        SCOPE_KEYS.with(|keys| {
            *keys.borrow_mut() = commands.iter().map(|command| (command.key, command.modifiers)).collect();
        });
        if commands.is_empty() {
            return None;
        }
        let key_commands: Vec<Retained<UIKeyCommand>> = commands
            .iter()
            .enumerate()
            .map(|(index, command)| {
                let number = NSNumber::new_usize(index);
                let property_list: &AnyObject = &number;
                // SAFETY: the action is the one the view answers; the property
                // list is a number.
                unsafe {
                    UIKeyCommand::commandWithTitle_image_action_input_modifierFlags_propertyList(
                        &NSString::from_str(&command.title),
                        None,
                        sel!(ferroKeyCommand:),
                        &input_string(&command.input),
                        UIKeyModifierFlags(modifier_flags(command.modifiers)),
                        Some(property_list),
                        mtm,
                    )
                }
            })
            .collect();
        Some(NSArray::from_retained_slice(&key_commands))
    }

    /// Gives the keys of a key command of the scope to the framework as a key
    /// press, which the focused element and the key bindings handle as the
    /// press UIKit took: the `ferroKeyCommand:` action of the view.
    pub fn perform_scope_key_command(view: &FerroView, sender: Option<&AnyObject>) {
        let Some(command) = sender.and_then(|sender| sender.downcast_ref::<UICommand>()) else { return };
        let Some(index) = command.propertyList().and_then(|list| list.downcast::<NSNumber>().ok()) else { return };
        let keys = SCOPE_KEYS.with(|keys| keys.borrow().get(index.as_usize()).copied());
        if let Some((key, modifiers)) = keys {
            view.send_key_press(key, modifiers);
        }
    }

    /// The menu bar of the iPad for the native menu of a top level.
    pub struct IosNativeMenuExporter;

    impl INativeMenuExporter for IosNativeMenuExporter {
        fn set_native_menu(&self, menu: Option<Ref<NativeMenu>>) {
            MAIN_MENU.with(|main_menu| *main_menu.borrow_mut() = menu.map(|menu| menu.downgrade()));
            if let Some(mtm) = MainThreadMarker::new() {
                UIMenuSystem::mainSystem(mtm).setNeedsRebuild();
            }
        }
    }

    impl ITopLevelNativeMenuExporter for IosNativeMenuExporter {
        fn is_native_menu_exported(&self) -> bool {
            MainThreadMarker::new().is_some_and(|mtm| {
                let idiom = UIDevice::currentDevice(mtm).userInterfaceIdiom();
                idiom == UIUserInterfaceIdiom::Pad || idiom == UIUserInterfaceIdiom::Mac
            })
        }

        fn on_is_native_menu_exported_changed(&self, _handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
            Disposable::empty()
        }
    }

    /// The elements of a native menu: commands, key commands and sub-menus,
    /// in inline groups between separators.
    fn native_elements(
        menu: &NativeMenu,
        used: &mut Vec<(KeyInput, KeyModifiers)>,
        mtm: MainThreadMarker,
    ) -> Vec<Retained<UIMenuElement>> {
        menu.to_exporter_events_bridge().raise_needs_update();
        let mut groups: Vec<Vec<Retained<UIMenuElement>>> = vec![Vec::new()];
        for item in menu.iter() {
            if item.is::<NativeMenuItemSeparator>() {
                groups.push(Vec::new());
                continue;
            }
            let Some(item) = item.cast::<NativeMenuItem>() else { continue };
            if !item.is_visible() {
                continue;
            }
            let title = NSString::from_str(&menu_title(&item.header().unwrap_or_default()));
            let element: Retained<UIMenuElement> = if let Some(sub_menu) = item.menu() {
                let children = native_elements(&sub_menu, used, mtm);
                Retained::into_super(UIMenu::menuWithTitle_children(&title, &NSArray::from_retained_slice(&children), mtm))
            } else {
                let id = MAIN_MENU_ITEMS.with(|items| {
                    let mut items = items.borrow_mut();
                    items.push(item.downgrade());
                    items.len() - 1
                });
                let id = NSNumber::new_usize(id);
                let property_list: &AnyObject = &id;
                let shortcut = item.gesture().and_then(|gesture| {
                    let input = key_input(gesture.key())?;
                    let modifiers = gesture.key_modifiers();
                    let free = !is_reserved_shortcut(&input, modifiers)
                        && !used.iter().any(|(used_input, used_modifiers)| *used_input == input && *used_modifiers == modifiers);
                    free.then(|| {
                        used.push((input.clone(), modifiers));
                        (input, modifiers)
                    })
                });
                let command: Retained<UICommand> = match shortcut {
                    // SAFETY: the action is the one the application delegate
                    // answers; the property list is a number.
                    Some((input, modifiers)) => Retained::into_super(unsafe {
                        UIKeyCommand::commandWithTitle_image_action_input_modifierFlags_propertyList(
                            &title,
                            None,
                            sel!(ferroMenuCommand:),
                            &input_string(&input),
                            UIKeyModifierFlags(modifier_flags(modifiers)),
                            Some(property_list),
                            mtm,
                        )
                    }),
                    // SAFETY: as above.
                    None => unsafe {
                        UICommand::commandWithTitle_image_action_propertyList(
                            &title,
                            None,
                            sel!(ferroMenuCommand:),
                            Some(property_list),
                            mtm,
                        )
                    },
                };
                if item.toggle_type() != MenuItemToggleType::None && item.is_checked() {
                    command.setState(UIMenuElementState::On);
                }
                if !item.is_enabled() {
                    command.setAttributes(UIMenuElementAttributes::Disabled);
                }
                Retained::into_super(command)
            };
            groups.last_mut().expect("one group at least").push(element);
        }
        groups.retain(|group| !group.is_empty());
        if groups.len() <= 1 {
            return groups.into_iter().flatten().collect();
        }
        groups
            .into_iter()
            .map(|group| {
                Retained::into_super(UIMenu::menuWithTitle_image_identifier_options_children(
                    &NSString::new(),
                    None,
                    None,
                    UIMenuOptions::DisplayInline,
                    &NSArray::from_retained_slice(&group),
                    mtm,
                ))
            })
            .collect()
    }

    /// Builds the menus of the native menu into the main menu of the
    /// application, before its Window menu: from `buildMenuWithBuilder:` of
    /// the application delegate.
    pub fn build_main_menu(builder: &ProtocolObject<dyn UIMenuBuilder>, mtm: MainThreadMarker) {
        if builder.system() != UIMenuSystem::mainSystem(mtm) {
            return;
        }
        let Some(native_menu) = MAIN_MENU.with(|main_menu| main_menu.borrow().as_ref().and_then(|menu| menu.upgrade()))
        else {
            return;
        };
        MAIN_MENU_ITEMS.with(|items| items.borrow_mut().clear());
        MAIN_MENU_SHORTCUTS.with(|shortcuts| shortcuts.borrow_mut().clear());
        let mut used = Vec::new();
        for (index, item) in native_menu.iter().enumerate() {
            let Some(item) = item.cast::<NativeMenuItem>() else { continue };
            let Some(sub_menu) = item.menu().filter(|_| item.is_visible()) else { continue };
            let children = native_elements(&sub_menu, &mut used, mtm);
            let title = NSString::from_str(&menu_title(&item.header().unwrap_or_default()));
            let identifier = NSString::from_str(&format!("org.ferroui.menu.{index}"));
            let menu = UIMenu::menuWithTitle_image_identifier_options_children(
                &title,
                None,
                Some(&identifier),
                UIMenuOptions(0),
                &NSArray::from_retained_slice(&children),
                mtm,
            );
            // SAFETY: the identifier of the Window menu is a constant of UIKit.
            builder.insertSiblingMenu_beforeMenuForIdentifier(&menu, unsafe { UIMenuWindow });
        }
        MAIN_MENU_SHORTCUTS.with(|shortcuts| *shortcuts.borrow_mut() = used);
    }

    /// Runs the item of the menu bar a command of `sender` stands for: from
    /// the `ferroMenuCommand:` action of the application delegate.
    pub fn perform_main_menu_command(sender: Option<&AnyObject>) {
        let Some(command) = sender.and_then(|sender| sender.downcast_ref::<UICommand>()) else { return };
        let Some(id) = command.propertyList().and_then(|list| list.downcast::<NSNumber>().ok()) else { return };
        let item = MAIN_MENU_ITEMS.with(|items| items.borrow().get(id.as_usize()).and_then(|item| item.upgrade()));
        if let Some(item) = item.filter(|item| item.is_enabled()) {
            item.to_exporter_events_bridge().raise_clicked();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::rc::Rc;

    #[test]
    fn keys_have_the_inputs_of_key_commands() {
        assert_eq!(Some(KeyInput::Text("s".to_string())), key_input(Key::S));
        assert_eq!(Some(KeyInput::Text("0".to_string())), key_input(Key::D0));
        assert_eq!(Some(KeyInput::Text("9".to_string())), key_input(Key::D9));
        assert_eq!(Some(KeyInput::Function(5)), key_input(Key::F5));
        assert_eq!(Some(KeyInput::UpArrow), key_input(Key::Up));
        assert_eq!(Some(KeyInput::Text("\r".to_string())), key_input(Key::Enter));
        assert_eq!(Some(KeyInput::Text(",".to_string())), key_input(Key::OemComma));
        assert_eq!(None, key_input(Key::CapsLock));
        assert_eq!(None, key_input(Key::F13));
    }

    #[test]
    fn meta_is_the_command_key() {
        assert_eq!(1 << 20, modifier_flags(KeyModifiers::META));
        assert_eq!((1 << 20) | (1 << 17), modifier_flags(KeyModifiers::META | KeyModifiers::SHIFT));
        assert_eq!((1 << 18) | (1 << 19), modifier_flags(KeyModifiers::CONTROL | KeyModifiers::ALT));
        assert_eq!(0, modifier_flags(KeyModifiers::empty()));
    }

    #[test]
    fn the_shortcuts_of_the_system_menus_are_reserved() {
        let text = |text: &str| KeyInput::Text(text.to_string());
        assert!(is_reserved_shortcut(&text("c"), KeyModifiers::META));
        assert!(is_reserved_shortcut(&text("z"), KeyModifiers::META | KeyModifiers::SHIFT));
        assert!(is_reserved_shortcut(&text("q"), KeyModifiers::META));
        assert!(!is_reserved_shortcut(&text("s"), KeyModifiers::META));
        assert!(!is_reserved_shortcut(&text("c"), KeyModifiers::META | KeyModifiers::SHIFT));
        assert!(!is_reserved_shortcut(&KeyInput::Function(5), KeyModifiers::empty()));
    }

    #[test]
    fn titles_leave_out_the_access_key_marker() {
        assert_eq!("File", menu_title("_File"));
        assert_eq!("Save As", menu_title("Save _As"));
        assert_eq!("snake_case", menu_title("snake__case"));
    }

    fn item(id: u32) -> PlatformMenuEntry {
        PlatformMenuEntry::Item(PlatformMenuItem {
            id,
            text: format!("Item {id}"),
            access_key: None,
            icon: None,
            toggle_type: Default::default(),
            is_checked: false,
            is_enabled: true,
            keyboard_accelerator: None,
            keyboard_accelerator_text: None,
            items: Vec::new(),
        })
    }

    /// An icon that is never drawn.
    struct NoIcon;

    impl IPlatformMenuIcon for NoIcon {
        fn size(&self) -> ferroui_base::Size {
            ferroui_base::Size::new(16.0, 16.0)
        }

        fn is_template(&self) -> bool {
            true
        }

        fn request_image(
            &self,
            _scale: f64,
            done: Box<dyn FnOnce(Option<Rc<ferroui_base::platform::PlatformMenuImage>>)>,
        ) {
            done(None);
        }
    }

    fn item_with_icon(id: u32, items: Vec<PlatformMenuEntry>) -> PlatformMenuEntry {
        let PlatformMenuEntry::Item(mut item) = item(id) else { unreachable!() };
        item.icon = Some(Rc::new(NoIcon));
        item.items = items;
        PlatformMenuEntry::Item(item)
    }

    #[test]
    fn the_icons_of_sub_menus_are_asked_for_too() {
        let entries = vec![
            item(1),
            item_with_icon(2, Vec::new()),
            PlatformMenuEntry::Separator,
            item_with_icon(3, vec![item_with_icon(4, Vec::new()), item(5)]),
        ];
        let ids: Vec<u32> = menu_icons(&entries).into_iter().map(|(id, _)| id).collect();
        assert_eq!(ids, vec![2, 3, 4]);
    }

    #[test]
    fn action_identifiers_name_their_items() {
        assert_eq!(item_of_action_identifier(&action_identifier(42)), Some(42));
        assert_eq!(item_of_action_identifier("org.ferroui.menu.item.x"), None);
        assert_eq!(item_of_action_identifier("com.example.action"), None);
    }

    #[test]
    fn scope_key_commands_need_a_modifier_a_title_and_free_keys() {
        let save = KeyGesture::new(Key::S, KeyModifiers::META);
        let shortcuts = vec![
            ("Save".to_string(), save),
            // A second shortcut with the same keys.
            ("Save as".to_string(), save),
            // No Command, Control or Option: left to the text input.
            ("Next".to_string(), KeyGesture::new(Key::Tab, KeyModifiers::SHIFT)),
            // A shortcut of a system menu.
            ("Copy".to_string(), KeyGesture::new(Key::C, KeyModifiers::META)),
            // A shortcut of the menu bar.
            ("Open".to_string(), KeyGesture::new(Key::O, KeyModifiers::META)),
            // No title.
            (" ".to_string(), KeyGesture::new(Key::R, KeyModifiers::CONTROL)),
            ("Refresh".to_string(), KeyGesture::new(Key::F5, KeyModifiers::ALT)),
        ];
        let taken = vec![(KeyInput::Text("o".to_string()), KeyModifiers::META)];
        let commands = scope_key_commands(shortcuts, &taken);
        assert_eq!(
            commands,
            vec![
                ScopeKeyCommand {
                    title: "Save".to_string(),
                    input: KeyInput::Text("s".to_string()),
                    key: Key::S,
                    modifiers: KeyModifiers::META,
                },
                ScopeKeyCommand {
                    title: "Refresh".to_string(),
                    input: KeyInput::Function(5),
                    key: Key::F5,
                    modifiers: KeyModifiers::ALT,
                },
            ]
        );
    }

    #[test]
    fn separators_split_the_items_into_groups() {
        let entries =
            [PlatformMenuEntry::Separator, item(1), item(2), PlatformMenuEntry::Separator, PlatformMenuEntry::Separator, item(3)];
        let ids: Vec<Vec<u32>> = groups(&entries).iter().map(|group| group.iter().map(|item| item.id).collect()).collect();
        assert_eq!(vec![vec![1, 2], vec![3]], ids);
        assert!(groups(&[]).is_empty());
    }

    /// A request that records its closing.
    fn request(kind: PlatformMenuKind, log: &Rc<RefCell<Vec<String>>>, name: &'static str) -> PlatformMenuRequest {
        let closed = log.clone();
        let invoked = log.clone();
        PlatformMenuRequest {
            anchor: ferroui_base::Rect::new(10.0, 20.0, 0.0, 0.0),
            kind,
            items: vec![item(1)],
            invoked: Rc::new(move |id| invoked.borrow_mut().push(format!("{name} invoked {id}"))),
            closed: Rc::new(move || closed.borrow_mut().push(format!("{name} closed"))),
        }
    }

    #[test]
    fn a_pointer_menu_outside_the_interaction_is_the_edit_menu() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let state = MenuState::default();
        assert_eq!(ShowAction::PresentEditMenu, state.show(request(PlatformMenuKind::Pointer, &log, "a"), true));
        assert_eq!(Presentation::EditMenu, state.presentation());
        assert_eq!(Some(Presentation::EditMenu), state.hide());
        assert!(!state.is_open());
        assert_eq!(vec!["a closed"], *log.borrow());
        // Nothing to hide any more.
        assert_eq!(None, state.hide());
    }

    #[test]
    fn the_interaction_captures_the_menu_it_asks_for() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let state = MenuState::default();
        let mut action = None;
        state.capture(|| action = Some(state.show(request(PlatformMenuKind::Pointer, &log, "a"), true)));
        assert_eq!(Some(ShowAction::Captured), action);
        assert_eq!(Presentation::ContextMenu, state.presentation());
        // A second request while the context menu is open replaces the first.
        assert_eq!(ShowAction::Replaced, state.show(request(PlatformMenuKind::Touch, &log, "b"), true));
        assert_eq!(vec!["a closed"], *log.borrow());
        // A captured menu closes when the framework closes it.
        assert_eq!(Some(Presentation::ContextMenu), state.hide());
        assert_eq!(vec!["a closed", "b closed"], *log.borrow());
    }

    #[test]
    fn a_long_press_waits_for_the_interaction_which_adopts_it() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let state = MenuState::default();
        assert_eq!(ShowAction::Await, state.show(request(PlatformMenuKind::Touch, &log, "a"), true));
        let generation = state.generation();
        assert!(state.adopt());
        assert_eq!(Presentation::ContextMenu, state.presentation());
        // The delay is over: the menu is the context menu's already.
        assert!(!state.await_elapsed(generation));
        // The press ends as cancelled when the interaction takes it: the
        // close of the framework that follows is ignored.
        assert_eq!(None, state.hide());
        assert!(state.is_open());
        // The context menu ends.
        assert_eq!(Some(()), state.closed());
        assert_eq!(vec!["a closed"], *log.borrow());
    }

    #[test]
    fn a_long_press_the_interaction_does_not_take_opens_as_the_edit_menu() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let state = MenuState::default();
        assert_eq!(ShowAction::Await, state.show(request(PlatformMenuKind::Touch, &log, "a"), true));
        let old_generation = state.generation();
        assert_eq!(ShowAction::Await, state.show(request(PlatformMenuKind::Touch, &log, "b"), true));
        // The delay of the first request does nothing for the second.
        assert!(!state.await_elapsed(old_generation));
        assert!(state.await_elapsed(state.generation()));
        assert_eq!(Presentation::EditMenu, state.presentation());
        // Without the interaction a long press is the edit menu at once.
        let other = MenuState::default();
        assert_eq!(ShowAction::PresentEditMenu, other.show(request(PlatformMenuKind::Touch, &log, "c"), false));
    }

    #[test]
    fn an_abandoned_request_is_not_told_it_closed() {
        let log = Rc::new(RefCell::new(Vec::new()));
        let state = MenuState::default();
        state.show(request(PlatformMenuKind::Pointer, &log, "a"), true);
        state.abandon();
        assert!(!state.is_open());
        assert_eq!(Presentation::Closed, state.presentation());
        assert!(log.borrow().is_empty());
    }
}
