//! Composing controls: a child goes where the parent holds its children, as the builders of the
//! declarative Rust API place them (`ferroui-view`, `mount.rs`): the `Children` of a panel, the
//! `Items` of an items control, the `Content` of a content control (a window included) or of a
//! content presenter, the `Child` of a decorator or of a popup.

use crate::error::{status, Error, Result};
use crate::handles;
use crate::thread;
use crate::{
    FerroHandle, FerroStatus, FERRO_INVALID_STATE, FERRO_INVALID_VALUE, FERRO_NOT_FOUND, FERRO_NOT_SUPPORTED, FERRO_TYPE_MISMATCH,
};
use ferroui_base::{FerroObject, Ref, StyledElement};
use ferroui_controls::presenters::ContentPresenter;
use ferroui_controls::primitives::Popup;
use ferroui_controls::{ContentControl, Control, Decorator, ItemsControl, NativeMenu, NativeMenuItemBase, Panel};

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

fn objects(parent: FerroHandle, child: FerroHandle) -> Result<(Ref<FerroObject>, Ref<FerroObject>)> {
    thread::check()?;
    Ok((handles::get(parent)?, handles::get(child)?))
}

/// `child` as a control: the child of every parent but a native menu.
fn control(child: &Ref<FerroObject>) -> Result<Ref<Control>> {
    child
        .cast::<Control>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a control", child.get_type().name())))
}

/// `child` as an item of a native menu (a `NativeMenuItem` or a `NativeMenuItemSeparator`).
fn menu_item(child: &Ref<FerroObject>) -> Result<Ref<NativeMenuItemBase>> {
    child.cast::<NativeMenuItemBase>().ok_or_else(|| {
        Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not an item of a native menu", child.get_type().name()))
    })
}

/// Adds `item` at the end of the items of `menu`: an item belongs to one menu, and a menu cannot hold the item
/// whose submenu it is, or one above it (the framework would recurse through the cycle).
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

/// Adds the control `child` to the children of `parent`: at the end of the `Children` of a panel
/// or of the `Items` of an items control, or the `NativeMenuItem` or `NativeMenuItemSeparator` `child` at
/// the end of the `Items` of a `NativeMenu` (an item belongs to one menu: [`FERRO_INVALID_STATE`]); as the one `Content` of a content control (a window)
/// or of a content presenter, or the `Child` of a decorator or a popup, which must not hold one
/// yet ([`FERRO_INVALID_STATE`]). A control cannot be added to itself or below itself
/// ([`FERRO_INVALID_VALUE`]). The parent holds its own reference: the handle of the child can be
/// released afterwards. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_add_child(parent: FerroHandle, child: FerroHandle) -> FerroStatus {
    status(|| {
        let (parent, child) = objects(parent, child)?;
        if let Some(menu) = parent.cast::<NativeMenu>() {
            return add_menu_item(&menu, &child);
        }
        let child = control(&child)?;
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

/// Removes the control `child` from the children of `parent` (see [`ferro_add_child`]);
/// [`FERRO_NOT_FOUND`] if it is not one of them. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_remove_child(parent: FerroHandle, child: FerroHandle) -> FerroStatus {
    status(|| {
        let (parent, child) = objects(parent, child)?;
        if let Some(menu) = parent.cast::<NativeMenu>() {
            return match menu.items().remove(&menu_item(&child)?) {
                true => Ok(()),
                false => Err(Error::new(FERRO_NOT_FOUND, "the item is not in the menu")),
            };
        }
        let child = control(&child)?;
        let holds = |held: Option<Ref<Control>>| held.is_some_and(|held| held.ptr_eq(&child));
        let removed = match Host::of(&parent)? {
            Host::Panel(panel) => panel.children().remove(child.clone()),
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
