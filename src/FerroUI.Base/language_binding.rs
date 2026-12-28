//! What a binding of another language has to know to write property values into the memory of an object itself
//! (docs/c-abi.md): the feature `language-binding`.
//!
//! A value store tells each change to whoever hears it. Most changes are heard by nobody but the layout or the drawing, which only
//! look at the objects later. [`effects_on`] says for which properties of an object that is so, and what they have an effect on.
//! A binding writes the values of those into the slots ([`StoreLayout`](crate::property_store::StoreLayout)) and gives the effects
//! in bulk ([`apply_effects`]), before anything looks ([`set_hooks`]).

use crate::animation::Animatable;
use crate::data::BindingPriority;
pub use crate::ferro_locator::set_stand_ins;
use crate::ferro_property::{Question, Settled};
use crate::input::{input_extensions, InputElement, KeyEventArgs};
pub use crate::layout::own_layout::{lay_out_with, source_within};
use crate::layout::Layoutable;
use crate::property_store::{BoxedBindingEntry, BoxedSource, IValueEntry, ImmediateValueFrame, ValueFrame};
use crate::styling::engine::Change;
use crate::type_system::{ChangeHandlerLayer, InheritedReaction};
use crate::{AnyValue, BoxedValue, FerroObject, FerroProperty, FerroPropertyChangedEventArgs, ObjectType, Ref, StyledElement, StyledProperty, StyledValue, TypeInfo, Upcast, Visual};
use ferroui_system::task::{self, FirstPoll, JoinHandle};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, OnceLock};

/// What is different in the classes a host language has for an element (`Classes::change_to`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ClassesChange {
    Nothing,
    /// One class is new, which has this place there.
    Came(usize),
    /// One class went, which has this place here.
    Went(usize),
    /// More than one.
    Some,
}

/// A change of the property makes the measure of the element invalid.
pub const MEASURE: u8 = 1;
/// It makes the arrangement invalid.
pub const ARRANGE: u8 = 2;
/// It makes the drawing invalid.
pub const RENDER: u8 = 4;
/// It makes what the compositor reads from the element invalid (the opacity), and leaves its drawing.
pub const COMPOSE: u8 = 8;
/// Beside the others: the handler looks at the value as well, to hear when that changes itself ([`follow`]). The last of several values is enough,
/// and it need not be told at once.
pub(crate) const FOLLOWED: u8 = 0x80;
/// A visual takes note of its new bounds, which are the value ([`Visual::is_placed`]).
pub(crate) const PLACED: u8 = 16;

/// Properties by their numbers, as two marks each: one of 64 for the lower part of the number and one of 32 for the upper part. A property
/// is one of them where both its marks are set, so that the listener of one property does not make another one heard. With several, one
/// that has a mark of each may count as heard though nobody hears it, never the other way round.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Marks {
    /// By the number modulo 64.
    pub low: u64,
    /// By the number divided by 64, modulo 32.
    pub high: u32,
}

impl Marks {
    /// Every property of an object: what one with a listener for all of them hears.
    pub const ALL: Self = Self { low: u64::MAX, high: u32::MAX };

    /// The marks of the property with a number.
    pub const fn of(id: u32) -> Self {
        Self { low: 1 << (id & 63), high: 1 << (id >> 6 & 31) }
    }

    /// These and those of `other`.
    #[must_use]
    pub const fn and(self, other: Self) -> Self {
        Self { low: self.low | other.low, high: self.high | other.high }
    }

    /// Whether a property may be both one of these and one of `other`.
    pub const fn meet(self, other: Self) -> bool {
        self.low & other.low != 0 && self.high & other.high != 0
    }

    /// Whether the property with a number may be one of these.
    pub const fn have(self, id: u32) -> bool {
        let one = Self::of(id);
        self.low & one.low != 0 && self.high & one.high != 0
    }
}

/// Reads the text a value of the binding is.
static TEXT_OF: OnceLock<fn(&dyn AnyValue) -> Option<String>> = OnceLock::new();

/// Sets what reads the text a value of the binding is, `None` for one that is no text ([`ValueTypes::text_of`](crate::data::core::ValueTypes::text_of)).
pub fn set_text_of(text_of: fn(&dyn AnyValue) -> Option<String>) {
    let _ = TEXT_OF.set(text_of);
}

/// The text a value of the binding is.
pub(crate) fn text_of(value: &dyn AnyValue) -> Option<String> {
    TEXT_OF.get().and_then(|text_of| text_of(value))
}

/// Hears that another element is above an element, or none.
static MOVED_ABOVE: OnceLock<fn(&StyledElement)> = OnceLock::new();

/// Sets what hears that another element is above an element in one of the two trees, or none, of which the binding knew what was there
/// ([`TreePlaces::ABOVE_KNOWN`]). It is told at once, before anybody hears of the change.
pub fn set_moved(moved: fn(&StyledElement)) {
    let _ = MOVED_ABOVE.set(moved);
}

/// Another element is above an element from now on, or none.
#[inline]
pub(crate) fn moved(element: &StyledElement) {
    if element.place.take_above_known() {
        if let Some(moved) = MOVED_ABOVE.get() {
            moved(element);
        }
    }
}

static HEARING: AtomicU32 = AtomicU32::new(1);

/// The address of a number that changes whenever an answer of [`effects_on`] may: a handler of a property was added, or the
/// metadata of one changed.
pub fn hearing_version() -> &'static AtomicU32 {
    &HEARING
}

pub(crate) fn advance_hearing() {
    HEARING.fetch_add(1, Ordering::Relaxed);
}

/// A transition that was for one property is for another one now: it may be one of any object, of which the binding has been told the properties
/// that start a transition ([`watched_by`]). From then on it is told every change ([`effects_on`]). Nobody does this but a program that changes the
/// transitions of a theme, or of an element, in place.
static MOVED: AtomicBool = AtomicBool::new(false);

#[cold]
pub(crate) fn transition_moved() {
    if !MOVED.swap(true, Ordering::Relaxed) {
        advance_hearing();
    }
}

/// Where an element has what is above it, what is below it, and what holds for it and those above it, in bytes from its start: a binding
/// reads the trees there, with no copy of them and no call for a step (docs/dotnet-architecture.md, section 3.7). Only the thread of
/// the interface may, as only that one changes them.
///
/// What is above is a weak reference: the first word is 0 for none, else the address of the counts of the other object, the first of which is
/// 0 where the object is gone; the object is `object` bytes after them. The list of what is below is made with the first child: the
/// word is 0 until then, and has the list `object` bytes after the address in it, as a [`ListView`](crate::collections::ListView).
/// The items are references of `child` bytes, each of which begins with the address of the counts of an object that is there.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct TreePlaces {
    pub object: u32,
    pub child: u32,
    pub number: u32,
    pub parent: u32,
    pub templated_parent: u32,
    pub logical_root: u32,
    pub logical_children: u32,
    pub is_initialized: u32,
    pub visual_parent: u32,
    pub presentation_source: u32,
    pub visual_children: u32,
    pub has_mirror_transform: u32,
    pub is_effectively_visible: u32,
    pub is_effectively_enabled: u32,
    pub is_focused: u32,
    pub is_keyboard_focus_within: u32,
    pub is_pointer_over: u32,
    /// A byte with the bits [`TreePlaces::ABOVE_KNOWN`] and [`TreePlaces::ROOT`], among others that are FerroUI's own.
    pub tree_marks: u32,
}

impl TreePlaces {
    /// The binding has a reference of its own to what is above the element in one of the two trees, which it takes without a look at the words from then on, and
    /// has set the bit. FerroUI takes it away when either is another one, and says so ([`set_moved`]).
    pub const ABOVE_KNOWN: u8 = 1 << 2;
    /// The element is the root of what is below it, which it stays when it is closed.
    pub const ROOT: u8 = 1 << 3;

    /// Those every object has. The classes add theirs, each those of its own fields.
    pub(crate) const OF_OBJECT: Self = Self {
        object: COUNTS as u32,
        child: std::mem::size_of::<crate::Ref<Visual>>() as u32,
        number: FerroObject::NUMBER_PLACE as u32,
        // SAFETY: numbers, which may be zero.
        ..unsafe { std::mem::zeroed() }
    };

    /// Those of an element.
    pub const ALL: Self = crate::input::InputElement::TREE_PLACES;
}

/// The two counts before an object that is shared.
pub(crate) const COUNTS: usize = 2 * std::mem::size_of::<usize>();

