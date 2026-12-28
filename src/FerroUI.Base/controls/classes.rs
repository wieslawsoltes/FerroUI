use crate::collections::{CollectionChangedHandler, FerroList};
#[cfg(feature = "language-binding")]
use crate::language_binding::ClassesChange;
use crate::styling::engine::{self, AskedClasses, Mask};
use crate::utilities::{HandlerList, OptionCell};
use crate::{StyledElement, WeakRef};
use std::cell::{Cell, OnceCell, Ref, RefCell};
use std::rc::Rc;

/// Exposes an interface for setting pseudoclasses on a [`Classes`] collection.
pub trait IPseudoClasses {
    /// Adds a pseudoclass to the collection.
    fn add_pseudo(&self, name: &str);
    /// Removes a pseudoclass from the collection.
    fn remove_pseudo(&self, name: &str) -> bool;
    /// Returns whether a pseudoclass is present in the collection.
    fn contains(&self, name: &str) -> bool;
}

/// Holds a collection of style classes for a styled element.
///
/// Similar to CSS, each control may have any number of styling classes
/// applied. Classes whose name starts with `:` are pseudoclasses and may only
/// be added or removed by the control itself, through [`IPseudoClasses`].
///
/// The value is a shared handle: clones refer to the same collection, and
/// handles compare by identity.
#[derive(Clone, Default)]
pub struct Classes(Rc<ClassesData>);

#[derive(Default)]
struct ClassesData {
    items: FerroList<String>,
    listeners: HandlerList<dyn IClassesChangedListener>,
    bits: Cell<Bits>,
    /// The numbers of the classes whose number is too high for a bit.
    high: RefCell<Vec<u32>>,
    /// The element whose styles ask for its classes, and the classes they ask for.
    styled: OptionCell<WeakRef<StyledElement>>,
    asked: Cell<Mask>,
    /// What tells a host language each class that comes or goes by itself, as every pseudoclass does.
    #[cfg(feature = "language-binding")]
    told: OnceCell<Rc<dyn Fn(&str, bool)>>,
}

/// What is known of the classes for the selectors.
#[derive(Clone, Copy, Default)]
struct Bits {
    /// The classes that selectors name and that have a bit, and the epoch of the bits, 0 for none made.
    mask: Mask,
    epoch: u32,
    /// Whether a class is there twice.
    is_twice: bool,
    /// Classes came or went that nobody asked for: what is known is right for those with one of `marks`, and says nothing of the others.
    is_partial: bool,
    /// The [marks](engine::text_mark) of the classes that the styles of the element ask for.
    marks: u64,
}

crate::ferro_thread_local! {
    /// The texts of a few classes that went, for those that come next: a pointer that moves and a focus that goes on take their classes from one
    /// element and give them to another.
    static TEXTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

/// As many classes come and go together at most, most of the time.
const KEPT_TEXTS: usize = 8;
/// A longer text is not kept.
const KEPT_LENGTH: usize = 32;

/// The text of a class that comes.
fn text_of(name: &str) -> String {
    let Some(mut text) = TEXTS.with(|texts| texts.borrow_mut().pop()) else {
        // One that is made is made in its length: an empty text that a name is added to grows, which is twice the work and a larger block.
        return name.to_string();
    };
    text.push_str(name);
    text
}

/// Keeps the text of a class that went.
fn keep_text(mut text: String) {
    if text.capacity() > KEPT_LENGTH {
        return;
    }
    TEXTS.with(|texts| {
        let mut texts = texts.borrow_mut();
        if texts.len() < KEPT_TEXTS {
            text.clear();
            texts.push(text);
        }
    });
}

/// Internal interface for listening to changes in [`Classes`] in a more
/// performant manner than subscribing to the collection changed event: the
/// listener is the object that listens, with no closure between the two.
pub(crate) trait IClassesChangedListener {
    /// Notifies the listener that the classes changed: `change` says which, where one class was added or removed.
    fn changed(&self, change: &ClassChange<'_>);
}

/// What changed of the classes: one class that was added or removed, or any classes. A listener whose answer depends
/// only on other classes can not change by it.
pub(crate) struct ClassChange<'a> {
    name: Option<&'a str>,
    /// The number of the class ([`engine::class_number`]), looked up for the first who asks.
    class: OnceCell<Option<u32>>,
}

impl<'a> ClassChange<'a> {
    /// Any classes changed, in any number.
    pub(crate) fn any() -> Self {
        Self { name: None, class: OnceCell::new() }
    }

    fn one(name: &'a str) -> Self {
        Self { name: Some(name), class: OnceCell::new() }
    }

    /// The class that changed, `None` where any did.
    pub(crate) fn name(&self) -> Option<&'a str> {
        self.name
    }

    /// The number of the class that changed, `None` within for one that no selector names; `None` where any did.
    pub(crate) fn class(&self) -> Option<Option<u32>> {
        self.name.map(|name| *self.class.get_or_init(|| engine::class_number(name)))
    }
}

