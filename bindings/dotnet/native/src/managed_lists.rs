//! Lists of elements a control holds beside its children, as the commands of a command bar: .NET gives those an application fills, and reads
//! the ones FerroUI fills (`managed_trees.rs` has their numbers).

use crate::managed::{managed_of, status_of};
use crate::managed_trees::{change_of, coming, give_children, ChildList, TreeChild, GIVEN_PAGES, KNOWN_ITEMS, MODAL_PAGES, OPENED_POPUPS, OVERFLOW_COMMANDS, OWN_ITEMS, PAGES, PRIMARY_COMMANDS, SHOWN_COMMANDS};
use crate::store::taking;
use ferroui_base::collections::NotifyCollectionChangedAction;
use ferroui_base::{FerroObject, ObjectType, Ref, Upcast};
use ferroui_capi::{FerroStatus, FERRO_OK};
use ferroui_controls::{language_binding, CommandBar, CommandBarButton, CommandBarSeparator, CommandBarToggleButton, ICommandBarElement, ItemsControl, MenuFlyout, MultiPage, NavigationPage, Page, PageList, TopLevel};
use std::cell::Cell;
use std::rc::Rc;

/// A control of an application that is a command of its own kind.
struct OwnCommand {
    object: Ref<FerroObject>,
    is_compact: Cell<bool>,
    is_in_overflow: Cell<bool>,
}

impl ICommandBarElement for OwnCommand {
    fn is_compact(&self) -> bool {
        self.is_compact.get()
    }

    fn set_is_compact(&self, value: bool) {
        self.is_compact.set(value);
    }

    fn is_in_overflow(&self) -> bool {
        self.is_in_overflow.get()
    }

    fn set_is_in_overflow(&self, value: bool) {
        self.is_in_overflow.set(value);
    }

    fn as_object(&self) -> Option<&FerroObject> {
        Some(&self.object)
    }
}

fn command_of(object: Ref<FerroObject>) -> Rc<dyn ICommandBarElement> {
    if let Some(button) = object.downcast_ref::<CommandBarButton>() {
        button.as_command_bar_element()
    } else if let Some(button) = object.downcast_ref::<CommandBarToggleButton>() {
        button.as_command_bar_element()
    } else if let Some(separator) = object.downcast_ref::<CommandBarSeparator>() {
        separator.as_command_bar_element()
    } else {
        Rc::new(OwnCommand { object, is_compact: Cell::new(false), is_in_overflow: Cell::new(false) })
    }
}

/// The elements of a list FerroUI fills; `None` where the object has no such list.
pub(crate) fn elements_of(object: &FerroObject, which: i32) -> Option<Rc<Vec<Ref<FerroObject>>>> {
    fn all<T: ObjectType + Upcast<FerroObject>>(found: impl IntoIterator<Item = Ref<T>>) -> Rc<Vec<Ref<FerroObject>>> {
        Rc::new(found.into_iter().map(Ref::upcast).collect())
    }
    match which {
        OPENED_POPUPS => object.downcast_ref::<TopLevel>().map(|top| all(top.opened_popups())),
        PAGES => object.downcast_ref::<NavigationPage>().map(|page| all(page.navigation_stack().iter().cloned())),
        MODAL_PAGES => object.downcast_ref::<NavigationPage>().map(|page| all(page.modal_stack().iter().cloned())),
        _ => None,
    }
}

/// A list of the commands of a command bar, by its number.
struct Commands<'a>(&'a CommandBar, i32);

impl ChildList for Commands<'_> {
    unsafe fn give(&self, from: usize, children: *mut TreeChild, room: usize) -> i32 {
        let Self(bar, which) = self;
        let commands = match *which {
            SHOWN_COMMANDS => bar.visible_primary_commands(),
            OVERFLOW_COMMANDS => bar.overflow_items(),
            _ => return 0,
        };
        let shown = commands.snapshot().iter().filter_map(|command| Some(command.as_object()?.to_ref())).collect();
        // SAFETY: the caller's.
        unsafe { give_children::<FerroObject>(Some(Rc::new(shown)), from, children, room) }
    }

    /// Gives the bar its commands, or the secondary ones, as .NET has them: one change, and none where it has the same.
    fn change(&self, _: &FerroObject, _: i32, _: &[*const FerroObject], came: &[*const FerroObject]) -> Result<FerroStatus, FerroStatus> {
        let Self(bar, which) = self;
        // SAFETY: the caller's: all of them are objects.
        let commands: Vec<_> = came.iter().map(|command| command_of(unsafe { &**command }.to_ref())).collect();
        Ok(status_of(|| {
            let list = if *which == PRIMARY_COMMANDS { bar.primary_commands() } else { bar.secondary_commands() };
            list.replace_all(commands);
        }))
    }

    fn move_children(&self, _: usize, _: usize, _: usize) {}
}