/// Where the objects of a class have what a member gives, where that is one cell of the object (`ferro_cells!`): a binding reads it there.
#[derive(Clone, Copy)]
pub struct CellPlace {
    /// The member in Rust.
    pub member: &'static str,
    /// The bytes from the start of the object to the cell, or to the box the cell is in.
    pub place: u32,
    /// The bytes from the start of what is in the box, 0 where there is none.
    pub inner: u32,
}

impl CellPlace {
    /// The cell of a member of a class. A name the class has no cell for ends the build.
    pub const fn of(cells: &[Self], member: &str) -> Self {
        let (mut at, member) = (0, member.as_bytes());
        while at < cells.len() {
            let one = cells[at].member.as_bytes();
            let mut same = 0;
            while same < one.len() && same < member.len() && one[same] == member[same] {
                same += 1;
            }
            if same == one.len() && same == member.len() {
                return cells[at];
            }
            at += 1;
        }
        panic!("the class has no cell for this member")
    }
}

/// What a binding reads without a call: a cell with a plain value, and one with an object or none.
pub trait ReadInPlace {
    /// What the member gives.
    type Given;
}

impl<T: Copy> ReadInPlace for Cell<T> {
    type Given = T;
}

impl<T: crate::ObjectType> ReadInPlace for crate::utilities::OptionCell<crate::Ref<T>> {
    type Given = Option<crate::Ref<T>>;
}

/// Compiles only where a member gives what is in the cell (`ferro_cells!`).
pub const fn gives_its_cell<O, C: ReadInPlace>(_member: fn(&O) -> C::Given, _cell: fn(&O) -> &C) {}

/// Compiles only where a field is a box, which is one word with the address of what is in it (`ferro_cells!`).
pub const fn is_in_a_box<O, T>(_field: fn(&O) -> &Box<T>) {}

/// What a reference is made of, on which the reading in place rests; which of its words is the address, the tests see
/// (`the_trees_are_read_where_they_are`).
#[cfg(not(feature = "tagged-weak-references"))]
const _: () = {
    use crate::utilities::OptionCell;
    use crate::{Ref, WeakRef};
    use std::mem::size_of;
    assert!(size_of::<Ref<Visual>>() == 2 * size_of::<usize>() && size_of::<OptionCell<WeakRef<Visual>>>() == 2 * size_of::<usize>());
    assert!(size_of::<std::cell::OnceCell<crate::collections::FerroList<Ref<Visual>>>>() == size_of::<usize>());
    assert!(size_of::<OptionCell<Ref<Visual>>>() == 2 * size_of::<usize>());
};

