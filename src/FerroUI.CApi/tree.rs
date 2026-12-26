//! Composing controls: a child goes where the parent holds its children, as the builders of the
//! declarative Rust API place them (`ferroui-view`, `mount.rs`): the `Children` of a panel, the
//! `Items` of an items control, the `Content` of a content control (a window included) or of a
//! content presenter, the `Child` of a decorator or of a popup.
//!
//! A `NativeMenu` holds the items of a native menu: a `NativeMenuItem` or `NativeMenuItemSeparator`
//! child goes at the end of its `Items`, and comes out of them again. A menu holds no controls, so
//! the two calls refuse it as they refuse any other parent of the kind, and their refusal goes to
//! the code of the menus ([`refused`]). With the tables of types (the full mode) it goes there
//! directly. In the by-use mode (docs/c-abi.md, section 16) the entries of the menu classes
//! ([`install_menus`], called by `ferro_type_native_menu()` and the entries of the items) make it go
//! there, so that a library or a program that names no menu class links none of that code. All of it
//! is the area `native-menus` (its Cargo feature, docs/c-abi.md, section 17.1): without the feature
//! the two calls are those of the controls alone.

use crate::error::{status, Error, Result};
use crate::handles;
use crate::thread;
use crate::{
    FerroHandle, FerroStatus, FERRO_INVALID_STATE, FERRO_INVALID_VALUE, FERRO_NOT_FOUND, FERRO_NOT_SUPPORTED, FERRO_TYPE_MISMATCH,
};
use ferroui_base::{FerroObject, Ref, StyledElement};
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::Popup;
use ferroui_controls::{ContentControl, Control, Decorator, ItemsControl, Panel};
#[cfg(feature = "native-menus")]
use ferroui_controls::{NativeMenu, NativeMenuItemBase};

/// Where a parent holds its children.
enum Host {
    Panel(Ref<Panel>),
    Items(Ref<ItemsControl>),
    Content(Ref<ContentControl>),
    Presenter(Ref<ContentPresenter>),
    Decorator(Ref<Decorator>),
    Popup(Ref<Popup>),
}

impl Host {
    fn of(parent: &Ref<FerroObject>) -> Result<Host> {
        // A popup first: it shows its child in a root of its own.
        if let Some(popup) = parent.cast::<Popup>() {
            return Ok(Host::Popup(popup));
        }
        if let Some(panel) = parent.cast::<Panel>() {
            return Ok(Host::Panel(panel));
        }
        if let Some(items) = parent.cast::<ItemsControl>() {
            return Ok(Host::Items(items));
        }
        if let Some(content) = parent.cast::<ContentControl>() {
            return Ok(Host::Content(content));
        }
        if let Some(presenter) = parent.cast::<ContentPresenter>() {
            return Ok(Host::Presenter(presenter));
        }
        if let Some(decorator) = parent.cast::<Decorator>() {
            return Ok(Host::Decorator(decorator));
        }
        Err(Error::new(FERRO_NOT_SUPPORTED, format!("a {} holds no children", parent.get_type().name())))
    }
}

fn objects(parent: FerroHandle, child: FerroHandle) -> Result<(Ref<FerroObject>, Ref<Control>)> {
    thread::check()?;
    let parent = handles::get(parent)?;
    let child = handles::get(child)?;
    let child = child
        .cast::<Control>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a control", child.get_type().name())))?;
    Ok((parent, child))
}

/// Whether `child` is `parent` or one of its ancestors: adding it would make a cycle of the tree,
/// which the framework does not check (finding the root of such a tree never ends).
fn is_ancestor_or_self(child: &Ref<Control>, parent: &Ref<FerroObject>) -> bool {
    let Some(child) = child.cast::<StyledElement>() else { return false };
    let mut current = parent.cast::<StyledElement>();
    while let Some(element) = current {
        if element.ptr_eq(&child) {
            return true;
        }
        current = element.parent();
    }
    false
}

#[cold]
fn occupied(parent: &Ref<FerroObject>) -> Error {
    Error::new(FERRO_INVALID_STATE, format!("the {} already holds its one child", parent.get_type().name()))
}

/// The status of [`ferro_add_child`] (`add`) or [`ferro_remove_child`] for `parent` and `child`
/// from the body of the parents that hold controls: without the area `native-menus` the status of
/// the body alone, so the two calls are those of the controls.
#[cfg(not(feature = "native-menus"))]
macro_rules! children_status {
    ($parent:expr, $child:expr, $add:expr, $body:expr) => {
        status($body)
    };
}

/// With the area `native-menus`: a refusal of the body goes to the items of native menus
/// ([`with_menus`]).
#[cfg(feature = "native-menus")]
macro_rules! children_status {
    ($parent:expr, $child:expr, $add:expr, $body:expr) => {
        status(|| with_menus(($body)(), $parent, $child, $add))
    };
}

