//! The automation peers of .NET. FerroUI has the peers of all controls, and the platform asks them; a peer of .NET is an object in front of one
//! of them. Where its class is one of an application, it overrides members, and FerroUI has to ask it: the peer of FerroUI gets a copy of the
//! table of its class in which every member a class of .NET can override asks .NET (`patch`), and what .NET does not override comes back with
//! [`ferro_dotnet_peer_base`], which runs the member FerroUI has. The patterns of an application (`IInvokeProvider`) are the same way around:
//! [`ManagedProvider`] stands for the ones .NET says it has.
//!
//! The tables below say which members cross, and with which numbers. `Peers.g.cs` is written from them.

use crate::managed::{for_call, managed_of, original, original_table, status_of};
use crate::slots::ManagedDecimal;
use ferroui_base::data::core::{ValueType, ValueTypes};
use ferroui_base::reactive::Subscription;
use ferroui_base::utilities::{Decimal, FormatError};
use ferroui_base::{instantiate, AnyValue, BoxedValue, FerroObject, ObjectType, Rect, Ref, Upcast};
use ferroui_capi::{handle_of, object_of, shim, FerroHandle, FerroStatus, FERRO_BAD_HANDLE, FERRO_INVALID_ARGUMENT, FERRO_NULL_POINTER, FERRO_OK, FERRO_TYPE_MISMATCH};
use ferroui_controls::automation::peers::*;
use ferroui_controls::automation::provider::*;
use ferroui_controls::automation::*;
use ferroui_controls::{ContentControl, Control, SelectionMode, TextBox};
use ferroui_controls::primitives::{RangeBase, SelectingItemsControl};
use std::cell::{Cell, RefCell};
use std::ffi::{c_char, c_void};
use std::rc::Rc;

/// What crosses for one member: the arguments on the way there, and what it returned on the way back. Numbers are in the first fields, two of them in
/// two, and a rectangle in all four. An enum, a flag and the handle of a peer are in `whole`; so is the length of what lies at `data`, the bytes of
/// a text or the handles of peers, where -1 stands for none. `kind` says what a value of any type is ([`boxed`]), or why a member refused.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PeerValue {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub whole: i64,
    pub data: *const c_void,
    pub kind: i32,
}

impl PeerValue {
    const NONE: Self = Self { x: 0.0, y: 0.0, width: 0.0, height: 0.0, whole: -1, data: std::ptr::null(), kind: 0 };
}

/// What .NET does for its peers. The first argument is the weak handle of one.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct PeerCalls {
    /// Answers for a member, by its number: false where the peer is gone, or failed.
    pub answer: unsafe extern "C" fn(*mut c_void, i32, *mut PeerValue) -> bool,
    /// Hears that a property changed, by its number, with both values.
    pub changed: unsafe extern "C" fn(*mut c_void, i32, *const PeerValue, *const PeerValue),
}

ferroui_base::ferro_thread_local! {
    static CALLS: Cell<Option<PeerCalls>> = const { Cell::new(None) };
    /// The two texts and the peers that crossed last: whoever gets them reads them before it does anything else. A change has two texts.
    static TEXTS: RefCell<[String; 2]> = const { RefCell::new([String::new(), String::new()]) };
    static PEERS: RefCell<Vec<FerroHandle>> = const { RefCell::new(Vec::new()) };
    /// The value for a text or for peers .NET wants to have kept: it copies the value at once.
    static KEPT: Cell<PeerValue> = const { Cell::new(PeerValue::NONE) };
    /// The peer, by its address, and the property whose change .NET raises now: .NET has told its own listeners.
    static RAISED: Cell<Option<(usize, i32)>> = const { Cell::new(None) };
}

// ---- the types that cross -----------------------------------------------------------------------

/// What a member returns.
trait Crossing: Sized {
    /// What stands for an answer nobody gives.
    fn none() -> Self;
    fn write(self, value: &mut PeerValue);
    fn read(value: &PeerValue) -> Self;
}

impl Crossing for () {
    fn none() {}
    fn write(self, _value: &mut PeerValue) {}
    fn read(_value: &PeerValue) {}
}

impl Crossing for bool {
    fn none() -> Self {
        false
    }
    fn write(self, value: &mut PeerValue) {
        value.whole = self.into();
    }
    fn read(value: &PeerValue) -> Self {
        value.whole != 0
    }
}

impl Crossing for i32 {
    fn none() -> Self {
        0
    }
    fn write(self, value: &mut PeerValue) {
        value.whole = self.into();
    }
    fn read(value: &PeerValue) -> Self {
        value.whole as i32
    }
}

impl Crossing for f64 {
    fn none() -> Self {
        0.0
    }
    fn write(self, value: &mut PeerValue) {
        value.x = self;
    }
    fn read(value: &PeerValue) -> Self {
        value.x
    }
}

/// A decimal of .NET is as long as two numbers, and is in their place.
impl Crossing for Decimal {
    fn none() -> Self {
        Self::ZERO
    }
    fn write(self, value: &mut PeerValue) {
        let (first, second) = ManagedDecimal::of(&self).halves();
        (value.x, value.y) = (f64::from_bits(first as u64), f64::from_bits(second as u64));
    }
    fn read(value: &PeerValue) -> Self {
        ManagedDecimal::of_halves(value.x.to_bits() as i64, value.y.to_bits() as i64).value()
    }
}

impl Crossing for Rect {
    fn none() -> Self {
        Self::default()
    }
    fn write(self, value: &mut PeerValue) {
        (value.x, value.y, value.width, value.height) = (self.x, self.y, self.width, self.height);
    }
    fn read(value: &PeerValue) -> Self {
        Self::new(value.x, value.y, value.width, value.height)
    }
}