/// The functions of a binding FerroUI calls.
#[derive(Clone, Copy)]
pub struct Hooks {
    /// An object with a record has another listener: the properties it hears now, as [`watched_by`] has them.
    pub watch: fn(&FerroObject, Marks),
    /// Something is about to look at what changes have an effect on.
    pub look: fn(),
    /// Whether a class is one of the binding, which answers for it with `hears`. The answer for a class never changes.
    pub is_own: fn(&TypeInfo) -> bool,
    /// Whether the binding has to be told a change of a property of an object, which nobody else hears. It is asked once for
    /// each change, before anything is done about it.
    pub hears: fn(&FerroObject, &'static FerroProperty) -> bool,
    /// What the answers of `hears` for an object go by: a number for its class, which is another one when an answer may be, and the properties that
    /// are heard on the object itself. `None` where `hears` has to be asked for each change.
    pub hearer: fn(&FerroObject) -> Option<(u64, Marks)>,
    /// [`hears`](Self::hears) for all objects with the same number, but for the properties that are heard on the object itself. An answer may only
    /// become no while the number and [`hearing_version`] stay.
    pub hears_on: fn(u64, &'static FerroProperty) -> Hears,
    /// What the classes of the binding state as their condition for a change of an inherited property ([`InheritedReaction::While`]): whether the binding
    /// has to be told that an object inherits another value.
    pub hears_inherited: fn(&FerroObject, &'static FerroProperty) -> bool,
    /// Whether an object with a number of `hearer` has to be asked [`hears_inherited`](Self::hears_inherited): where not, it is `false` for all of them, but
    /// for the properties that are heard on the object itself. An answer may only become no while the number and [`hearing_version`] stay.
    pub asks_inherited: fn(u64, &'static FerroProperty) -> bool,
    /// The bytes of an asset of the binding, by its address; with `true` the addresses of the assets in and below a folder, one on
    /// each line. None for what it does not have. It is asked for its own scheme ([`set_asset_scheme`]) and for embedded resources (`resm:`),
    /// before the assets of the crates.
    pub assets: fn(&url::Url, bool) -> Option<Vec<u8>>,
    /// A key goes down: the binding runs the key bindings it has on the element with the focus and around it, before those of FerroUI and before
    /// the event. One that takes the key marks the event as handled.
    pub keys: fn(&Ref<InputElement>, &KeyEventArgs),
}

/// Whether the binding has to be told a change ([`Hooks::hears_on`]).
#[derive(Clone, Copy)]
pub enum Hears {
    No,
    Yes,
    /// The binding has two properties for one thing, and gives the one here what the other one gets. It hears nothing where that has the value
    /// already: the function says whether a value of the first one stands for the one of the other, `None` for one that has no value of its own
    /// any more.
    Unless(&'static FerroProperty, fn(&dyn AnyValue, Option<&dyn AnyValue>) -> bool),
}

/// The scheme of the assets of a binding ([`set_asset_scheme`]).
static ASSET_SCHEME: OnceLock<&'static str> = OnceLock::new();

/// Sets the scheme of the addresses of the binding's assets, once for the process: they are read as those of the crates.
pub fn set_asset_scheme(scheme: &'static str) {
    let _ = ASSET_SCHEME.set(scheme);
}

/// Whether a scheme is that of the binding's assets.
pub(crate) fn is_asset_scheme(scheme: &str) -> bool {
    ASSET_SCHEME.get().is_some_and(|own| *own == scheme)
}

/// FerroUI's loader for the assets of the assemblies of a binding, which makes the tables of them ([`AssemblyDescriptor::of`]) and says which assembly has a name.
pub mod assets {
    pub use crate::platform::internal::{AssemblyDescriptor, AssetMap, EmbeddedAssetDescriptor, IAssemblyDescriptor, IAssemblyDescriptorResolver};
    use crate::platform::StandardAssetLoader;
    use crate::utilities::UriRef;
    use std::rc::Rc;

    /// One question to the loader: on any thread, as it holds nothing of its own.
    pub struct Question(StandardAssetLoader);

    impl Question {
        /// With the assembly that is meant where the address of a resource names none.
        pub fn new(resolver: Box<dyn IAssemblyDescriptorResolver>, default: Option<Rc<dyn IAssemblyDescriptor>>) -> Self {
            Self(StandardAssetLoader::with_resolver(resolver, default))
        }

        /// The asset at an address, with the assembly that has it.
        pub fn asset(&self, uri: &UriRef, base: Option<&url::Url>) -> Option<(Rc<dyn IAssemblyDescriptor>, EmbeddedAssetDescriptor)> {
            self.0.try_get_asset(uri, base)
        }

        /// The assembly an address names.
        pub fn assembly(&self, uri: &UriRef, base: Option<&url::Url>) -> Option<Rc<dyn IAssemblyDescriptor>> {
            self.0.assembly_at(uri, base)
        }

        /// The addresses of the assets in and below a folder, or of the resources with a text in their names.
        pub fn assets(&self, uri: &UriRef, base: Option<&url::Url>) -> Vec<url::Url> {
            self.0.assets_at(uri, base)
        }
    }
}

/// What a [`StringLogSink`](crate::logging::StringLogSink) writes of a message, without its source: with `None` for the values as of one that has none.
pub fn log_message(area: &str, template: &str, values: Option<&[&dyn std::fmt::Display]>) -> String {
    crate::logging::StringLogSink::format_message(area, template, values)
}

/// Hot per-thread binding hooks and traversal state kept together so macOS/Linux TLS needs one lookup instead of many.
struct BindingTls {
    hooks: Cell<Option<&'static Hooks>>,
    after_handlers: Cell<Option<Handler>>,
    above: Cell<*const FerroObject>,
    moves: Cell<Option<Moved>>,
    formats: Cell<Option<fn()>>,
    takes: Cell<Option<TakesInherited>>,
    waits: Cell<Option<fn(usize)>>,
    looks: Cell<usize>,
}

crate::ferro_thread_local! {
    static TLS: BindingTls = const {
        BindingTls {
            hooks: Cell::new(None),
            after_handlers: Cell::new(None),
            above: Cell::new(std::ptr::null()),
            moves: Cell::new(None),
            formats: Cell::new(None),
            takes: Cell::new(None),
            waits: Cell::new(None),
            looks: Cell::new(0),
        }
    };
    /// The polls of the tasks that a call of [`go_on`] woke, while it wakes.
    static WOKEN: RefCell<Option<Vec<Turn>>> = const { RefCell::new(None) };
}

#[inline(always)]
fn tls() -> &'static BindingTls {
    // SAFETY: `BindingTls` has no `Drop` glue, so it lives as long as its thread, and references to `Cell` stay on this thread.
    TLS.with(|tls| unsafe { &*std::ptr::from_ref(tls) })
}

/// What the binding has at an address ([`Hooks::assets`]).
pub(crate) fn asset(uri: &url::Url, is_folder: bool) -> Option<Vec<u8>> {
    if !is_asset_scheme(uri.scheme()) && uri.scheme() != "resm" {
        return None;
    }
    tls().hooks.get().and_then(|hooks| (hooks.assets)(uri, is_folder))
}

/// Has the binding run its key bindings ([`Hooks::keys`]).
pub(crate) fn run_key_bindings(element: &Ref<InputElement>, args: &KeyEventArgs) {
    if let Some(hooks) = tls().hooks.get() {
        (hooks.keys)(element, args);
    }
}

/// A poll of a task that waits for its turn.
type Turn = Box<dyn FnOnce() + Send>;

/// Has `tell` run after the handlers of the property whose change is raised now, and before those who listen to the object. Upstream the handlers a class
/// adds to its properties are there before anybody else's, so who listens finds done what they do. It is the last thing a change handler of a class of
/// the binding does, for a property that has handlers (`has_observers`).
pub fn after_handlers(tell: fn(&FerroObject, &FerroPropertyChangedEventArgs<'_>)) {
    tls().after_handlers.set(Some(tell));
}

/// What [`after_handlers`] was given, once.
#[inline]
pub(crate) fn take_after_handlers(property: &'static FerroProperty) -> Option<Handler> {
    if property.changed().has_observers() { tls().after_handlers.take() } else { None }
}

/// Runs `wake`, and then within this call the tasks of the dispatcher of this thread it woke. A binding calls it where its own scheduler
/// has given the turn to what goes on after a task of its own (a `TaskScheduler` of .NET): a job of the dispatcher would be a second turn,
/// after what that scheduler does next. What these tasks wake themselves has jobs, as ever.
pub fn go_on(wake: impl FnOnce()) {
    /// Has the wakes from before this call their place again, also when `wake` panics.
    struct Above(Option<Vec<Turn>>);
    impl Drop for Above {
        fn drop(&mut self) {
            WOKEN.with(|woken| woken.replace(self.0.take()));
        }
    }
    let above = Above(WOKEN.with(|woken| woken.replace(Some(Vec::new()))));
    wake();
    let woken = WOKEN.with(RefCell::take);
    drop(above);
    woken.into_iter().flatten().for_each(|poll| poll());
}

/// Starts a task that goes on inside the call that wakes it: one that has no more to do then than to end, so that who waits for it is woken
/// there ([`go_on`]). UI thread only.
pub fn start_at_once<F: Future<Output: 'static> + 'static>(future: F) -> JoinHandle<F::Output> {
    task::spawn_local_on(future, Arc::new(|poll: Turn| poll()), FirstPoll::Now)
}

/// Takes the poll of a task of this thread that is woken in a call of [`go_on`], or gives it back.
pub(crate) fn woken(poll: Turn) -> Option<Turn> {
    WOKEN.with(|woken| match &mut *woken.borrow_mut() {
        Some(woken) => {
            woken.push(poll);
            None
        }
        None => Some(poll),
    })
}

/// Sets the functions of the binding of this thread.
pub fn set_hooks(hooks: &'static Hooks) {
    tls().hooks.set(Some(hooks));
}

/// Whether another language has the classes of the program. The answer is for the calling thread: the hooks are those of the UI thread, and any other
/// thread hears no.
#[inline]
pub(crate) fn is_there() -> bool {
    tls().hooks.get().is_some()
}

/// Whether an object is of a class of the binding.
pub fn is_own(object: &FerroObject) -> bool {
    tls().hooks.get().is_some_and(|hooks| (hooks.is_own)(object.get_type()))
}

/// Tells a change of the value of a property to those who do something with it. Whether that was done. If not, the change has to be raised.
///
/// A change that is raised goes through each class of the object and through the handlers of the property, each of which looks at the property to find
/// that the change does not concern it. What they would find is the same for all objects of a class, so the property keeps it; a class that reacts for
/// some of its objects only states a question, which the object is asked. Most changes a style makes have an effect on the layout or the drawing and
/// on nothing else, and so has another brush ([`follow`]): that is done at once. For the others the classes are called that react
/// ([`find_layers`]), and then the handlers of the property. Those who listen to the object are told last, as ever.
#[inline]
pub(crate) fn settle(object: &FerroObject, change: &FerroPropertyChangedEventArgs<'_>) -> bool {
    let Some(hooks) = tls().hooks.get() else { return false };
    let (class, property) = (object.get_type(), change.property());
    let known = property.changed();
    let settled = known.settled_on_class(class, property, hooks.is_own).filter(|settled| !settled.unless.is_some_and(|reacts| reacts(object, property)));
    let layers = if settled.is_some() { None } else { known.layers_on_class(class, property, hooks.is_own) };
    if settled.is_none() && layers.is_none() || starts_transition(object, property) || (hooks.hears)(object, property) {
        return false;
    }
    match (settled, layers) {
        (Some(Settled { effects, .. }), _) => {
            crate::perf_count!(PropertyChangesSettled);
            if effects & (FOLLOWED | PLACED) != 0 {
                look_at_value(object, property, effects, change.old_value(), change.new_value());
            }
            if effects != 0 {
                apply_effects(object, effects);
            }
        }
        (None, layers) => {
            crate::perf_count!(PropertyChangesToldToLayers);
            change.tell_layers(object, layers.as_deref().unwrap_or_default());
            property.notify_changed(change);
        }
    }
    object.tell_listeners(change);
    true
}

/// A change handler of a class, as the virtual table has it.
pub(crate) type Handler = fn(&FerroObject, &FerroPropertyChangedEventArgs<'_>);

/// The change handlers of the classes of an object, the most derived first, that do something with a change of `property`: each of the others only
/// calls the next one, by what its class states ([`InheritedReactions`](crate::InheritedReactions)). The transitions of an object are not among them:
/// every object is asked for those (`starts_transition`). `None` where a class has a handler before that of the transitions, or one of which nothing
/// is known: then all are called.
pub(crate) fn find_layers(class: &'static TypeInfo, property: &'static FerroProperty, is_own: fn(&TypeInfo) -> bool) -> Option<Rc<[Handler]>> {
    let mut layers: smallvec::SmallVec<[Handler; 8]> = smallvec::SmallVec::new();
    let mut layer = (!property.is_foreign()).then_some(class);
    while let Some(current) = layer {
        let reaction = match current.change_handler_layer() {
            ChangeHandlerLayer::Absent => InheritedReaction::Never,
            _ if is_own(current) => InheritedReaction::Never,
            ChangeHandlerLayer::Stated(reactions) => reactions.reaction_to_any(property),
            ChangeHandlerLayer::Unknown => InheritedReaction::Always,
        };
        match reaction {
            InheritedReaction::Never => {}
            InheritedReaction::While(_) if is_animatable(current) => {}
            _ => layers.push(current.change_handler()?),
        }
        layer = current.base_type();
    }
    Some(layers.as_slice().into())
}

/// Whether a class is the one whose change handler starts the transitions.
fn is_animatable(class: &TypeInfo) -> bool {
    class.identity().is_some_and(|identity| std::ptr::eq(identity, <crate::animation::Animatable as crate::ObjectType>::IDENTITY))
}

/// Does what the handlers do that look at the value.
#[inline(never)]
fn look_at_value(object: &FerroObject, property: &'static FerroProperty, effects: u8, old: Option<&dyn std::any::Any>, value: &dyn std::any::Any) {
    if effects & FOLLOWED != 0 {
        follow(object, property, value);
    }
    if effects & PLACED != 0 {
        if let Some((visual, bounds)) = object.downcast_ref::<Visual>().zip(value.downcast_ref::<crate::Rect>()) {
            visual.is_placed(old.and_then(|old| old.downcast_ref()).copied(), *bounds);
        }
    }
}

/// Has a visual listen to the new value of a property it draws, where that can change itself, and no more to the one before: what the handler of
/// [`Visual::affects_render`] does before it makes the drawing invalid.
#[inline(never)]
fn follow(object: &FerroObject, property: &'static FerroProperty, value: &dyn std::any::Any) {
    if let Some(visual) = object.downcast_ref::<Visual>() {
        visual.follow_value(property, value);
    }
}

/// Whether the binding is the last one that hears of a change of `property` on an object, and nothing is done about it after that: what
/// [`settle`] asks, and that the change has no effect. The binding may tell it when the write that made it is over then. Who is told that the change begins
/// and ends has it between the two, and an object hears it before those that inherit the value, unless the binding sees to both (`has_heirs`).
pub fn ends_with_binding(object: &FerroObject, property: &'static FerroProperty, has_heirs: bool) -> bool {
    let class = object.get_type();
    let unheard = tls().hooks.get().is_some_and(|hooks| {
        if has_heirs && property.notifying().is_some() && !has_inheritance_children(object) {
            property.changed().effects_on(class) == Some(0)
                && !property.coerces(|| class)
                && property.changed().layers_on_class(class, property, hooks.is_own).is_some_and(|layers| layers.is_empty())
        } else {
            property.changed().effects_on_class(class, property, hooks.is_own) == Some(0)
        }
    });
    unheard
        && !object.is_listened_to(property)
        && !starts_transition(object, property)
        && (has_heirs || property.notifying().is_none() && !(property.inherits() && has_inheritance_children(object)))
}

/// Whether `object` itself holds a value for `property` (at higher priority than `Inherited`, or as an overridden current value),
/// without walking its inheritance chain.
#[inline]
pub fn has_own_value(object: &FerroObject, property: &FerroProperty) -> bool {
    object.values().has_own_value(property)
}

/// The priority of the expression that gives a property its value, or of the setter of a style that gives it a resource.
pub fn expression_priority(object: &FerroObject, property: &'static FerroProperty) -> Option<BindingPriority> {
    object.values().expression(object, property, false).map(|expression| expression.priority())
}

/// The binding of an object it has something for though its class is none of the binding's, as an element FerroUI made: such a class does not say that the binding hears its objects.
#[inline]
fn beside_class(object: &FerroObject) -> Option<&'static Hooks> {
    if object.record_number() == 0 {
        return None;
    }
    tls().hooks.get().filter(|hooks| !(hooks.is_own)(object.get_type()))
}

/// Whether the binding hears that an object inherits another value of a property, where its class does not say so.
#[inline]
pub(crate) fn hears_beside_class(object: &FerroObject, property: &'static FerroProperty) -> bool {
    beside_class(object).is_some_and(|hooks| (hooks.hears_inherited)(object, property))
}

/// What the answers for all objects of a class go by ([`InheritedHearing::of`]).
#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct InheritedHearing {
    class: *const TypeInfo,
    /// The number of the binding, 0 without one.
    number: u64,
    version: u32,
}

impl InheritedHearing {
    /// That of an object, with the properties that are heard on the object itself. `None` where it has to be asked for each property.
    #[inline]
    pub fn of(object: &FerroObject) -> Option<(Self, Marks)> {
        let (number, mut own) = match tls().hooks.get() {
            Some(hooks) => (hooks.hearer)(object)?,
            None => (0, Marks::default()),
        };
        own = own.and(watched_by(object));
        Some((Self { class: object.get_type(), number, version: HEARING.load(Ordering::Relaxed) }, own))
    }

    /// Whether both are for the same class, whatever is known of it.
    pub fn is_same_class(&self, other: &Self) -> bool {
        std::ptr::eq(self.class, other.class) && self.number as u32 == other.number as u32
    }

    /// Whether an object like `object`, whose class it is, may hear that it inherits another value of a property: it is asked then
    /// (`FerroObject::hears_inherited`).
    pub fn may_hear(&self, object: &FerroObject, property: &'static FerroProperty) -> bool {
        let hooks = tls().hooks.get();
        let may_class_hear = property.changed().may_hear_inherited(object.get_type(), property, |question| {
            // The properties of its transitions are among those that are heard on the object itself.
            !std::ptr::fn_addr_eq(question, crate::animation::Animatable::FOLLOWS)
                && hooks.is_none_or(|hooks| !std::ptr::fn_addr_eq(question, hooks.hears_inherited) || (hooks.asks_inherited)(self.number, property))
        });
        may_class_hear || beside_class(object).is_some_and(|hooks| (hooks.asks_inherited)(self.number, property))
    }
}

/// The changes of an edge of the style engine (`styling::engine`) that nobody hears on the objects of a class but the layout and the drawing.
pub(crate) struct Quiet {
    /// The number the binding gave the class, and the version of the handlers.
    of: (u64, u32),
    /// What each change has an effect on, or [`LOUD`].
    pub effects: Box<[u8]>,
    /// All effects, where no change is loud.
    pub all: Option<u8>,
    /// The properties of those that are not loud, together and each: with the one beside it that has to have the same value ([`Hears::Unless`]).
    marks: Marks,
    each: Box<[Marks]>,
}

/// A change that somebody hears.
pub(crate) const LOUD: u8 = u8::MAX;

/// The [`Quiet`] of one edge, for the class it was asked for last.
#[derive(Default)]
pub(crate) struct KnownQuiet {
    known: RefCell<Option<Rc<Quiet>>>,
    /// How often the binding was asked in vain: it finds out who hears a property when it is told a change.
    tries: Cell<u8>,
}

impl KnownQuiet {
    /// Which of the changes nobody hears on the element `object`, whose class is `class`, but for the properties that are heard on the element itself:
    /// `None` for none of them.
    pub fn on(&self, object: &FerroObject, class: &'static TypeInfo, changes: &[Change]) -> Option<(Rc<Quiet>, Marks)> {
        let hooks = tls().hooks.get()?;
        let (number, heard) = (hooks.hearer)(object)?;
        let of = (number, HEARING.load(Ordering::Relaxed));
        let known = self.known.borrow().as_ref().filter(|known| known.of == of).cloned();
        let quiet = known.unwrap_or_else(|| self.find(hooks, of, class, changes));
        (quiet.marks.low != 0).then(|| (quiet, heard.and(watched_by_element(object))))
    }

    #[cold]
    fn find(&self, hooks: &Hooks, of: (u64, u32), class: &'static TypeInfo, changes: &[Change]) -> Rc<Quiet> {
        let mut is_asked_again = false;
        let mut marks = vec![Marks::default(); changes.len()];
        let effects_of = |(at, change): (usize, &Change)| {
            let property = change.property;
            // One with an effective value is told in another way.
            if change.is_kept {
                return LOUD;
            }
            let mut effects = 0;
            // Nobody is told of a value that is the same.
            if change.is_other {
                // An edge is for all objects of the class: one is not asked.
                let settled = property.changed().settled_on_class(class, property, hooks.is_own).filter(|settled| settled.unless.is_none() && !settled.is_inherited);
                let Some(settled) = settled else { return LOUD };
                effects = settled.effects;
                if effects & FOLLOWED != 0 && !Visual::is_followed(change.old_value().as_any()) && !Visual::is_followed(change.new_value().as_any()) {
                    effects &= !FOLLOWED;
                }
                match (hooks.hears_on)(of.0, property) {
                    Hears::No => {}
                    // The other one is looked for on the element, too (`ValueStore::quiet_changes`).
                    Hears::Unless(other, stands_for) if is_given(&changes[..at], change, other, stands_for) => marks[at] = Marks::of(other.id()),
                    _ => {
                        is_asked_again = true;
                        return LOUD;
                    }
                }
            }
            marks[at] = marks[at].and(Marks::of(property.id()));
            effects
        };
        let effects: Box<[u8]> = changes.iter().enumerate().map(effects_of).collect();
        let all = effects.iter().try_fold(0, |all, one| (*one != LOUD).then_some(all | one));
        let quiet = Rc::new(Quiet { of, effects, all, marks: marks.iter().copied().fold(Marks::default(), Marks::and), each: marks.into() });
        if !is_asked_again || self.tries.replace(self.tries.get().saturating_add(1)) >= 8 {
            *self.known.borrow_mut() = Some(quiet.clone());
        }
        quiet
    }
}

/// Whether an element without values of its own has the value a change gives in the property `other` already ([`Hears::Unless`]): a change before
/// this one gave it, or this one takes a value away, which the other does not mind.
fn is_given(before: &[Change], change: &Change, other: &'static FerroProperty, stands_for: fn(&dyn AnyValue, Option<&dyn AnyValue>) -> bool) -> bool {
    let Some(new) = &change.new else { return stands_for(change.new_value(), None) };
    let beside = before.iter().find(|one| std::ptr::eq(one.property, other) && !one.is_kept).and_then(|one| one.new.as_ref());
    beside.is_some_and(|beside| beside.priority <= new.priority && stands_for(&*new.value, Some(&*beside.value)))
}

impl Quiet {
    /// Gives the effects of all changes, none of which is loud: `all` are theirs together.
    pub fn give(&self, object: &FerroObject, changes: &[Change], all: u8) {
        if all & FOLLOWED != 0 {
            changes.iter().enumerate().for_each(|(at, change)| self.follow(object, at, change));
        }
        apply_effects(object, all);
    }

    /// Has an object [`follow`] the value of the change at a place, where that or the one before can change itself.
    pub fn follow(&self, object: &FerroObject, at: usize, change: &Change) {
        if self.effects[at] != LOUD && self.effects[at] & FOLLOWED != 0 {
            follow(object, change.property, change.new_value().as_any());
        }
    }

    /// All effects, where no change is loud and none may be of one of `own`: the properties that the object hears itself, or has a value of its own for.
    #[inline]
    pub fn all_but(&self, own: Marks) -> Option<u8> {
        self.all.filter(|_| !self.marks.meet(own))
    }

    /// The effects of the change at a place, where it is not loud and may not be of one of `own`.
    #[inline]
    pub fn effects_but(&self, at: usize, own: Marks) -> Option<u8> {
        (self.effects[at] != LOUD && !self.each[at].meet(own)).then(|| self.effects[at])
    }
}

/// Tells the binding that an object hears more than before.
#[cold]
#[inline(never)]
pub(crate) fn listener_added(object: &FerroObject) {
    if object.record_number() != 0 {
        if let Some(hooks) = tls().hooks.get() {
            (hooks.watch)(object, watched_by(object));
        }
    }
}

/// Tells the binding that every change of a brush, a pen or a transform concerns somebody from now on ([`crate::media::used`]).
#[cold]
#[inline(never)]
pub(crate) fn use_begins(object: &FerroObject) {
    if object.record_number() != 0 {
        if let Some(hooks) = tls().hooks.get() {
            (hooks.watch)(object, Marks::ALL);
        }
    }
}

/// Whether nothing happens with the values of an object of a class before something is drawn with it, or listens to it: the binding may have some that
/// nobody has asked for yet.
pub fn is_idle_until_used(class: &TypeInfo) -> bool {
    [crate::media::Brush::IDENTITY, crate::media::Pen::IDENTITY, crate::media::Transform::IDENTITY].iter().any(|known| class.derives_from(*known))
}

/// Has the binding give the effects of what it wrote.
#[inline]
pub(crate) fn look() {
    if let Some(hooks) = tls().hooks.get() {
        (hooks.look)();
    }
}

/// The properties whose changes the object itself hears at once: those its listeners were added for (all of them with a listener for every property),
/// those a change of which starts a transition, and all of a brush, a pen or a transform that is used ([`crate::media::used`]).
pub fn watched_by(object: &FerroObject) -> Marks {
    // No element is one of the three, and the class says in one look that it is one.
    if !object.is::<StyledElement>() && crate::media::used::is_used(object) {
        return Marks::ALL;
    }
    watched_by_element(object)
}

/// [`watched_by`] for an element, which is no brush, no pen and no transform.
fn watched_by_element(object: &FerroObject) -> Marks {
    debug_assert!(object.is::<StyledElement>() || !crate::media::used::is_used(object));
    let listened = watched_when_made(object);
    animatable(object).map_or(listened, |animatable| listened.and(animatable.transition_marks()))
}

/// What may have transitions: every element, which its class says in one look, and of the others those that derive from it.
#[inline]
fn animatable(object: &FerroObject) -> Option<&Animatable> {
    match object.downcast_ref::<StyledElement>() {
        Some(element) => Some(element.upcast()),
        None => object.downcast_ref::<Animatable>(),
    }
}

/// [`watched_by`] for an object that was made just now, which has no transitions yet.
#[inline]
pub fn watched_when_made(object: &FerroObject) -> Marks {
    if object.has_listeners() { object.listened_properties() } else { Marks::default() }
}

/// Whether the object itself hears a change of a property at once: exactly, where the marks of [`watched_by`] only say that it may.
pub fn is_watched(object: &FerroObject, property: &FerroProperty) -> bool {
    object.is_listened_to(property) || starts_transition(object, property)
}

/// Whether a class of FerroUI may do something with a change of `property` on an object: with one the binding registered
/// ([`FerroProperty::mark_foreign`]) only the transitions do. A binding that hears the changes of a class itself asks this before it has
/// the class hear them.
pub fn concerns_classes(object: &FerroObject, property: &FerroProperty) -> bool {
    !property.is_foreign() || starts_transition(object, property)
}

/// Whether a change of `property` on the object may start a transition.
fn starts_transition(object: &FerroObject, property: &FerroProperty) -> bool {
    animatable(object).is_some_and(|animatable| animatable.starts_transition(property))
}

/// What a change of `property` on an object of the class of `object` has an effect on ([`MEASURE`], [`ARRANGE`], [`RENDER`], none of
/// them), when that is all that happens: no coercion or inheritance, and no handler of the class or of the property that
/// does anything else. The classes `is_own` is true for are those of the binding, which answers for them itself. `None` where somebody has to
/// hear the change, or may. What the object itself hears is not part of the answer
/// ([`watched_by`]), and neither is whether FerroUI refuses some values ([`is_validated`]).
pub fn effects_on<T: StyledValue>(object: &FerroObject, property: &'static StyledProperty<T>, is_own: fn(&TypeInfo) -> bool) -> Option<u8> {
    if property.as_property().coerces(|| object.get_type()) || MOVED.load(Ordering::Relaxed) {
        return None;
    }
    effects_of(object, property.as_property(), is_own)
}

/// Whether a change of `property` on an object of the class of `object` may be told later than it was asked for, with the last of several values: it has
/// effects only, as for [`effects_on`], or a handler that hears when the value changes itself.
pub fn may_wait<T: StyledValue>(object: &FerroObject, property: &'static StyledProperty<T>, is_own: fn(&TypeInfo) -> bool) -> bool {
    let is_settled = |settled: Settled| settled.unless.is_none() && !settled.is_inherited;
    !property.as_property().coerces(|| object.get_type()) && !MOVED.load(Ordering::Relaxed) && find_settled(object.get_type(), property.as_property(), is_own).is_some_and(is_settled)
}

/// The effects by the class. That a brush, a pen or a transform reacts while it is used only is in the marks of the object ([`watched_by`]).
fn effects_of(object: &FerroObject, plain: &'static FerroProperty, is_own: fn(&TypeInfo) -> bool) -> Option<u8> {
    let mut settled = find_settled(object.get_type(), plain, is_own)?;
    settled.unless = settled.unless.filter(|question| !std::ptr::fn_addr_eq(*question, crate::media::used::reacts as Question));
    settled.plain_effects()
}

/// [`effects_on`] for the objects of a class, whatever the values are, also where a handler looks at the value, or a class at the object.
pub(crate) fn find_settled(class: &'static TypeInfo, plain: &'static FerroProperty, is_own: fn(&TypeInfo) -> bool) -> Option<Settled> {
    if plain.notifying().is_some() {
        return None;
    }
    let effects = plain.changed().effects_on(class)?;
    // No class of FerroUI knows a property of the binding ([`concerns_classes`]).
    let mut layer = (!plain.is_foreign()).then_some(class);
    let mut unless = None;
    while let Some(current) = layer {
        match current.change_handler_layer() {
            ChangeHandlerLayer::Absent => {}
            _ if is_own(current) => {}
            ChangeHandlerLayer::Stated(reactions) => match reactions.reaction_to_any(plain) {
                InheritedReaction::Never => {}
                // The transitions: every object is asked for them (`starts_transition`).
                InheritedReaction::While(_) if is_animatable(current) => {}
                InheritedReaction::While(question) if unless.is_none() => unless = Some(question),
                _ => return None,
            },
            ChangeHandlerLayer::Unknown => return None,
        }
        layer = current.base_type();
    }
    Some(Settled { effects, unless, is_inherited: plain.inherits() })
}

/// A value of the type of a property as an untyped one; `None`: it is not of that type.
pub fn boxed_value(property: &'static FerroProperty, value: &dyn std::any::Any) -> Option<crate::BoxedValue> {
    property.routes().route_box_value(value)
}

/// Gives an object a local value of a property over the one a style gives, or over the default: the value before, and whether the new one is
/// another. It is for a property [`effects_on`] has an answer for, on an object that does not hear it ([`watched_by`]): nobody is told, and the
/// binding gives the effects. `None`, with nothing done, where the object has another value, inherits one, or has one above the local ones: then
/// [`FerroObject::set_value`] does it.
pub fn put_over<T: StyledValue>(object: &FerroObject, property: &'static StyledProperty<T>, value: T) -> Option<(T, bool)> {
    if property.as_property().coerces(|| object.get_type()) {
        return None;
    }
    let value = value.into_storage();
    let before = object.values().put_local_over(property.as_property(), value.clone(), || Some(property.stored().get_default_value_for(object)))?;
    let is_other = !crate::ferro_property::value_equals(&before, &value);
    // SAFETY: the store has values of the property in its storage type.
    Some((unsafe { T::from_storage_trusted(before) }, is_other))
}

/// Gives an object other local values of two properties in the place of those it has: the values before. It is for properties nobody hears on the object, neither
/// its class ([`is_unheard_by_class`]) nor somebody who listens to it, and for values that are other ones: nobody is told, and who writes tells those that inherit them. `None`, with
/// nothing done and `values` not called, where one of the two has no local value that is all the object has for it, or checks its values: then [`FerroObject::set_value`] does it.
pub fn exchange<T: StyledValue, U: StyledValue>(object: &FerroObject, one: &'static StyledProperty<T>, other: &'static StyledProperty<U>, values: impl FnOnce() -> (T, U)) -> Option<(T, U)> {
    let (first, second) = (one.as_property(), other.as_property());
    if one.stored().is_checked() || other.stored().is_checked() {
        return None;
    }
    let stored = || {
        let (value, other) = values();
        (value.into_storage(), other.into_storage())
    };
    let (value, other) = object.values().exchange(first, second, stored)?;
    if first.inherits() || second.inherits() {
        crate::property_store::inherited_value_changes();
    }
    // SAFETY: the store has values of a property in its storage type.
    Some(unsafe { (T::from_storage_trusted(value), U::from_storage_trusted(other)) })
}

/// Whether [`exchange`] finds a local value of each of two properties in its place.
#[inline]
pub fn has_both(object: &FerroObject, one: &FerroProperty, other: &FerroProperty) -> bool {
    object.values().slots_of(one, other).is_some()
}

/// Whether no class of an object changes its values of a property or reacts to a change of one itself. Those of the binding are not asked, and neither are the handlers of the property
/// ([`OthersInClass`]), nor who listens to the object. The answer is that for all objects of the class, for as long as the [`hearing_version`] stays.
pub fn is_unheard_by_class(object: &FerroObject, property: &'static FerroProperty) -> bool {
    let class = object.get_type();
    let layers = tls().hooks.get().and_then(|hooks| property.changed().layers_on_class(class, property, hooks.is_own));
    !property.coerces(|| class) && layers.is_some_and(|layers| layers.is_empty())
}

/// Takes the local value of a property away and tells nobody, as [`put_over`] gives it: what a style gives, or the default, is there again. False, with nothing done, where
/// [`FerroObject::clear_value_untyped`] has to do it.
pub fn take_away(object: &FerroObject, property: &'static FerroProperty) -> bool {
    !property.coerces(|| object.get_type()) && object.values().take_local_away(object, property)
}

/// [`put_over`] for a property [`member_slot`] has an answer for, with the numbers of its members.
pub fn put_member_over(object: &FerroObject, property: &'static FerroProperty, number: i64) -> Option<(i64, bool)> {
    // The store has numbers of members only.
    property.members()?.index_of(number)?;
    let default = || property.styled_codec().enum_storage((*default_value(property, object.get_type())).as_any());
    let before = object.values().put_local_over(property, crate::EnumValue::new(number), default)?.value();
    Some((before, before != number))
}

/// The values a binding of another language gives an object for a styled property at the priority of a style, a template or an animation: an entry
/// of the store that listens to nobody. The store has it, and the binding finds it as long as that is so ([`there`](Self::there)).
pub struct GivenValues(Weak<BoxedBindingEntry>);

impl GivenValues {
    /// A new entry, without a value yet. `None`, with nothing done and the argument refused: for a direct property, which has no priorities, and
    /// for local values, which are written ([`FerroObject::set_value`]).
    pub fn new(object: &FerroObject, property: &'static FerroProperty, priority: BindingPriority) -> Option<Self> {
        if property.is_direct() || priority == BindingPriority::LocalValue {
            crate::refuse!(Argument, return None, "The property '{}' has no source of values at the priority {priority:?}.", property.name());
        }
        crate::unless_refused!(FerroObject::validate_priority(priority), return None);
        Some(Self(Rc::downgrade(&object.values().add_boxed_entry(object, property, BoxedSource::None, priority))))
    }

    /// Whether the store has the entry no more: the object is gone, or somebody ended it.
    pub fn is_gone(&self) -> bool {
        self.0.strong_count() == 0
    }

    /// The entry, as long as the store has it.
    pub fn there(&self) -> Option<GivenThere> {
        let entry = self.0.upgrade()?;
        Some(GivenThere { object: entry.owner()?, entry })
    }
}

/// One value of a property at a priority other than that of local values, in a box nobody else has.
pub struct GivenValue {
    frame: Weak<ImmediateValueFrame>,
    entry: Weak<crate::property_store::FixedValueEntry>,
    property: &'static FerroProperty,
}

impl GivenValue {
    /// Gives an object the value, `None` for the default value of the property: the strongest one counts at once. Nothing is done, and the argument refused, as
    /// with [`GivenValues::new`] and for a value the property does not take.
    pub fn new(object: &FerroObject, property: &'static FerroProperty, value: Option<BoxedValue>, priority: BindingPriority) -> Option<Self> {
        if property.is_direct() || priority == BindingPriority::LocalValue {
            crate::refuse!(Argument, return None, "The property '{}' has no value at the priority {priority:?}.", property.name());
        }
        crate::unless_refused!(FerroObject::validate_priority(priority), return None);
        if value.as_ref().is_some_and(|value| !property.is_valid_value((**value).as_any())) {
            property.value_not_valid();
            return None;
        }
        let value = value.unwrap_or_else(|| property.routes().route_get_default_value(object.get_type()));
        let (frame, entry) = object.values().set_boxed_value(object, property, value, priority);
        Some(Self { frame, entry, property })
    }

    /// Whether the store has the value no more, as the object is gone.
    pub fn is_gone(&self) -> bool {
        self.frame.strong_count() == 0
    }

    /// The object that has the value.
    pub fn object(&self) -> Option<Ref<FerroObject>> {
        self.frame.upgrade()?.base().owner()
    }

    /// The property it is for.
    pub fn property(&self) -> &'static FerroProperty {
        self.property
    }

    /// Takes the value back: the property is as it was without it. Returns the boxed value if no other owner holds it so the caller can reuse the allocation.
    pub fn end(self) -> Option<BoxedValue> {
        let frame = self.frame.upgrade()?;
        let entry = self.entry.upgrade();
        let property = self.property;
        drop(self);
        frame.on_entry_disposed(property);
        ImmediateValueFrame::recycle(frame);
        entry.and_then(|entry| crate::property_store::FixedValueEntry::recycle(entry, property))
    }
}

static ASK: OnceLock<fn(i64, bool)> = OnceLock::new();

/// Gives what the store calls with the number of a source ([`GivenThere::follow`]) when it wants the values of that, which are given before the call ends,
/// and with `false` when it does not any more. The first one stays. UI thread only.
pub fn ask_by(ask: fn(i64, bool)) {
    let _ = ASK.set(ask);
}

pub(crate) fn ask(number: i64, is_wanted: bool) {
    if let Some(ask) = ASK.get() {
        ask(number, is_wanted);
    }
}

static IS_SAME: OnceLock<fn(&dyn AnyValue, &dyn AnyValue) -> bool> = OnceLock::new();

/// Gives what says whether two values are one object of the other language, which nothing here can tell. The first one stays.
pub fn compare_by(is_same: fn(&dyn AnyValue, &dyn AnyValue) -> bool) {
    let _ = IS_SAME.set(is_same);
}

/// Whether two values are one object of the other language ([`compare_by`]).
pub fn is_same(one: &dyn AnyValue, other: &dyn AnyValue) -> bool {
    IS_SAME.get().is_some_and(|is_same| is_same(one, other))
}

/// [`GivenValues`] the store has.
pub struct GivenThere {
    object: Ref<FerroObject>,
    entry: Rc<BoxedBindingEntry>,
}

impl GivenThere {
    /// The object that has the values.
    pub fn object(&self) -> &FerroObject {
        &self.object
    }

    /// The property they are for.
    pub fn property(&self) -> &'static FerroProperty {
        self.entry.property()
    }

    /// Whether the store looks for the value right now: it tells what becomes of that when it has it.
    pub fn is_asked(&self) -> bool {
        self.entry.is_asked()
    }

    /// The next value, in a box nobody else has; `None` for the default value of the property, which a value has too that the property does not
    /// take. A box comes back that is not used any more, with the value before, or with this one where they are the same.
    pub fn give(&self, value: Option<BoxedValue>) -> Option<BoxedValue> {
        self.entry.give(value)
    }

    /// Has the store ask for the values by `number` from now on, with [`ask_by`]: whether it wants them now. It asks when a stronger value goes that hid
    /// them, and says so when one comes.
    pub fn follow(&self, number: i64) -> bool {
        self.entry.follow(number)
    }

    /// There are no more, and the property is as it was without them.
    pub fn end(&self) {
        self.entry.end();
    }
}

/// The member of the enumeration of a property with a number, as an untyped value.
pub fn boxed_member(property: &'static FerroProperty, number: i64) -> Option<crate::BoxedValue> {
    let members = property.members()?;
    crate::ferro_property::box_enum_member(members, members.index_of(number)?)
}

/// Registers a styled property of any value type on a class.
pub fn register_property(owner: &'static TypeInfo, property: &'static FerroProperty) {
    crate::FerroPropertyRegistry::instance().register_core(owner, property);
}

/// Begins or ends the update of the data context of an object, which a binding has in a property of its own.
pub fn notify_data_context(object: &FerroObject, property: &'static FerroProperty, update_started: bool) {
    if let Some(element) = object.downcast_ref::<crate::StyledElement>() {
        element.data_context_notifying_core(property, update_started);
    }
}

/// As [`notify_data_context`] for an object whose class does nothing when an update begins or ends: it is noted, and those below are left to who knows them. False, with nothing done:
/// it was in an update already, or is in none.
#[inline]
pub fn note_updating(object: &FerroObject, property: &'static FerroProperty, is_updating: bool) -> bool {
    object.downcast_ref::<crate::StyledElement>().is_some_and(|element| element.note_updating(property, is_updating))
}

/// Whether an object is one of the logical children of the one it inherits from, which are in an update of the data context with it.
#[inline]
pub fn is_updated_with(object: &FerroObject, above: &FerroObject) -> bool {
    object.downcast_ref::<crate::StyledElement>().is_some_and(|element| element.is_logical_parent(above))
}

/// Whether the update of the data context of an element that is running is the one of `property`.
pub fn is_updating_data_context(element: &crate::StyledElement, property: &'static FerroProperty) -> bool {
    element.is_updating_data_context(property)
}

/// A property with the members of an enumeration that are numbered from zero in order, which the store keeps as numbers of 64 bits.
#[derive(Clone, Copy, Debug)]
pub struct MemberSlot {
    /// What a change has an effect on ([`effects_on`]).
    pub effects: u8,
    /// The meta word of a slot with a member.
    pub meta: u16,
    /// How many members there are: a binding writes no other number.
    pub count: u16,
}

/// [`effects_on`] for a property with the members of an enumeration, whatever type they have. `None` also where the numbers are others, or
/// the property refuses some members.
pub fn member_slot(object: &FerroObject, property: &'static FerroProperty, is_own: fn(&TypeInfo) -> bool) -> Option<MemberSlot> {
    let members = property.members()?;
    let count = members.count_in_order()?;
    if property.is_direct() || property.coerces(|| object.get_type()) || property.validates_values() {
        return None;
    }
    // Only what the store keeps as a number.
    property.styled_codec().enum_storage(members.member(0)?)?;
    let meta = crate::property_store::word_meta::<crate::EnumValue>(property)?;
    Some(MemberSlot { effects: effects_of(object, property, is_own)?, meta, count })
}

/// Whether the values of `property` are coerced on the objects of the class of `object`: a binding that keeps a value beside it asks what became of the one it gave.
pub fn is_coerced(object: &FerroObject, property: &'static FerroProperty) -> bool {
    property.coerces(|| object.get_type())
}

/// Whether a property refuses some values: a binding writes only what it has checked in the same way.
pub fn is_validated<T: StyledValue>(property: &'static StyledProperty<T>) -> bool {
    property.is_validated()
}

/// The meta word of a slot that holds a value of `property`, whose values fit into a word.
pub fn slot_meta<T: StyledValue>(property: &'static StyledProperty<T>) -> Option<u16> {
    crate::property_store::word_meta::<T::Storage>(property.as_property())
}

/// Whether an object has the default value of a property, which is that of its class: it has none of its own and inherits none.
pub fn has_default(object: &FerroObject, property: &'static FerroProperty) -> bool {
    object.values().get_priority(property) == BindingPriority::Unset
}

/// The objects with values `object` inherits, the nearest first, which is the object itself where it has one: none where no object has one for `property`.
pub fn holders(object: &FerroObject, property: &'static FerroProperty) -> impl Iterator<Item = Ref<FerroObject>> {
    let nearest = if property.holders() == 0 { None } else { object.values().inheritance_ancestor() };
    std::iter::successors(nearest, |holder| holder.values().holder_above(holder))
}

/// Says for as long as it is there that a store looks at all its values, as when the last style goes: a change of state too, whose values come and go one after the other.
pub(crate) struct Looks(());

impl Looks {
    #[inline]
    pub fn begin() -> Self {
        let looks = &tls().looks;
        looks.set(looks.get() + 1);
        Self(())
    }

    #[inline]
    pub fn is_one_going() -> bool {
        tls().looks.get() > 0
    }
}

impl Drop for Looks {
    #[inline]
    fn drop(&mut self) {
        let looks = &tls().looks;
        looks.set(looks.get() - 1);
        state_told();
    }
}

/// Says for as long as it is there of which object an inherited value is whose change is told below it.
pub(crate) struct Below(*const FerroObject);

impl Below {
    #[inline]
    pub fn of(holder: &FerroObject) -> Self {
        Self(tls().above.replace(holder))
    }
}

impl Drop for Below {
    #[inline]
    fn drop(&mut self) {
        tls().above.set(self.0);
    }
}

/// Has the current thread call `ask` before anything formats or reads with its culture ([`current_formatting`](crate::utilities::CultureInfo::current_formatting)):
/// where the program sets the culture in another language, it may be another one since that language told of it, and `ask` sets that one here then. The locale of
/// the thread is not asked for: the layout of every text reads [`current_locale`](fn@crate::utilities::current_locale), which stays the one that was told.
pub fn ask_before_formatting(ask: Option<fn()>) {
    tls().formats.set(ask);
}

#[inline]
pub(crate) fn culture_is_used() {
    if let Some(ask) = tls().formats.get() {
        ask();
    }
}

/// The change of a value that others inherit, on its way down to them.
pub struct InheritedChange<'a> {
    holder: &'a FerroObject,
    property: &'static FerroProperty,
    old_value: &'a dyn Any,
    new_value: &'a dyn Any,
}

impl<'a> InheritedChange<'a> {
    pub fn new(holder: &'a FerroObject, property: &'static FerroProperty, old_value: &'a dyn Any, new_value: &'a dyn Any) -> Self {
        Self { holder, property, old_value, new_value }
    }

