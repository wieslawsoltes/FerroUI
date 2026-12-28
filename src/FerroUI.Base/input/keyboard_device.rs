use super::raw::{IRawInputEventArgs, RawKeyEventArgs, RawKeyEventType, RawTextInputEventArgs};
use super::text_input::TextInputMethodManager;
use super::{
    FocusChangedEventArgs, FocusChangingEventArgs, IFocusManager, IInputDevice, IInputManager, IInputRoot, IKeyboardDevice, InputElement,
    KeyEventArgs, KeyModifiers, NavigationMethod, TextInputEventArgs,
};
use crate::reactive::{Disposable, Subscription};
use crate::utilities::HandlerList;
use crate::{FerroLocator, LocatorExtensions, Ref};
use std::any::Any;
use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use smallvec::SmallVec;

#[cfg(test)]
crate::ferro_thread_local! {
    /// How many elements had their children looked through for the one that has the focus within.
    pub(crate) static LOOKED_THROUGH: Cell<usize> = const { Cell::new(0) };
}

/// Represents the keyboard: turns raw key and text input into routed
/// events on the focused element, and is the source of truth about which
/// element has keyboard focus.
pub struct KeyboardDevice {
    this: Weak<KeyboardDevice>,
    focused_element: RefCell<Option<Ref<InputElement>>>,
    focused_root: RefCell<Option<Rc<dyn IInputRoot>>>,
    text_input_manager: Rc<TextInputMethodManager>,
    property_changed: HandlerList<dyn Fn(&str)>,
    /// Advanced by every accepted focus change, so that an enclosing change whose
    /// events are still being raised stops (DEVIATIONS.md, Input).
    focus_generation: Cell<u64>,
}

impl KeyboardDevice {
    /// Creates a keyboard device.
    pub fn new() -> Rc<KeyboardDevice> {
        Rc::new_cyclic(|this| KeyboardDevice {
            this: this.clone(),
            focused_element: RefCell::new(None),
            focused_root: RefCell::new(None),
            text_input_manager: TextInputMethodManager::new(),
            property_changed: HandlerList::new(),
            focus_generation: Cell::new(0),
        })
    }

    /// The keyboard device registered with the locator (as
    /// `dyn IKeyboardDevice`), if it is a [`KeyboardDevice`].
    pub fn instance() -> Option<Rc<KeyboardDevice>> {
        FerroLocator::current()
            .get_service::<dyn IKeyboardDevice>()
            .and_then(|device| device.as_any().downcast_ref::<KeyboardDevice>().and_then(|d| d.this.upgrade()))
    }

    /// The input manager registered with the locator.
    pub fn input_manager(&self) -> Option<Rc<dyn IInputManager>> {
        FerroLocator::current().get_service::<dyn IInputManager>()
    }

    /// The focus manager registered with the locator.
    pub fn focus_manager(&self) -> Option<Rc<dyn IFocusManager>> {
        FerroLocator::current().get_service::<dyn IFocusManager>()
    }

    /// Raised with the name of a property of the device that changed
    /// (`"FocusedElement"`). Dropping the returned guard removes the
    /// handler; [`Subscription::detach`] keeps it for the life of the
    /// device.
    pub fn property_changed(&self, handler: impl Fn(&str) + 'static) -> Subscription {
        let token = self.property_changed.add(Rc::new(handler));
        let weak = self.this.clone();
        Subscription::new(Disposable::create(move || {
            if let Some(this) = weak.upgrade() {
                this.property_changed.remove(token);
            }
        }))
    }

    /// The element that has keyboard focus.
    pub fn focused_element(&self) -> Option<Ref<InputElement>> {
        self.focused_element.borrow().clone()
    }

    fn visual_parent_element(element: &InputElement) -> Option<Ref<InputElement>> {
        element.visual_parent().and_then(|parent| parent.downcast::<InputElement>().ok())
    }

    fn clear_focus_within_ancestors(element: Option<Ref<InputElement>>) {
        let mut el = element;

        while let Some(current) = el {
            current.set_is_keyboard_focus_within(false);
            // A parent that is not an input element ends the walk.
            el = Self::visual_parent_element(&current);
        }
    }