impl Crossing for SelectionMode {
    fn none() -> Self {
        Self::default()
    }
    fn write(self, value: &mut PeerValue) {
        value.whole = self.bits().into();
    }
    fn read(value: &PeerValue) -> Self {
        Self::from_bits_truncate(value.whole as i32)
    }
}

/// Enums whose numbers go from 0 to that of the last member without a gap, with what stands for no answer.
macro_rules! numbered {
    ($($kind:ident: $none:ident to $last:ident,)*) => {$(
        impl Crossing for $kind {
            fn none() -> Self {
                Self::$none
            }
            fn write(self, value: &mut PeerValue) {
                value.whole = self as i64;
            }
            fn read(value: &PeerValue) -> Self {
                if !(0..=Self::$last as i64).contains(&value.whole) {
                    return Self::none();
                }
                // SAFETY: the enum is an `i32`, and has a member for each number up to the last.
                unsafe { std::mem::transmute::<i32, Self>(value.whole as i32) }
            }
        }
    )*};
}

numbered! {
    AutomationControlType: None to ScrollViewer,
    AutomationLandmarkType: Custom to Custom,
    AutomationLiveSetting: Off to Assertive,
    ExpandCollapseState: Collapsed to PartiallyExpanded,
    ToggleState: Off to Indeterminate,
    ScrollAmount: NoAmount to SmallIncrement,
}

impl Crossing for Option<AutomationLandmarkType> {
    fn none() -> Self {
        None
    }
    fn write(self, value: &mut PeerValue) {
        match self {
            Some(kind) => kind.write(value),
            None => value.whole = -1,
        }
    }
    fn read(value: &PeerValue) -> Self {
        (value.whole >= 0).then(|| Crossing::read(value))
    }
}

/// Puts a text where the other side reads it.
fn keep_text(text: String, value: &mut PeerValue) {
    let (data, length) = keep(text);
    (value.data, value.whole) = (data.cast(), length as i64);
}

/// Keeps a text until two others came, and says where its bytes are, and how many.
pub(crate) fn keep(text: String) -> (*const u8, usize) {
    TEXTS.with(|kept| {
        let mut kept = kept.borrow_mut();
        kept.swap(0, 1);
        kept[0] = text;
        (kept[0].as_ptr(), kept[0].len())
    })
}

fn keep_peers(peers: Vec<FerroHandle>, value: &mut PeerValue) {
    PEERS.with(|kept| {
        let mut kept = kept.borrow_mut();
        *kept = peers;
        (value.data, value.whole) = (kept.as_ptr().cast(), kept.len() as i64);
    });
}

impl Crossing for Option<String> {
    fn none() -> Self {
        None
    }
    fn write(self, value: &mut PeerValue) {
        match self {
            Some(text) => keep_text(text, value),
            None => value.whole = -1,
        }
    }
    fn read(value: &PeerValue) -> Self {
        // SAFETY: a value has the address of its text and the length of it.
        (value.whole >= 0).then(|| String::from_utf8_lossy(unsafe { bytes_at(value) }).into_owned())
    }
}

/// The bytes of the text of a value.
///
/// # Safety
/// There are `whole` bytes at `data`, or `whole` is 0.
unsafe fn bytes_at(value: &PeerValue) -> &[u8] {
    if value.whole <= 0 {
        return &[];
    }
    // SAFETY: the caller's.
    unsafe { std::slice::from_raw_parts(value.data.cast(), value.whole as usize) }
}

impl Crossing for String {
    fn none() -> Self {
        Self::new()
    }
    fn write(self, value: &mut PeerValue) {
        keep_text(self, value);
    }
    fn read(value: &PeerValue) -> Self {
        Option::<Self>::read(value).unwrap_or_default()
    }
}

/// A peer crosses to .NET with a reference of its own, which .NET gives back; .NET keeps the reference of what it gives.
impl Crossing for Option<Ref<AutomationPeer>> {
    fn none() -> Self {
        None
    }
    fn write(self, value: &mut PeerValue) {
        value.whole = self.and_then(|peer| handle_of(peer.upcast())).map_or(0, |handle| handle as i64);
    }
    fn read(value: &PeerValue) -> Self {
        object_of(value.whole as FerroHandle)?.cast()
    }
}

impl Crossing for Option<Vec<Ref<AutomationPeer>>> {
    fn none() -> Self {
        None
    }
    fn write(self, value: &mut PeerValue) {
        match self {
            Some(peers) => keep_peers(peers.into_iter().filter_map(|peer| handle_of(peer.upcast())).collect(), value),
            None => value.whole = -1,
        }
    }
    fn read(value: &PeerValue) -> Self {
        let count = usize::try_from(value.whole).ok()?;
        if count == 0 {
            return Some(Vec::new());
        }
        // SAFETY: a value has the address of the handles and their count.
        let handles = unsafe { std::slice::from_raw_parts(value.data.cast::<FerroHandle>(), count) };
        Some(handles.iter().filter_map(|handle| object_of(*handle)?.cast()).collect())
    }
}

impl Crossing for Vec<Ref<AutomationPeer>> {
    fn none() -> Self {
        Self::new()
    }
    fn write(self, value: &mut PeerValue) {
        Some(self).write(value);
    }
    fn read(value: &PeerValue) -> Self {
        Option::<Self>::read(value).unwrap_or_default()
    }
}

impl Crossing for Rc<Vec<Ref<AutomationPeer>>> {
    fn none() -> Self {
        Self::default()
    }
    fn write(self, value: &mut PeerValue) {
        (*self).clone().write(value);
    }
    fn read(value: &PeerValue) -> Self {
        Self::new(Crossing::read(value))
    }
}

