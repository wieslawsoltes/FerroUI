//! Accessibility for classes written in another language (docs/c-abi.md, section 23; #2077): the
//! instances of a class registered with [`ferro_class_register`](crate::ferro_class_register) get
//! an automation peer whose answers come from one callback of the class, so a knob, a fader or a
//! piano roll drawn in C is read and operated by the screen readers of every platform as the
//! built-in controls are.
//!
//! [`ferro_class_set_automation`] gives a class its control type, the patterns it supports
//! (invoke, value, range value, toggle, expand and collapse, selection item) and the callback.
//! The callback answers queries (`FERRO_AUTOMATION_NAME`, a range value, a toggle state, bounds)
//! with `ferro_automation_result*`, and performs actions (invoke, set a value, toggle, expand,
//! select) that the screen reader asks for. [`ferro_automation_changed`] tells the screen reader
//! that an answer changed; [`ferro_automation_announce`] makes an element a live region with a
//! text.
//!
//! The peer is a `ControlAutomationPeer` of the framework, so the rest of what it reports (the
//! automation ID, the labelled-by element, enabled, focus, keyboard focusability, the tree) is the
//! one of every control, and `AutomationProperties` set on an instance win over the callback.

use crate::error::{status, Error, Result};
use crate::foreign::{self, ForeignClass, Instance};
use crate::handles;
use crate::thread::UiCell;
use crate::{FerroHandle, FerroStatus, FERRO_INVALID_ARGUMENT, FERRO_INVALID_STATE, FERRO_NULL_POINTER, FERRO_TYPE_MISMATCH};
use ferroui_base::{
    ferro_class, instantiate, BoxedValue, FerroObject, FerroObjectImpl, Rect, Ref, StyledElement, Upcast,
};
use ferroui_controls::automation::peers::{
    AutomationControlType, AutomationPeer, AutomationPeerImpl, AutomationPeerImplExt, ControlAutomationPeer,
    ControlAutomationPeerImpl,
};
use ferroui_controls::automation::provider::{
    IExpandCollapseProvider, IInvokeProvider, IRangeValueProvider, ISelectionItemProvider, ISelectionProvider,
    IToggleProvider, IValueProvider, ProviderError, ToggleState,
};
use ferroui_controls::automation::{
    AutomationElementIdentifiers, AutomationError, AutomationLiveSetting, AutomationProperties, AutomationProperty,
    ElementNotEnabledError, ExpandCollapsePatternIdentifiers, ExpandCollapseState, RangeValuePatternIdentifiers,
    SelectionItemPatternIdentifiers, TogglePatternIdentifiers, ValuePatternIdentifiers,
};
use ferroui_controls::Control;
use ferroui_base::data::core::ValueType;
use std::ffi::{c_char, c_void};
use std::rc::Rc;

/// The automation callback of a class: `query` is a `FERRO_AUTOMATION_*` question or action,
/// `argument` the number of an action that takes one (`FERRO_AUTOMATION_SET_RANGE_VALUE`). A query
/// answers with `ferro_automation_result*` before it returns; an action returns `0` when it was
/// done, or a negative status (the screen reader is told it failed).
pub type FerroAutomationFn =
    Option<unsafe extern "C" fn(data: *mut c_void, object: FerroHandle, query: i32, argument: f64) -> FerroStatus>;

/// The pattern of an element that does one thing (a button): [`FERRO_AUTOMATION_INVOKE`].
pub const FERRO_PATTERN_INVOKE: i64 = 1;
/// The pattern of an element with a text value: [`FERRO_AUTOMATION_VALUE`],
/// [`FERRO_AUTOMATION_SET_VALUE`].
pub const FERRO_PATTERN_VALUE: i64 = 2;
/// The pattern of an element with a value in a range (a knob, a fader, a slider).
pub const FERRO_PATTERN_RANGE_VALUE: i64 = 4;
/// The pattern of an element that is on, off or neither (a check box, a switch).
pub const FERRO_PATTERN_TOGGLE: i64 = 8;
/// The pattern of an element that expands and collapses (a tree node, a group).
pub const FERRO_PATTERN_EXPAND_COLLAPSE: i64 = 16;
/// The pattern of an element that is selected or not (a piano-roll note, a list item).
pub const FERRO_PATTERN_SELECTION_ITEM: i64 = 32;

