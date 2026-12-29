//! `TableViewSource` (WinUI's tabular `TableViewSource`): an items list over another items
//! source, which a [`TableView`](crate::TableView) presents filtered (`Filter`), in an order (the
//! sort of a column) and in groups (`GroupBy`), each group led by a [`TableViewGroupInfo`] row.
//!
//! The view holds the entries it presents: the indexes of the items of its source, and the
//! groups. It is built again when the filter, the order, the groups, the expansion of a group or
//! the source change, and then raises a reset: a sort or a filter reorders every row anyway. A
//! source that does not notify is read when the view is built ([`refresh`](TableViewSource::refresh)
//! builds it on demand).

use crate::{IItemsList, ItemsChangedEventArgs, ItemsChangedHandler, ItemsSource, TableViewGroupInfo};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::{BoxedValue, FerroObject, Ref};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::cmp::Ordering;
use std::collections::{HashMap, HashSet};
use std::rc::{Rc, Weak};

/// Selects the value an item is sorted by.
pub(crate) type TableViewSortKey = Rc<dyn Fn(&Option<BoxedValue>) -> Option<BoxedValue>>;

/// Selects the key of the group of an item (WinUI's `TableViewKeySelector`).
pub type TableViewKeySelector = Rc<dyn Fn(&Option<BoxedValue>) -> Option<BoxedValue>>;

/// Selects the identity of the group of an item, the string that buckets the rows and keeps the
/// expansion of the group (WinUI's `TableViewIdentitySelector`).
pub type TableViewIdentitySelector = Rc<dyn Fn(&Option<BoxedValue>) -> String>;

/// Decides whether an item is presented (the predicate of WinUI's `TableViewSource.Filter`).
pub type TableViewFilterPredicate = Rc<dyn Fn(&Option<BoxedValue>) -> bool>;

/// The order of a [`TableViewSource`]: the value of each item it sorts by, and the direction.
#[derive(Clone)]
pub(crate) struct TableViewSortDescription {
    pub(crate) key: TableViewSortKey,
    pub(crate) descending: bool,
}

/// The grouping of a [`TableViewSource`].
#[derive(Clone)]
struct TableViewGrouping {
    key: TableViewKeySelector,
    identity: Option<TableViewIdentitySelector>,
}

/// An entry of the view: an item of the source, or the header of a group.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ViewEntry {
    /// The index of the item in the source.
    Item(usize),
    /// The index of the group in `groups`.
    Group(usize),
}

/// What the user and the application asked about the expansion of the groups: the state every
/// group has, and the identities of the groups that have the other one. It is kept by identity,
/// so it survives a filter, a sort and a regrouping that create the groups again.
struct GroupExpansion {
    expanded_by_default: bool,
    exceptions: HashSet<String>,
}

impl GroupExpansion {
    fn is_expanded(&self, identity: &str) -> bool {
        self.expanded_by_default != self.exceptions.contains(identity)
    }
}

/// An items list over another items source, presented filtered, in the order of a sort and in
/// groups.
pub struct TableViewSource {
    source: ItemsSource,
    filter: RefCell<Option<TableViewFilterPredicate>>,
    sort: RefCell<Option<TableViewSortDescription>>,
    grouping: RefCell<Option<TableViewGrouping>>,
    expansion: RefCell<GroupExpansion>,
    /// The groups of the view, in the order they are presented.
    groups: RefCell<Vec<Ref<TableViewGroupInfo>>>,
    /// The entries of the view, in the order it presents them.
    view: RefCell<Vec<ViewEntry>>,
    handlers: RefCell<Vec<(u64, Rc<ItemsChangedHandler>)>>,
    next_token: Cell<u64>,
    /// The subscription to the changes of `source`, if it notifies.
    source_token: Cell<Option<u64>>,
}