/// A pattern crosses as the peer that has it.
macro_rules! patterns {
    ($($provider:ident,)*) => {$(
        impl Crossing for Option<Rc<dyn $provider>> {
            fn none() -> Self {
                None
            }
            fn write(self, value: &mut PeerValue) {
                self.map(|provider| provider.peer()).write(value);
            }
            fn read(value: &PeerValue) -> Self {
                Option::<Ref<AutomationPeer>>::read(value)?.get_provider::<dyn $provider>()
            }
        }
    )*};
}

patterns! { IScrollProvider, ISelectionProvider, }

/// Why a member refused: the number of the refusal, and what it says.
trait Refusal {
    fn refused(self) -> (i32, String);
}

impl Refusal for AutomationError {
    fn refused(self) -> (i32, String) {
        refusal(self)
    }
}

impl Refusal for ElementNotEnabledError {
    fn refused(self) -> (i32, String) {
        AutomationError::ElementNotEnabled(self).refused()
    }
}

impl Refusal for ProviderError {
    fn refused(self) -> (i32, String) {
        let error = match self.downcast::<AutomationError>() {
            Ok(error) => return error.refused(),
            Err(error) => error,
        };
        match error.downcast::<ElementNotEnabledError>() {
            Ok(error) => error.refused(),
            Err(error) => (if error.is::<FormatError>() { FORMAT } else { NOT_KNOWN }, error.to_string()),
        }
    }
}

macro_rules! refusals {
    ($($number:literal $refusal:ident,)*) => {
        fn refusal(error: AutomationError) -> (i32, String) {
            match error {
                $(AutomationError::$refusal(why) => ($number, why.to_string()),)*
                error => (NOT_KNOWN, format!("{error:?}")),
            }
        }
    };
}

/// A refusal without a number is an operation that is not valid now.
const NOT_KNOWN: i32 = 1;
/// The refusal of a text that is no value of the control: an error of its own type.
const FORMAT: i32 = 5;

// .NET throws the exception with the name of the refusal.
refusals! {
    1 InvalidOperation,
    2 ElementNotEnabled,
    3 ArgumentOutOfRange,
    4 NotSupported,
}

/// .NET throws the exception for a refusal (`kind`); what .NET throws itself does not come back here.
impl<E: Refusal> Crossing for Result<(), E> {
    fn none() -> Self {
        Ok(())
    }
    fn write(self, value: &mut PeerValue) {
        let Err(error) = self else { return };
        let (kind, text) = error.refused();
        keep_text(text, value);
        value.kind = kind;
    }
    fn read(_value: &PeerValue) -> Self {
        Ok(())
    }
}

/// What a member takes: `at` is the place among the numbers.
trait Argument {
    type Kept;
    fn put(&self, value: &mut PeerValue, at: usize);
    fn keep(value: &PeerValue, at: usize) -> Self::Kept;
}

impl Argument for f64 {
    type Kept = Self;
    fn put(&self, value: &mut PeerValue, at: usize) {
        *(if at == 0 { &mut value.x } else { &mut value.y }) = *self;
    }
    fn keep(value: &PeerValue, at: usize) -> Self {
        if at == 0 { value.x } else { value.y }
    }
}

impl Argument for ScrollAmount {
    type Kept = Self;
    fn put(&self, value: &mut PeerValue, at: usize) {
        f64::from(*self as i32).put(value, at);
    }
    fn keep(value: &PeerValue, at: usize) -> Self {
        Crossing::read(&PeerValue { whole: f64::keep(value, at) as i64, ..PeerValue::NONE })
    }
}

impl Argument for Option<Ref<AutomationPeer>> {
    type Kept = Self;
    fn put(&self, value: &mut PeerValue, _at: usize) {
        self.clone().write(value);
    }
    fn keep(value: &PeerValue, _at: usize) -> Self {
        Crossing::read(value)
    }
}

impl Argument for Option<&str> {
    type Kept = Option<String>;
    fn put(&self, value: &mut PeerValue, _at: usize) {
        self.map(str::to_owned).write(value);
    }
    fn keep(value: &PeerValue, _at: usize) -> Option<String> {
        Crossing::read(value)
    }
}

/// Gives a member what was kept for it.
trait Lent<'a, T> {
    fn lent(&'a self) -> T;
}

impl<T: Clone> Lent<'_, T> for T {
    fn lent(&self) -> T {
        self.clone()
    }
}

impl<'a> Lent<'a, Option<&'a str>> for Option<String> {
    fn lent(&'a self) -> Option<&'a str> {
        self.as_deref()
    }
}

// ---- the members .NET overrides -----------------------------------------------------------------

/// Asks the object of .NET that stands for one of FerroUI; none where there is no such object any more, or it failed.
fn ask<R: Crossing>(object: &FerroObject, member: i32, put: impl FnOnce(&mut PeerValue)) -> Option<R> {
    let ((data, _), calls) = managed_of(object).zip(for_call(CALLS.with(Cell::get)))?;
    let mut value = PeerValue::NONE;
    put(&mut value);
    // SAFETY: .NET gave the function, and the data for this object; the value lives through the call.
    unsafe { (calls.answer)(data, member, &mut value) }.then(|| R::read(&value))
}

/// Whether FerroUI has no members for a peer: the class of .NET has them all.
fn is_bare(object: &FerroObject) -> bool {
    [AutomationPeer::TYPE, UnrealizedElementAutomationPeer::TYPE].iter().any(|bare| std::ptr::eq(object.get_type(), *bare))
}

