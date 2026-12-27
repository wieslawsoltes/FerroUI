use super::{FramePriority, FrameType, IValueEntry};
use crate::data::BindingPriority;
use crate::utilities::OptionCell;
use crate::{FerroObject, FerroProperty, Ref, WeakRef};
use smallvec::SmallVec;
use std::any::Any;
use ferroui_system::cell::RefCell;
use std::cell::Cell;
use std::rc::Rc;

/// Entries that the frames of many objects have in common: the plain setters of a style. They give the same value
/// everywhere, so they know no owner and are never unsubscribed.
pub(crate) type SharedEntries = Rc<[Rc<dyn IValueEntry>]>;

/// The entries of a frame: its own, shared ones, or both. The size is that of a vector.
enum Entries {
    Own(Vec<Rc<dyn IValueEntry>>),
    /// One entry of its own, held without a vector: the frame of a binding of a setter, of the bindings of a template
    /// to a part of it, has one.
    One(Rc<dyn IValueEntry>),
    Shared(SharedEntries),
    Both(Box<(SharedEntries, Vec<Rc<dyn IValueEntry>>)>),
}

impl Entries {
    #[inline]
    fn parts(&self) -> (&[Rc<dyn IValueEntry>], &[Rc<dyn IValueEntry>]) {
        match self {
            Self::Own(own) => (own, &[]),
            Self::One(one) => (std::slice::from_ref(one), &[]),
            Self::Shared(shared) => (shared, &[]),
            Self::Both(both) => (&both.0, &both.1),
        }
    }

    #[inline]
    fn find(&self, property: &FerroProperty) -> Option<&Rc<dyn IValueEntry>> {
        let (first, second) = self.parts();
        let id = property.id();
        let is_it = |entry: &&Rc<dyn IValueEntry>| entry.property().id() == id;
        first.iter().find(is_it).or_else(|| second.iter().find(is_it))
    }

    fn own(&self) -> &[Rc<dyn IValueEntry>] {
        match self {
            Self::Own(own) => own,
            Self::One(one) => std::slice::from_ref(one),
            Self::Shared(_) => &[],
            Self::Both(both) => &both.1,
        }
    }

    fn own_mut(&mut self) -> &mut Vec<Rc<dyn IValueEntry>> {
        if let Self::Shared(shared) = self {
            *self = Self::Both(Box::new((shared.clone(), Vec::new())));
        }
        if matches!(self, Self::One(_)) {
            let Self::One(one) = std::mem::replace(self, Self::Own(Vec::new())) else { unreachable!() };
            *self = Self::Own(vec![one]);
        }
        match self {
            Self::Own(own) => own,
            Self::Both(both) => &mut both.1,
            Self::One(_) | Self::Shared(_) => unreachable!("one entry and shared ones were made a list above"),
        }
    }

    /// Adds an entry of its own; the first of a frame without any is held without a vector.
    fn push(&mut self, value: Rc<dyn IValueEntry>) {
        match self {
            Self::Own(own) if own.capacity() == 0 => *self = Self::One(value),
            _ => self.own_mut().push(value),
        }
    }

    /// Whether the frame has no entry of its own and no room made for one.
    fn is_bare(&self) -> bool {
        matches!(self, Self::Own(own) if own.capacity() == 0)
    }
}

/// State shared by all value frame kinds.
pub(crate) struct ValueFrameBase {
    entries: RefCell<Entries>,
    owner: OptionCell<WeakRef<FerroObject>>,
    is_shared: Cell<bool>,
    /// The frame came after the styles of its object, which wins among frames of one rank.
    is_after_styles: Cell<bool>,
    /// Nothing in the frame gives a value now: it counts as absent.
    is_idle: Cell<bool>,
    priority: BindingPriority,
    frame_priority: FramePriority,
}