/// Query: the name (text). `AutomationProperties.Name` of the instance wins over it.
pub const FERRO_AUTOMATION_NAME: i32 = 1;
/// Query: the help text (text).
pub const FERRO_AUTOMATION_HELP_TEXT: i32 = 2;
/// Query: the text value ([`FERRO_PATTERN_VALUE`]).
pub const FERRO_AUTOMATION_VALUE: i32 = 3;
/// Query: the value in the range ([`FERRO_PATTERN_RANGE_VALUE`]).
pub const FERRO_AUTOMATION_RANGE_VALUE: i32 = 4;
/// Query: the minimum of the range.
pub const FERRO_AUTOMATION_RANGE_MINIMUM: i32 = 5;
/// Query: the maximum of the range.
pub const FERRO_AUTOMATION_RANGE_MAXIMUM: i32 = 6;
/// Query: the small step of the range (an arrow key).
pub const FERRO_AUTOMATION_RANGE_SMALL_CHANGE: i32 = 7;
/// Query: the large step of the range (a page key).
pub const FERRO_AUTOMATION_RANGE_LARGE_CHANGE: i32 = 8;
/// Query: the toggle state: `0` off, `1` on, `2` indeterminate.
pub const FERRO_AUTOMATION_TOGGLE_STATE: i32 = 9;
/// Query: the expand state: `0` collapsed, `1` expanded, `2` a leaf, `3` partially expanded.
pub const FERRO_AUTOMATION_EXPAND_STATE: i32 = 10;
/// Query: `1` when the element is selected.
pub const FERRO_AUTOMATION_IS_SELECTED: i32 = 11;
/// Query: `1` when the value cannot be changed (value and range value).
pub const FERRO_AUTOMATION_IS_READ_ONLY: i32 = 12;
/// Query: the bounds of the element, in its coordinates
/// ([`ferro_automation_result_rect`]); without an answer, the element's own.
pub const FERRO_AUTOMATION_BOUNDS: i32 = 13;
/// Action: do the one thing ([`FERRO_PATTERN_INVOKE`]).
pub const FERRO_AUTOMATION_INVOKE: i32 = 20;
/// Action: set the text value; [`ferro_automation_text`] is the text.
pub const FERRO_AUTOMATION_SET_VALUE: i32 = 21;
/// Action: set the value in the range; the argument is the value.
pub const FERRO_AUTOMATION_SET_RANGE_VALUE: i32 = 22;
/// Action: toggle.
pub const FERRO_AUTOMATION_TOGGLE: i32 = 23;
/// Action: expand.
pub const FERRO_AUTOMATION_EXPAND: i32 = 24;
/// Action: collapse.
pub const FERRO_AUTOMATION_COLLAPSE: i32 = 25;
/// Action: select the element alone.
pub const FERRO_AUTOMATION_SELECT: i32 = 26;
/// Action: add the element to the selection.
pub const FERRO_AUTOMATION_ADD_TO_SELECTION: i32 = 27;
/// Action: remove the element from the selection.
pub const FERRO_AUTOMATION_REMOVE_FROM_SELECTION: i32 = 28;

/// [`ferro_automation_announce`]: not a live region.
pub const FERRO_LIVE_OFF: i32 = 0;
/// [`ferro_automation_announce`]: read when the reader is done with what it reads.
pub const FERRO_LIVE_POLITE: i32 = 1;
/// [`ferro_automation_announce`]: read at once.
pub const FERRO_LIVE_ASSERTIVE: i32 = 2;

/// Control types of [`ferro_class_set_automation`]: every member of `AutomationControlType`, by its
/// position (`0` none, `1` button ... `42` scroll viewer); the ones a custom control is most often.
pub const FERRO_CONTROL_BUTTON: i32 = 1;
pub const FERRO_CONTROL_CHECK_BOX: i32 = 3;
pub const FERRO_CONTROL_COMBO_BOX: i32 = 4;
pub const FERRO_CONTROL_EDIT: i32 = 6;
pub const FERRO_CONTROL_IMAGE: i32 = 8;
pub const FERRO_CONTROL_LIST_ITEM: i32 = 9;
pub const FERRO_CONTROL_LIST: i32 = 10;
pub const FERRO_CONTROL_PROGRESS_BAR: i32 = 14;
pub const FERRO_CONTROL_RADIO_BUTTON: i32 = 15;
pub const FERRO_CONTROL_SLIDER: i32 = 17;
pub const FERRO_CONTROL_SPINNER: i32 = 18;
pub const FERRO_CONTROL_TEXT: i32 = 22;
pub const FERRO_CONTROL_TREE_ITEM: i32 = 26;
pub const FERRO_CONTROL_CUSTOM: i32 = 27;
pub const FERRO_CONTROL_GROUP: i32 = 28;
pub const FERRO_CONTROL_DOCUMENT: i32 = 32;
pub const FERRO_CONTROL_PANE: i32 = 35;