macro_rules! members {
    ($($class:ident {
        $($number:literal $slot:ident($($argument:ident: $kind:ty),*) -> $returned:ty,)*
        $(cold { $($cold_number:literal $cold_slot:ident($($cold_argument:ident: $cold_kind:ty),*) -> $cold_returned:ty,)* })?
    })*) => {
        mod slots {
            use super::*;
            $($(pub(super) fn $slot(this: &$class $(, $argument: $kind)*) -> $returned {
                let object: &FerroObject = this.upcast();
                #[allow(unused_mut, unused_variables, unused_assignments)]
                let answer = ask(object, $number, |value| {
                    let mut at = 0;
                    $($argument.put(value, at); at += 1;)*
                });
                match answer {
                    Some(answer) => answer,
                    None if is_bare(object) => Crossing::none(),
                    None => (original_table(this).$slot)(this $(, $argument)*),
                }
            })*
            $($(pub(super) fn $cold_slot(this: &$class $(, $cold_argument: $cold_kind)*) -> $cold_returned {
                let object: &FerroObject = this.upcast();
                #[allow(unused_mut, unused_variables, unused_assignments)]
                let answer = ask(object, $cold_number, |value| {
                    let mut at = 0;
                    $($cold_argument.put(value, at); at += 1;)*
                });
                match answer {
                    Some(answer) => answer,
                    None if is_bare(object) => Crossing::none(),
                    None => (original_table(this).cold.$cold_slot)(this $(, $cold_argument)*),
                }
            })*)?)*
        }

        /// Runs the member of a peer that its class in FerroUI has. False: it has none with this number.
        #[allow(unused_mut, unused_variables, unused_assignments)]
        fn run_member(peer: &AutomationPeer, member: i32, value: &mut PeerValue) -> bool {
            let object: &FerroObject = peer.upcast();
            match member {
                $($($number => {
                    let Some(this) = object.downcast_ref::<$class>() else { return false };
                    let mut at = 0;
                    $(let $argument = <$kind as Argument>::keep(value, at); at += 1;)*
                    (original(this).$slot)(this $(, $argument)*).write(value);
                })*
                $($($cold_number => {
                    let Some(this) = object.downcast_ref::<$class>() else { return false };
                    let mut at = 0;
                    $(let $cold_argument = <$cold_kind as Argument>::keep(value, at); at += 1;)*
                    (original(this).cold.$cold_slot)(this $(, $cold_argument)*).write(value);
                })*)?)*
                _ => return false,
            }
            true
        }

        /// Has the members of a peer ask .NET.
        ///
        /// # Safety
        /// `table` is a table of `object`.
        unsafe fn patch_members(table: *mut u8, object: &FerroObject) {
            $(if object.is::<$class>() {
                // SAFETY: the caller's; the table of a class starts with that of its base.
                let table = unsafe { &mut *(table as *mut <$class as ObjectType>::VTable) };
                $(table.$slot = slots::$slot;)*
                $(
                    let mut cold = *table.cold;
                    $(cold.$cold_slot = slots::$cold_slot;)*
                    table.cold = Box::leak(Box::new(cold));
                )?
            })*
        }
    };
}

members! {
    AutomationPeer {
        3 get_automation_control_type_core() -> AutomationControlType,
        5 get_bounding_rectangle_core() -> Rect,
        6 get_class_name_core() -> String,
        17 get_name_core() -> Option<String>,
        18 get_or_create_children_core() -> Rc<Vec<Ref<AutomationPeer>>>,
        19 get_parent_core() -> Option<Ref<AutomationPeer>>,
        21 has_keyboard_focus_core() -> bool,
        22 is_content_element_core() -> bool,
        24 is_control_element_core() -> bool,
        26 is_enabled_core() -> bool,
        27 is_keyboard_focusable_core() -> bool,
        cold {
            0 bring_into_view_core() -> (),
            1 get_accelerator_key_core() -> Option<String>,
            2 get_access_key_core() -> Option<String>,
            4 get_automation_id_core() -> Option<String>,
            7 get_class_name_override_core() -> String,
            8 get_control_type_override_core() -> AutomationControlType,
            9 get_heading_level_core() -> i32,
            10 get_help_text_core() -> Option<String>,
            11 get_item_status_core() -> Option<String>,
            12 get_item_type_core() -> Option<String>,
            13 get_labeled_by_core() -> Option<Ref<AutomationPeer>>,
            14 get_landmark_type_core() -> Option<AutomationLandmarkType>,
            15 get_live_setting_core() -> AutomationLiveSetting,
            16 get_localized_control_type_core() -> String,
            20 get_placeholder_text_core() -> Option<String>,
            23 is_content_element_override_core() -> bool,
            25 is_control_element_override_core() -> bool,
            28 is_offscreen_core() -> bool,
            29 set_focus_core() -> (),
            30 show_context_menu_core() -> bool,
            31 try_set_parent(parent: Option<Ref<AutomationPeer>>) -> bool,
        }
    }
    ControlAutomationPeer {
        32 get_children_core() -> Option<Vec<Ref<AutomationPeer>>>,
    }
    ItemsControlAutomationPeer {
        33 scroller() -> Option<Rc<dyn IScrollProvider>>,
    }
    SelectingItemsControlAutomationPeer {
        34 get_selection_core() -> Option<Vec<Ref<AutomationPeer>>>,
        35 get_selection_mode_core() -> SelectionMode,
    }
}

/// What .NET is asked beside the members: whether a peer has a pattern, by its number.
const HAS_PATTERN: i32 = 36;

// ---- the patterns -------------------------------------------------------------------------------

/// A pattern a peer of .NET says it has.
struct ManagedProvider(Ref<AutomationPeer>);