impl TableViewSource {
    /// A view over `items` (WinUI's `TableViewSource.From`), in their order. The view is built
    /// when it is returned.
    pub fn from(items: ItemsSource) -> Rc<Self> {
        let this = Rc::new_cyclic(|weak: &Weak<Self>| {
            let source_token = if items.is_notifying() {
                let weak = weak.clone();
                items.list().add_collection_changed(Rc::new(move |_: &ItemsChangedEventArgs<'_>| {
                    if let Some(this) = weak.upgrade() {
                        this.refresh();
                    }
                }))
            } else {
                None
            };
            Self {
                source: items,
                filter: RefCell::new(None),
                sort: RefCell::new(None),
                grouping: RefCell::new(None),
                expansion: RefCell::new(GroupExpansion { expanded_by_default: true, exceptions: HashSet::new() }),
                groups: RefCell::new(Vec::new()),
                view: RefCell::new(Vec::new()),
                handlers: RefCell::new(Vec::new()),
                next_token: Cell::new(1),
                source_token: Cell::new(source_token),
            }
        });
        this.rebuild();
        this
    }

    /// The items source the view presents.
    pub fn source(&self) -> &ItemsSource {
        &self.source
    }

    /// The index in [`source`](Self::source) of the item at `index` of the view; `None` for the
    /// header of a group.
    pub fn source_index(&self, index: usize) -> Option<usize> {
        match self.view.borrow().get(index) {
            Some(ViewEntry::Item(source_index)) => Some(*source_index),
            _ => None,
        }
    }

    /// Presents only the items `predicate` accepts (WinUI's `Filter`); a second filter replaces
    /// the first. A group whose last item is filtered out is not presented. Returns the view, so
    /// that the calls chain.
    pub fn filter(&self, predicate: impl Fn(&Option<BoxedValue>) -> bool + 'static) -> &Self {
        *self.filter.borrow_mut() = Some(Rc::new(predicate));
        self.refresh();
        self
    }

    /// Presents every item again (WinUI's `ClearFilter`).
    pub fn clear_filter(&self) -> &Self {
        if self.filter.borrow_mut().take().is_some() {
            self.refresh();
        }
        self
    }

    /// Whether the view has a filter.
    pub fn is_filtered(&self) -> bool {
        self.filter.borrow().is_some()
    }

    /// Groups the items by the key `key_selector` returns (WinUI's `GroupBy`); a second grouping
    /// replaces the first (one level). The identity of a group is the text of its key, which
    /// must be a string, a number, a Boolean or an enumeration value, neither null nor empty: a
    /// key without that identity panics when the view is built (WinUI throws), so a key of an
    /// object needs [`group_by_with_identity`](Self::group_by_with_identity).
    ///
    /// The groups are presented in the order of their first item in the source; the sort of a
    /// column orders the items within each group.
    pub fn group_by(&self, key_selector: impl Fn(&Option<BoxedValue>) -> Option<BoxedValue> + 'static) -> &Self {
        *self.grouping.borrow_mut() = Some(TableViewGrouping { key: Rc::new(key_selector), identity: None });
        self.refresh();
        self
    }

    /// Groups the items by the key `key_selector` returns, with the identity of each group from
    /// `identity_selector` (WinUI's `GroupBy` with a `TableViewIdentitySelector`): two keys with
    /// one identity are one group. An empty identity panics when the view is built.
    pub fn group_by_with_identity(
        &self,
        key_selector: impl Fn(&Option<BoxedValue>) -> Option<BoxedValue> + 'static,
        identity_selector: impl Fn(&Option<BoxedValue>) -> String + 'static,
    ) -> &Self {
        *self.grouping.borrow_mut() =
            Some(TableViewGrouping { key: Rc::new(key_selector), identity: Some(Rc::new(identity_selector)) });
        self.refresh();
        self
    }

    /// Removes the groups (WinUI's `ClearGroupBy`).
    pub fn clear_group_by(&self) -> &Self {
        if self.grouping.borrow_mut().take().is_some() {
            self.refresh();
        }
        self
    }

    /// Whether the view groups its items.
    pub fn is_grouped(&self) -> bool {
        self.grouping.borrow().is_some()
    }

    /// The groups of the view, in the order it presents them; empty without a grouping.
    pub fn groups(&self) -> Vec<Ref<TableViewGroupInfo>> {
        self.groups.borrow().clone()
    }

    /// Expands every group, also the groups that do not exist yet (WinUI's `ExpandAllGroups` of
    /// the table): the default changes and the groups the user toggled follow it.
    pub fn expand_all_groups(&self) {
        self.set_all_groups_expanded(true);
    }

    /// Collapses every group, also the groups that do not exist yet (WinUI's
    /// `CollapseAllGroups` of the table).
    pub fn collapse_all_groups(&self) {
        self.set_all_groups_expanded(false);
    }

    fn set_all_groups_expanded(&self, expanded: bool) {
        {
            let mut expansion = self.expansion.borrow_mut();
            expansion.expanded_by_default = expanded;
            expansion.exceptions.clear();
        }
        if self.is_grouped() {
            self.refresh();
        }
    }

    /// Expands a collapsed group and collapses an expanded one (a click on its header).
    pub(crate) fn toggle_group(&self, group: &TableViewGroupInfo) {
        let identity = group.identity();
        {
            let mut expansion = self.expansion.borrow_mut();
            if !expansion.exceptions.remove(&identity) {
                expansion.exceptions.insert(identity);
            }
        }
        self.refresh();
    }

    /// Sets the order of the view, or the order of the source with `None`, and raises a reset.
    pub(crate) fn set_sort(&self, value: Option<TableViewSortDescription>) {
        *self.sort.borrow_mut() = value;
        self.refresh();
    }

    /// Builds the view again and raises a reset.
    pub fn refresh(&self) {
        self.rebuild();
        let handlers: Vec<Rc<ItemsChangedHandler>> =
            self.handlers.borrow().iter().map(|(_, handler)| handler.clone()).collect();
        for handler in handlers {
            handler(&ItemsChangedEventArgs::RESET);
        }
    }

    fn rebuild(&self) {
        let count = self.source.count();
        let items: Vec<Option<BoxedValue>> = (0..count).map(|index| self.source.get_at(index)).collect();

        // The filter first: a group whose items are all filtered out is not built.
        let filter = self.filter.borrow().clone();
        let mut indexes: Vec<usize> = match filter {
            Some(filter) => (0..count).filter(|&index| filter(&items[index])).collect(),
            None => (0..count).collect(),
        };
        // The groups in the order of their first item in the source, before the sort.
        let in_source_order = indexes.clone();

        if let Some(sort) = self.sort.borrow().as_ref() {
            // One key per item, read once: the key may evaluate a binding.
            let keys: HashMap<usize, Option<BoxedValue>> =
                indexes.iter().map(|&index| (index, (sort.key)(&items[index]))).collect();
            // A stable sort: equal keys keep the order of the source, in both directions.
            indexes.sort_by(|a, b| {
                let ordering = compare_keys(&keys[a], &keys[b]);
                if sort.descending {
                    ordering.reverse()
                } else {
                    ordering
                }
            });
        }

        let grouping = self.grouping.borrow().clone();
        let Some(grouping) = grouping else {
            self.groups.borrow_mut().clear();
            *self.view.borrow_mut() = indexes.into_iter().map(ViewEntry::Item).collect();
            return;
        };

        // The group of each item, and the groups in the order of their first item.
        let mut group_of: HashMap<usize, usize> = HashMap::with_capacity(in_source_order.len());
        let mut identities: Vec<String> = Vec::new();
        let mut keys: Vec<Option<BoxedValue>> = Vec::new();
        let mut by_identity: HashMap<String, usize> = HashMap::new();
        for &index in &in_source_order {
            let key = (grouping.key)(&items[index]);
            let identity = match &grouping.identity {
                Some(identity) => identity(&items[index]),
                None => builtin_identity(&key),
            };
            if identity.is_empty() {
                ferroui_base::refuse!(State, continue, "The identity of the group of an item of a TableViewSource is empty.");
            }
            let group = *by_identity.entry(identity.clone()).or_insert_with(|| {
                identities.push(identity);
                keys.push(key);
                identities.len() - 1
            });
            group_of.insert(index, group);
        }

        let mut members: Vec<Vec<usize>> = vec![Vec::new(); identities.len()];
        for &index in &indexes {
            members[group_of[&index]].push(index);
        }

        // The group infos of the groups that still exist are kept, so that a header keeps its
        // bindings; the others are created.
        let previous: HashMap<String, Ref<TableViewGroupInfo>> =
            self.groups.borrow().iter().map(|group| (group.identity(), group.clone())).collect();
        let expansion = self.expansion.borrow();
        let mut groups = Vec::with_capacity(identities.len());
        let mut view = Vec::with_capacity(indexes.len() + identities.len());
        for (group, ((identity, key), members)) in identities.into_iter().zip(keys).zip(members).enumerate() {
            let expanded = expansion.is_expanded(&identity);
            let info = match previous.get(&identity) {
                Some(info) => info.clone(),
                None => TableViewGroupInfo::create(identity.clone()),
            };
            info.update(key, members.len(), expanded);
            groups.push(info);
            view.push(ViewEntry::Group(group));
            if expanded {
                view.extend(members.into_iter().map(ViewEntry::Item));
            }
        }
        drop(expansion);
        *self.groups.borrow_mut() = groups;
        *self.view.borrow_mut() = view;
    }
}