/// Adds the control `child` to the children of `parent`: at the end of the `Children` of a panel
/// or of the `Items` of an items control, or the `NativeMenuItem` or `NativeMenuItemSeparator` `child` at
/// the end of the `Items` of a `NativeMenu` (an item belongs to one menu: [`FERRO_INVALID_STATE`]); as the one `Content` of a content control (a window)
/// or of a content presenter, or the `Child` of a decorator or a popup, which must not hold one
/// yet ([`FERRO_INVALID_STATE`]). A control cannot be added to itself or below itself
/// ([`FERRO_INVALID_VALUE`]). The parent holds its own reference: the handle of the child can be
/// released afterwards. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_add_child(parent: FerroHandle, child: FerroHandle) -> FerroStatus {
    children_status!(parent, child, true, || {
        let (parent, child) = objects(parent, child)?;
        if is_ancestor_or_self(&child, &parent) {
            return Err(Error::new(FERRO_INVALID_VALUE, "a control cannot be a child of itself or of one of its descendants"));
        }
        match Host::of(&parent)? {
            Host::Panel(panel) => panel.children().add(child),
            Host::Items(items) => {
                items.items().add(Some(Control::boxed(child)));
            }
            Host::Content(content) => {
                if content.content().is_some() {
                    return Err(occupied(&parent));
                }
                content.set_content(Some(Control::boxed(child)));
            }
            Host::Presenter(presenter) => {
                if presenter.content().is_some() {
                    return Err(occupied(&parent));
                }
                presenter.set_content(Some(Control::boxed(child)));
            }
            Host::Decorator(decorator) => {
                if decorator.child().is_some() {
                    return Err(occupied(&parent));
                }
                decorator.set_child(child);
            }
            Host::Popup(popup) => {
                if popup.child().is_some() {
                    return Err(occupied(&parent));
                }
                popup.set_child(child);
            }
        }
        Ok(())
    })
}

/// Where a child is among the children of a panel, searched from both ends: those that are removed one after the other
/// are the first or the last ones.
fn place_of(children: &[Ref<Control>], child: &Ref<Control>) -> Option<usize> {
    let count = children.len();
    (0..count.div_ceil(2)).find_map(|near| {
        let far = count - 1 - near;
        if children[near].ptr_eq(child) {
            Some(near)
        } else {
            children[far].ptr_eq(child).then_some(far)
        }
    })
}

/// Removes the control `child` from the children of `parent` (see [`ferro_add_child`]);
/// [`FERRO_NOT_FOUND`] if it is not one of them. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_remove_child(parent: FerroHandle, child: FerroHandle) -> FerroStatus {
    children_status!(parent, child, false, || {
        let (parent, child) = objects(parent, child)?;
        let holds = |held: Option<Ref<Control>>| held.is_some_and(|held| held.ptr_eq(&child));
        let removed = match Host::of(&parent)? {
            Host::Panel(panel) => {
                let children = panel.children();
                let place = place_of(&children.snapshot(), &child);
                if let Some(place) = place {
                    children.remove_at(place);
                }
                place.is_some()
            }
            // Items compare by value, and a control by identity.
            Host::Items(items) => items.items().remove(&Some(Control::boxed(child.clone()))),
            Host::Content(content) => {
                let held = content.content().and_then(|value| Control::from_boxed(&value));
                let removed = holds(held);
                if removed {
                    content.set_content(None);
                }
                removed
            }
            Host::Presenter(presenter) => {
                let held = presenter.content().and_then(|value| Control::from_boxed(&value));
                let removed = holds(held);
                if removed {
                    presenter.set_content(None);
                }
                removed
            }
            Host::Decorator(decorator) => {
                let removed = holds(decorator.child());
                if removed {
                    decorator.set_child(None::<Ref<Control>>);
                }
                removed
            }
            Host::Popup(popup) => {
                let removed = holds(popup.child());
                if removed {
                    popup.set_child(None::<Ref<Control>>);
                }
                removed
            }
        };
        if removed {
            Ok(())
        } else {
            Err(Error::new(FERRO_NOT_FOUND, "the control is not a child of the parent"))
        }
    })
}

/// The items of native menus in [`ferro_add_child`] and [`ferro_remove_child`], in the by-use mode:
/// empty until an entry of a menu class fills it ([`install_menus`]), so a library or a program
/// that names no menu class links none of that code (docs/c-abi.md, section 17.2). The tables of
/// types know every class from the start, and reach it directly.
#[cfg(all(feature = "native-menus", not(feature = "type-tables")))]
static MENUS: std::sync::atomic::AtomicPtr<()> = std::sync::atomic::AtomicPtr::new(std::ptr::null_mut());