macro_rules! providers {
    ($($number:literal $provider:ident { $($member:literal $method:ident($($argument:ident: $kind:ty),*) -> $returned:ty,)* })*) => {
        $(impl $provider for ManagedProvider {
            fn peer(&self) -> Ref<AutomationPeer> {
                self.0.clone()
            }

            $(#[allow(unused_mut, unused_variables, unused_assignments)]
            fn $method(&self $(, $argument: $kind)*) -> $returned {
                let answer = ask((*self.0).upcast(), $member, |value| {
                    let mut at = 0;
                    $($argument.put(value, at); at += 1;)*
                });
                answer.unwrap_or_else(Crossing::none)
            })*
        })*

        /// The number of a pattern .NET has an interface for.
        fn pattern_number(kind: ValueType) -> Option<i32> {
            $(if kind == ValueType::of::<Rc<dyn $provider>>() {
                return Some($number);
            })*
            None
        }

        fn pattern_type(number: i32) -> Option<ValueType> {
            match number {
                $($number => Some(ValueType::of::<Rc<dyn $provider>>()),)*
                _ => None,
            }
        }

        fn managed_pattern(number: i32, peer: &AutomationPeer) -> Option<BoxedValue> {
            let provider = Rc::new(ManagedProvider(peer.to_ref()));
            match number {
                $($number => Some(Rc::new(provider as Rc<dyn $provider>)),)*
                _ => None,
            }
        }

        /// Runs a member of a pattern the class of a peer has in FerroUI; nothing where it has none. False: there is no such member.
        #[allow(unused_mut, unused_variables, unused_assignments)]
        fn run_pattern(peer: &AutomationPeer, member: i32, value: &mut PeerValue) -> bool {
            match member {
                $($($member => {
                    let returned: $returned = match own_pattern::<dyn $provider>(peer) {
                        Some(provider) => {
                            let mut at = 0;
                            $(let $argument = <$kind as Argument>::keep(value, at); at += 1;)*
                            provider.$method($($argument.lent()),*)
                        }
                        None => Crossing::none(),
                    };
                    returned.write(value);
                })*)*
                _ => return false,
            }
            true
        }
    };
}

/// A pattern the class of FerroUI has, also where the peer refuses it now.
fn class_pattern(peer: &AutomationPeer, kind: ValueType) -> Option<BoxedValue> {
    let object: BoxedValue = Rc::new(peer.to_ref().upcast::<FerroObject>());
    ValueTypes::try_cast(&object, kind)
}

fn own_pattern<I: ?Sized + 'static>(peer: &AutomationPeer) -> Option<Rc<I>> {
    let provider = class_pattern(peer, ValueType::of::<Rc<I>>())?;
    let provider: &dyn AnyValue = &*provider;
    provider.downcast_ref::<Rc<I>>().cloned()
}

providers! {
    0 IInvokeProvider {
        40 invoke() -> Result<(), ElementNotEnabledError>,
    }
    1 IExpandCollapseProvider {
        41 expand_collapse_state() -> ExpandCollapseState,
        42 shows_menu() -> bool,
        43 expand() -> Result<(), AutomationError>,
        44 collapse() -> Result<(), AutomationError>,
    }
    2 IRangeValueProvider {
        45 is_read_only() -> bool,
        46 minimum() -> f64,
        47 maximum() -> f64,
        48 value() -> f64,
        49 large_change() -> f64,
        50 small_change() -> f64,
        51 set_value(value: f64) -> Result<(), AutomationError>,
    }
    3 IScrollProvider {
        52 horizontally_scrollable() -> bool,
        53 horizontal_scroll_percent() -> f64,
        54 horizontal_view_size() -> f64,
        55 vertically_scrollable() -> bool,
        56 vertical_scroll_percent() -> f64,
        57 vertical_view_size() -> f64,
        58 scroll(horizontal_amount: ScrollAmount, vertical_amount: ScrollAmount) -> Result<(), AutomationError>,
        59 set_scroll_percent(horizontal_percent: f64, vertical_percent: f64) -> Result<(), AutomationError>,
    }
    4 ISelectionProvider {
        60 can_select_multiple() -> bool,
        61 is_selection_required() -> bool,
        62 get_selection() -> Vec<Ref<AutomationPeer>>,
    }
    5 ISelectionItemProvider {
        63 is_selected() -> bool,
        64 selection_container() -> Option<Rc<dyn ISelectionProvider>>,
        65 add_to_selection() -> Result<(), AutomationError>,
        66 remove_from_selection() -> Result<(), AutomationError>,
        67 select() -> Result<(), AutomationError>,
    }
    6 IToggleProvider {
        68 toggle_state() -> ToggleState,
        69 toggle() -> Result<(), AutomationError>,
    }
    7 IValueProvider {
        70 is_read_only() -> bool,
        71 value() -> Option<String>,
        72 set_value(value: Option<&str>) -> Result<(), ProviderError>,
    }
}

/// .NET says which patterns its peer has. Those it has no interface for are FerroUI's, and so is that a password box has no value for the platform.
fn pattern_slot(this: &AutomationPeer, kind: ValueType) -> Option<BoxedValue> {
    let known = pattern_number(kind).filter(|number| *number != VALUE_PATTERN || !hides_text(this));
    let asked = known.and_then(|number| Some((number, ask::<bool>(this.upcast(), HAS_PATTERN, |value| value.whole = number.into())?)));
    match asked {
        Some((number, has_it)) => managed_pattern(number, this).filter(|_| has_it),
        None => (original_table(this).get_provider_core)(this, kind),
    }
}

// ---- what a text box shows ----------------------------------------------------------------------

/// The numbers of the pattern of a value, of its member that reads it, and of the property that says it changed.
const VALUE_PATTERN: i32 = 7;
const VALUE: i32 = 71;
const VALUE_PROPERTY: i32 = 26;