/// The members of `AutomationControlType`, in their order.
const CONTROL_TYPES: [AutomationControlType; 43] = {
    use AutomationControlType::*;
    [
        None, Button, Calendar, CheckBox, ComboBox, ComboBoxItem, Edit, Hyperlink, Image, ListItem, List, Menu, MenuBar,
        MenuItem, ProgressBar, RadioButton, ScrollBar, Slider, Spinner, StatusBar, Tab, TabItem, Text, ToolBar, ToolTip,
        Tree, TreeItem, Custom, Group, Thumb, DataGrid, DataItem, Document, SplitButton, Window, Pane, Header,
        HeaderItem, Table, TitleBar, Separator, Expander, ScrollViewer,
    ]
};

// ---- a call of the callback ------------------------------------------------------------------

/// An answer of the callback.
#[derive(Clone)]
enum Answer {
    Number(f64),
    Text(String),
    Rect(Rect),
}

/// The calls of the callback that run (innermost last): their answers, and the text argument.
struct Call {
    answer: Option<Answer>,
    text: Vec<u8>,
}

static CALLS: UiCell<Vec<Call>> = UiCell::new(Vec::new());

/// Calls the callback of the class of `control` with `query`: its status and its answer. `None`
/// for an instance whose class has no callback.
fn ask(control: &Control, query: i32, argument: f64, text: Option<&str>) -> Option<(FerroStatus, Option<Answer>)> {
    let object = control.to_ref().upcast::<FerroObject>();
    let (instance, _) = foreign::instance_of(&object)?;
    let class = instance.class.get()?;
    let callback = class.callbacks.automation.get()?;
    let mut call = Call { answer: None, text: Vec::new() };
    if let Some(text) = text {
        call.text.extend_from_slice(text.split('\0').next().unwrap_or_default().as_bytes());
        call.text.push(0);
    }
    CALLS.with(|calls| calls.push(call)).ok()?;
    // SAFETY: the language gave a function of the signature.
    let code = foreign::with_handle(&object, instance, |handle| unsafe {
        callback(instance.data.get(), handle, query, argument)
    });
    let answer = CALLS.with(|calls| calls.pop()).ok().flatten().and_then(|call| call.answer);
    if code < 0 {
        foreign::callback_failed(class, "automation", code);
    }
    Some((code, answer))
}

fn number(control: &Control, query: i32) -> f64 {
    match ask(control, query, 0.0, None) {
        Some((_, Some(Answer::Number(value)))) => value,
        _ => 0.0,
    }
}

fn text(control: &Control, query: i32) -> Option<String> {
    match ask(control, query, 0.0, None) {
        Some((_, Some(Answer::Text(text)))) => Some(text),
        Some((_, Some(Answer::Number(value)))) => Some(value.to_string()),
        _ => None,
    }
}

/// Performs an action: `Ok` when the callback did it.
fn act(control: &Control, action: i32, argument: f64, text: Option<&str>) -> std::result::Result<(), AutomationError> {
    if !control.is_effectively_enabled() {
        return Err(AutomationError::ElementNotEnabled(ElementNotEnabledError::new()));
    }
    match ask(control, action, argument, text) {
        Some((code, _)) if code >= 0 => Ok(()),
        Some((code, _)) => Err(AutomationError::InvalidOperation(format!("the action failed ({code})"))),
        None => Err(AutomationError::NotSupported("the element has no automation".to_owned())),
    }
}

fn answer(answer: Answer) -> FerroStatus {
    status(|| {
        CALLS
            .with(|calls| calls.last_mut().map(|call| call.answer = Some(answer)))?
            .ok_or_else(|| Error::new(FERRO_INVALID_STATE, "no automation callback runs"))
    })
}

/// Answers the query of the running automation callback with a number. UI thread only, in the
/// callback.
#[no_mangle]
pub extern "C" fn ferro_automation_result(value: f64) -> FerroStatus {
    answer(Answer::Number(value))
}

