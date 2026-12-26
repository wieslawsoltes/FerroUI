//! The wrapper of an automation peer: what an accessibility element of
//! UIKit says of the peer (label, value, hint, identifier, traits, frame),
//! the accessibility container over the children of the peer, and the
//! actions of assistive technology (activate, increment, decrement, scroll).
//!
//! The wrapper is plain: it keeps what the element answers with and has
//! the logic of the reference, so the tests of the crate run it on the
//! development machine. The object of UIKit (the class
//! `FerroAutomationPeerElement`, in the module `uikit`) answers every
//! question of the accessibility protocol from its wrapper.

#[cfg(any(target_os = "ios", test))]
use ferroui_accessibility_contracts::{
    AccessibilityNodeId, AccessibilityRole, AutomationElementIdentifiers, AutomationProperty, IAccessibilityNode,
    ISelectionItemPattern, RangeValuePatternIdentifiers, ScrollAmount, SelectionItemPatternIdentifiers,
    ValuePatternIdentifiers,
};
#[cfg(any(target_os = "ios", test))]
use ferroui_geometry::{PixelPoint, PixelRect, Point, Rect};
#[cfg(any(target_os = "ios", test))]
use ferroui_platform_core::{IDisposable, IPlatformHandle};
#[cfg(any(target_os = "ios", test))]
use std::cell::{Cell, RefCell};
#[cfg(any(target_os = "ios", test))]
use std::collections::{HashMap, HashSet};
#[cfg(any(target_os = "ios", test))]
use std::rc::{Rc, Weak};

bitflags::bitflags! {
    /// The accessibility traits of UIKit the wrapper sets, with the
    /// values of the constants of the system (`UIAccessibilityTrait...`).
    #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
    pub struct AccessibilityTraits: u64 {
        const BUTTON = 1;
        const LINK = 2;
        const IMAGE = 4;
        const SELECTED = 8;
        const NOT_ENABLED = 256;
        const ADJUSTABLE = 4096;
        const HEADER = 65536;
    }
}

/// The container type of an accessibility container, with the values of
/// `UIAccessibilityContainerType`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(isize)]
pub enum AccessibilityContainerType {
    None = 0,
    DataTable = 1,
    List = 2,
    Landmark = 3,
    SemanticGroup = 4,
}

/// The direction of a scroll of assistive technology, with the values of
/// `UIAccessibilityScrollDirection`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(isize)]
pub enum AccessibilityScrollDirection {
    Right = 1,
    Left = 2,
    Up = 3,
    Down = 4,
    Next = 5,
    Previous = 6,
}

impl AccessibilityScrollDirection {
    /// The direction of a value of the system.
    pub fn from_native(value: isize) -> Option<Self> {
        match value {
            1 => Some(Self::Right),
            2 => Some(Self::Left),
            3 => Some(Self::Up),
            4 => Some(Self::Down),
            5 => Some(Self::Next),
            6 => Some(Self::Previous),
            _ => None,
        }
    }
}

/// The index an accessibility container answers with for an element it
/// does not have (`NSNotFound`).
pub const NOT_FOUND: isize = isize::MAX;

/// Whether a node of the role is a container of other elements
/// and not an element of its own.
#[cfg(any(target_os = "ios", test))]
pub(crate) fn is_container_type(control_type: AccessibilityRole) -> bool {
    matches!(
        control_type,
        AccessibilityRole::Calendar
            | AccessibilityRole::ComboBoxItem
            | AccessibilityRole::Custom
            | AccessibilityRole::DataGrid
            | AccessibilityRole::DataItem
            | AccessibilityRole::Document
            | AccessibilityRole::Expander
            | AccessibilityRole::Group
            | AccessibilityRole::List
            | AccessibilityRole::ListItem
            | AccessibilityRole::Menu
            | AccessibilityRole::MenuBar
            | AccessibilityRole::MenuItem
            | AccessibilityRole::Pane
            | AccessibilityRole::ScrollViewer
            | AccessibilityRole::SplitButton
            | AccessibilityRole::Tab
            | AccessibilityRole::TabItem
            | AccessibilityRole::Table
            | AccessibilityRole::TitleBar
            | AccessibilityRole::ToolBar
            | AccessibilityRole::Tree
            | AccessibilityRole::TreeItem
            | AccessibilityRole::Window
    )
}

/// The traits of a node of the role that is enabled or not.
#[cfg(any(target_os = "ios", test))]
pub(crate) fn traits_of(control_type: AccessibilityRole, is_enabled: bool) -> AccessibilityTraits {
    let mut traits = AccessibilityTraits::empty();

    match control_type {
        AccessibilityRole::Button => traits |= AccessibilityTraits::BUTTON,
        AccessibilityRole::Header => traits |= AccessibilityTraits::HEADER,
        AccessibilityRole::Hyperlink => traits |= AccessibilityTraits::LINK,
        AccessibilityRole::Image => traits |= AccessibilityTraits::IMAGE,
        _ => {}
    }

    if !is_enabled {
        traits |= AccessibilityTraits::NOT_ENABLED;
    }

    traits
}

/// The frame of an element: the rectangle between the two corners of its
/// bounds on the screen.
#[cfg(any(target_os = "ios", test))]
pub(crate) fn frame_of(top_left: PixelPoint, bottom_right: PixelPoint) -> Rect {
    let screen_rect = PixelRect::from_points(top_left, bottom_right);
    Rect::new(
        f64::from(screen_rect.x),
        f64::from(screen_rect.y),
        f64::from(screen_rect.width),
        f64::from(screen_rect.height),
    )
}

/// The value of a range as the element says it: at most two decimals,
/// none that are zero (the format `0.##` of the reference).
#[cfg(any(target_os = "ios", test))]
pub(crate) fn format_range_value(value: f64) -> String {
    if !value.is_finite() {
        return value.to_string();
    }

    // A value that lies exactly between two values of two decimals is
    // rounded away from zero by the reference; such a value is a multiple
    // of an eighth that is no multiple of a quarter.
    let eighths = value * 8.0;
    let rounded = if eighths.fract() == 0.0 && (value * 4.0).fract() != 0.0 && eighths.abs() < 1e15 {
        (value * 100.0).round() / 100.0
    } else {
        value
    };

    let text = format!("{rounded:.2}");
    let text = text.trim_end_matches('0').trim_end_matches('.');
    text.to_string()
}

/// The amounts (horizontal, vertical) of a scroll in a direction, and
/// whether the direction is one the wrapper scrolls in.
#[cfg(any(target_os = "ios", test))]
pub(crate) fn scroll_amounts(direction: Option<AccessibilityScrollDirection>) -> (ScrollAmount, ScrollAmount, bool) {
    match direction {
        Some(AccessibilityScrollDirection::Up) => (ScrollAmount::NoAmount, ScrollAmount::LargeIncrement, true),
        Some(AccessibilityScrollDirection::Down) => (ScrollAmount::NoAmount, ScrollAmount::LargeDecrement, true),
        Some(AccessibilityScrollDirection::Left) => (ScrollAmount::LargeIncrement, ScrollAmount::NoAmount, true),
        Some(AccessibilityScrollDirection::Right) => (ScrollAmount::LargeDecrement, ScrollAmount::NoAmount, true),
        _ => (ScrollAmount::NoAmount, ScrollAmount::NoAmount, false),
    }
}

/// What a wrapper asks of the view it belongs to.
#[cfg(any(target_os = "ios", test))]
pub(crate) trait IWrapperView {
    /// A point of the root element of the top-level of the view in the
    /// coordinates of the screen.
    fn point_to_screen(&self, point: Point) -> Option<PixelPoint>;

    /// Tells assistive technology that a page was scrolled.
    #[cfg(target_os = "ios")]
    fn post_page_scrolled(&self);

    /// The view, as the accessibility container of the root wrapper.
    #[cfg(target_os = "ios")]
    fn native_view(&self) -> Option<objc2::rc::Retained<objc2_ui_kit::UIView>>;

    /// The address of the view of a native control the view hosts, when the view of `handle`
    /// is a subview of it and is not hidden; `None` for a detached or hidden one.
    fn native_control_view(&self, handle: &dyn IPlatformHandle) -> Option<usize>;
}

/// An accessibility element of a container: the wrapper of a node, or the view of a native
/// control, which is listed in place of its interop node.
#[derive(Clone)]
#[cfg(any(target_os = "ios", test))]
pub(crate) enum AccessibilityChild {
    Wrapper(Rc<AutomationPeerWrapper>),
    /// The view, by its address.
    NativeView(usize),
}

/// The setters of the properties of an element, in the order the
/// reference declares them for the automation properties.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg(any(target_os = "ios", test))]
enum PropertySetter {
    AutomationId,
    Name,
    HelpText,
    BoundingRectangle,
    IsReadOnly,
    Value,
    Selected,
}