/// A listener that is a routine ([`Classes::add_listener`]).
struct RoutineListener(Rc<dyn Fn()>);

impl IClassesChangedListener for RoutineListener {
    fn changed(&self, _: &ClassChange<'_>) {
        (self.0)()
    }
}

impl PartialEq for Classes {
    fn eq(&self, other: &Self) -> bool {
        self.ptr_eq(other)
    }
}

impl std::fmt::Debug for Classes {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Classes({})", self.snapshot().join(" "))
    }
}

impl Classes {
    /// Creates an empty collection.
    pub fn new() -> Self {
        Self::default()
    }

    /// Creates a collection from the given class names.
    pub fn from_names<S: Into<String>>(items: impl IntoIterator<Item = S>) -> Self {
        Self(Rc::new(ClassesData {
            items: FerroList::from_items(items.into_iter().map(Into::into)),
            ..ClassesData::default()
        }))
    }

    /// Whether two handles refer to the same collection.
    pub fn ptr_eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }

    /// Parses a space-separated list of class names.
    pub fn parse(s: &str) -> Classes {
        Self::from_names(s.split(' '))
    }

    /// The number of class names the collection can hold before its storage
    /// grows.
    pub fn capacity(&self) -> usize {
        self.0.items.capacity()
    }

    /// Sets the number of class names the collection can hold before its
    /// storage grows.
    ///
    /// # Panics
    /// Panics if `capacity` is less than the number of class names.
    pub fn set_capacity(&self, capacity: usize) {
        self.0.items.set_capacity(capacity);
    }

    /// The number of classes.
    pub fn count(&self) -> usize {
        self.0.items.count()
    }

    /// The class at `index`.
    pub fn get(&self, index: usize) -> String {
        self.0.items.get(index)
    }

    /// A snapshot of the classes.
    pub fn snapshot(&self) -> Rc<Vec<String>> {
        self.0.items.snapshot()
    }

    /// Returns whether a class is present in the collection.
    pub fn contains(&self, name: &str) -> bool {
        self.0.items.snapshot().iter().any(|c| c == name)
    }

    /// Subscribes to collection changes; see [`FerroList::add_collection_changed`].
    pub fn add_collection_changed(&self, handler: Rc<CollectionChangedHandler<String>>) -> u64 {
        self.0.items.add_collection_changed(handler)
    }

    pub fn remove_collection_changed(&self, token: u64) -> bool {
        self.0.items.remove_collection_changed(token)
    }

    /// Adds a style class to the collection. Only standard classes may be
    /// added via this method.
    pub fn add(&self, name: &str) {
        crate::unless_refused!(Self::panic_if_pseudoclass(name, "added"), return);
        if !self.contains(name) {
            self.0.items.add(text_of(name));
            self.notify_of(name, true);
        }
    }

    /// Adds style classes to the collection.
    pub fn add_range<S: AsRef<str>>(&self, names: impl IntoIterator<Item = S>) {
        let mut to_add: Vec<String> = Vec::new();
        for name in names {
            let name = name.as_ref();
            crate::unless_refused!(Self::panic_if_pseudoclass(name, "added"), return);
            if !self.contains(name) {
                to_add.push(name.to_string());
            }
        }
        self.0.items.add_range(to_add);
        self.notify_changed();
    }

    /// Removes all non-pseudoclasses from the collection.
    pub fn clear(&self) {
        let mut i = self.0.items.count();
        while i > 0 {
            i -= 1;
            if !self.0.items.get(i).starts_with(':') {
                self.0.items.remove_at(i);
            }
        }
        self.notify_changed();
    }

    /// Inserts a style class into the collection.
    pub fn insert(&self, index: usize, name: &str) {
        crate::unless_refused!(Self::panic_if_pseudoclass(name, "added"), return);
        if !self.contains(name) {
            self.0.items.insert(index, name.to_string());
            self.notify_changed();
        }
    }

    /// Inserts style classes into the collection.
    pub fn insert_range<S: AsRef<str>>(&self, index: usize, names: impl IntoIterator<Item = S>) {
        let mut to_insert: Vec<String> = Vec::new();
        for name in names {
            let name = name.as_ref();
            crate::unless_refused!(Self::panic_if_pseudoclass(name, "added"), return);
            if !self.contains(name) {
                to_insert.push(name.to_string());
            }
        }
        if !to_insert.is_empty() {
            self.0.items.insert_range(index, to_insert);
            self.notify_changed();
        }
    }

    /// Removes a style class from the collection.
    pub fn remove(&self, name: &str) -> bool {
        crate::unless_refused!(Self::panic_if_pseudoclass(name, "removed"), return false);
        self.take(name)
    }

    /// Removes the first class of a name without making a `String` of it: whether there was one.
    fn take(&self, name: &str) -> bool {
        let index = self.0.items.snapshot().iter().position(|c| c == name);
        if let Some(index) = index {
            keep_text(self.0.items.take_at(index));
            self.notify_of(name, false);
        }
        index.is_some()
    }

    /// How the classes `wanted` differ from these. Nothing is made for it.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn change_to<'a>(&self, wanted: impl Iterator<Item = &'a str> + Clone) -> ClassesChange {
        let items = self.snapshot();
        let came = wanted.clone().enumerate().filter(|(_, name)| !items.iter().any(|known| known == name)).map(|(place, _)| ClassesChange::Came(place));
        let went = items.iter().enumerate().filter(|(_, known)| !wanted.clone().any(|name| *known == name)).map(|(place, _)| ClassesChange::Went(place));
        let mut all = came.chain(went);
        match (all.next(), all.next()) {
            (None, _) => ClassesChange::Nothing,
            (Some(one), None) => one,
            _ => ClassesChange::Some,
        }
    }

    /// Adds a class of either kind that is not there and that the host language has for the element already: everybody hears of it but the host
    /// language ([`tell_of`](Self::tell_of)).
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn add_given(&self, name: &str) {
        self.0.items.add(text_of(name));
        self.notify_here_of(name, true);
    }

    /// Removes the class at a place, of either kind, that the host language has no more, as [`add_given`](Self::add_given) adds one.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn take_given(&self, index: usize) {
        let name = self.0.items.take_at(index);
        self.notify_here_of(&name, false);
        keep_text(name);
    }

    /// Removes style classes from the collection.
    pub fn remove_all<S: AsRef<str>>(&self, names: impl IntoIterator<Item = S>) {
        let mut to_remove: Vec<String> = Vec::new();
        for name in names {
            crate::unless_refused!(Self::panic_if_pseudoclass(name.as_ref(), "removed"), return);
            to_remove.push(name.as_ref().to_string());
        }
        if !to_remove.is_empty() {
            self.0.items.remove_all(to_remove);
            self.notify_changed();
        }
    }

    /// Removes the style class at the specified index.
    pub fn remove_at(&self, index: usize) {
        let name = self.0.items.get(index);
        crate::unless_refused!(Self::panic_if_pseudoclass(&name, "removed"), return);
        self.0.items.remove_at(index);
        self.notify_changed();
    }

    /// Removes a range of style classes from the collection.
    pub fn remove_range(&self, index: usize, count: usize) {
        self.0.items.remove_range(index, count);
        self.notify_changed();
    }

    /// Removes all non-pseudoclasses in the collection and adds a new set.
    pub fn replace<S: AsRef<str>>(&self, source: &[S]) {
        for name in source {
            crate::unless_refused!(Self::panic_if_pseudoclass(name.as_ref(), "added"), return);
        }
        let to_remove: Vec<String> = self.0.items.snapshot().iter().filter(|n| !n.starts_with(':')).cloned().collect();
        if !to_remove.is_empty() {
            self.0.items.remove_all(to_remove);
        }
        self.0.items.add_range(source.iter().map(|s| s.as_ref().to_string()));
        self.notify_changed();
    }

    /// Adds or removes a style class.
    pub fn set(&self, name: &str, value: bool) {
        if value {
            if !self.contains(name) {
                self.add(name);
            }
        } else {
            self.remove(name);
        }
    }

    /// Registers a listener invoked whenever the classes change. Returns a
    /// token for [`remove_listener`](Self::remove_listener).
    pub fn add_listener(&self, listener: Rc<dyn Fn()>) -> u64 {
        self.0.listeners.add(Rc::new(RoutineListener(listener)))
    }

    /// Registers an object as a listener notified whenever the classes change.
    /// Returns a token for [`remove_listener`](Self::remove_listener). The
    /// collection keeps the listener alive until it is removed.
    pub(crate) fn add_changed_listener(&self, listener: Rc<dyn IClassesChangedListener>) -> u64 {
        self.0.listeners.add(listener)
    }

    pub fn remove_listener(&self, token: u64) -> bool {
        self.0.listeners.remove(token)
    }

    /// Tells a host language each class that comes or goes by itself from now on, before the styles use it. Once.
    #[cfg(feature = "language-binding")]
    #[doc(hidden)]
    pub fn tell_of(&self, tell: Rc<dyn Fn(&str, bool)>) {
        let _ = self.0.told.set(tell);
    }

    /// The number of registered listeners.
    pub fn listener_count(&self) -> usize {
        self.0.listeners.len()
    }

    /// The classes that selectors name, as bits, and whether only the list tells: a class is in it twice.
    pub(crate) fn mask(&self) -> (Mask, bool) {
        self.mask_for(u64::MAX)
    }

    /// [`mask`](Self::mask) for one who asks for classes with these [marks](engine::text_mark) alone: it may say nothing of others.
    #[inline]
    pub(crate) fn mask_for(&self, marks: u64) -> (Mask, bool) {
        let known = self.0.bits.get();
        if known.epoch == engine::names_epoch() && (!known.is_partial || marks & !known.marks == 0) {
            return (known.mask, known.is_twice);
        }
        self.look_at_classes()
    }

    #[inline(never)]
    fn look_at_classes(&self) -> (Mask, bool) {
        let items = self.snapshot();
        let mut high = self.0.high.borrow_mut();
        high.clear();
        let mut mask = 0;
        for class in items.iter().filter_map(|name| engine::class_number(name)) {
            match engine::bit(class) {
                0 => high.push(class),
                bit => mask |= bit,
            }
        }
        let is_exact = items.iter().enumerate().any(|(index, name)| items[..index].contains(name));
        self.0.bits.set(Bits { mask, epoch: engine::names_epoch(), is_twice: is_exact, is_partial: false, marks: self.0.bits.get().marks });
        (mask, is_exact)
    }

    /// The classes that selectors name and that are not in the mask, as they were when it was asked for, and for whom.
    pub(crate) fn high(&self) -> Ref<'_, Vec<u32>> {
        self.0.high.borrow()
    }

    /// Has the changes of `asked` restyle the element.
    pub(crate) fn set_styled(&self, element: &StyledElement, asked: AskedClasses) {
        self.0.asked.set(asked.bits);
        let known = self.0.bits.get();
        if known.marks != asked.marks {
            // One that nobody asked for as it came or went may be asked for now.
            let is_unseen = known.is_partial && asked.marks & !known.marks != 0;
            self.0.bits.set(Bits { marks: asked.marks, ..if is_unseen { Bits::default() } else { known } });
        }
        if !asked.is_none() && !self.0.styled.is_some() {
            self.0.styled.set(Some(element.to_ref().downgrade()));
        }
    }

    /// A class came that was not there, or went. One that no selector names, or that no style of the element asks for,
    /// is nothing to the styles.
    fn notify_of(&self, name: &str, is_there: bool) {
        // Before the styles: what they change finds the class.
        #[cfg(feature = "language-binding")]
        if let Some(tell) = self.0.told.get() {
            tell(name, is_there);
        }
        self.notify_here_of(name, is_there);
    }

    /// [`notify_of`](Self::notify_of) for those that are not the host language.
    fn notify_here_of(&self, name: &str, is_there: bool) {
        let known = self.0.bits.get();
        let Bits { mask, epoch, is_twice, .. } = known;
        let asked = self.0.asked.get();
        if self.0.listeners.is_empty() {
            if asked == 0 {
                // Nobody asks: bits that were made are of no use any more, and without them nothing is written.
                if epoch != 0 {
                    self.0.bits.set(Bits::default());
                }
                return;
            }
            // The styles do not ask for it: it is not looked for, and nothing is known of it from now on.
            if !is_twice && engine::text_mark(name) & known.marks == 0 {
                if !known.is_partial {
                    self.0.bits.set(Bits { is_partial: true, ..known });
                }
                return;
            }
        }
        let change = ClassChange::one(name);
        if epoch != engine::names_epoch() || is_twice {
            if asked == 0 && epoch == 0 {
                return self.notify_listeners(&change);
            }
            return self.notify_changed_with(&change);
        }
        if let Some(class) = change.class().flatten() {
            let bit = engine::bit(class);
            if bit != 0 {
                self.0.bits.set(Bits { mask: if is_there { mask | bit } else { mask & !bit }, ..known });
            } else {
                // They are in the order of the list, where one that comes is the last.
                let mut high = self.0.high.borrow_mut();
                if is_there {
                    high.push(class);
                } else if let Some(at) = high.iter().position(|known| *known == class) {
                    high.remove(at);
                }
            }
            // All bits say that a rule asks for a class without one.
            if bit & asked != 0 || bit == 0 && asked == Mask::MAX {
                self.notify_styles(Some(class));
            }
        }
        self.notify_listeners(&change);
    }

    /// `class`: the number of the only class that changed.
    fn notify_styles(&self, class: Option<u32>) {
        if let Some(element) = self.0.styled.upgrade() {
            element.values().style_classes_changed(&element, self, class);
        }
    }

    fn notify_changed(&self) {
        self.notify_changed_with(&ClassChange::any());
    }

    fn notify_changed_with(&self, change: &ClassChange<'_>) {
        let known = self.0.bits.get();
        let Bits { mask: before, epoch, is_twice: was_exact, .. } = known;
        self.0.bits.set(Bits { marks: known.marks, ..Bits::default() });
        let asked = self.0.asked.get();
        if asked != 0 {
            let (now, is_exact) = self.mask();
            if was_exact || is_exact || asked == Mask::MAX || epoch != engine::names_epoch() || (before ^ now) & asked != 0 {
                self.notify_styles(None);
            }
        }
        self.notify_listeners(change);
    }

    #[inline]
    fn notify_listeners(&self, change: &ClassChange<'_>) {
        if self.0.listeners.is_empty() {
            return;
        }
        for (_, listener) in self.0.listeners.snapshot().iter() {
            listener.changed(change);
        }
    }

    fn panic_if_pseudoclass(name: &str, operation: &str) {
        if name.starts_with(':') {
            crate::refuse!(Argument, return, "The pseudoclass '{name}' may only be {operation} by the control itself.");
        }
    }
}