    /// The object that has the value.
    pub fn holder(&self) -> &FerroObject {
        self.holder
    }

    pub fn property(&self) -> &'static FerroProperty {
        self.property
    }

    /// The value before, as one of its type.
    pub fn old_value<T: 'static>(&self) -> Option<&T> {
        self.old_value.downcast_ref()
    }

    pub fn new_value<T: 'static>(&self) -> Option<&T> {
        self.new_value.downcast_ref()
    }

    /// Tells an object that it inherits the new value, if somebody hears that there, as the engine does on its own way down.
    pub fn tell(&self, object: &FerroObject) {
        if object.hears_inherited(self.property) {
            object.raise_inherited_property_changed(self.property, self.old_value, self.new_value, BindingPriority::Inherited);
        }
    }

    /// As [`tell`](Self::tell) for an object of the class `others` is for, where the binding itself has nothing to hear of the change now. Gives whether something was run.
    pub fn tell_others(&self, object: &FerroObject, others: OthersInClass) -> bool {
        let is_heard = others.are_told(object, self.property);
        if is_heard {
            object.raise_inherited_property_changed(self.property, self.old_value, self.new_value, BindingPriority::Inherited);
        }
        is_heard
    }

    /// The changes that are told until this is dropped come from the holder ([`told_from`]).
    #[must_use]
    pub fn below(&self) -> impl Drop {
        Below::of(self.holder)
    }
}