/// The identity of a group key without an identity selector: the text of a string, a number, a
/// Boolean or an enumeration value. Panics for a null key, an empty string or an object.
fn builtin_identity(key: &Option<BoxedValue>) -> String {
    let Some(key) = key else {
        ferroui_base::refuse!(State, return String::new(), "The group key of an item of a TableViewSource is null; GroupBy needs a key for every item.");
    };
    let value: &dyn ferroui_base::AnyValue = &**key;
    let text = if let Some(text) = value.downcast_ref::<String>() {
        Some(text.clone())
    } else if let Some(text) = value.downcast_ref::<&'static str>() {
        Some(text.to_string())
    } else if let Some(text) = value.downcast_ref::<Rc<str>>() {
        Some(text.to_string())
    } else if ValueTypes::as_object(value).is_some() {
        None
    } else {
        ValueTypes::try_to_string(value)
    };
    match text {
        Some(text) if !text.is_empty() => text,
        Some(_) => ferroui_base::refuse!(State, String::new(), "The group key of an item of a TableViewSource is empty; GroupBy needs a key for every item."),
        None => ferroui_base::refuse!(
            State,
            String::new(),
            "The group key of an item of a TableViewSource ({}) has no built-in identity; use group_by_with_identity.",
            value.type_name()
        ),
    }
}