/// Answers the query of the running automation callback with a text (UTF-8, `length` bytes,
/// negative for NUL-terminated). UI thread only, in the callback.
#[no_mangle]
pub unsafe extern "C" fn ferro_automation_result_text(text: *const c_char, length: i64) -> FerroStatus {
    // SAFETY: the caller passes a string as `ferro_set_str` documents.
    match unsafe { crate::strings::borrowed(text, length) } {
        Ok(text) => answer(Answer::Text(text.to_owned())),
        Err(error) => error.record(),
    }
}

/// Answers [`FERRO_AUTOMATION_BOUNDS`] of the running automation callback: the bounds of the
/// element in its own coordinates (a key of a piano drawn in one control). UI thread only, in the
/// callback.
#[no_mangle]
pub extern "C" fn ferro_automation_result_rect(x: f64, y: f64, width: f64, height: f64) -> FerroStatus {
    answer(Answer::Rect(Rect::new(x, y, width, height)))
}

/// The text of the running action [`FERRO_AUTOMATION_SET_VALUE`], NUL-terminated and owned by the
/// library until the callback returns; `NULL` (recorded) outside it. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_automation_text() -> *const c_char {
    let found = CALLS.with(|calls| calls.last().filter(|call| !call.text.is_empty()).map(|call| call.text.as_ptr().cast()));
    match found {
        Ok(Some(text)) => text,
        Ok(None) => Error::new(FERRO_INVALID_STATE, "no action with a text runs").record_null(),
        Err(error) => error.record_null(),
    }
}

trait RecordNull {
    fn record_null(self) -> *const c_char;
}

impl RecordNull for Error {
    fn record_null(self) -> *const c_char {
        self.record();
        std::ptr::null()
    }
}

// ---- the peer ---------------------------------------------------------------------------------

/// The automation peer of an instance of a class with an automation callback.
#[repr(C)]
pub(crate) struct ForeignAutomationPeer {
    base: ControlAutomationPeer,
}

ferro_class!(ForeignAutomationPeer: ControlAutomationPeer);

impl FerroObjectImpl for ForeignAutomationPeer {}
impl ControlAutomationPeerImpl for ForeignAutomationPeer {}

impl ForeignAutomationPeer {
    pub(crate) fn new(owner: &Control) -> Ref<ForeignAutomationPeer> {
        instantiate(ForeignAutomationPeer { base: ControlAutomationPeer::construct(owner) })
    }

    fn class(&self) -> Option<&'static ForeignClass> {
        let owner = self.owner().upcast::<FerroObject>();
        let (instance, _): (&Instance, i32) = foreign::instance_of(&owner)?;
        instance.class.get()
    }

    fn patterns(&self) -> i64 {
        self.class().map_or(0, |class| class.callbacks.patterns.get())
    }
}

impl AutomationPeerImpl for ForeignAutomationPeer {
    fn get_name_core(this: &Self) -> Option<String> {
        let named = Self::parent_get_name_core(this);
        if named.as_deref().is_some_and(|name| !name.trim().is_empty()) {
            return named;
        }
        text(&this.owner(), FERRO_AUTOMATION_NAME).or(named)
    }

    fn get_help_text_core(this: &Self) -> Option<String> {
        let help = Self::parent_get_help_text_core(this);
        if help.as_deref().is_some_and(|help| !help.trim().is_empty()) {
            return help;
        }
        text(&this.owner(), FERRO_AUTOMATION_HELP_TEXT).or(help)
    }

    fn get_class_name_core(this: &Self) -> String {
        this.class().map_or_else(|| Self::parent_get_class_name_core(this), |class| class.name.to_owned())
    }

    fn get_automation_control_type_core(this: &Self) -> AutomationControlType {
        this.class()
            .and_then(|class| CONTROL_TYPES.get(class.callbacks.automation_type.get() as usize).copied())
            .unwrap_or(AutomationControlType::Custom)
    }

    fn get_bounding_rectangle_core(this: &Self) -> Rect {
        let own = Self::parent_get_bounding_rectangle_core(this);
        match ask(&this.owner(), FERRO_AUTOMATION_BOUNDS, 0.0, None) {
            Some((_, Some(Answer::Rect(part)))) => Rect::new(own.x + part.x, own.y + part.y, part.width, part.height),
            _ => own,
        }
    }