/// Who beside the binding hears an [`InheritedChange`] on the objects of one class: asked once for all of them. It holds as long as the [`hearing_version`] does.
#[derive(Clone, Copy)]
pub struct OthersInClass {
    hears: Heard,
    /// It may start a transition of the object.
    follows: bool,
}

#[derive(Clone, Copy)]
enum Heard {
    No,
    Yes,
    /// Where this says so of the object.
    One(Question),
    /// The object is asked all there is to ask.
    Asked,
}

impl OthersInClass {
    /// For a class nothing is known of: each object is asked.
    pub const ASKED: Self = Self { hears: Heard::Asked, follows: false };

    /// Who hears a change of `property` on the objects of the class of `object`.
    pub fn of(object: &FerroObject, property: &'static FerroProperty) -> Self {
        let Some(questions) = property.changed().questions_to(object.get_type(), property) else { return Self { hears: Heard::Yes, follows: false } };
        let is_follows = |question: &Question| std::ptr::fn_addr_eq(*question, Animatable::FOLLOWS);
        let is_binding = |question: &Question| tls().hooks.get().is_some_and(|hooks| std::ptr::fn_addr_eq(*question, hooks.hears_inherited));
        let follows = questions.iter().flatten().any(is_follows);
        let mut asked = questions.into_iter().flatten().filter(|question| !is_follows(question) && !is_binding(question));
        let hears = match (asked.next(), asked.next()) {
            (None, _) => Heard::No,
            (Some(question), None) => Heard::One(question),
            _ => Heard::Asked,
        };
        Self { hears, follows }
    }

