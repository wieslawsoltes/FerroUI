//! The jump list of the application (`JumpList`), its items (`JumpListItem`) and the contract of
//! the platforms (`IJumpListImpl`).

use ferroui_platform_core::{Disposable, Subscription};
use ferroui_platform_core::{FerroLocator, LocatorExtensions};
use std::cell::{Cell, RefCell};
use std::fmt;
use std::rc::Rc;

/// What a jump list item is (`JumpListItemKind`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum JumpListItemKind {
    /// An item that starts or activates the application with its arguments.
    #[default]
    Arguments,
    /// A line between the items around it.
    Separator,
}

/// The list of the system the platform adds to the jump list (`JumpListSystemGroupKind`): the
/// files the application opened often or recently. Windows shows it for an application that
/// registered the type of the files; the other platforms show none.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum JumpListSystemGroupKind {
    /// No list of the system.
    #[default]
    None,
    /// The files opened most often.
    Frequent,
    /// The files opened last.
    Recent,
}

/// An item of the jump list (`JumpListItem`): the arguments the application is given when the
/// user chooses it, the name shown, a description and the group it is shown in.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JumpListItem {
    kind: JumpListItemKind,
    arguments: String,
    display_name: String,
    description: String,
    group_name: String,
}

impl JumpListItem {
    /// An item that gives the application `arguments` and shows `display_name`
    /// (`CreateWithArguments`).
    pub fn create_with_arguments(arguments: impl Into<String>, display_name: impl Into<String>) -> Self {
        Self { arguments: arguments.into(), display_name: display_name.into(), ..Self::default() }
    }

    /// A separator (`CreateSeparator`).
    pub fn create_separator() -> Self {
        Self { kind: JumpListItemKind::Separator, ..Self::default() }
    }

    /// What the item is (`Kind`).
    pub fn kind(&self) -> JumpListItemKind {
        self.kind
    }

    /// The arguments the application is given (`Arguments`).
    pub fn arguments(&self) -> &str {
        &self.arguments
    }

    /// The name shown (`DisplayName`).
    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    /// Sets the name shown.
    pub fn set_display_name(&mut self, display_name: impl Into<String>) {
        self.display_name = display_name.into();
    }

    /// The description (`Description`): the tool tip of the item on Windows and macOS, the long
    /// label on Android and the subtitle on iOS.
    pub fn description(&self) -> &str {
        &self.description
    }

    /// Sets the description.
    pub fn set_description(&mut self, description: impl Into<String>) {
        self.description = description.into();
    }

    /// The item with `description`.
    pub fn with_description(mut self, description: impl Into<String>) -> Self {
        self.set_description(description);
        self
    }

    /// The name of the group the item is shown in (`GroupName`); an item without one is a task.
    pub fn group_name(&self) -> &str {
        &self.group_name
    }

    /// Sets the name of the group.
    pub fn set_group_name(&mut self, group_name: impl Into<String>) {
        self.group_name = group_name.into();
    }

    /// The item in the group `group_name`.
    pub fn with_group_name(mut self, group_name: impl Into<String>) -> Self {
        self.set_group_name(group_name);
        self
    }
}

/// A group of the jump list as the platforms show it: the name of the group (`None` for the
/// tasks) and its items, in their order in the list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JumpListGroup<'a> {
    /// The name of the group, or `None` for the tasks.
    pub name: Option<&'a str>,
    /// The items of the group.
    pub items: Vec<&'a JumpListItem>,
}

/// Why a jump list was not saved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum JumpListError {
    /// The platform has no jump list, or the application did not register its service.
    NotSupported,
    /// The service of the platform refused the list.
    Failed(String),
}

impl fmt::Display for JumpListError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported => f.write_str("jump lists are not supported"),
            Self::Failed(reason) => write!(f, "the jump list was not saved: {reason}"),
        }
    }
}

impl std::error::Error for JumpListError {}

/// What the application is given when the user chooses an item of the jump list.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JumpListItemInvokedEventArgs {
    arguments: String,
}

impl JumpListItemInvokedEventArgs {
    /// The arguments of the item that was chosen.
    pub fn new(arguments: impl Into<String>) -> Self {
        Self { arguments: arguments.into() }
    }

    /// The arguments of the item that was chosen (`Arguments`).
    pub fn arguments(&self) -> &str {
        &self.arguments
    }
}

/// The jump list service of a platform.
///
/// Every method is called on the UI thread. A platform reports the item the user chose with
/// [`JumpList::raise_item_invoked`], on the UI thread.
pub trait IJumpListImpl {
    /// Whether the platform shows the jump list of this application.
    fn is_supported(&self) -> bool;

    /// Replaces the shortcuts of the application with the items of `list`.
    fn save(&self, list: &JumpList) -> Result<(), JumpListError>;
}

/// The jump list service the application registered, or `None` (the platform has none, or the
/// application did not ask for it).
pub fn jump_list_impl() -> Option<Rc<dyn IJumpListImpl>> {
    FerroLocator::current().get_service::<dyn IJumpListImpl>()
}

/// Registers `service` as the jump list service of the application.
pub fn register_jump_list_impl(service: Rc<dyn IJumpListImpl>) {
    FerroLocator::current_mutable().bind::<dyn IJumpListImpl>().to_constant(service);
}

type InvokedHandler = Rc<dyn Fn(&JumpListItemInvokedEventArgs)>;

ferroui_platform_core::ferro_thread_local! {
    /// The list the application saved last.
    static CURRENT: RefCell<Option<JumpList>> = const { RefCell::new(None) };
    /// The handlers of `item_invoked`, with the keys of their subscriptions.
    static INVOKED: RefCell<Vec<(u64, InvokedHandler)>> = const { RefCell::new(Vec::new()) };
    static NEXT_HANDLER: Cell<u64> = const { Cell::new(0) };
    /// The items chosen before a handler was subscribed (the item the application was started
    /// with), given to the first handler.
    static PENDING: RefCell<Vec<JumpListItemInvokedEventArgs>> = const { RefCell::new(Vec::new()) };
}

