//! The jump list of the application over a test double of the platform's service: nothing
//! reaches the taskbar, the Dock, the launcher or the home screen of the system.

use super::*;
use ferroui_platform_core::FerroLocator;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// A jump list service that records the lists it is given.
#[derive(Default)]
struct RecordingJumpList {
    supported: Cell<bool>,
    refuse: Cell<bool>,
    saved: RefCell<Vec<JumpList>>,
}

impl IJumpListImpl for RecordingJumpList {
    fn is_supported(&self) -> bool {
        self.supported.get()
    }

    fn save(&self, list: &JumpList) -> Result<(), JumpListError> {
        if self.refuse.get() {
            return Err(JumpListError::Failed("refused".into()));
        }
        self.saved.borrow_mut().push(list.clone());
        Ok(())
    }
}

fn with_service(supported: bool, test: impl FnOnce(&RecordingJumpList)) {
    let scope = FerroLocator::enter_scope();
    JumpList::reset_for_tests();
    let service = Rc::new(RecordingJumpList::default());
    service.supported.set(supported);
    register_jump_list_impl(service.clone());
    test(&service);
    JumpList::reset_for_tests();
    scope.dispose();
}

/// The list of the gallery's example: two tasks and two items of a group.
fn example() -> JumpList {
    let mut list = JumpList::default();
    let items = list.items_mut();
    items.push(JumpListItem::create_with_arguments("/compose", "New Message").with_description("Compose"));
    items.push(JumpListItem::create_with_arguments("/project-alpha", "Project Alpha").with_group_name("Projects"));
    items.push(JumpListItem::create_with_arguments("/search", "Search"));
    items.push(JumpListItem::create_with_arguments("/project-beta", "Project Beta").with_group_name("Projects"));
    list
}

#[test]
fn an_item_has_the_values_it_was_created_with() {
    let mut item = JumpListItem::create_with_arguments("/compose", "New Message");
    assert_eq!(item.kind(), JumpListItemKind::Arguments);
    assert_eq!((item.arguments(), item.display_name()), ("/compose", "New Message"));
    assert_eq!((item.description(), item.group_name()), ("", ""));
    item.set_display_name("Compose");
    item.set_description("Compose a new message");
    item.set_group_name("Mail");
    assert_eq!((item.display_name(), item.description(), item.group_name()), ("Compose", "Compose a new message", "Mail"));

    let separator = JumpListItem::create_separator();
    assert_eq!(separator.kind(), JumpListItemKind::Separator);
    assert_eq!(separator.arguments(), "");
    assert_eq!(JumpList::default().system_group_kind(), JumpListSystemGroupKind::None);
}

#[test]
fn the_groups_come_in_the_order_of_their_first_item_and_the_tasks_last() {
    let list = example();
    let groups = list.groups();
    assert_eq!(groups.len(), 2);
    assert_eq!(groups[0].name, Some("Projects"));
    let names: Vec<_> = groups[0].items.iter().map(|item| item.display_name()).collect();
    assert_eq!(names, ["Project Alpha", "Project Beta"]);
    assert_eq!(groups[1].name, None);
    let names: Vec<_> = groups[1].items.iter().map(|item| item.display_name()).collect();
    assert_eq!(names, ["New Message", "Search"]);

    let mut tasks_only = JumpList::default();
    tasks_only.items_mut().push(JumpListItem::create_with_arguments("/a", "A"));
    assert_eq!(tasks_only.groups().len(), 1);
    assert_eq!(tasks_only.groups()[0].name, None);
    assert!(JumpList::default().groups().is_empty());
}

#[test]
fn without_a_service_the_jump_list_is_not_supported() {
    let scope = FerroLocator::enter_scope();
    JumpList::reset_for_tests();
    assert!(jump_list_impl().is_none());
    assert!(!JumpList::is_supported());
    assert_eq!(example().save(), Err(JumpListError::NotSupported));
    assert_eq!(JumpList::load_current(), JumpList::default());
    scope.dispose();
}

#[test]
fn a_service_that_cannot_show_the_list_is_not_used() {
    with_service(false, |service| {
        assert!(!JumpList::is_supported());
        assert_eq!(example().save(), Err(JumpListError::NotSupported));
        assert!(service.saved.borrow().is_empty());
    });
}

#[test]
fn a_saved_list_goes_to_the_service_and_is_loaded_again() {
    with_service(true, |service| {
        assert!(JumpList::is_supported());
        let mut list = example();
        list.set_system_group_kind(JumpListSystemGroupKind::Recent);
        assert_eq!(list.save(), Ok(()));
        assert_eq!(*service.saved.borrow(), [list.clone()]);
        assert_eq!(JumpList::load_current(), list);

        // Cleared and saved again: the service is given the empty list.
        let mut list = JumpList::load_current();
        list.items_mut().clear();
        list.save().unwrap();
        assert!(service.saved.borrow()[1].items().is_empty());
        assert!(JumpList::load_current().items().is_empty());
    });
}

#[test]
fn a_list_the_service_refused_is_not_kept() {
    with_service(true, |service| {
        service.refuse.set(true);
        assert_eq!(example().save(), Err(JumpListError::Failed("refused".into())));
        assert_eq!(JumpList::load_current(), JumpList::default());
        assert_eq!(
            JumpListError::Failed("refused".into()).to_string(),
            "the jump list was not saved: refused"
        );
    });
}

#[test]
fn a_chosen_item_reaches_the_handlers_until_their_subscription_is_dropped() {
    with_service(true, |_| {
        let seen = Rc::new(RefCell::new(Vec::new()));
        let subscription = {
            let seen = seen.clone();
            JumpList::item_invoked(move |args| seen.borrow_mut().push(args.arguments().to_string()))
        };
        JumpList::raise_item_invoked("/compose");
        assert_eq!(*seen.borrow(), ["/compose"]);
        drop(subscription);
        // Without a handler the item is kept for the next one; the dropped one sees nothing.
        JumpList::raise_item_invoked("/search");
        assert_eq!(*seen.borrow(), ["/compose"]);
    });
}

#[test]
fn the_item_the_application_was_started_with_goes_to_the_first_handler() {
    with_service(true, |_| {
        JumpList::raise_item_invoked("/project-alpha");
        let first = Rc::new(RefCell::new(Vec::new()));
        let _first_subscription = {
            let first = first.clone();
            JumpList::item_invoked(move |args| first.borrow_mut().push(args.arguments().to_string()))
        };
        assert_eq!(*first.borrow(), ["/project-alpha"]);
        let second = Rc::new(Cell::new(0));
        let _second_subscription = {
            let second = second.clone();
            JumpList::item_invoked(move |_| second.set(second.get() + 1))
        };
        assert_eq!(second.get(), 0);
        JumpList::raise_item_invoked("/search");
        assert_eq!(*first.borrow(), ["/project-alpha", "/search"]);
        assert_eq!(second.get(), 1);
    });
}