    /// Whether somebody beside the binding hears a change of `property` that reaches an object of this class.
    #[inline]
    pub fn are_told(&self, object: &FerroObject, property: &'static FerroProperty) -> bool {
        let hears = match self.hears {
            Heard::No => false,
            Heard::Yes => true,
            Heard::One(question) => question(object, property),
            Heard::Asked => object.hears_inherited(property),
        };
        // SAFETY: the question is one to the class, whose objects have an `Animatable` at offset zero.
        hears || object.is_listened_to(property) || self.follows && unsafe { crate::cast_this::<FerroObject, Animatable>(object) }.starts_transition(property)
    }
}

type TakesInherited = fn(&InheritedChange<'_>) -> bool;

/// Has a binding asked first when the change of a value that others inherit is about to go down from its object, or nobody: where the answer is yes, the binding tells those
/// below itself. Gives what was asked before.
pub fn take_inherited(takes: Option<TakesInherited>) -> Option<TakesInherited> {
    tls().takes.replace(takes)
}

#[inline]
pub(crate) fn takes_inherited(holder: &FerroObject, property: &'static FerroProperty, old_value: &dyn Any, new_value: &dyn Any) -> bool {
    tls().takes.get().is_some_and(|takes| takes(&InheritedChange::new(holder, property, old_value, new_value)))
}

type Moved = (*const FerroObject, *const Option<Ref<FerroObject>>);

/// Says for as long as it is there which object moves, and what it inherited from: it, and what is below it, is told what it inherits now.
pub(crate) struct Moves<'a>(*const FerroObject, Option<Moved>, std::marker::PhantomData<&'a FerroObject>);