/// The jump list of the application (`JumpList`): its items and the list of the system shown
/// with them.
///
/// ```no_run
/// use ferroui_windowing_contracts::platform::jump_list::{JumpList, JumpListItem};
///
/// if JumpList::is_supported() {
///     let mut list = JumpList::load_current();
///     list.items_mut().clear();
///     list.items_mut().push(
///         JumpListItem::create_with_arguments("/compose", "New Message")
///             .with_description("Compose a new message"),
///     );
///     list.save().ok();
/// }
/// let _subscription = JumpList::item_invoked(|args| println!("chosen: {}", args.arguments()));
/// ```
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct JumpList {
    items: Vec<JumpListItem>,
    system_group_kind: JumpListSystemGroupKind,
}

impl JumpList {
    /// Whether the platform shows the jump list (`IsSupported`): the application registered the
    /// jump list service of a platform that has one.
    pub fn is_supported() -> bool {
        jump_list_impl().is_some_and(|service| service.is_supported())
    }

    /// The list the application saved last in this run, or an empty one (`LoadCurrentAsync`).
    /// The platforms keep the shortcuts of an application between its runs; a list is read back
    /// from the application, which saves its list again when it starts.
    pub fn load_current() -> Self {
        CURRENT.with(|current| current.borrow().clone()).unwrap_or_default()
    }

    /// The items of the list (`Items`).
    pub fn items(&self) -> &[JumpListItem] {
        &self.items
    }

    /// The items of the list, to change.
    pub fn items_mut(&mut self) -> &mut Vec<JumpListItem> {
        &mut self.items
    }

    /// The list of the system shown with the items (`SystemGroupKind`).
    pub fn system_group_kind(&self) -> JumpListSystemGroupKind {
        self.system_group_kind
    }

    /// Sets the list of the system shown with the items.
    pub fn set_system_group_kind(&mut self, kind: JumpListSystemGroupKind) {
        self.system_group_kind = kind;
    }

    /// The groups of the list as the platforms show them: each named group, in the order its
    /// first item has in the list, then the tasks (the items without a group name), when there
    /// are any.
    pub fn groups(&self) -> Vec<JumpListGroup<'_>> {
        let mut groups: Vec<JumpListGroup<'_>> = Vec::new();
        for item in &self.items {
            if item.group_name.is_empty() {
                continue;
            }
            match groups.iter_mut().find(|group| group.name == Some(item.group_name.as_str())) {
                Some(group) => group.items.push(item),
                None => groups.push(JumpListGroup { name: Some(&item.group_name), items: vec![item] }),
            }
        }
        let tasks: Vec<_> = self.items.iter().filter(|item| item.group_name.is_empty()).collect();
        if !tasks.is_empty() {
            groups.push(JumpListGroup { name: None, items: tasks });
        }
        groups
    }

    /// Replaces the shortcuts of the application with this list (`SaveAsync`), which
    /// [`load_current`](Self::load_current) returns from then on.
    pub fn save(&self) -> Result<(), JumpListError> {
        let service = jump_list_impl().filter(|service| service.is_supported()).ok_or(JumpListError::NotSupported)?;
        service.save(self)?;
        CURRENT.with(|current| *current.borrow_mut() = Some(self.clone()));
        Ok(())
    }

    /// Calls `handler` on the UI thread when the user chooses an item of the jump list, until the
    /// subscription is dropped. The item the application was started with, chosen before a
    /// handler was subscribed, is given to the first handler when it is subscribed.
    ///
    /// On Windows an item starts the application with the item's arguments on its command line,
    /// as the shell starts a shortcut: the started process reads them from its arguments.
    pub fn item_invoked(handler: impl Fn(&JumpListItemInvokedEventArgs) + 'static) -> Subscription {
        let key = NEXT_HANDLER.with(|next| {
            let key = next.get();
            next.set(key + 1);
            key
        });
        let handler: InvokedHandler = Rc::new(handler);
        INVOKED.with(|handlers| handlers.borrow_mut().push((key, handler.clone())));
        let pending = PENDING.with(|pending| std::mem::take(&mut *pending.borrow_mut()));
        for args in &pending {
            handler(args);
        }
        Subscription::new(Disposable::create(move || {
            // The thread can be ending when the last subscription is dropped.
            let _ = INVOKED.try_with(|handlers| handlers.borrow_mut().retain(|(k, _)| *k != key));
        }))
    }

    /// Calls the handlers of [`item_invoked`](Self::item_invoked) with the item's `arguments`, or
    /// keeps them for the first handler when there is none: what a platform calls, on the UI
    /// thread, when the user chooses an item.
    pub fn raise_item_invoked(arguments: &str) {
        let args = JumpListItemInvokedEventArgs::new(arguments);
        // The handlers are copied out, so that a handler can subscribe or unsubscribe.
        let handlers: Vec<InvokedHandler> =
            INVOKED.with(|handlers| handlers.borrow().iter().map(|(_, handler)| handler.clone()).collect());
        if handlers.is_empty() {
            PENDING.with(|pending| pending.borrow_mut().push(args));
            return;
        }
        for handler in handlers {
            handler(&args);
        }
    }

    /// Forgets the saved list and the items kept for a handler (for the tests of an application).
    #[cfg(any(test, feature = "testing"))]
    pub fn reset_for_tests() {
        CURRENT.with(|current| *current.borrow_mut() = None);
        PENDING.with(|pending| pending.borrow_mut().clear());
    }
}