/// The automation properties a wrapper follows, each with its setter.
#[cfg(any(target_os = "ios", test))]
fn property_setters() -> [(&'static AutomationProperty, PropertySetter); 10] {
    [
        (AutomationElementIdentifiers::automation_id_property(), PropertySetter::AutomationId),
        (AutomationElementIdentifiers::name_property(), PropertySetter::Name),
        (AutomationElementIdentifiers::help_text_property(), PropertySetter::HelpText),
        // The hint carries the full description after the help text.
        (AutomationElementIdentifiers::full_description_property(), PropertySetter::HelpText),
        (AutomationElementIdentifiers::bounding_rectangle_property(), PropertySetter::BoundingRectangle),
        (RangeValuePatternIdentifiers::is_read_only_property(), PropertySetter::IsReadOnly),
        (RangeValuePatternIdentifiers::value_property(), PropertySetter::Value),
        (ValuePatternIdentifiers::is_read_only_property(), PropertySetter::IsReadOnly),
        (ValuePatternIdentifiers::value_property(), PropertySetter::Value),
        (SelectionItemPatternIdentifiers::is_selected_property(), PropertySetter::Selected),
    ]
}

#[cfg(any(target_os = "ios", test))]
fn node_key(node: &dyn IAccessibilityNode) -> AccessibilityNodeId {
    node.node_id()
}

/// Wraps an accessibility node for the accessibility of UIKit.
#[cfg(any(target_os = "ios", test))]
pub(crate) struct AutomationPeerWrapper {
    this: Weak<AutomationPeerWrapper>,
    view: Rc<dyn IWrapperView>,
    node: Rc<dyn IAccessibilityNode>,
    parent: Option<Weak<AutomationPeerWrapper>>,
    children_list: RefCell<Vec<AccessibilityChild>>,
    /// The wrapper of each child, by the node id of its accessibility node, which the
    /// entry keeps alive.
    children_map: RefCell<HashMap<AccessibilityNodeId, (Rc<dyn IAccessibilityNode>, Rc<AutomationPeerWrapper>)>>,
    is_container: bool,
    /// The handlers on the events of the node.
    subscriptions: RefCell<Vec<Rc<dyn IDisposable>>>,

    // What the element answers with.
    accessibility_identifier: RefCell<Option<String>>,
    accessibility_label: RefCell<Option<String>>,
    accessibility_hint: RefCell<Option<String>>,
    accessibility_value: RefCell<Option<String>>,
    accessibility_frame: Cell<Rect>,
    accessibility_traits: Cell<AccessibilityTraits>,
    accessibility_responds_to_user_interaction: Cell<bool>,
    is_accessibility_element: Cell<bool>,
    accessibility_container_type: Cell<AccessibilityContainerType>,

    /// The object of UIKit, made when UIKit first needs it.
    #[cfg(target_os = "ios")]
    element: std::cell::OnceCell<objc2::rc::Retained<uikit::AutomationPeerElement>>,
}

#[cfg(any(target_os = "ios", test))]
impl AutomationPeerWrapper {
    /// The wrapper of a child of `parent`.
    fn new_child(
        parent: &Rc<AutomationPeerWrapper>,
        view: Rc<dyn IWrapperView>,
        node: Rc<dyn IAccessibilityNode>,
    ) -> Rc<Self> {
        Self::create(Some(Rc::downgrade(parent)), view, node)
    }

    /// The wrapper of the root node of a view.
    pub(crate) fn new(view: Rc<dyn IWrapperView>, node: Rc<dyn IAccessibilityNode>) -> Rc<Self> {
        Self::create(None, view, node)
    }

    fn create(
        parent: Option<Weak<AutomationPeerWrapper>>,
        view: Rc<dyn IWrapperView>,
        node: Rc<dyn IAccessibilityNode>,
    ) -> Rc<Self> {
        let control_type = node.role();
        // Deviation (DEVIATIONS.md, Automation peers): an element with a landmark type is a
        // landmark container, which the reference does not have.
        let is_landmark = node.landmark_type().is_some();
        let is_container = is_container_type(control_type) || is_landmark;

        let this = Rc::new_cyclic(|this: &Weak<Self>| Self {
            this: this.clone(),
            view,
            node: node.clone(),
            parent,
            children_list: RefCell::new(Vec::new()),
            children_map: RefCell::new(HashMap::new()),
            is_container,
            subscriptions: RefCell::new(Vec::new()),
            accessibility_identifier: RefCell::new(None),
            accessibility_label: RefCell::new(None),
            accessibility_hint: RefCell::new(None),
            accessibility_value: RefCell::new(None),
            accessibility_frame: Cell::new(Rect::default()),
            accessibility_traits: Cell::new(AccessibilityTraits::empty()),
            // What an accessibility element of UIKit says before it is
            // told otherwise.
            accessibility_responds_to_user_interaction: Cell::new(true),
            is_accessibility_element: Cell::new(!is_container),
            accessibility_container_type: Cell::new(if is_landmark {
                AccessibilityContainerType::Landmark
            } else if is_container {
                AccessibilityContainerType::SemanticGroup
            } else {
                AccessibilityContainerType::None
            }),
            #[cfg(target_os = "ios")]
            element: std::cell::OnceCell::new(),
        });

        let weak = Rc::downgrade(&this);
        let children_changed = node.on_children_changed(Rc::new(move || {
            if let Some(this) = weak.upgrade() {
                this.update_children();
            }
        }));
        let weak = Rc::downgrade(&this);
        let property_changed = node.on_property_changed(Rc::new(move |e| {
            if let Some(this) = weak.upgrade() {
                this.update_properties(&[e.property()]);
            }
        }));
        *this.subscriptions.borrow_mut() = vec![children_changed, property_changed];

        this
    }

    pub(crate) fn accessibility_identifier(&self) -> Option<String> {
        self.accessibility_identifier.borrow().clone()
    }

    pub(crate) fn accessibility_label(&self) -> Option<String> {
        self.accessibility_label.borrow().clone()
    }

    pub(crate) fn accessibility_hint(&self) -> Option<String> {
        self.accessibility_hint.borrow().clone()
    }

    pub(crate) fn accessibility_value(&self) -> Option<String> {
        self.accessibility_value.borrow().clone()
    }

    pub(crate) fn accessibility_frame(&self) -> Rect {
        self.accessibility_frame.get()
    }

    pub(crate) fn accessibility_traits(&self) -> AccessibilityTraits {
        self.accessibility_traits.get()
    }

    pub(crate) fn accessibility_responds_to_user_interaction(&self) -> bool {
        self.accessibility_responds_to_user_interaction.get()
    }

    pub(crate) fn is_accessibility_element(&self) -> bool {
        self.is_accessibility_element.get()
    }

    pub(crate) fn accessibility_container_type(&self) -> AccessibilityContainerType {
        self.accessibility_container_type.get()
    }

    pub(crate) fn set_accessibility_container_type(&self, value: AccessibilityContainerType) {
        self.accessibility_container_type.set(value);
    }

    /// The number of the accessibility elements of the container, which
    /// are brought up to date first.
    pub(crate) fn accessibility_element_count(&self) -> isize {
        self.update_children();
        self.children_list.borrow().len() as isize
    }

    /// The accessibility element at an index. The reference fails for an index outside of the
    /// list, which would end the process from a method UIKit calls; the port answers with
    /// nothing.
    pub(crate) fn get_accessibility_child_at(&self, index: isize) -> Option<AccessibilityChild> {
        self.children_list.borrow().get(usize::try_from(index).ok()?).cloned()
    }

    /// The wrapper of the accessibility element at an index; nothing for the view of a native
    /// control or an index outside of the list.
    #[cfg(test)]
    pub(crate) fn get_accessibility_element_at(&self, index: isize) -> Option<Rc<AutomationPeerWrapper>> {
        match self.get_accessibility_child_at(index)? {
            AccessibilityChild::Wrapper(wrapper) => Some(wrapper),
            AccessibilityChild::NativeView(_) => None,
        }
    }

    /// The index of the accessibility element of a wrapper, or
    /// [`NOT_FOUND`]. `None` stands for an element that is no wrapper.
    pub(crate) fn get_index_of_accessibility_element(&self, element: Option<&AutomationPeerWrapper>) -> isize {
        let Some(wrapper) = element else {
            return NOT_FOUND;
        };
        self.index_of(|child| matches!(child, AccessibilityChild::Wrapper(child) if child.node.node_id() == wrapper.node.node_id()))
    }

    /// The index of the view of a native control, by its address, or [`NOT_FOUND`].
    pub(crate) fn get_index_of_native_view(&self, address: usize) -> isize {
        self.index_of(|child| matches!(child, AccessibilityChild::NativeView(view) if *view == address))
    }

    fn index_of(&self, found: impl Fn(&AccessibilityChild) -> bool) -> isize {
        match self.children_list.borrow().iter().position(found) {
            Some(index_of) => index_of as isize,
            None => NOT_FOUND,
        }
    }

    fn update_children(&self) {
        self.update_all_properties();
        self.update_traits();

        let Some(this) = self.this.upgrade() else {
            return;
        };

        let mut children = Vec::new();
        let mut retained_children = HashSet::new();
        for child in self.node.children().iter() {
            // The node of a native control answers almost no member, so its view is listed
            // instead of a wrapper.
            if child.is_interop() {
                if let Some(handle) = child.interop_platform_handle() {
                    if let Some(view) = self.view.native_control_view(&*handle) {
                        children.push(AccessibilityChild::NativeView(view));
                    }
                }
                continue;
            }

            if child.is_offscreen() {
                continue;
            }

            let key = node_key(&**child);
            let existing = self.children_map.borrow().get(&key).map(|(_, wrapper)| wrapper.clone());
            let wrapper = match existing {
                Some(wrapper) => wrapper,
                None => {
                    let wrapper = Self::new_child(&this, self.view.clone(), child.clone());
                    self.children_map.borrow_mut().insert(key, (child.clone(), wrapper.clone()));
                    wrapper
                }
            };

            retained_children.insert(key);
            wrapper.update_all_properties();
            wrapper.update_traits();
            children.push(AccessibilityChild::Wrapper(wrapper));
        }

        let removed: Vec<Rc<AutomationPeerWrapper>> = {
            let mut children_map = self.children_map.borrow_mut();
            let keys: Vec<AccessibilityNodeId> =
                children_map.keys().copied().filter(|key| !retained_children.contains(key)).collect();
            keys.into_iter().filter_map(|key| children_map.remove(&key)).map(|(_, wrapper)| wrapper).collect()
        };
        for wrapper in removed {
            wrapper.dispose();
        }

        *self.children_list.borrow_mut() = children;
    }

    fn update_automation_id(&self) {
        *self.accessibility_identifier.borrow_mut() = self.node.automation_id();
    }

    fn update_name(&self) {
        *self.accessibility_label.borrow_mut() = Some(self.node.name().unwrap_or_default());
    }

    /// The help text, then the full description (AutomationProperties.FullDescription), each when
    /// the element has it: UIKit has one hint.
    fn update_help_text(&self) {
        let help = self.node.help_text().unwrap_or_default();
        let hint = match self.node.full_description() {
            Some(description) if help.is_empty() => description,
            Some(description) => format!("{help}\n{description}"),
            None => help,
        };
        *self.accessibility_hint.borrow_mut() = Some(hint);
    }

    fn update_bounding_rectangle(&self) {
        let bounds = self.node.bounding_rectangle();
        let native_rect = frame_of(
            self.view.point_to_screen(bounds.top_left()).unwrap_or_default(),
            self.view.point_to_screen(bounds.bottom_right()).unwrap_or_default(),
        );
        if self.accessibility_frame.get() != native_rect {
            self.accessibility_frame.set(native_rect);
        }
    }

    fn update_is_read_only(&self) {
        let node = &self.node;
        let range_value_is_writable = node.as_range_value().is_some_and(|provider| !provider.is_read_only());
        self.accessibility_responds_to_user_interaction.set(
            node.is_enabled()
                && (node.as_value().is_some_and(|provider| !provider.is_read_only())
                    || range_value_is_writable
                    || self.get_selection_item_provider().is_some()
                    || node.as_toggle().is_some()
                    || node.as_invoke().is_some()
                    || node.as_scroll().is_some()),
        );

        let mut traits = self.accessibility_traits.get();
        traits.remove(AccessibilityTraits::ADJUSTABLE);
        if range_value_is_writable {
            traits.insert(AccessibilityTraits::ADJUSTABLE);
        }
        self.accessibility_traits.set(traits);
    }

    fn update_value(&self) {
        let new_value = match self.node.as_range_value() {
            Some(provider) => Some(format_range_value(provider.value())),
            None => self.node.as_value().and_then(|provider| provider.value()),
        };
        if *self.accessibility_value.borrow() != new_value {
            *self.accessibility_value.borrow_mut() = new_value;
        }
    }

    fn update_selected(&self) {
        let mut traits = self.accessibility_traits.get();
        traits.remove(AccessibilityTraits::SELECTED);
        if self.get_selection_item_provider().is_some_and(|provider| provider.is_selected()) {
            traits.insert(AccessibilityTraits::SELECTED);
        }
        self.accessibility_traits.set(traits);
    }

    fn update_properties(&self, properties: &[&'static AutomationProperty]) {
        let setters = property_setters();
        let mut called_setters: Vec<PropertySetter> = Vec::new();
        for property in properties {
            let setter = setters.iter().find(|(key, _)| key == property).map(|(_, setter)| *setter);
            if let Some(setter) = setter {
                if !called_setters.contains(&setter) {
                    called_setters.push(setter);
                    match setter {
                        PropertySetter::AutomationId => self.update_automation_id(),
                        PropertySetter::Name => self.update_name(),
                        PropertySetter::HelpText => self.update_help_text(),
                        PropertySetter::BoundingRectangle => self.update_bounding_rectangle(),
                        PropertySetter::IsReadOnly => self.update_is_read_only(),
                        PropertySetter::Value => self.update_value(),
                        PropertySetter::Selected => self.update_selected(),
                    }
                }
            }
        }
    }

    /// Reads every property of the element from the node.
    pub(crate) fn update_all_properties(&self) {
        let keys: Vec<&'static AutomationProperty> = property_setters().iter().map(|(key, _)| *key).collect();
        self.update_properties(&keys);
        let is_accessibility_element = !self.node.is_offscreen() && self.node.is_control_element();
        if self.is_container {
            let is_named_selection_item = self.node.as_selection_item().is_some()
                && !self.node.name().unwrap_or_default().chars().all(char::is_whitespace);
            self.set_accessibility_container_type(if is_named_selection_item {
                AccessibilityContainerType::None
            } else if self.node.landmark_type().is_some() {
                AccessibilityContainerType::Landmark
            } else {
                AccessibilityContainerType::SemanticGroup
            });
            self.is_accessibility_element.set(is_named_selection_item && is_accessibility_element);
        } else {
            self.is_accessibility_element.set(is_accessibility_element);
        }
    }

    /// Sets the traits of the element from the control type and the
    /// state of the node.
    pub(crate) fn update_traits(&self) {
        let traits = traits_of(self.node.role(), self.node.is_enabled());

        self.accessibility_traits.set(traits);
        self.update_selected();
    }

    /// The default action of the element. A provider that refuses (its
    /// element is not enabled) makes the answer false, where the failure
    /// of the reference would leave a method UIKit called.
    pub(crate) fn accessibility_activate(&self) -> bool {
        let selection_item_provider = self.node.as_selection_item();
        let toggle_provider = self.node.as_toggle();
        let invoke_provider = self.node.as_invoke();
        if let Some(selection_item_provider) = selection_item_provider {
            let selected = selection_item_provider.select().is_ok();
            self.update_traits();
            selected
        } else if let Some(toggle_provider) = toggle_provider {
            toggle_provider.toggle().is_ok()
        } else if let Some(invoke_provider) = invoke_provider {
            invoke_provider.invoke().is_ok()
        } else if let Some(parent_selection_item_provider) =
            self.parent().and_then(|parent| parent.get_selection_item_provider())
        {
            let selected = parent_selection_item_provider.select().is_ok();
            self.update_traits();
            selected
        } else {
            false
        }
    }

    #[cfg(target_os = "ios")]
    pub(crate) fn accessibility_element_is_focused(&self) -> bool {
        self.node.has_keyboard_focus()
    }

    #[cfg(target_os = "ios")]
    pub(crate) fn accessibility_element_did_become_focused(&self) {
        self.node.bring_into_view();
    }

    pub(crate) fn accessibility_decrement(&self) {
        if let Some(provider) = self.node.as_range_value() {
            let value = provider.value();
            let _ = provider.set_value(value - provider.small_change());
        }
    }

    pub(crate) fn accessibility_increment(&self) {
        if let Some(provider) = self.node.as_range_value() {
            let value = provider.value();
            let _ = provider.set_value(value + provider.small_change());
        }
    }

    #[cfg(target_os = "ios")]
    pub(crate) fn accessibility_scroll(&self, direction: Option<AccessibilityScrollDirection>) -> bool {
        if let Some(scroll_provider) = self.node.as_scroll() {
            let (horizontal_amount, vertical_amount, did_scroll) = scroll_amounts(direction);

            if scroll_provider.scroll(horizontal_amount, vertical_amount).is_ok() && did_scroll {
                self.view.post_page_scrolled();
                return true;
            }
        }
        false
    }

    fn parent(&self) -> Option<Rc<AutomationPeerWrapper>> {
        self.parent.as_ref().and_then(Weak::upgrade)
    }

    fn get_selection_item_provider(&self) -> Option<Rc<dyn ISelectionItemPattern>> {
        if let Some(provider) = self.node.as_selection_item() {
            return Some(provider);
        }

        let mut wrapper = self.parent();
        while let Some(current) = wrapper {
            if let Some(provider) = current.node.as_selection_item() {
                return Some(provider);
            }
            wrapper = current.parent();
        }

        None
    }

    /// Removes the handlers of the wrapper and of its children from
    /// their nodes.
    pub(crate) fn dispose(&self) {
        for sub in self.subscriptions.take() {
            sub.dispose();
        }

        let children: Vec<Rc<AutomationPeerWrapper>> =
            self.children_map.borrow_mut().drain().map(|(_, (_, wrapper))| wrapper).collect();
        for child in children {
            child.dispose();
        }

        self.children_list.borrow_mut().clear();
    }
}

/// Converts a wrapper to its underlying accessibility node.
#[cfg(any(target_os = "ios", test))]
impl From<&AutomationPeerWrapper> for Rc<dyn IAccessibilityNode> {
    fn from(instance: &AutomationPeerWrapper) -> Self {
        instance.node.clone()
    }
}

#[cfg(target_os = "ios")]
pub(crate) use uikit::{accessibility_elements_of, index_of_element, object_of_child, ViewWrapperHost};

#[cfg(target_os = "ios")]
mod uikit {
    use super::{AccessibilityChild, AccessibilityScrollDirection, AutomationPeerWrapper, IWrapperView, NOT_FOUND};
    use crate::ferro_view::FerroView;
    use crate::native_control_host_impl::UIViewControlHandle;
    use ferroui_geometry::{PixelPoint, Point};
    use ferroui_platform_core::IPlatformHandle;
    use ferroui_windowing_contracts::platform::ITopLevelImpl;
    use objc2::rc::{Retained, Weak as ObjcWeak};
    use objc2::runtime::AnyObject;
    use objc2::{define_class, msg_send, DefinedClass, MainThreadMarker, MainThreadOnly};
    use objc2_core_foundation::{CGPoint, CGRect, CGSize};
    use objc2_foundation::{NSArray, NSInteger, NSObjectProtocol, NSString};
    use objc2_ui_kit::{
        UIAccessibilityElement, UIAccessibilityPageScrolledNotification, UIAccessibilityPostNotification,
        UIAccessibilityScrollDirection, UIView,
    };
    use std::rc::{Rc, Weak};

    /// What a wrapper asks of the view of the port.
    pub(crate) struct ViewWrapperHost {
        view: ObjcWeak<FerroView>,
    }

    impl ViewWrapperHost {
        pub(crate) fn new(view: &Retained<FerroView>) -> Rc<Self> {
            Rc::new(Self { view: ObjcWeak::from_retained(view) })
        }
    }

    impl IWrapperView for ViewWrapperHost {
        fn point_to_screen(&self, point: Point) -> Option<PixelPoint> {
            let view = self.view.load()?;
            Some(view.top_level_impl().point_to_screen(point))
        }

        fn post_page_scrolled(&self) {
            // SAFETY: the notification of a scrolled page takes an
            // optional description of the new position; none is given.
            unsafe { UIAccessibilityPostNotification(UIAccessibilityPageScrolledNotification, None) };
        }

        fn native_view(&self) -> Option<Retained<UIView>> {
            self.view.load().map(Retained::into_super)
        }

        fn native_control_view(&self, handle: &dyn IPlatformHandle) -> Option<usize> {
            if handle.handle_descriptor() != Some(UIViewControlHandle::UI_VIEW_DESCRIPTOR) || handle.handle() == 0 {
                return None;
            }
            let view = self.view.load()?;
            let subviews = view.subviews();
            let subview = subviews.iter().find(|subview| Retained::as_ptr(subview) as isize == handle.handle())?;
            (!subview.isHidden()).then_some(handle.handle() as usize)
        }
    }

    /// The object UIKit is given for an accessibility element.
    pub(crate) fn object_of_child(child: &AccessibilityChild) -> Option<Retained<AnyObject>> {
        match child {
            AccessibilityChild::Wrapper(wrapper) => element_object_of(wrapper),
            // SAFETY: the address is of a subview of the view, found in its subviews on this
            // call of UIKit on the main thread, which the view retains.
            AccessibilityChild::NativeView(view) => unsafe { Retained::retain(*view as *mut AnyObject) },
        }
    }

    /// The index of an element UIKit asks for: a wrapper of the port or the view of a native
    /// control.
    pub(crate) fn index_of_element(wrapper: &AutomationPeerWrapper, element: &AnyObject) -> NSInteger {
        match wrapper_of(element) {
            Some(child) => wrapper.get_index_of_accessibility_element(Some(&child)),
            None => wrapper.get_index_of_native_view(element as *const AnyObject as usize),
        }
    }

    /// The elements of a container, in order: without this list VoiceOver cannot swipe out of
    /// the view of a native control; the count and the index alone are not enough.
    pub(crate) fn accessibility_elements_of(wrapper: &AutomationPeerWrapper) -> Retained<NSArray<AnyObject>> {
        let count = wrapper.accessibility_element_count();
        let elements: Vec<Retained<AnyObject>> = (0..count)
            .filter_map(|index| wrapper.get_accessibility_child_at(index))
            .filter_map(|child| object_of_child(&child))
            .collect();
        NSArray::from_retained_slice(&elements)
    }

    /// The instance variables of an element: its wrapper, which owns the
    /// element.
    pub(crate) struct AutomationPeerElementIvars {
        wrapper: Weak<AutomationPeerWrapper>,
    }

    define_class!(
        // SAFETY: `UIAccessibilityElement` is made to be subclassed; the
        // overrides are the getters and the actions of the accessibility
        // protocols, with the types the protocols declare; the class does
        // not implement `Drop`.
        #[unsafe(super(UIAccessibilityElement))]
        #[thread_kind = MainThreadOnly]
        #[name = "FerroAutomationPeerElement"]
        #[ivars = AutomationPeerElementIvars]
        pub(crate) struct AutomationPeerElement;

        impl AutomationPeerElement {
            #[unsafe(method(accessibilityElementCount))]
            fn accessibility_element_count(&self) -> NSInteger {
                self.wrapper().map_or(0, |wrapper| wrapper.accessibility_element_count())
            }

            #[unsafe(method_id(accessibilityElementAtIndex:))]
            fn get_accessibility_element_at(&self, index: NSInteger) -> Option<Retained<AnyObject>> {
                let child = self.wrapper().and_then(|wrapper| wrapper.get_accessibility_child_at(index));
                child.and_then(|child| object_of_child(&child))
            }

            #[unsafe(method(indexOfAccessibilityElement:))]
            fn get_index_of_accessibility_element(&self, element: &AnyObject) -> NSInteger {
                self.wrapper().map_or(NOT_FOUND, |wrapper| index_of_element(&wrapper, element))
            }

            #[unsafe(method_id(accessibilityElements))]
            fn accessibility_elements(&self) -> Option<Retained<NSArray<AnyObject>>> {
                self.wrapper().map(|wrapper| accessibility_elements_of(&wrapper))
            }

            #[unsafe(method(accessibilityContainerType))]
            fn accessibility_container_type(&self) -> NSInteger {
                self.wrapper().map_or(0, |wrapper| wrapper.accessibility_container_type() as NSInteger)
            }

            #[unsafe(method(isAccessibilityElement))]
            fn is_accessibility_element(&self) -> bool {
                self.wrapper().is_some_and(|wrapper| wrapper.is_accessibility_element())
            }

            #[unsafe(method_id(accessibilityIdentifier))]
            fn accessibility_identifier(&self) -> Option<Retained<NSString>> {
                let text = self.wrapper().and_then(|wrapper| wrapper.accessibility_identifier());
                text.map(|text| NSString::from_str(&text))
            }

            #[unsafe(method_id(accessibilityLabel))]
            fn accessibility_label(&self) -> Option<Retained<NSString>> {
                let text = self.wrapper().and_then(|wrapper| wrapper.accessibility_label());
                text.map(|text| NSString::from_str(&text))
            }

            #[unsafe(method_id(accessibilityHint))]
            fn accessibility_hint(&self) -> Option<Retained<NSString>> {
                let text = self.wrapper().and_then(|wrapper| wrapper.accessibility_hint());
                text.map(|text| NSString::from_str(&text))
            }

            #[unsafe(method_id(accessibilityValue))]
            fn accessibility_value(&self) -> Option<Retained<NSString>> {
                let text = self.wrapper().and_then(|wrapper| wrapper.accessibility_value());
                text.map(|text| NSString::from_str(&text))
            }

            #[unsafe(method(accessibilityFrame))]
            fn accessibility_frame(&self) -> CGRect {
                let frame = self.wrapper().map(|wrapper| wrapper.accessibility_frame()).unwrap_or_default();
                CGRect::new(CGPoint::new(frame.x, frame.y), CGSize::new(frame.width, frame.height))
            }

            #[unsafe(method(accessibilityTraits))]
            fn accessibility_traits(&self) -> u64 {
                self.wrapper().map_or(0, |wrapper| wrapper.accessibility_traits().bits())
            }

            #[unsafe(method(accessibilityRespondsToUserInteraction))]
            fn accessibility_responds_to_user_interaction(&self) -> bool {
                self.wrapper().is_some_and(|wrapper| wrapper.accessibility_responds_to_user_interaction())
            }

            #[unsafe(method(accessibilityActivate))]
            fn accessibility_activate(&self) -> bool {
                self.wrapper().is_some_and(|wrapper| wrapper.accessibility_activate())
            }

            #[unsafe(method(accessibilityElementIsFocused))]
            fn accessibility_element_is_focused(&self) -> bool {
                // SAFETY: the method of the superclass this one overrides.
                let _: bool = unsafe { msg_send![super(self), accessibilityElementIsFocused] };
                self.wrapper().is_some_and(|wrapper| wrapper.accessibility_element_is_focused())
            }

            #[unsafe(method(accessibilityElementDidBecomeFocused))]
            fn accessibility_element_did_become_focused(&self) {
                // SAFETY: the method of the superclass this one overrides.
                let _: () = unsafe { msg_send![super(self), accessibilityElementDidBecomeFocused] };
                if let Some(wrapper) = self.wrapper() {
                    wrapper.accessibility_element_did_become_focused();
                }
            }

            #[unsafe(method(accessibilityDecrement))]
            fn accessibility_decrement(&self) {
                // SAFETY: the method of the superclass this one overrides.
                let _: () = unsafe { msg_send![super(self), accessibilityDecrement] };
                if let Some(wrapper) = self.wrapper() {
                    wrapper.accessibility_decrement();
                }
            }

            #[unsafe(method(accessibilityIncrement))]
            fn accessibility_increment(&self) {
                // SAFETY: the method of the superclass this one overrides.
                let _: () = unsafe { msg_send![super(self), accessibilityIncrement] };
                if let Some(wrapper) = self.wrapper() {
                    wrapper.accessibility_increment();
                }
            }

            #[unsafe(method(accessibilityScroll:))]
            fn accessibility_scroll(&self, direction: UIAccessibilityScrollDirection) -> bool {
                // SAFETY: the method of the superclass this one overrides,
                // with its argument.
                let _: bool = unsafe { msg_send![super(self), accessibilityScroll: direction] };
                self.wrapper().is_some_and(|wrapper| {
                    wrapper.accessibility_scroll(AccessibilityScrollDirection::from_native(direction.0))
                })
            }
        }

        unsafe impl NSObjectProtocol for AutomationPeerElement {}
    );

    impl AutomationPeerElement {
        fn new(wrapper: &Rc<AutomationPeerWrapper>, container: &AnyObject, mtm: MainThreadMarker) -> Retained<Self> {
            let this = mtm.alloc::<Self>().set_ivars(AutomationPeerElementIvars { wrapper: Rc::downgrade(wrapper) });
            // SAFETY: the designated initializer of the superclass, on
            // the object that was just allocated and whose instance
            // variables are set; the container is an object of UIKit (the
            // view, or the element of the parent), which the element
            // refers to weakly.
            unsafe { msg_send![super(this), initWithAccessibilityContainer: container] }
        }

        /// The wrapper of the element, while its parent has it.
        fn wrapper(&self) -> Option<Rc<AutomationPeerWrapper>> {
            self.ivars().wrapper.upgrade()
        }
    }

    /// The object of UIKit of a wrapper: made once, with the element of
    /// the parent, or the view for the root, as its accessibility
    /// container.
    fn element_of(wrapper: &Rc<AutomationPeerWrapper>) -> Option<Retained<AutomationPeerElement>> {
        if let Some(element) = wrapper.element.get() {
            return Some(element.clone());
        }

        let mtm = MainThreadMarker::new()?;
        let container: Retained<AnyObject> = match wrapper.parent() {
            Some(parent) => element_object_of(&parent)?,
            None => Retained::into_super(Retained::into_super(wrapper.view.native_view()?)).into(),
        };
        let element = AutomationPeerElement::new(wrapper, &container, mtm);
        Some(wrapper.element.get_or_init(|| element).clone())
    }

    /// The object of UIKit of a wrapper, as UIKit is given it.
    pub(crate) fn element_object_of(wrapper: &Rc<AutomationPeerWrapper>) -> Option<Retained<AnyObject>> {
        let element = element_of(wrapper)?;
        Some(Retained::into_super(Retained::into_super(Retained::into_super(element))).into())
    }

    /// The wrapper of an accessibility element, when the element is one
    /// of the port whose wrapper is alive.
    pub(crate) fn wrapper_of(element: &AnyObject) -> Option<Rc<AutomationPeerWrapper>> {
        element.downcast_ref::<AutomationPeerElement>()?.wrapper()
    }
}

#[cfg(test)]
mod tests {
    // Not from the reference, which has no tests of this file.
    use super::*;
    use ferroui_accessibility_contracts::{
        AccessibilityLandmark, AccessibilityPropertyChangedEventArgs, AccessibilityPropertyValue, AccessibilityState,
        AutomationError, IInvokePattern, IRangeValuePattern, ITogglePattern, IValuePattern, ProviderError, ToggleState,
    };
    use ferroui_platform_core::utilities::HandlerList;
    use ferroui_platform_core::Disposable;
    use std::any::Any;
    use std::sync::atomic::{AtomicU64, Ordering};

    static NEXT_MOCK_ID: AtomicU64 = AtomicU64::new(1);

    /// A view whose root is at an offset on a screen of a scaling.
    struct TestView {
        offset: (f64, f64),
        scaling: f64,
        page_scrolled: Cell<u32>,
    }

    impl TestView {
        fn new() -> Rc<Self> {
            Rc::new(Self { offset: (0.0, 0.0), scaling: 1.0, page_scrolled: Cell::new(0) })
        }
    }

    impl IWrapperView for TestView {
        fn point_to_screen(&self, point: Point) -> Option<PixelPoint> {
            Some(PixelPoint::new(
                ((point.x + self.offset.0) * self.scaling) as i32,
                ((point.y + self.offset.1) * self.scaling) as i32,
            ))
        }

        #[cfg(target_os = "ios")]
        fn post_page_scrolled(&self) {
            self.page_scrolled.set(self.page_scrolled.get() + 1);
        }

        /// The tests have no view of UIKit.
        #[cfg(target_os = "ios")]
        fn native_view(&self) -> Option<objc2::rc::Retained<objc2_ui_kit::UIView>> {
            None
        }

        /// A native control of the tests is attached when its handle is odd.
        fn native_control_view(&self, handle: &dyn IPlatformHandle) -> Option<usize> {
            (handle.handle() % 2 == 1).then_some(handle.handle() as usize)
        }
    }

    struct MockNode {
        this: Weak<MockNode>,
        id: AccessibilityNodeId,
        role: AccessibilityRole,
        name: RefCell<Option<String>>,
        automation_id: RefCell<Option<String>>,
        help_text: RefCell<Option<String>>,
        full_description: RefCell<Option<String>>,
        landmark: Cell<Option<AccessibilityLandmark>>,
        enabled: Cell<bool>,
        offscreen: Cell<bool>,
        control_element: Cell<bool>,
        bounds: Cell<Rect>,
        children: RefCell<Vec<Rc<MockNode>>>,
        on_children: HandlerList<dyn Fn()>,
        on_property: HandlerList<dyn Fn(&AccessibilityPropertyChangedEventArgs)>,
        // Optional patterns
        invoke_clicks: Option<Rc<Cell<u32>>>,
        toggle_checked: Option<Rc<Cell<bool>>>,
        text_value: Option<Rc<RefCell<Option<String>>>>,
        text_masked: Cell<bool>,
        range_value: Option<Rc<Cell<(f64, f64, f64, f64)>>>,
    }

    impl MockNode {
        fn new(role: AccessibilityRole, name: &str) -> Rc<Self> {
            Rc::new_cyclic(|this| Self {
                this: this.clone(),
                id: AccessibilityNodeId(NEXT_MOCK_ID.fetch_add(1, Ordering::Relaxed)),
                role,
                name: RefCell::new((!name.is_empty()).then(|| name.to_string())),
                automation_id: RefCell::new(None),
                help_text: RefCell::new(None),
                full_description: RefCell::new(None),
                landmark: Cell::new(None),
                enabled: Cell::new(true),
                offscreen: Cell::new(false),
                control_element: Cell::new(true),
                bounds: Cell::new(Rect::default()),
                children: RefCell::new(Vec::new()),
                on_children: HandlerList::new(),
                on_property: HandlerList::new(),
                invoke_clicks: None,
                toggle_checked: None,
                text_value: None,
                text_masked: Cell::new(false),
                range_value: None,
            })
        }

        fn panel(name: &str) -> Rc<Self> {
            let node = Self::new(AccessibilityRole::None, name);
            node.control_element.set(false);
            node
        }

        fn button(name: &str, clicks: Rc<Cell<u32>>) -> Rc<Self> {
            Rc::new_cyclic(|this| Self {
                this: this.clone(),
                id: AccessibilityNodeId(NEXT_MOCK_ID.fetch_add(1, Ordering::Relaxed)),
                role: AccessibilityRole::Button,
                name: RefCell::new((!name.is_empty()).then(|| name.to_string())),
                automation_id: RefCell::new(None),
                help_text: RefCell::new(None),
                full_description: RefCell::new(None),
                landmark: Cell::new(None),
                enabled: Cell::new(true),
                offscreen: Cell::new(false),
                control_element: Cell::new(true),
                bounds: Cell::new(Rect::default()),
                children: RefCell::new(Vec::new()),
                on_children: HandlerList::new(),
                on_property: HandlerList::new(),
                invoke_clicks: Some(clicks),
                toggle_checked: None,
                text_value: None,
                text_masked: Cell::new(false),
                range_value: None,
            })
        }

        fn check_box(name: &str, checked: Rc<Cell<bool>>) -> Rc<Self> {
            Rc::new_cyclic(|this| Self {
                this: this.clone(),
                id: AccessibilityNodeId(NEXT_MOCK_ID.fetch_add(1, Ordering::Relaxed)),
                role: AccessibilityRole::CheckBox,
                name: RefCell::new((!name.is_empty()).then(|| name.to_string())),
                automation_id: RefCell::new(None),
                help_text: RefCell::new(None),
                full_description: RefCell::new(None),
                landmark: Cell::new(None),
                enabled: Cell::new(true),
                offscreen: Cell::new(false),
                control_element: Cell::new(true),
                bounds: Cell::new(Rect::default()),
                children: RefCell::new(Vec::new()),
                on_children: HandlerList::new(),
                on_property: HandlerList::new(),
                invoke_clicks: None,
                toggle_checked: Some(checked),
                text_value: None,
                text_masked: Cell::new(false),
                range_value: None,
            })
        }

        fn text_box(name: &str) -> Rc<Self> {
            Rc::new_cyclic(|this| Self {
                this: this.clone(),
                id: AccessibilityNodeId(NEXT_MOCK_ID.fetch_add(1, Ordering::Relaxed)),
                role: AccessibilityRole::Edit,
                name: RefCell::new((!name.is_empty()).then(|| name.to_string())),
                automation_id: RefCell::new(None),
                help_text: RefCell::new(None),
                full_description: RefCell::new(None),
                landmark: Cell::new(None),
                enabled: Cell::new(true),
                offscreen: Cell::new(false),
                control_element: Cell::new(true),
                bounds: Cell::new(Rect::default()),
                children: RefCell::new(Vec::new()),
                on_children: HandlerList::new(),
                on_property: HandlerList::new(),
                invoke_clicks: None,
                toggle_checked: None,
                text_value: Some(Rc::new(RefCell::new(None))),
                text_masked: Cell::new(false),
                range_value: None,
            })
        }

        fn slider(name: &str, min: f64, max: f64, small_change: f64, value: f64) -> Rc<Self> {
            Rc::new_cyclic(|this| Self {
                this: this.clone(),
                id: AccessibilityNodeId(NEXT_MOCK_ID.fetch_add(1, Ordering::Relaxed)),
                role: AccessibilityRole::Slider,
                name: RefCell::new((!name.is_empty()).then(|| name.to_string())),
                automation_id: RefCell::new(None),
                help_text: RefCell::new(None),
                full_description: RefCell::new(None),
                landmark: Cell::new(None),
                enabled: Cell::new(true),
                offscreen: Cell::new(false),
                control_element: Cell::new(true),
                bounds: Cell::new(Rect::default()),
                children: RefCell::new(Vec::new()),
                on_children: HandlerList::new(),
                on_property: HandlerList::new(),
                invoke_clicks: None,
                toggle_checked: None,
                text_value: None,
                text_masked: Cell::new(false),
                range_value: Some(Rc::new(Cell::new((min, max, small_change, value)))),
            })
        }

        fn add_child(&self, child: Rc<MockNode>) {
            self.children.borrow_mut().push(child);
            for (_, h) in self.on_children.snapshot().iter() {
                h();
            }
        }

        fn remove_child(&self, child: &Rc<MockNode>) {
            self.children.borrow_mut().retain(|c| c.id != child.id);
            for (_, h) in self.on_children.snapshot().iter() {
                h();
            }
        }

        fn raise_property(&self, prop: &'static AutomationProperty) {
            let args = AccessibilityPropertyChangedEventArgs::new(
                prop,
                AccessibilityPropertyValue::None,
                AccessibilityPropertyValue::None,
            );
            for (_, h) in self.on_property.snapshot().iter() {
                h(&args);
            }
        }

        fn set_text(&self, text: Option<&str>) {
            if let Some(slot) = &self.text_value {
                *slot.borrow_mut() = text.map(str::to_string);
                self.raise_property(ValuePatternIdentifiers::value_property());
            }
        }

        fn set_masked(&self, masked: bool) {
            self.text_masked.set(masked);
            self.raise_property(ValuePatternIdentifiers::value_property());
        }

        fn range_val(&self) -> f64 {
            self.range_value.as_ref().map_or(0.0, |c| c.get().3)
        }
    }

    struct MockInvoke(Rc<MockNode>);
    impl IInvokePattern for MockInvoke {
        fn node(&self) -> Rc<dyn IAccessibilityNode> {
            self.0.clone()
        }
        fn invoke(&self) -> Result<(), AutomationError> {
            if !self.0.enabled.get() {
                return Err(AutomationError::ElementNotEnabled(
                    ferroui_accessibility_contracts::ElementNotEnabledError::new(),
                ));
            }
            if let Some(clicks) = &self.0.invoke_clicks {
                clicks.set(clicks.get() + 1);
            }
            Ok(())
        }
    }

    struct MockToggle(Rc<MockNode>);
    impl ITogglePattern for MockToggle {
        fn node(&self) -> Rc<dyn IAccessibilityNode> {
            self.0.clone()
        }
        fn toggle_state(&self) -> ToggleState {
            if self.0.toggle_checked.as_ref().is_some_and(|c| c.get()) {
                ToggleState::On
            } else {
                ToggleState::Off
            }
        }
        fn toggle(&self) -> Result<(), AutomationError> {
            if let Some(c) = &self.0.toggle_checked {
                c.set(!c.get());
            }
            Ok(())
        }
    }

    struct MockValue(Rc<MockNode>);
    impl IValuePattern for MockValue {
        fn node(&self) -> Rc<dyn IAccessibilityNode> {
            self.0.clone()
        }
        fn is_read_only(&self) -> bool {
            false
        }
        fn value(&self) -> Option<String> {
            if self.0.text_masked.get() {
                return None;
            }
            self.0.text_value.as_ref().and_then(|s| s.borrow().clone())
        }
        fn set_value(&self, value: Option<&str>) -> Result<(), ProviderError> {
            self.0.set_text(value);
            Ok(())
        }
    }

    struct MockRange(Rc<MockNode>);
    impl IRangeValuePattern for MockRange {
        fn node(&self) -> Rc<dyn IAccessibilityNode> {
            self.0.clone()
        }
        fn is_read_only(&self) -> bool {
            false
        }
        fn minimum(&self) -> f64 {
            self.0.range_value.as_ref().map_or(0.0, |c| c.get().0)
        }
        fn maximum(&self) -> f64 {
            self.0.range_value.as_ref().map_or(0.0, |c| c.get().1)
        }
        fn value(&self) -> f64 {
            self.0.range_val()
        }
        fn large_change(&self) -> f64 {
            1.0
        }
        fn small_change(&self) -> f64 {
            self.0.range_value.as_ref().map_or(1.0, |c| c.get().2)
        }
        fn set_value(&self, value: f64) -> Result<(), AutomationError> {
            if let Some(c) = &self.0.range_value {
                let (min, max, small, _) = c.get();
                c.set((min, max, small, value.clamp(min, max)));
                self.0.raise_property(RangeValuePatternIdentifiers::value_property());
            }
            Ok(())
        }
    }

    impl IAccessibilityNode for MockNode {
        fn node_id(&self) -> AccessibilityNodeId {
            self.id
        }
        fn parent(&self) -> Option<Rc<dyn IAccessibilityNode>> {
            None
        }
        fn children(&self) -> Vec<Rc<dyn IAccessibilityNode>> {
            self.children.borrow().iter().map(|c| c.clone() as Rc<dyn IAccessibilityNode>).collect()
        }
        fn role(&self) -> AccessibilityRole {
            self.role
        }
        fn name(&self) -> Option<String> {
            self.name.borrow().clone()
        }
        fn automation_id(&self) -> Option<String> {
            self.automation_id.borrow().clone()
        }
        fn help_text(&self) -> Option<String> {
            self.help_text.borrow().clone()
        }
        fn full_description(&self) -> Option<String> {
            self.full_description.borrow().clone()
        }
        fn landmark_type(&self) -> Option<AccessibilityLandmark> {
            self.landmark.get()
        }
        fn bounding_rectangle(&self) -> Rect {
            self.bounds.get()
        }
        fn state(&self) -> AccessibilityState {
            let mut s = AccessibilityState::ELEMENT_AVAILABLE | AccessibilityState::CONTENT_ELEMENT;
            if self.enabled.get() {
                s |= AccessibilityState::ENABLED;
            }
            if self.offscreen.get() {
                s |= AccessibilityState::OFFSCREEN;
            }
            if self.control_element.get() {
                s |= AccessibilityState::CONTROL_ELEMENT;
            }
            s
        }
        fn on_children_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable> {
            let token = self.on_children.add(handler);
            let weak = self.this.clone();
            Disposable::create(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_children.remove(token);
                }
            })
        }
        fn on_property_changed(
            &self,
            handler: Rc<dyn Fn(&AccessibilityPropertyChangedEventArgs)>,
        ) -> Rc<dyn IDisposable> {
            let token = self.on_property.add(handler);
            let weak = self.this.clone();
            Disposable::create(move || {
                if let Some(this) = weak.upgrade() {
                    this.on_property.remove(token);
                }
            })
        }
        fn as_invoke(&self) -> Option<Rc<dyn IInvokePattern>> {
            self.invoke_clicks.as_ref().and_then(|_| self.this.upgrade()).map(|n| Rc::new(MockInvoke(n)) as Rc<dyn IInvokePattern>)
        }
        fn as_toggle(&self) -> Option<Rc<dyn ITogglePattern>> {
            self.toggle_checked.as_ref().and_then(|_| self.this.upgrade()).map(|n| Rc::new(MockToggle(n)) as Rc<dyn ITogglePattern>)
        }
        fn as_value(&self) -> Option<Rc<dyn IValuePattern>> {
            self.text_value.as_ref().and_then(|_| self.this.upgrade()).map(|n| Rc::new(MockValue(n)) as Rc<dyn IValuePattern>)
        }
        fn as_range_value(&self) -> Option<Rc<dyn IRangeValuePattern>> {
            self.range_value.as_ref().and_then(|_| self.this.upgrade()).map(|n| Rc::new(MockRange(n)) as Rc<dyn IRangeValuePattern>)
        }
        fn as_any(&self) -> &dyn Any {
            self
        }
    }

    fn wrapper_of_node(node: &Rc<MockNode>) -> (Rc<AutomationPeerWrapper>, Rc<TestView>) {
        let view = TestView::new();
        let wrapper = AutomationPeerWrapper::new(view.clone(), node.clone());
        (wrapper, view)
    }

    #[test]
    fn the_traits_follow_the_control_type_and_the_enabled_state() {
        assert_eq!(AccessibilityTraits::BUTTON, traits_of(AccessibilityRole::Button, true));
        assert_eq!(AccessibilityTraits::HEADER, traits_of(AccessibilityRole::Header, true));
        assert_eq!(AccessibilityTraits::LINK, traits_of(AccessibilityRole::Hyperlink, true));
        assert_eq!(AccessibilityTraits::IMAGE, traits_of(AccessibilityRole::Image, true));
        assert_eq!(AccessibilityTraits::empty(), traits_of(AccessibilityRole::Slider, true));
        assert_eq!(AccessibilityTraits::empty(), traits_of(AccessibilityRole::CheckBox, true));
        assert_eq!(AccessibilityTraits::empty(), traits_of(AccessibilityRole::Edit, true));
        assert_eq!(
            AccessibilityTraits::BUTTON | AccessibilityTraits::NOT_ENABLED,
            traits_of(AccessibilityRole::Button, false)
        );
        assert_eq!(AccessibilityTraits::NOT_ENABLED, traits_of(AccessibilityRole::Text, false));
    }

    #[test]
    fn the_container_types_are_the_ones_of_the_reference() {
        for control_type in [
            AccessibilityRole::Custom,
            AccessibilityRole::Group,
            AccessibilityRole::List,
            AccessibilityRole::ListItem,
            AccessibilityRole::Pane,
            AccessibilityRole::ScrollViewer,
            AccessibilityRole::TabItem,
            AccessibilityRole::Window,
        ] {
            assert!(is_container_type(control_type), "{control_type:?}");
        }
        // Unlike on Android, a node without a control type is no container.
        for control_type in [
            AccessibilityRole::None,
            AccessibilityRole::Button,
            AccessibilityRole::CheckBox,
            AccessibilityRole::Edit,
            AccessibilityRole::Slider,
            AccessibilityRole::Text,
            AccessibilityRole::ComboBox,
        ] {
            assert!(!is_container_type(control_type), "{control_type:?}");
        }
    }

    #[test]
    fn the_frame_is_the_rectangle_between_the_corners_on_the_screen() {
        assert_eq!(Rect::new(10.0, 20.0, 30.0, 40.0), frame_of(PixelPoint::new(10, 20), PixelPoint::new(40, 60)));
        assert_eq!(Rect::new(0.0, 0.0, 0.0, 0.0), frame_of(PixelPoint::default(), PixelPoint::default()));
    }

    #[test]
    fn a_range_value_has_at_most_two_decimals() {
        assert_eq!("0", format_range_value(0.0));
        assert_eq!("5", format_range_value(5.0));
        assert_eq!("5.5", format_range_value(5.5));
        assert_eq!("5.25", format_range_value(5.25));
        assert_eq!("0.33", format_range_value(1.0 / 3.0));
        assert_eq!("0.67", format_range_value(2.0 / 3.0));
        assert_eq!("0.13", format_range_value(0.125));
        assert_eq!("-0.13", format_range_value(-0.125));
        assert_eq!("0.38", format_range_value(0.375));
        assert_eq!("1", format_range_value(1.005));
        assert_eq!("100", format_range_value(99.999));
        assert_eq!("12.3", format_range_value(12.3));
    }

    #[test]
    fn a_scroll_is_a_page_in_the_direction() {
        use AccessibilityScrollDirection::*;
        assert_eq!((ScrollAmount::NoAmount, ScrollAmount::LargeIncrement, true), scroll_amounts(Some(Up)));
        assert_eq!((ScrollAmount::NoAmount, ScrollAmount::LargeDecrement, true), scroll_amounts(Some(Down)));
        assert_eq!((ScrollAmount::LargeIncrement, ScrollAmount::NoAmount, true), scroll_amounts(Some(Left)));
        assert_eq!((ScrollAmount::LargeDecrement, ScrollAmount::NoAmount, true), scroll_amounts(Some(Right)));
        assert_eq!((ScrollAmount::NoAmount, ScrollAmount::NoAmount, false), scroll_amounts(Some(Next)));
        assert_eq!((ScrollAmount::NoAmount, ScrollAmount::NoAmount, false), scroll_amounts(None));
        assert_eq!(Some(Up), AccessibilityScrollDirection::from_native(3));
        assert_eq!(None, AccessibilityScrollDirection::from_native(0));
    }

    #[test]
    fn the_children_are_the_children_of_the_peer_in_their_order() {
        let panel = MockNode::panel("");
        let button = MockNode::button("Press", Rc::new(Cell::new(0)));
        let text_box = MockNode::text_box("Name");
        let check_box = MockNode::check_box("Agree", Rc::new(Cell::new(false)));
        let slider = MockNode::slider("Volume", 0.0, 10.0, 1.0, 0.0);
        panel.add_child(button);
        panel.add_child(text_box.clone());
        panel.add_child(check_box.clone());
        panel.add_child(slider);

        let (wrapper, _view) = wrapper_of_node(&panel);
        assert_eq!(4, wrapper.accessibility_element_count());

        let labels: Vec<Option<String>> = (0..4)
            .map(|index| wrapper.get_accessibility_element_at(index).and_then(|child| child.accessibility_label()))
            .collect();
        assert_eq!(
            vec![
                Some("Press".to_string()),
                Some("Name".to_string()),
                Some("Agree".to_string()),
                Some("Volume".to_string())
            ],
            labels
        );

        let third = wrapper.get_accessibility_element_at(2).unwrap();
        assert_eq!(2, wrapper.get_index_of_accessibility_element(Some(&third)));
        assert_eq!(NOT_FOUND, third.get_index_of_accessibility_element(Some(&wrapper)));
        assert_eq!(NOT_FOUND, wrapper.get_index_of_accessibility_element(None));
        assert!(wrapper.get_accessibility_element_at(4).is_none());
        assert!(wrapper.get_accessibility_element_at(-1).is_none());

        let again = wrapper.get_accessibility_element_at(2).unwrap();
        assert!(Rc::ptr_eq(&third, &again));

        let second = wrapper.get_accessibility_element_at(1).unwrap();
        panel.remove_child(&text_box);
        assert_eq!(3, wrapper.accessibility_element_count());
        assert!(Rc::ptr_eq(&third, &wrapper.get_accessibility_element_at(1).unwrap()));
        assert_eq!(NOT_FOUND, wrapper.get_index_of_accessibility_element(Some(&second)));

        check_box.offscreen.set(true);
        assert_eq!(2, wrapper.accessibility_element_count());
    }

    #[test]
    fn a_landmark_is_a_landmark_container_and_the_hint_has_the_full_description() {
        let panel = MockNode::panel("Viewers");
        panel.landmark.set(Some(AccessibilityLandmark::Custom));
        let button = MockNode::button("Clear", Rc::new(Cell::new(0)));
        *button.help_text.borrow_mut() = Some("Help".to_string());
        *button.full_description.borrow_mut() = Some("Removes the saved files".to_string());
        panel.add_child(button.clone());

        let (wrapper, _view) = wrapper_of_node(&panel);
        wrapper.update_all_properties();
        assert_eq!(AccessibilityContainerType::Landmark, wrapper.accessibility_container_type());
        let (button_wrapper, _view) = wrapper_of_node(&button);
        button_wrapper.update_all_properties();
        assert_eq!(Some("Help\nRemoves the saved files".to_owned()), button_wrapper.accessibility_hint());
    }

    #[test]
    fn a_button_is_an_element_with_the_button_trait_that_activates() {
        let panel = MockNode::panel("");
        let clicks = Rc::new(Cell::new(0));
        let button = MockNode::button("Press", clicks.clone());
        panel.add_child(button.clone());

        let (wrapper, _view) = wrapper_of_node(&panel);
        assert_eq!(1, wrapper.accessibility_element_count());
        assert!(!wrapper.is_accessibility_element());
        assert_eq!(AccessibilityContainerType::None, wrapper.accessibility_container_type());
        assert!(!wrapper.accessibility_activate());

        let element = wrapper.get_accessibility_element_at(0).unwrap();
        assert!(element.is_accessibility_element());
        assert_eq!(AccessibilityContainerType::None, element.accessibility_container_type());
        assert_eq!(AccessibilityTraits::BUTTON, element.accessibility_traits());
        assert!(element.accessibility_responds_to_user_interaction());
        assert_eq!(None, element.accessibility_value());

        assert!(element.accessibility_activate());
        assert_eq!(1, clicks.get());

        button.enabled.set(false);
        wrapper.accessibility_element_count();
        assert_eq!(AccessibilityTraits::BUTTON | AccessibilityTraits::NOT_ENABLED, element.accessibility_traits());
        assert!(!element.accessibility_responds_to_user_interaction());
        assert!(!element.accessibility_activate());
        assert_eq!(1, clicks.get());
    }

    #[test]
    fn a_check_box_toggles_and_a_text_box_has_its_text_as_the_value() {
        let panel = MockNode::panel("");
        let checked = Rc::new(Cell::new(false));
        let check_box = MockNode::check_box("Agree", checked.clone());
        let text_box = MockNode::text_box("Name");
        text_box.set_text(Some("abc"));
        *text_box.help_text.borrow_mut() = Some("Your name".to_string());
        *text_box.automation_id.borrow_mut() = Some("name-box".to_string());
        panel.add_child(check_box);
        panel.add_child(text_box.clone());

        let (wrapper, _view) = wrapper_of_node(&panel);
        assert_eq!(2, wrapper.accessibility_element_count());
        let check = wrapper.get_accessibility_element_at(0).unwrap();
        let text = wrapper.get_accessibility_element_at(1).unwrap();

        assert!(!checked.get());
        assert!(check.accessibility_activate());
        assert!(checked.get());

        assert_eq!(Some("abc".to_string()), text.accessibility_value());
        assert_eq!(Some("Your name".to_string()), text.accessibility_hint());
        assert_eq!(Some("name-box".to_string()), text.accessibility_identifier());
        assert!(text.accessibility_responds_to_user_interaction());
        assert!(!text.accessibility_activate());

        text_box.set_text(Some("abcd"));
        assert_eq!(Some("abcd".to_string()), text.accessibility_value());
    }

    #[test]
    fn a_text_box_that_becomes_masked_forgets_its_cached_value() {
        let panel = MockNode::panel("");
        let text_box = MockNode::text_box("Password");
        text_box.set_text(Some("synthetic fixture"));
        panel.add_child(text_box.clone());

        let (wrapper, _view) = wrapper_of_node(&panel);
        assert_eq!(1, wrapper.accessibility_element_count());
        let element = wrapper.get_accessibility_element_at(0).unwrap();
        assert_eq!(Some("synthetic fixture".to_string()), element.accessibility_value());

        text_box.set_masked(true);
        assert_eq!(None, element.accessibility_value());
        text_box.set_text(Some("other fixture"));
        assert_eq!(None, element.accessibility_value());
    }

    #[test]
    fn a_slider_has_its_value_and_is_incremented_by_its_small_change() {
        let panel = MockNode::panel("");
        let slider = MockNode::slider("Volume", 0.0, 10.0, 0.5, 4.0);
        panel.add_child(slider.clone());

        let (wrapper, _view) = wrapper_of_node(&panel);
        assert_eq!(1, wrapper.accessibility_element_count());
        let element = wrapper.get_accessibility_element_at(0).unwrap();
        assert_eq!(Some("4".to_string()), element.accessibility_value());
        assert!(element.accessibility_responds_to_user_interaction());

        element.accessibility_increment();
        assert_eq!(4.5, slider.range_val());
        assert_eq!(Some("4.5".to_string()), element.accessibility_value());
        element.accessibility_decrement();
        element.accessibility_decrement();
        assert_eq!(3.5, slider.range_val());
        assert_eq!(Some("3.5".to_string()), element.accessibility_value());

        assert_eq!(AccessibilityTraits::empty(), element.accessibility_traits());
        element.update_all_properties();
        assert_eq!(AccessibilityTraits::ADJUSTABLE, element.accessibility_traits());
        element.update_traits();
        assert_eq!(AccessibilityTraits::empty(), element.accessibility_traits());
    }

    #[test]
    fn the_frame_of_an_element_is_its_bounds_on_the_screen() {
        let button = MockNode::button("Press", Rc::new(Cell::new(0)));
        let view = Rc::new(TestView { offset: (5.0, 7.0), scaling: 2.0, page_scrolled: Cell::new(0) });
        let wrapper = AutomationPeerWrapper::new(view.clone(), button);
        wrapper.update_all_properties();
        assert_eq!(Rect::new(10.0, 14.0, 0.0, 0.0), wrapper.accessibility_frame());
        assert_eq!(0, view.page_scrolled.get());
    }

    #[test]
    fn a_disposed_wrapper_does_not_follow_its_peer() {
        let panel = MockNode::panel("");
        let text_box = MockNode::text_box("Name");
        text_box.set_text(Some("abc"));
        panel.add_child(text_box.clone());

        let (wrapper, _view) = wrapper_of_node(&panel);
        assert_eq!(1, wrapper.accessibility_element_count());
        let text = wrapper.get_accessibility_element_at(0).unwrap();
        assert_eq!(Some("abc".to_string()), text.accessibility_value());

        wrapper.dispose();
        assert!(wrapper.get_accessibility_element_at(0).is_none());
        text_box.set_text(Some("abcd"));
        assert_eq!(Some("abc".to_string()), text.accessibility_value());
    }

    #[test]
    fn a_wrapper_converts_to_its_peer_and_its_container_type_is_set() {
        let panel = MockNode::panel("");
        let wrapper = AutomationPeerWrapper::new(TestView::new(), panel.clone());

        let converted: Rc<dyn IAccessibilityNode> = (&*wrapper).into();
        assert_eq!(converted.node_id(), panel.node_id());

        wrapper.set_accessibility_container_type(AccessibilityContainerType::SemanticGroup);
        assert_eq!(AccessibilityContainerType::SemanticGroup, wrapper.accessibility_container_type());
        wrapper.set_accessibility_container_type(AccessibilityContainerType::None);
        assert_eq!(AccessibilityContainerType::None, wrapper.accessibility_container_type());
        assert_eq!(NOT_FOUND, wrapper.get_index_of_native_view(0x1234));
    }
}