impl ValueFrameBase {
    pub fn new(priority: BindingPriority, type_: FrameType) -> Self {
        Self {
            entries: RefCell::new(Entries::Own(Vec::new())),
            owner: OptionCell::new(),
            is_shared: Cell::new(false),
            is_after_styles: Cell::new(false),
            is_idle: Cell::new(false),
            priority,
            frame_priority: FramePriority::new(priority, type_),
        }
    }

    /// Creates the state for a frame that begins with entries other frames have too.
    pub fn with_entries(priority: BindingPriority, type_: FrameType, entries: SharedEntries) -> Self {
        let entries = if entries.is_empty() { Entries::Own(Vec::new()) } else { Entries::Shared(entries) };
        Self { entries: RefCell::new(entries), ..Self::new(priority, type_) }
    }

    /// Whether the frame is shared between several stores.
    #[inline]
    pub fn is_shared(&self) -> bool {
        self.is_shared.get()
    }

    #[inline]
    pub fn is_after_styles(&self) -> bool {
        self.is_after_styles.get()
    }

    #[inline]
    pub fn set_after_styles(&self, value: bool) {
        self.is_after_styles.set(value);
    }

    #[inline]
    pub fn is_idle(&self) -> bool {
        self.is_idle.get()
    }

    #[inline]
    pub fn set_idle(&self, value: bool) {
        self.is_idle.set(value);
    }

    #[cfg(feature = "language-binding")]
    #[inline]
    pub(crate) fn reset_for_reuse(&self) {
        self.owner.set(None);
        self.is_after_styles.set(false);
        self.is_idle.set(false);
    }

    /// Marks the frame as shared between several stores: it no longer has a
    /// single owner.
    pub fn make_shared(&self) {
        self.is_shared.set(true);
        self.owner.set(None);
    }

    #[inline]
    pub fn entry_count(&self) -> usize {
        let entries = self.entries.borrow();
        let (first, second) = entries.parts();
        first.len() + second.len()
    }

    #[inline]
    pub fn priority(&self) -> BindingPriority {
        self.priority
    }

    #[inline]
    pub fn frame_priority(&self) -> FramePriority {
        self.frame_priority
    }

    /// The object whose value store owns the frame.
    pub fn owner(&self) -> Option<Ref<FerroObject>> {
        assert!(!self.is_shared.get(), "Cannot get owner for shared ValueFrame");
        self.owner.upgrade()
    }

    pub fn set_owner(&self, owner: Option<WeakRef<FerroObject>>) {
        if self.is_shared.get() {
            return;
        }
        if owner.is_some() && self.owner.is_some() {
            panic!("ValueFrame already has an owner.");
        }
        self.owner.set(owner);
    }

    pub fn contains(&self, property: &FerroProperty) -> bool {
        self.entries.borrow().find(property).is_some()
    }