/// What the peers of text boxes add to those of other controls. It is in the part of the text box ([`crate::class_parts`]).
pub(crate) struct ShownText {
    hides: fn(&AutomationPeer) -> bool,
    read: fn(&AutomationPeer, &mut PeerValue) -> bool,
    tell: fn(&Ref<AutomationPeer>, Subscription) -> Subscription,
}

pub(crate) static SHOWN_TEXT: ShownText = ShownText { hides: |peer| password_box(peer).is_some(), read: read_password, tell: tell_shown };

/// [`SHOWN_TEXT`] for the peer of a text box, which only a program with text boxes has.
fn shown_text(peer: &AutomationPeer) -> Option<&'static ShownText> {
    peer.is::<TextBoxAutomationPeer>().then(crate::class_parts::shown_text)?
}

fn text_box(peer: &AutomationPeer) -> Option<Ref<TextBox>> {
    peer.downcast_ref::<TextBoxAutomationPeer>().and_then(|peer| peer.try_owner())?.cast()
}

/// Whether the peer is the one of a text box whose text is hidden.
fn hides_text(peer: &AutomationPeer) -> bool {
    shown_text(peer).is_some_and(|shown| (shown.hides)(peer))
}

/// The text box of a peer whose text is hidden. FerroUI tells the platform nothing of that text, not how long it is and not that there is one;
/// an application reads the text as the box shows it.
fn password_box(peer: &AutomationPeer) -> Option<Ref<TextBox>> {
    text_box(peer).filter(|owner| owner.password_char() != '\0')
}

/// A text as a text box shows it: the mask as often as the text has characters of .NET, or the text itself.
fn shown(text: Option<String>, mask: char, is_revealed: bool) -> Option<String> {
    let hides = mask != '\0' && !is_revealed;
    text.map(|text| if hides { mask.to_string().repeat(text.encode_utf16().count()) } else { text })
}

/// Runs the member of a password box that reads its value. False: it is another member, or another peer.
fn run_password(peer: &AutomationPeer, member: i32, value: &mut PeerValue) -> bool {
    member == VALUE && shown_text(peer).is_some_and(|shown| (shown.read)(peer, value))
}

fn read_password(peer: &AutomationPeer, value: &mut PeerValue) -> bool {
    let Some(owner) = password_box(peer) else { return false };
    shown(owner.text(), owner.password_char(), owner.reveal_password()).write(value);
    true
}

/// Tells .NET how the text a text box shows changes, for as long as the subscription is kept; `others` ends with it.
fn tell_shown(peer: &Ref<AutomationPeer>, others: Subscription) -> Subscription {
    let Some(owner) = text_box(peer) else { return others };
    let weak = peer.downgrade();
    owner.property_changed(move |change| {
        let _kept = &others;
        let Some((peer, owner)) = weak.upgrade().and_then(|peer| text_box(&peer).map(|owner| (peer, owner))) else { return };
        let (text, mask, is_revealed) = (owner.text(), owner.password_char(), owner.reveal_password());
        let property = change.property();
        let before = if property == TextBox::text_property().as_property() {
            shown(change.get_old_value::<Option<String>>().flatten(), mask, is_revealed)
        } else if property == TextBox::password_char_property().as_property() {
            shown(text.clone(), change.get_old_value::<char>().unwrap_or_default(), is_revealed)
        } else if property == TextBox::reveal_password_property().as_property() {
            shown(text.clone(), mask, change.get_old_value::<bool>().unwrap_or_default())
        } else {
            return;
        };
        let boxed = |text: Option<String>| text.map(|text| Rc::new(text) as BoxedValue);
        tell(&peer, VALUE_PROPERTY, boxed(before).as_ref(), boxed(shown(text, mask, is_revealed)).as_ref());
    })
}

/// .NET makes the peer of its control.
fn create_peer_slot(this: &Control) -> Ref<AutomationPeer> {
    // SAFETY: .NET gave the function, and the data for this object.
    let made = managed_of(this.upcast()).and_then(|(data, calls)| object_of(unsafe { (calls.create_peer)(data) }));
    made.and_then(|peer| peer.cast()).unwrap_or_else(|| (original_table(this).on_create_automation_peer)(this))
}

/// Has a peer ask .NET for its members and patterns, or a control for its peer.
///
/// # Safety
/// `table` is a table of `object`.
pub(crate) unsafe fn patch(table: *mut u8, object: &FerroObject) {
    // SAFETY: the caller's; the table of a class starts with that of its base.
    unsafe {
        if object.is::<Control>() {
            (*(table as *mut <Control as ObjectType>::VTable)).on_create_automation_peer = create_peer_slot;
        } else if object.is::<AutomationPeer>() {
            (*(table as *mut <AutomationPeer as ObjectType>::VTable)).get_provider_core = pattern_slot;
            patch_members(table, object);
        }
    }
}

// ---- the peers .NET makes -----------------------------------------------------------------------
//
// A class of peers has a function of the C ABI that makes one, and a program has the peers it calls the functions of. The classes here are bases:
// FerroUI makes no object of them, but a class of an application may have them as its base.

/// The control of a peer as the class FerroUI's peer is of, or what there is instead.
fn owner_as<T: ObjectType>(owner: Option<&FerroObject>) -> Result<&T, String> {
    let known = owner.and_then(|owner| owner.downcast_ref::<T>());
    known.ok_or_else(|| format!("The automation peer is of a {}, and the control is {}.", T::TYPE.name(), owner.map_or("none", |owner| owner.get_type().name())))
}