/// The order of two sort keys: a missing value before every value, values in the order of
/// [`ValueTypes::compare`], and values without an order between them as equal.
pub(crate) fn compare_keys(a: &Option<BoxedValue>, b: &Option<BoxedValue>) -> Ordering {
    match (a, b) {
        (None, None) => Ordering::Equal,
        (None, Some(_)) => Ordering::Less,
        (Some(_), None) => Ordering::Greater,
        (Some(a), Some(b)) => ValueTypes::compare(a, b).unwrap_or(Ordering::Equal),
    }
}

impl Drop for TableViewSource {
    fn drop(&mut self) {
        if let Some(token) = self.source_token.take() {
            self.source.list().remove_collection_changed(token);
        }
    }
}

impl IItemsList for TableViewSource {
    fn count(&self) -> usize {
        self.view.borrow().len()
    }

    fn get_at(&self, index: usize) -> Option<BoxedValue> {
        let entry = self.view.borrow()[index];
        match entry {
            ViewEntry::Item(source_index) => self.source.get_at(source_index),
            ViewEntry::Group(group) => {
                let info = self.groups.borrow()[group].clone();
                Some(Rc::new(info.upcast::<FerroObject>()) as BoxedValue)
            }
        }
    }

    fn is_notifying(&self) -> bool {
        true
    }

    fn add_collection_changed(&self, handler: Rc<ItemsChangedHandler>) -> Option<u64> {
        let token = self.next_token.get();
        self.next_token.set(token + 1);
        self.handlers.borrow_mut().push((token, handler));
        Some(token)
    }

    fn remove_collection_changed(&self, token: u64) {
        self.handlers.borrow_mut().retain(|(t, _)| *t != token);
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl From<Rc<TableViewSource>> for ItemsSource {
    fn from(value: Rc<TableViewSource>) -> Self {
        ItemsSource::new(value)
    }
}