    fn clear_focus_within(element: &InputElement, clear_root: bool) {
        #[cfg(test)]
        LOOKED_THROUGH.set(LOOKED_THROUGH.get() + 1);
        if let Some(children) = element.visual_children_snapshot() {
            for visual in children.iter() {
                if let Some(el) = visual.downcast_ref::<InputElement>() {
                    if el.is_keyboard_focus_within() {
                        Self::clear_focus_within(el, true);
                        break;
                    }
                }
            }
        }

        if clear_root {
            element.set_is_keyboard_focus_within(false);
        }
    }

    /// Clears the flag of `element`, which had the focus, and of what it is in up to `branch`, the innermost first: the elements
    /// [`clear_focus_within`](Self::clear_focus_within) looks for among all the children on the way down. `false`, and nothing
    /// cleared, where the way up does not lead there: the element was moved or taken out since.
    fn clear_focus_within_below(branch: &Ref<InputElement>, element: &Ref<InputElement>) -> bool {
        let mut path = SmallVec::<[Ref<InputElement>; 16]>::new();
        let mut el = Some(element.clone());

        while let Some(current) = el.filter(|current| current.is_keyboard_focus_within()) {
            if current == *branch {
                path.iter().for_each(|element| element.set_is_keyboard_focus_within(false));
                // Whether something in the branch still has the flag is not known where it had the focus itself.
                return !path.is_empty();
            }
            el = Self::visual_parent_element(&current);
            path.push(current);
        }

        false
    }

    fn set_is_focus_within(old_element: Option<&Ref<InputElement>>, new_element: Option<&Ref<InputElement>>) {
        if new_element.is_none() && old_element.is_some() {
            Self::clear_focus_within_ancestors(old_element.cloned());
            return;
        }

        let mut branch: Option<Ref<InputElement>> = None;
        let mut el = new_element.cloned();

        while let Some(current) = el {
            if current.is_keyboard_focus_within() {
                branch = Some(current);
                break;
            }
            el = Self::visual_parent_element(&current);
        }

        if let (Some(old_element), Some(branch)) = (old_element, &branch) {
            if !Self::clear_focus_within_below(branch, old_element) {
                Self::clear_focus_within(branch, false);
            }
        }

        el = new_element.cloned();

        while let Some(current) = el {
            if Some(&current) == branch.as_ref() {
                break;
            }
            current.set_is_keyboard_focus_within(true);
            el = Self::visual_parent_element(&current);
        }
    }

    /// Moves keyboard focus to an element (or clears it); the change can be
    /// cancelled or redirected by `LosingFocus`/`GettingFocus` handlers.
    pub fn set_focused_element(
        &self,
        element: Option<&Ref<InputElement>>,
        method: NavigationMethod,
        key_modifiers: KeyModifiers,
    ) {
        self.set_focused_element_with(element, method, key_modifiers, true);
    }