    fn get_provider_core(this: &Self, provider_type: ValueType) -> Option<BoxedValue> {
        let patterns = this.patterns();
        let peer = this.to_ref();
        let provider = Rc::new(ForeignProvider(peer));
        let boxed: Option<BoxedValue> = if provider_type == ValueType::of::<Rc<dyn IInvokeProvider>>() {
            (patterns & FERRO_PATTERN_INVOKE != 0).then(|| Rc::new(provider as Rc<dyn IInvokeProvider>) as BoxedValue)
        } else if provider_type == ValueType::of::<Rc<dyn IValueProvider>>() {
            (patterns & FERRO_PATTERN_VALUE != 0).then(|| Rc::new(provider as Rc<dyn IValueProvider>) as BoxedValue)
        } else if provider_type == ValueType::of::<Rc<dyn IRangeValueProvider>>() {
            (patterns & FERRO_PATTERN_RANGE_VALUE != 0)
                .then(|| Rc::new(provider as Rc<dyn IRangeValueProvider>) as BoxedValue)
        } else if provider_type == ValueType::of::<Rc<dyn IToggleProvider>>() {
            (patterns & FERRO_PATTERN_TOGGLE != 0).then(|| Rc::new(provider as Rc<dyn IToggleProvider>) as BoxedValue)
        } else if provider_type == ValueType::of::<Rc<dyn IExpandCollapseProvider>>() {
            (patterns & FERRO_PATTERN_EXPAND_COLLAPSE != 0)
                .then(|| Rc::new(provider as Rc<dyn IExpandCollapseProvider>) as BoxedValue)
        } else if provider_type == ValueType::of::<Rc<dyn ISelectionItemProvider>>() {
            (patterns & FERRO_PATTERN_SELECTION_ITEM != 0)
                .then(|| Rc::new(provider as Rc<dyn ISelectionItemProvider>) as BoxedValue)
        } else {
            None
        };
        boxed.or_else(|| Self::parent_get_provider_core(this, provider_type))
    }
}

/// The patterns of a foreign peer, answered by the callback of its class.
struct ForeignProvider(Ref<ForeignAutomationPeer>);

impl ForeignProvider {
    fn owner(&self) -> Ref<Control> {
        self.0.owner()
    }
}

impl IInvokeProvider for ForeignProvider {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn invoke(&self) -> std::result::Result<(), ElementNotEnabledError> {
        match act(&self.owner(), FERRO_AUTOMATION_INVOKE, 0.0, None) {
            Err(AutomationError::ElementNotEnabled(error)) => Err(error),
            _ => Ok(()),
        }
    }
}

impl IValueProvider for ForeignProvider {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn is_read_only(&self) -> bool {
        number(&self.owner(), FERRO_AUTOMATION_IS_READ_ONLY) != 0.0
    }

    fn value(&self) -> Option<String> {
        text(&self.owner(), FERRO_AUTOMATION_VALUE)
    }

    fn set_value(&self, value: Option<&str>) -> std::result::Result<(), ProviderError> {
        act(&self.owner(), FERRO_AUTOMATION_SET_VALUE, 0.0, Some(value.unwrap_or_default()))
            .map_err(|error| -> ProviderError { format!("{error:?}").into() })
    }
}

impl IRangeValueProvider for ForeignProvider {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn is_read_only(&self) -> bool {
        number(&self.owner(), FERRO_AUTOMATION_IS_READ_ONLY) != 0.0
    }

    fn minimum(&self) -> f64 {
        number(&self.owner(), FERRO_AUTOMATION_RANGE_MINIMUM)
    }

    fn maximum(&self) -> f64 {
        number(&self.owner(), FERRO_AUTOMATION_RANGE_MAXIMUM)
    }

    fn value(&self) -> f64 {
        number(&self.owner(), FERRO_AUTOMATION_RANGE_VALUE)
    }

    fn large_change(&self) -> f64 {
        number(&self.owner(), FERRO_AUTOMATION_RANGE_LARGE_CHANGE)
    }

    fn small_change(&self) -> f64 {
        number(&self.owner(), FERRO_AUTOMATION_RANGE_SMALL_CHANGE)
    }

    fn set_value(&self, value: f64) -> std::result::Result<(), AutomationError> {
        act(&self.owner(), FERRO_AUTOMATION_SET_RANGE_VALUE, value, None)
    }
}