    /// The property of the entry at `index`, if there is one.
    pub fn property_at(&self, index: usize) -> Option<&'static FerroProperty> {
        let entries = self.entries.borrow();
        let (first, second) = entries.parts();
        first.get(index).or_else(|| second.get(index - first.len())).map(|entry| entry.property())
    }

    pub fn get_entry(&self, index: usize) -> Rc<dyn IValueEntry> {
        let entries = self.entries.borrow();
        let (first, second) = entries.parts();
        first.get(index).unwrap_or_else(|| &second[index - first.len()]).clone()
    }

    /// The place of the entry for `property` among the entries of the frame, and the entry.
    pub fn entry_place(&self, property: &FerroProperty) -> Option<(usize, Rc<dyn IValueEntry>)> {
        let entries = self.entries.borrow();
        let (first, second) = entries.parts();
        let id = property.id();
        first.iter().chain(second).enumerate().find(|(_, entry)| entry.property().id() == id).map(|(place, entry)| (place, entry.clone()))
    }

    pub fn find_entry(&self, property: &FerroProperty) -> Option<Rc<dyn IValueEntry>> {
        self.entries.borrow().find(property).cloned()
    }

    pub fn add(&self, value: Rc<dyn IValueEntry>) {
        debug_assert!(!value.property().is_direct());
        self.entries.borrow_mut().push(value);
    }

    /// Adds entries at places among those of its own that are there, each counted without the new ones; those of one
    /// place in their order.
    pub fn add_at(&self, values: &[(usize, Rc<dyn IValueEntry>)]) {
        let mut entries = self.entries.borrow_mut();
        let own = entries.own_mut();
        own.reserve_exact(values.len());
        for (at, value) in values.iter().rev() {
            own.insert((*at).min(own.len()), value.clone());
        }
    }

    pub fn remove(&self, property: &FerroProperty) {
        debug_assert!(!property.is_direct());
        // A shared entry never completes.
        let mut entries = self.entries.borrow_mut();
        if entries.own().is_empty() {
            return;
        }
        if let Entries::One(one) = &*entries {
            if one.property().id() == property.id() {
                *entries = Entries::Own(Vec::new());
            }
            return;
        }
        let entries = entries.own_mut();
        if let Some(index) = entries.iter().position(|e| e.property().id() == property.id()) {
            entries.remove(index);
        }
    }

    /// Makes room for `additional` entries, and no more: the frame of a style
    /// gets one for each of its setters, once.
    pub fn reserve(&self, additional: usize) {
        let mut entries = self.entries.borrow_mut();
        // One entry is held without a vector.
        if additional > 1 || additional == 1 && !entries.is_bare() {
            entries.own_mut().reserve_exact(additional);
        }
    }

    pub fn unsubscribe_all(&self) {
        if self.entries.borrow().own().is_empty() {
            return;
        }
        // The entries as they are now, out of the list while they unsubscribe; the frames of a control hold a
        // few entries each, which need no allocation.
        let entries: SmallVec<[Rc<dyn IValueEntry>; 16]> = self.entries.borrow().own().iter().cloned().collect();
        for entry in entries {
            entry.unsubscribe();
        }
    }
}

/// A set of values for properties that share a priority and an activation
/// state: an immediate (non-local) value set on an object, or an instance of a
/// style or theme.
pub(crate) trait ValueFrame: Any {
    fn base(&self) -> &ValueFrameBase;

    /// Returns whether the frame is active and whether that state has changed
    /// since it was last read.
    fn get_is_active(&self) -> (bool, bool);

    /// Whether an entry of the frame may give the property a value now, whether the frame is active or not.
    fn has_say_in(&self, property: &FerroProperty) -> bool {
        self.base().contains(property)
    }

    /// Releases the frame's entries.
    fn dispose(&self) {
        self.base().unsubscribe_all();
    }

    fn as_any(&self) -> &dyn Any;
}

impl dyn ValueFrame {
    pub fn is_active(&self) -> bool {
        self.get_is_active().0
    }

    /// Whether a style of the element has the frame, not a value that something gives at a priority.
    pub fn is_of_style(&self) -> bool {
        self.base().priority() > BindingPriority::Animation && !self.as_any().is::<super::ImmediateValueFrame>()
    }

    /// Looks up the entry for `property`. Returns the entry if present and the
    /// frame is active, along with whether the active state has changed.
    pub fn try_get_entry_if_active(&self, property: &FerroProperty) -> (Option<Rc<dyn IValueEntry>>, bool) {
        match self.base().find_entry(property) {
            Some(entry) => {
                let (active, changed) = self.get_is_active();
                (active.then_some(entry), changed)
            }
            None => (None, false),
        }
    }

    /// Called by a binding entry of this frame when its source completes.
    pub fn on_binding_completed(self: &Rc<Self>, property: &'static FerroProperty) {
        self.base().remove(property);
        if let Some(owner) = self.base().owner() {
            owner.values().on_value_entry_removed(&owner, self, property);
        }
    }
}

/// Identity comparison of two value frames.
#[inline]
pub(crate) fn frame_ptr_eq(a: &Rc<dyn ValueFrame>, b: &Rc<dyn ValueFrame>) -> bool {
    std::ptr::addr_eq(Rc::as_ptr(a), Rc::as_ptr(b))
}