    /// Moves keyboard focus to an element (or clears it).
    ///
    /// `is_focus_change_cancellable` tells whether `LosingFocus` and
    /// `GettingFocus` handlers may cancel or redirect the change.
    pub fn set_focused_element_with(
        &self,
        element: Option<&Ref<InputElement>>,
        method: NavigationMethod,
        key_modifiers: KeyModifiers,
        is_focus_change_cancellable: bool,
    ) {
        if method == NavigationMethod::Pointer && element.is_some_and(|e| !e.allow_focus_on_interaction()) {
            return;
        }
        let focused_element = self.focused_element();

        if element == focused_element.as_ref() {
            if let Some(el) = element {
                match method {
                    NavigationMethod::Pointer => {
                        el.clear_focus_visible();
                    }
                    NavigationMethod::Tab | NavigationMethod::Directional => {
                        if el.set_focus_visible() {
                            let mut got_focus = FocusChangedEventArgs::new(InputElement::got_focus_event());
                            got_focus.old_focused_element = focused_element.clone();
                            got_focus.new_focused_element = Some(el.clone());
                            got_focus.navigation_method = method;
                            got_focus.key_modifiers = key_modifiers;
                            el.raise_event(&got_focus);
                        }
                    }
                    NavigationMethod::Unspecified => {}
                }
            }
            return;
        }
        let initial_generation = self.focus_generation.get();

        let mut element = element.cloned();
        let interactive = focused_element.clone();
        let mut change_focus = true;

        let mut losing_focus = FocusChangingEventArgs::new(InputElement::losing_focus_event());
        losing_focus.old_focused_element = focused_element.clone();
        losing_focus.set_new_focused_element(element.clone());
        losing_focus.navigation_method = method;
        losing_focus.key_modifiers = key_modifiers;
        losing_focus.can_cancel_or_redirect_focus = is_focus_change_cancellable;

        if let Some(interactive) = &interactive {
            interactive.raise_event(&losing_focus);
        }
        if self.focus_generation.get() != initial_generation {
            return;
        }

        if losing_focus.canceled() {
            change_focus = false;
        }

        if change_focus {
            if let Some(new_focus) = losing_focus.new_focused_element() {
                let mut getting_focus =
                    FocusChangingEventArgs::new(InputElement::getting_focus_event());
                getting_focus.old_focused_element = focused_element.clone();
                getting_focus.set_new_focused_element(Some(new_focus.clone()));
                getting_focus.navigation_method = method;
                getting_focus.key_modifiers = key_modifiers;
                getting_focus.can_cancel_or_redirect_focus = is_focus_change_cancellable;

                new_focus.raise_event(&getting_focus);
                if self.focus_generation.get() != initial_generation {
                    return;
                }

                if getting_focus.canceled() {
                    change_focus = false;
                }

                element = getting_focus.new_focused_element();
            }
        }

        if !change_focus || (method == NavigationMethod::Pointer && element.as_ref().is_some_and(|e| !e.allow_focus_on_interaction())) {
            return;
        }

        // Only an accepted focus change supersedes an enclosing request. A
        // canceled nested request leaves the outer transition intact, while
        // a committed round trip still invalidates its old event sequence
        // (DEVIATIONS.md, Input).
        let generation = initial_generation.wrapping_add(1);
        self.focus_generation.set(generation);

        let old_element = self.focused_element();
        let focused_root = self.focused_root.borrow().clone();
        let new_root = element.as_ref().and_then(|e| e.get_input_root());
        if self.focus_generation.get() != generation {
            return;
        }

        // Clear keyboard focus from the currently focused element.
        if let (Some(old), Some(focused_root)) = (&old_element, &focused_root) {
            let same_root = new_root
                .as_ref()
                .is_some_and(|r| std::ptr::addr_eq(Rc::as_ptr(r), Rc::as_ptr(focused_root)));

            if !old.is_attached_to_visual_tree() || !same_root {
                Self::clear_focus_within(&focused_root.root_element(), true);
            }
        }
        if self.focus_generation.get() != generation {
            return;
        }

        Self::set_is_focus_within(old_element.as_ref(), element.as_ref());
        if let Some(old) = &old_element {
            if let Some(engaged) = super::navigation::XYFocus::find_engaged_control(old) {
                let stayed_inside = element
                    .as_ref()
                    .is_some_and(|new_el| engaged.ptr_eq(new_el) || engaged.is_visual_ancestor_of(new_el));
                if !stayed_inside {
                    super::navigation::XYFocus::set_is_focus_engaged(&engaged, false);
                }
            }
        }
        if self.focus_generation.get() != generation {
            return;
        }
        drop(self.focused_element.replace(element.clone()));
        drop(self.focused_root.replace(new_root));

        let current =
            || self.focus_generation.get() == generation && self.focused_element() == element;
        if !current() {
            return;
        }

        if let Some(interactive) = &interactive {
            let mut lost_focus = FocusChangedEventArgs::new(InputElement::lost_focus_event());
            lost_focus.old_focused_element = old_element.clone();
            lost_focus.new_focused_element = element.clone();
            lost_focus.navigation_method = method;
            lost_focus.key_modifiers = key_modifiers;
            interactive.raise_event(&lost_focus);
        }
        if !current() {
            return;
        }

        if let Some(new_element) = &element {
            let mut got_focus = FocusChangedEventArgs::new(InputElement::got_focus_event());
            got_focus.old_focused_element = old_element.clone();
            got_focus.new_focused_element = element.clone();
            got_focus.navigation_method = method;
            got_focus.key_modifiers = key_modifiers;
            new_element.raise_event(&got_focus);
        }
        if !current() {
            return;
        }

        // The element that has focus now (DEVIATIONS.md, Input: a nested focus change
        // supersedes this one).
        self.text_input_manager
            .set_focused_element(self.focused_element());
        if !current() {
            return;
        }
        self.raise_property_changed("FocusedElement");
    }