macro_rules! peers {
    ($($number:literal $peer:ident($owner:ident),)*) => {
        fn make_peer(kind: i32, owner: Option<&FerroObject>) -> Result<Ref<AutomationPeer>, String> {
            Ok(match kind {
                0 => instantiate(AutomationPeer::construct()),
                1 => instantiate(UnrealizedElementAutomationPeer::construct()).upcast(),
                $($number => instantiate($peer::construct(owner_as::<$owner>(owner)?)).upcast(),)*
                _ => return Err(format!("There is no automation peer with the number {kind}.")),
            })
        }
    };
}

peers! {
    2 ContentControlAutomationPeer(ContentControl),
    3 RangeBaseAutomationPeer(RangeBase),
    4 SelectingItemsControlAutomationPeer(SelectingItemsControl),
}

/// Gives FerroUI what .NET does for its peers. Once, before the first of them; UI thread only.
///
/// # Safety
/// `calls` points to a table of functions that live as long as the process.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_peer_calls(calls: *const PeerCalls) {
    // SAFETY: the caller's.
    CALLS.with(|slot| slot.set(Some(unsafe { *calls })));
}

/// Makes a peer of a class that is only a base (`peers!`) for a control, or for none: `made` gets a new handle. A control of another class has no such peer
/// ([`FERRO_TYPE_MISMATCH`]). UI thread only.
///
/// # Safety
/// `made` points to a handle.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_peer_new(kind: i32, owner: FerroHandle, made: *mut FerroHandle) -> FerroStatus {
    crate::changes::take_first!();
    if made.is_null() {
        return FERRO_NULL_POINTER;
    }
    shim::run(|| {
        let owner = object_of(owner);
        let peer = make_peer(kind, owner.as_deref()).map_err(|why| shim::failed_as(FERRO_TYPE_MISMATCH, &why))?;
        // SAFETY: the caller's.
        unsafe { *made = handle_of(peer.upcast()).unwrap_or(0) };
        Ok(())
    })
}

fn with_peer(handle: FerroHandle, call: impl FnOnce(&Ref<AutomationPeer>) -> bool) -> FerroStatus {
    let Some(peer) = object_of(handle).and_then(|object| object.cast::<AutomationPeer>()) else { return FERRO_BAD_HANDLE };
    let mut is_known = false;
    match status_of(|| is_known = call(&peer)) {
        FERRO_OK if !is_known => FERRO_INVALID_ARGUMENT,
        status => status,
    }
}

/// The control of a peer: a new handle, or 0 where it has none, or none any more. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_peer_owner(handle: FerroHandle) -> FerroHandle {
    let mut owner = 0;
    with_peer(handle, |peer| {
        let control = (*peer).downcast_ref::<ControlAutomationPeer>().and_then(ControlAutomationPeer::try_owner);
        owner = control.and_then(|control| handle_of(control.upcast())).unwrap_or(0);
        true
    });
    owner
}

/// Runs the member of a peer that FerroUI has, or one of its patterns, by its number: what a class of .NET does not override. The value has the
/// arguments, and gets what the member returns. UI thread only.
///
/// # Safety
/// `value` is a value of .NET, whose text and handles are where it says.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_peer_base(handle: FerroHandle, member: i32, value: *mut PeerValue) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let value = unsafe { &mut *value };
    with_peer(handle, |peer| run_member(peer, member, value) || run_password(peer, member, value) || run_pattern(peer, member, value))
}

/// Whether the class of FerroUI has a pattern, by its number, which this peer does not have now: a menu item without a menu does not expand. A
/// password box has a value for .NET, which is what it shows.
/// UI thread only.
#[no_mangle]
pub extern "C" fn ferro_dotnet_peer_refuses(handle: FerroHandle, pattern: i32) -> bool {
    let mut refuses = false;
    with_peer(handle, |peer| {
        let Some(kind) = pattern_type(pattern) else { return false };
        refuses = (pattern != VALUE_PATTERN || !hides_text(peer)) && class_pattern(peer, kind).is_some() && (original(&**peer).get_provider_core)(peer, kind).is_none();
        true
    });
    refuses
}

fn kept(write: impl FnOnce(&mut PeerValue)) -> *const PeerValue {
    let mut value = PeerValue::NONE;
    write(&mut value);
    KEPT.with(|kept| {
        kept.set(value);
        kept.as_ptr().cast_const()
    })
}

/// Keeps a text, or none for null, and gives the value for it, which holds until the next: what .NET returns must last longer than its call.
/// UI thread only.
///
/// # Safety
/// `text` has `length` bytes, or is null.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_peer_text(text: *const c_char, length: i64) -> *const PeerValue {
    let whole = if text.is_null() { -1 } else { length };
    kept(|value| <Option<String> as Crossing>::read(&PeerValue { data: text.cast(), whole, ..PeerValue::NONE }).write(value))
}

/// The same for the handles of peers. UI thread only.
///
/// # Safety
/// `peers` has `count` handles.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_peer_list(peers: *const FerroHandle, count: i32) -> *const PeerValue {
    // SAFETY: the caller's.
    let peers = if count > 0 { unsafe { std::slice::from_raw_parts(peers, count as usize) } } else { &[] };
    kept(|value| keep_peers(peers.to_vec(), value))
}

// ---- the changes --------------------------------------------------------------------------------

macro_rules! properties {
    ($($number:literal $identifiers:ident::$property:ident,)*) => {
        fn property_number(property: &AutomationProperty) -> Option<i32> {
            $(if property == $identifiers::$property() {
                return Some($number);
            })*
            None
        }

        fn property_of(number: i32) -> Option<&'static AutomationProperty> {
            match number {
                $($number => Some($identifiers::$property()),)*
                _ => None,
            }
        }
    };
}