fn toggle_state(value: f64) -> ToggleState {
    match value as i64 {
        1 => ToggleState::On,
        2 => ToggleState::Indeterminate,
        _ => ToggleState::Off,
    }
}

fn expand_state(value: f64) -> ExpandCollapseState {
    match value as i64 {
        1 => ExpandCollapseState::Expanded,
        2 => ExpandCollapseState::LeafNode,
        3 => ExpandCollapseState::PartiallyExpanded,
        _ => ExpandCollapseState::Collapsed,
    }
}

impl IToggleProvider for ForeignProvider {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn toggle_state(&self) -> ToggleState {
        toggle_state(number(&self.owner(), FERRO_AUTOMATION_TOGGLE_STATE))
    }

    fn toggle(&self) -> std::result::Result<(), AutomationError> {
        act(&self.owner(), FERRO_AUTOMATION_TOGGLE, 0.0, None)
    }
}

impl IExpandCollapseProvider for ForeignProvider {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn expand_collapse_state(&self) -> ExpandCollapseState {
        expand_state(number(&self.owner(), FERRO_AUTOMATION_EXPAND_STATE))
    }

    fn shows_menu(&self) -> bool {
        false
    }

    fn expand(&self) -> std::result::Result<(), AutomationError> {
        act(&self.owner(), FERRO_AUTOMATION_EXPAND, 0.0, None)
    }

    fn collapse(&self) -> std::result::Result<(), AutomationError> {
        act(&self.owner(), FERRO_AUTOMATION_COLLAPSE, 0.0, None)
    }
}

impl ISelectionItemProvider for ForeignProvider {
    fn peer(&self) -> Ref<AutomationPeer> {
        self.0.clone().upcast()
    }

    fn is_selected(&self) -> bool {
        number(&self.owner(), FERRO_AUTOMATION_IS_SELECTED) != 0.0
    }

    fn selection_container(&self) -> Option<Rc<dyn ISelectionProvider>> {
        None
    }

    fn add_to_selection(&self) -> std::result::Result<(), AutomationError> {
        act(&self.owner(), FERRO_AUTOMATION_ADD_TO_SELECTION, 0.0, None)
    }

    fn remove_from_selection(&self) -> std::result::Result<(), AutomationError> {
        act(&self.owner(), FERRO_AUTOMATION_REMOVE_FROM_SELECTION, 0.0, None)
    }

    fn select(&self) -> std::result::Result<(), AutomationError> {
        act(&self.owner(), FERRO_AUTOMATION_SELECT, 0.0, None)
    }
}

// ---- the calls --------------------------------------------------------------------------------

/// Gives the instances of a class an automation peer: the control type `control_type`
/// (`FERRO_CONTROL_*`, or any member of `AutomationControlType` by its position), the patterns
/// `patterns` (`FERRO_PATTERN_*`, combined) and the callback that answers and acts (`NULL`: the
/// peer of the base class). Instances made before keep the peer they have. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_class_set_automation(
    class_id: i64,
    control_type: i32,
    patterns: i64,
    callback: FerroAutomationFn,
) -> FerroStatus {
    status(|| {
        let class = foreign::class_of(class_id)?;
        if !(0..CONTROL_TYPES.len() as i32).contains(&control_type) {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{control_type} is not a control type")));
        }
        if patterns & !63 != 0 {
            return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{patterns} has patterns the ABI does not know")));
        }
        class.callbacks.automation_type.set(control_type);
        class.callbacks.patterns.set(patterns);
        class.callbacks.automation.set(callback);
        Ok(())
    })
}