impl<'a> Moves<'a> {
    #[inline]
    pub fn of(object: &'a FerroObject, old: &'a Option<Ref<FerroObject>>) -> Self {
        let tls = tls();
        Self(tls.above.replace(std::ptr::null()), tls.moves.replace(Some((object, old))), std::marker::PhantomData)
    }
}

impl Drop for Moves<'_> {
    #[inline]
    fn drop(&mut self) {
        let tls = tls();
        tls.above.set(self.0);
        tls.moves.set(self.1);
    }
}

/// The object that moves, and the one above it before if there was one, where a change is told that comes from no object above ([`told_from`]).
pub fn who_moves() -> Option<(Ref<FerroObject>, Option<Ref<FerroObject>>)> {
    // SAFETY: the frame both lie in is there as long as they are set.
    tls().moves.get().map(|(object, old)| unsafe { ((*object).to_ref(), (*old).clone()) })
}

/// The object with the value whose change `object` hears because it inherits it. None where it moved, and inherits from another one.
pub fn told_from(object: &FerroObject) -> Option<Ref<FerroObject>> {
    let from = tls().above.get();
    if from.is_null() {
        return None;
    }
    std::iter::successors(object.inheritance_parent(), |above| above.inheritance_parent()).find(|above| std::ptr::eq(&**above, from))
}