properties! {
    0 AutomationElementIdentifiers::automation_id_property,
    1 AutomationElementIdentifiers::bounding_rectangle_property,
    2 AutomationElementIdentifiers::class_name_property,
    3 AutomationElementIdentifiers::heading_level_property,
    4 AutomationElementIdentifiers::help_text_property,
    5 AutomationElementIdentifiers::item_status_property,
    6 AutomationElementIdentifiers::landmark_type_property,
    7 AutomationElementIdentifiers::name_property,
    8 ExpandCollapsePatternIdentifiers::expand_collapse_state_property,
    9 RangeValuePatternIdentifiers::is_read_only_property,
    10 RangeValuePatternIdentifiers::maximum_property,
    11 RangeValuePatternIdentifiers::minimum_property,
    12 RangeValuePatternIdentifiers::value_property,
    13 ScrollPatternIdentifiers::horizontal_scroll_percent_property,
    14 ScrollPatternIdentifiers::horizontal_view_size_property,
    15 ScrollPatternIdentifiers::horizontally_scrollable_property,
    16 ScrollPatternIdentifiers::vertical_scroll_percent_property,
    17 ScrollPatternIdentifiers::vertical_view_size_property,
    18 ScrollPatternIdentifiers::vertically_scrollable_property,
    19 SelectionItemPatternIdentifiers::is_selected_property,
    20 SelectionItemPatternIdentifiers::selection_container_property,
    21 SelectionPatternIdentifiers::can_select_multiple_property,
    22 SelectionPatternIdentifiers::is_selection_required_property,
    23 SelectionPatternIdentifiers::selection_property,
    24 TogglePatternIdentifiers::toggle_state_property,
    25 ValuePatternIdentifiers::is_read_only_property,
    26 ValuePatternIdentifiers::value_property,
}

/// The values of any type that cross with a change, by the number of the type (`kind`); 0 is none, or a type .NET has no counterpart of.
macro_rules! kinds {
    ($($number:literal $kind:ty,)*) => {
        fn value_of(value: &BoxedValue) -> PeerValue {
            let any: &dyn AnyValue = &**value;
            let text = any.downcast_ref::<String>().or_else(|| any.downcast_ref::<Option<String>>()?.as_ref());
            if let Some(text) = text {
                return PeerValue { kind: 1, data: text.as_ptr().cast(), whole: text.len() as i64, ..PeerValue::NONE };
            }
            let mut crossed = PeerValue::NONE;
            $(if let Some(known) = any.downcast_ref::<$kind>() {
                (*known).write(&mut crossed);
                crossed.kind = $number;
            })*
            crossed
        }

        fn boxed(value: &PeerValue) -> Option<BoxedValue> {
            match value.kind {
                1 => Some(Rc::new(<String as Crossing>::read(value))),
                $($number => Some(Rc::new(<$kind as Crossing>::read(value))),)*
                _ => None,
            }
        }
    };
}

kinds! {
    2 f64,
    3 bool,
    4 i32,
    5 Rect,
    6 ToggleState,
    7 ExpandCollapseState,
    8 AutomationLandmarkType,
    9 Decimal,
}

fn address(peer: &AutomationPeer) -> usize {
    std::ptr::from_ref(peer).cast::<()>() as usize
}

/// Tells .NET the changes of the properties of its peer, for as long as the subscription is kept: until .NET lets go of the peer.
pub(crate) fn tell_changes(peer: &Ref<AutomationPeer>) -> Subscription {
    let weak = peer.downgrade();
    let shown = shown_text(peer);
    let shows_text = shown.is_some();
    let told = peer.property_changed(move |change| {
        let Some((peer, number)) = weak.upgrade().zip(property_number(change.property())) else { return };
        if RAISED.with(Cell::get) == Some((address(&peer), number)) {
            // Once: what somebody who hears it changes is told.
            RAISED.with(|known| known.set(None));
            return;
        }
        if number != VALUE_PROPERTY || !shows_text {
            tell(&peer, number, change.old_value(), change.new_value());
        }
    });
    match shown {
        Some(shown) => (shown.tell)(peer, told),
        None => told,
    }
}

fn tell(peer: &AutomationPeer, property: i32, before: Option<&BoxedValue>, after: Option<&BoxedValue>) {
    let Some(((data, _), calls)) = managed_of(peer.upcast()).zip(for_call(CALLS.with(Cell::get))) else { return };
    let value = |value: Option<&BoxedValue>| value.map_or(PeerValue::NONE, value_of);
    let (before, after) = (value(before), value(after));
    // SAFETY: .NET gave the function, and the data for this object; the values live through the call.
    unsafe { (calls.changed)(data, property, &before, &after) };
}

/// Raises the change of a property of a peer, by its number, which .NET has told its own listeners of: the platform hears it. Nothing for a
/// property FerroUI does not know: no platform knows one of an application. UI thread only.
///
/// # Safety
/// The values are values of .NET, whose texts are where they say.
#[no_mangle]
pub unsafe extern "C" fn ferro_dotnet_peer_raise(handle: FerroHandle, property: i32, before: *const PeerValue, after: *const PeerValue) -> FerroStatus {
    crate::changes::take_first!();
    // SAFETY: the caller's.
    let (before, after) = unsafe { (boxed(&*before), boxed(&*after)) };
    with_peer(handle, |peer| {
        let Some(known) = property_of(property) else { return true };
        let outer = RAISED.with(|raised| raised.replace(Some((address(peer), property))));
        peer.raise_property_changed_event(known, before, after);
        RAISED.with(|raised| raised.set(outer));
        true
    })
}

#[cfg(test)]
#[path = "managed_automation_tests.rs"]
pub(crate) mod tests;