fn control_of(object: FerroHandle) -> Result<Ref<Control>> {
    let object = handles::get(object)?;
    object
        .cast::<Control>()
        .ok_or_else(|| Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not a control", object.get_type().name())))
}

/// Tells the screen readers that the answer to `query` (`FERRO_AUTOMATION_NAME` to
/// `FERRO_AUTOMATION_BOUNDS`) of an instance changed: its peer raises the change with the new
/// answer. Nothing is raised before a screen reader asked for the peer. UI thread only.
#[no_mangle]
pub extern "C" fn ferro_automation_changed(object: FerroHandle, query: i32) -> FerroStatus {
    status(|| {
        let control = control_of(object)?;
        let identifier: &'static AutomationProperty = match query {
            FERRO_AUTOMATION_NAME => AutomationElementIdentifiers::name_property(),
            FERRO_AUTOMATION_HELP_TEXT => AutomationElementIdentifiers::help_text_property(),
            FERRO_AUTOMATION_VALUE => ValuePatternIdentifiers::value_property(),
            FERRO_AUTOMATION_RANGE_VALUE => RangeValuePatternIdentifiers::value_property(),
            FERRO_AUTOMATION_RANGE_MINIMUM => RangeValuePatternIdentifiers::minimum_property(),
            FERRO_AUTOMATION_RANGE_MAXIMUM => RangeValuePatternIdentifiers::maximum_property(),
            FERRO_AUTOMATION_RANGE_SMALL_CHANGE => RangeValuePatternIdentifiers::small_change_property(),
            FERRO_AUTOMATION_RANGE_LARGE_CHANGE => RangeValuePatternIdentifiers::large_change_property(),
            FERRO_AUTOMATION_TOGGLE_STATE => TogglePatternIdentifiers::toggle_state_property(),
            FERRO_AUTOMATION_EXPAND_STATE => ExpandCollapsePatternIdentifiers::expand_collapse_state_property(),
            FERRO_AUTOMATION_IS_SELECTED => SelectionItemPatternIdentifiers::is_selected_property(),
            FERRO_AUTOMATION_IS_READ_ONLY => RangeValuePatternIdentifiers::is_read_only_property(),
            FERRO_AUTOMATION_BOUNDS => AutomationElementIdentifiers::bounding_rectangle_property(),
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{query} is not a query"))),
        };
        let Some(peer) = ControlAutomationPeer::from_element(&control) else {
            return Ok(());
        };
        let value: Option<BoxedValue> = match query {
            FERRO_AUTOMATION_NAME => Some(Rc::new(peer.get_name())),
            FERRO_AUTOMATION_HELP_TEXT => Some(Rc::new(peer.get_help_text())),
            FERRO_AUTOMATION_VALUE => text(&control, query).map(|value| Rc::new(value) as BoxedValue),
            FERRO_AUTOMATION_TOGGLE_STATE => Some(Rc::new(toggle_state(number(&control, query)))),
            FERRO_AUTOMATION_EXPAND_STATE => Some(Rc::new(expand_state(number(&control, query)))),
            FERRO_AUTOMATION_IS_SELECTED | FERRO_AUTOMATION_IS_READ_ONLY => Some(Rc::new(number(&control, query) != 0.0)),
            FERRO_AUTOMATION_BOUNDS => Some(Rc::new(peer.get_bounding_rectangle())),
            _ => Some(Rc::new(number(&control, query))),
        };
        peer.raise_property_changed_event(identifier, None, value);
        Ok(())
    })
}

/// Makes `object` a live region that says `text` (UTF-8, `length` bytes, negative for
/// NUL-terminated): its automation name becomes the text and the screen readers read it, at once
/// with [`FERRO_LIVE_ASSERTIVE`], when they are done with [`FERRO_LIVE_POLITE`]. Any element can
/// announce (a status line, the value of a knob being turned); [`FERRO_LIVE_OFF`] with `NULL` and
/// `0` ends the live region. UI thread only.
#[no_mangle]
pub unsafe extern "C" fn ferro_automation_announce(
    object: FerroHandle,
    text: *const c_char,
    length: i64,
    politeness: i32,
) -> FerroStatus {
    status(|| {
        let setting = match politeness {
            FERRO_LIVE_OFF => AutomationLiveSetting::Off,
            FERRO_LIVE_POLITE => AutomationLiveSetting::Polite,
            FERRO_LIVE_ASSERTIVE => AutomationLiveSetting::Assertive,
            _ => return Err(Error::new(FERRO_INVALID_ARGUMENT, format!("{politeness} is not a live setting"))),
        };
        if text.is_null() && length != 0 {
            return Err(Error::new(FERRO_NULL_POINTER, "the text is NULL"));
        }
        // SAFETY: the caller passes a string as `ferro_set_str` documents.
        let text = unsafe { crate::strings::borrowed(text, length) }?;
        let object = handles::get(object)?;
        let element = object.cast::<StyledElement>().ok_or_else(|| {
            Error::new(FERRO_TYPE_MISMATCH, format!("a {} is not an element", object.get_type().name()))
        })?;
        AutomationProperties::set_live_setting(&element, setting);
        AutomationProperties::set_name(&element, (setting != AutomationLiveSetting::Off).then_some(text));
        Ok(())
    })
}