/// Whether the inherited value whose change is told now is one of this object, which may be gone.
#[inline]
pub fn is_told_from(holder: *const FerroObject) -> bool {
    std::ptr::eq(tls().above.get(), holder)
}

/// Whether an object inherits from this one.
#[inline]
pub fn has_inheritance_children(object: &FerroObject) -> bool {
    object.has_inheritance_children()
}

/// Whether an object has no value of its own for either of two properties.
#[inline]
pub fn has_neither(object: &FerroObject, one: &FerroProperty, other: &FerroProperty) -> bool {
    object.values().has_neither(one, other)
}

/// Whether `f` is true for all objects that inherit from this one, asked in the order in which they are told of an inherited value, up to the first it is false for.
pub fn all_inheritance_children(object: &FerroObject, f: impl FnMut(&Ref<FerroObject>) -> bool) -> bool {
    object.all_inheritance_children(f)
}

/// Whether the change of state an object is told of gives `property` another value after the one that is told now. Where the values are told by looks that is not
/// known before: then it may, where something gives the property a value, or gave it the one it has.
pub fn is_to_come(object: &FerroObject, property: &FerroProperty) -> bool {
    object.values().is_to_come(property)
}

/// Which of the two properties a binding has for one thing has a value that was set by `set_current_value`: whether it is the first one, which is asked first.
/// `None` where neither has, and where the second one has no value at all, so that nothing of it is over or in the way: for most objects two bits say that.
#[inline]
pub fn current_of(object: &FerroObject, first: &FerroProperty, second: &FerroProperty) -> Option<bool> {
    object.values().current_of(first, second)
}

/// Whether an object may have a value of a property, and one that was set by `set_current_value`, of this property or of another one. For most objects the
/// answer is no, which two bits say: what stands before a question that costs more than that.
#[inline]
pub fn may_have_where_current(object: &FerroObject, property: &FerroProperty) -> bool {
    object.values().may_have_where_current(property)
}

/// How many changes of state are told now, each in a handler of the one before.
pub fn states_going() -> usize {
    crate::property_store::states_going() + tls().looks.get()
}

/// Calls `then` whenever a change of state is told, with how many still are. `None`: nobody waits any more.
pub fn wait_for_state(then: Option<fn(usize)>) {
    tls().waits.set(then);
}

/// A change of state is told.
#[inline]
pub(crate) fn state_told() {
    if let Some(then) = tls().waits.get() {
        then(states_going());
    }
}

/// Does what changes with `effects` have an effect on.
pub fn apply_effects(object: &FerroObject, effects: u8) {
    if let Some(element) = object.downcast_ref::<Layoutable>() {
        if effects & MEASURE != 0 {
            element.invalidate_measure();
        }
        if effects & ARRANGE != 0 {
            element.invalidate_arrange();
        }
    }
    if effects & (RENDER | COMPOSE) != 0 {
        if let Some(visual) = object.downcast_ref::<Visual>() {
            if effects & RENDER != 0 {
                visual.invalidate_visual();
            }
            if effects & COMPOSE != 0 {
                visual.invalidate_composition_properties();
            }
        }
    }
}

/// Keeps the casts above honest: what is laid out is drawn.
const _: fn(&Layoutable) -> &Visual = |element| element.upcast();

/// Which elements an input hit test finds: elements that take input, are shown and in a tree, and with `enabled_only` those that are
/// enabled too.
pub fn input_filter(enabled_only: bool) -> fn(&Visual) -> bool {
    input_extensions::hit_test_filter(enabled_only)
}

#[cfg(test)]
#[path = "language_binding_tests.rs"]
mod tests;

/// The default a property has for a class, as an untyped value.
pub fn default_value(property: &FerroProperty, class: &'static crate::TypeInfo) -> crate::BoxedValue {
    property.routes().route_get_default_value(class)
}