/// The lists of a command bar.
pub(crate) fn lists_of_bar(object: &FerroObject, which: i32, with: &mut dyn FnMut(&dyn ChildList)) {
    if let Some(bar) = object.downcast_ref::<CommandBar>().filter(|_| (PRIMARY_COMMANDS..=OVERFLOW_COMMANDS).contains(&which)) {
        with(&Commands(bar, which));
    }
}

// Where the pages of .NET change (`ferro_avalonia_tree_change`), where that is no place in the list.
/// The list has other pages.
const ALL_PAGES: i32 = -1;
/// It is another list.
const ANOTHER_LIST: i32 = -2;
/// There is none.
const NO_LIST: i32 = -3;

/// The pages .NET gives a page with several of them. A list of .NET has one of FerroUI, which has its changes: one each, as the page tells them.
struct GivenPages<'a>(&'a MultiPage);

impl ChildList for GivenPages<'_> {
    unsafe fn give(&self, from: usize, children: *mut TreeChild, room: usize) -> i32 {
        // SAFETY: the caller's.
        unsafe { give_children(self.0.pages().map(|pages| pages.snapshot()), from, children, room) }
    }

    fn change(&self, object: &FerroObject, at: i32, gone: &[*const FerroObject], came: &[*const FerroObject]) -> Result<FerroStatus, FerroStatus> {
        let Self(page) = self;
        let place = MultiPage::pages_property();
        let give = |pages| Ok(status_of(|| taking(object, place.as_property(), || page.set_current_value(place, pages))));
        // A navigation page has the pages of its stack, and refuses others: .NET takes its list back then, for none.
        if object.is::<NavigationPage>() {
            return if at == NO_LIST { Ok(FERRO_OK) } else { give(Some(PageList::from_items(Vec::new()))) };
        }
        match page.pages() {
            _ if at == NO_LIST => give(None),
            Some(pages) if at == ALL_PAGES => {
                let came = coming::<Page>(object, came)?;
                Ok(status_of(|| {
                    pages.replace_all(came);
                }))
            }
            Some(pages) if at != ANOTHER_LIST => match (usize::try_from(at), gone, came) {
                // One for another is one change.
                (Ok(place), [_], [_]) if place < pages.count() => {
                    let came = coming::<Page>(object, came)?;
                    Ok(status_of(|| came.into_iter().for_each(|page| pages.set(place, page))))
                }
                _ => change_of(object, &pages, at, gone, came),
            },
            _ => give(Some(PageList::from_items(coming::<Page>(object, came)?))),
        }
    }

    fn move_children(&self, from: usize, count: usize, to: usize) {
        if let Some(pages) = self.0.pages() {
            pages.move_range(from, count, to);
        }
    }
}

/// The pages of a page with several.
pub(crate) fn lists_of_pages(object: &FerroObject, which: i32, with: &mut dyn FnMut(&dyn ChildList)) {
    if let Some(page) = object.downcast_ref::<MultiPage>().filter(|_| which == GIVEN_PAGES) {
        with(&GivenPages(page));
    }
}

/// The items a control has itself, as those a theme gives it.
pub(crate) fn lists_of_items(object: &FerroObject, which: i32, with: &mut dyn FnMut(&dyn ChildList)) {
    let control = object.downcast_ref::<ItemsControl>().filter(|_| matches!(which, OWN_ITEMS | KNOWN_ITEMS));
    if let Some(items) = control.and_then(language_binding::known_items) {
        with(&*items);
    }
}

/// Those of a menu. A theme leaves them for the first who asks for them, which is no one who only reads.
pub(crate) fn lists_of_menu(object: &FerroObject, which: i32, with: &mut dyn FnMut(&dyn ChildList)) {
    let Some(menu) = object.downcast_ref::<MenuFlyout>() else { return };
    let items = match which {
        OWN_ITEMS => language_binding::items_of_menu(menu),
        KNOWN_ITEMS => language_binding::known_items_of_menu(menu),
        _ => None,
    };
    if let Some(items) = items {
        with(&*items);
    }
}

/// Tells .NET each change of the commands a command bar shows (`children_changed`). One that moves is told by its new place and the one it
/// had, and -1 that came.
pub(crate) fn connect(object: &Ref<FerroObject>, bar: &CommandBar) {
    for (which, list) in [(SHOWN_COMMANDS, bar.visible_primary_commands()), (OVERFLOW_COMMANDS, bar.overflow_items())] {
        let weak = object.downgrade();
        list.add_collection_changed(Rc::new(move |e| {
            let Some(object) = weak.upgrade() else { return };
            let Some((data, calls)) = managed_of(&object) else { return };
            let (at, removed, added) = match e.action {
                NotifyCollectionChangedAction::Move => (e.new_starting_index, e.old_starting_index, -1),
                NotifyCollectionChangedAction::Remove => (e.old_starting_index, e.old_items.len() as i32, 0),
                _ => (e.new_starting_index, 0, e.new_items.len() as i32),
            };
            // SAFETY: .NET gave the function and the data for this object.
            unsafe { (calls.children_changed)(data, which, at, removed, added) };
        }));
    }
}