impl IPseudoClasses for Classes {
    fn add_pseudo(&self, name: &str) {
        if !Classes::contains(self, name) {
            self.0.items.add(text_of(name));
            self.notify_of(name, true);
        }
    }

    fn remove_pseudo(&self, name: &str) -> bool {
        self.take(name)
    }

    fn contains(&self, name: &str) -> bool {
        Classes::contains(self, name)
    }
}

impl dyn IPseudoClasses + '_ {
    /// Adds or removes a pseudoclass depending on a boolean value.
    pub fn set(&self, name: &str, value: bool) -> bool {
        if value {
            self.add_pseudo(name);
        } else {
            self.remove_pseudo(name);
        }
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn duplicates_should_not_be_added() {
        let target = Classes::new();
        target.add("foo");
        target.add("foo");
        assert_eq!(*target.snapshot(), vec!["foo".to_string()]);
    }

    #[test]
    #[should_panic]
    fn should_not_be_able_to_add_pseudoclass() {
        Classes::new().add(":foo");
    }

    #[test]
    fn should_be_able_to_add_pseudoclass_through_interface() {
        let target = Classes::new();
        target.add_pseudo(":foo");
        assert_eq!(*target.snapshot(), vec![":foo".to_string()]);
    }

    #[test]
    fn clear_should_not_remove_pseudoclasses() {
        let target = Classes::new();
        target.add("foo");
        target.add_pseudo(":bar");
        target.add("baz");
        target.clear();
        assert_eq!(*target.snapshot(), vec![":bar".to_string()]);
    }

    #[test]
    fn replace_should_not_replace_pseudoclasses() {
        let target = Classes::new();
        target.add("foo");
        target.add("bar");
        target.add_pseudo(":baz");
        target.replace(&["qux"]);
        assert_eq!(*target.snapshot(), vec![":baz".to_string(), "qux".to_string()]);
    }

    #[test]
    fn the_text_of_a_class_that_went_is_used_for_one_that_comes() {
        let (one, other) = (Classes::new(), Classes::new());
        one.add_pseudo(":the-first-class");
        let text = one.snapshot()[0].as_ptr();
        assert!(one.remove_pseudo(":the-first-class"));
        other.add_pseudo(":another");
        assert_eq!(*other.snapshot(), vec![":another".to_string()]);
        assert_eq!(other.snapshot()[0].as_ptr(), text, "a class that comes makes no text of its own");

        // Nothing that is long is kept, and no more than a few.
        other.remove_pseudo(":another");
        one.add_pseudo(&format!(":{}", "long".repeat(KEPT_LENGTH)));
        one.remove_pseudo(&format!(":{}", "long".repeat(KEPT_LENGTH)));
        let names: Vec<String> = (0..2 * KEPT_TEXTS).map(|index| format!(":{index}")).collect();
        names.iter().for_each(|name| one.add_pseudo(name));
        names.iter().for_each(|name| assert!(one.remove_pseudo(name)));
        TEXTS.with(|texts| {
            assert_eq!(texts.borrow().len(), KEPT_TEXTS);
            assert!(texts.borrow().iter().all(|text| text.is_empty() && text.capacity() <= KEPT_LENGTH));
        });
    }

    #[cfg(feature = "language-binding")]
    #[test]
    fn one_class_that_differs_is_found_without_a_list() {
        let target = Classes::new();
        target.add("foo");
        target.add_pseudo(":bar");
        let change = |wanted: &[&str]| target.change_to(wanted.iter().copied());
        assert_eq!(change(&[":bar", "foo"]), ClassesChange::Nothing);
        assert_eq!(change(&["foo", "more", ":bar"]), ClassesChange::Came(1));
        assert_eq!(change(&["foo"]), ClassesChange::Went(1));
        assert_eq!((change(&[]), change(&[":bar", "more"])), (ClassesChange::Some, ClassesChange::Some));
        let heard = Rc::new(RefCell::new(Vec::new()));
        let told = heard.clone();
        target.tell_of(Rc::new(move |name, is_there| told.borrow_mut().push((name.to_string(), is_there))));
        let count = Rc::new(Cell::new(0));
        let counted = count.clone();
        target.add_listener(Rc::new(move || counted.set(counted.get() + 1)));
        target.take_given(1);
        target.add_given("given");
        assert_eq!((heard.borrow().len(), count.get()), (0, 2), "the host language has them, the others hear of them");
        target.add_pseudo(":baz");
        target.remove("given");
        assert_eq!(*target.snapshot(), ["foo", ":baz"]);
        assert_eq!(*heard.borrow(), [(":baz".to_string(), true), ("given".to_string(), false)]);
    }

    #[test]
    fn listeners_are_notified() {
        let target = Classes::new();
        let count = Rc::new(Cell::new(0));
        let c = count.clone();
        target.add_listener(Rc::new(move || c.set(c.get() + 1)));
        target.add("foo");
        target.remove("foo");
        assert_eq!(count.get(), 2);
    }

    /// An object that listens (`add_changed_listener`) is told as a routine is, in the order
    /// the two were added, and the classes hold it until its token is removed.
    #[test]
    fn an_object_that_listens_is_notified_and_held_until_it_is_removed() {
        struct Listener {
            name: &'static str,
            heard: Rc<RefCell<Vec<&'static str>>>,
        }

        impl IClassesChangedListener for Listener {
            fn changed(&self, _: &ClassChange<'_>) {
                self.heard.borrow_mut().push(self.name);
            }
        }

        let target = Classes::new();
        let heard = Rc::new(RefCell::new(Vec::new()));
        let listener = Rc::new(Listener { name: "object", heard: heard.clone() });
        let token = target.add_changed_listener(listener.clone());
        let routine = heard.clone();
        target.add_listener(Rc::new(move || routine.borrow_mut().push("routine")));
        assert_ne!(token, 0, "a token is never zero");
        assert_eq!(target.listener_count(), 2);
        assert_eq!(Rc::strong_count(&listener), 2);

        target.add("foo");
        assert_eq!(*heard.borrow(), ["object", "routine"]);

        target.remove_listener(token);
        assert_eq!(target.listener_count(), 1);
        assert_eq!(Rc::strong_count(&listener), 1);
        target.remove("foo");
        assert_eq!(*heard.borrow(), ["object", "routine", "routine"]);
    }
}