/// The `result` of [`ferro_add_child`] (`add`) or [`ferro_remove_child`] for the parents that hold
/// controls, with a refusal handed to the items of native menus ([`refused`]).
#[cfg(feature = "native-menus")]
#[inline(always)]
fn with_menus(result: Result<()>, parent: FerroHandle, child: FerroHandle, add: bool) -> Result<()> {
    result.or_else(|error| refused(error, parent, child, add))
}

/// What [`ferro_add_child`] (`add`) or [`ferro_remove_child`] returns for its refusal `error` of
/// `parent` and `child`: the refusal, unless the parent is a `NativeMenu`, whose items the code of
/// the menus adds and removes. Out of line, so the calls only pass their refusal on.
#[cfg(feature = "native-menus")]
#[cold]
#[inline(never)]
fn refused(error: Error, parent: FerroHandle, child: FerroHandle, add: bool) -> Result<()> {
    #[cfg(feature = "type-tables")]
    {
        menu_edit(error, parent, child, add)
    }
    #[cfg(not(feature = "type-tables"))]
    {
        // Through `black_box`: the optimizer would otherwise see that the one value ever stored is
        // `menu_edit` and call it directly, which would link it into every program.
        let edit = std::hint::black_box(&MENUS).load(std::sync::atomic::Ordering::Acquire);
        if edit.is_null() {
            return Err(error);
        }
        // SAFETY: only `install_menus` stores, and it stores a `MenuEdit`.
        let edit = unsafe { std::mem::transmute::<*mut (), MenuEdit>(edit) };
        edit(error, parent, child, add)
    }
}

/// What [`refused`] calls with a refusal of `ferro_add_child` (`add`) or `ferro_remove_child`.
#[cfg(all(feature = "native-menus", not(feature = "type-tables")))]
type MenuEdit = fn(error: Error, parent: FerroHandle, child: FerroHandle, add: bool) -> Result<()>;

/// Makes `ferro_add_child` and `ferro_remove_child` take the items of native menus in the by-use
/// mode: the entries of the menu classes call it (`api_types.rs`, written by `tests/types_tests.rs`).
/// With the tables of types they take them from the start.
#[inline]
pub(crate) fn install_menus() {
    #[cfg(all(feature = "native-menus", not(feature = "type-tables")))]
    MENUS.store(menu_edit as MenuEdit as *mut (), std::sync::atomic::Ordering::Release);
}

/// The result of `ferro_add_child` (`add`) or `ferro_remove_child` for their refusal `error` of
/// `parent` and `child`: the change of the items of a `NativeMenu` parent, else the refusal.
#[cfg(feature = "native-menus")]
fn menu_edit(error: Error, parent: FerroHandle, child: FerroHandle, add: bool) -> Result<()> {
    // A child that is not a control, or a parent that holds none: both handles were found on the
    // UI thread before either refusal.
    if error.code != FERRO_TYPE_MISMATCH && error.code != FERRO_NOT_SUPPORTED {
        return Err(error);
    }
    let Some(menu) = handles::get(parent)?.cast::<NativeMenu>() else {
        return Err(error);
    };
    let child = handles::get(child)?;
    if add {
        add_menu_item(&menu, &child)
    } else {
        match menu.items().remove(&menu_item(&child)?) {
            true => Ok(()),
            false => Err(Error::new(FERRO_NOT_FOUND, "the item is not in the menu")),
        }
    }
}

/// `child` as an item of a native menu (a `NativeMenuItem` or a `NativeMenuItemSeparator`).
#[cfg(feature = "native-menus")]
fn menu_item(child: &Ref<FerroObject>) -> Result<Ref<NativeMenuItemBase>> {
    child.cast::<NativeMenuItemBase>().ok_or_else(|| {
        Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not an item of a native menu", child.get_type().name()))
    })
}

/// Adds `item` at the end of the items of `menu`: an item belongs to one menu, and a menu cannot hold the item
/// whose submenu it is, or one above it (the framework would recurse through the cycle).
#[cfg(feature = "native-menus")]
fn add_menu_item(menu: &Ref<NativeMenu>, item: &Ref<FerroObject>) -> Result<()> {
    let item = menu_item(item)?;
    if item.parent().is_some() {
        return Err(Error::new(FERRO_INVALID_STATE, "the menu item already belongs to a menu"));
    }
    let mut holder = menu.parent();
    while let Some(above) = holder {
        let above = above.upcast::<NativeMenuItemBase>();
        if above.ptr_eq(&item) {
            return Err(Error::new(FERRO_INVALID_VALUE, "a menu cannot hold the item whose submenu it is"));
        }
        holder = above.parent().and_then(|menu| menu.parent());
    }
    menu.add(item);
    Ok(())
}