    fn raise_property_changed(&self, property_name: &str) {
        if self.property_changed.is_empty() {
            return;
        }
        for (_, handler) in self.property_changed.snapshot().iter() {
            handler(property_name);
        }
    }
}

impl IInputDevice for KeyboardDevice {
    fn process_raw_event(&self, e: &dyn IRawInputEventArgs) {
        if e.handled() {
            return;
        }

        let element = self.focused_element().unwrap_or_else(|| e.root().focus_root());

        if let Some(key_input) = e.downcast_ref::<RawKeyEventArgs>() {
            let routed_event = match key_input.type_() {
                RawKeyEventType::KeyDown => InputElement::key_down_event(),
                RawKeyEventType::KeyUp => InputElement::key_up_event(),
            };

            let mut ev = KeyEventArgs::new().with_platform_input_event_cookie(key_input.platform_input_event_cookie().cloned());
            ev.set_routed_event(Some(routed_event));
            ev.key = key_input.key();
            ev.key_modifiers = key_input.modifiers().to_key_modifiers();
            ev.physical_key = key_input.physical_key();
            ev.key_symbol = key_input.key_symbol();
            ev.key_device_type = key_input.key_device_type();
            ev.key_text = key_input.key_text();
            ev.alternate_key_text = key_input.alternate_key_text();
            ev.consumed_modifiers = key_input.consumed_modifiers().map(|m| m.to_key_modifiers());
            ev.platform_key_info = key_input.platform_key_info();
            ev.set_source(&element);

            if key_input.type_() == RawKeyEventType::KeyDown {
                #[cfg(feature = "language-binding")]
                crate::language_binding::run_key_bindings(&element, &ev);

                let mut current_handler: Option<Ref<crate::Visual>> = Some(element.clone().upcast());

                while let Some(current) = current_handler {
                    if ev.handled() {
                        break;
                    }

                    if let Some(bindings) = current.downcast_ref::<InputElement>().and_then(InputElement::existing_key_bindings) {
                        // Work on a copy of the key bindings if there's a
                        // binding which matches the event: handling a
                        // binding may change the list (e.g. when a new view
                        // is loaded which adds its own key bindings).
                        let bindings_copy = {
                            let bindings = bindings.snapshot();
                            if bindings.iter().any(|b| b.gesture().is_some_and(|g| g.matches(Some(&ev)))) {
                                Some(bindings)
                            } else {
                                None
                            }
                        };

                        if let Some(bindings_copy) = bindings_copy {
                            for binding in bindings_copy.iter() {
                                if ev.handled() {
                                    break;
                                }
                                binding.try_handle(&ev);
                            }
                        }
                    }

                    current_handler = current.visual_parent();
                }
            }

            element.raise_event(&ev);
            e.set_handled(ev.handled());
        }

        if let Some(text) = e.downcast_ref::<RawTextInputEventArgs>() {
            // A commit of the exact-edit connection goes to the owner it was made
            // for, not to whatever has focus now; a stale commit is dropped. Text
            // without a commit (every legacy client) goes to the focused element.
            let target = if let Some(commit) = text.input_method_commit() {
                if !commit.is_current() {
                    commit.complete(Err(super::text_input::TextInputMethodError::StateChanged));
                    e.set_handled(true);
                    return;
                }
                let Some(owner) = commit.owner() else {
                    e.set_handled(true);
                    return;
                };
                owner
            } else {
                element.clone()
            };
            let mut ev = TextInputEventArgs::new();
            ev.text = Some(text.text().to_string());
            ev.input_method_commit = text.input_method_commit().cloned();
            ev.from_input_method = text.is_from_input_method();
            ev.set_source(&target);
            ev.set_routed_event(Some(InputElement::text_input_event()));

            target.raise_event(&ev);
            e.set_handled(ev.handled());
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl IKeyboardDevice for KeyboardDevice {}
