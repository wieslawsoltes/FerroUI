//! `TextMenu`: the choice between the text menu of the platform and the menus of the framework
//! (docs/porting/native-text-services.md, #1792). Not in the original: there a text control
//! always shows its `ContextFlyout` or `SelectionFlyout`.

use crate::{Control, TopLevel};
use ferroui_base::input::ContextRequestedEventArgs;
use ferroui_base::platform::{
    IOptionalFeatureProvider, ITextMenuImpl, TextMenuCommand, TextMenuCommands, TextMenuKind, TextMenuRequest,
};
use ferroui_base::WeakRef;
use std::cell::RefCell;
use ferroui_base::{
    ferro_properties, ferro_property, ferro_static_type, AttachedProperty, FerroProperty, Rect,
    StyledPropertyOptions, Visual,
};
use std::rc::Rc;

/// Holds `TextMenu.UseSystemMenu`, the choice of the text menu of the text controls.
///
/// With `true` (the default) a text control shows the text menu of the platform where the
/// platform has one: the floating text toolbar on Android, the edit menu on iOS, the context menu
/// of a text view on macOS and of an edit control on Windows. With `false`, on a platform
/// without one, or when the platform cannot show it, the control shows its `ContextFlyout` and
/// `SelectionFlyout` as before. The value is inherited, so one setter on a window, a page or an
/// application style applies to every text control below it. A `ContextFlyout` set on the
/// control itself (not by a style) is the application's own menu and always wins.
pub struct TextMenu;

ferro_static_type!(TextMenu);

ferro_properties! { impl TextMenu {
    ferro_property!(
        /// Defines the `UseSystemMenu` attached property.
        pub fn use_system_menu_property() -> AttachedProperty<bool> {
            FerroProperty::register_attached_with::<TextMenu, Control, _>(
                "UseSystemMenu",
                StyledPropertyOptions::new(true).inherits(true),
            )
        }
    );
}}

impl TextMenu {
    /// Whether the text controls at `element` and below use the text menu of the platform.
    pub fn get_use_system_menu(element: &Control) -> bool {
        element.get_value(Self::use_system_menu_property())
    }

    /// Sets whether the text controls at `element` and below use the text menu of the platform.
    pub fn set_use_system_menu(element: &Control, value: bool) {
        element.set_value(Self::use_system_menu_property(), value);
    }

    /// The text menu of the platform for `control`, when the control is to use it: the choice
    /// says so, the control has no `ContextFlyout` of its own, and its top level has one.
    pub(crate) fn platform_menu(control: &Control) -> Option<Rc<dyn ITextMenuImpl>> {
        if !Self::get_use_system_menu(control) {
            return None;
        }
        // A menu set on the control itself, by the application.
        if control.get_local_value(Control::context_flyout_property()).flatten().is_some()
            || control.has_local_value_binding(Control::context_flyout_property().as_property())
        {
            return None;
        }
        let top_level = TopLevel::get_top_level(Some(control))?;
        let platform = top_level.platform_impl()?;
        let provider: &dyn IOptionalFeatureProvider = &*platform;
        provider.try_get::<dyn ITextMenuImpl>()
    }

    /// `rect` of `visual` in device-independent pixels of its top level.
    pub(crate) fn to_top_level(visual: &Visual, rect: Rect) -> Option<Rect> {
        let top_level = TopLevel::get_top_level(Some(visual))?;
        let transform = visual.transform_to_visual(&top_level)?;
        Some(rect.transform_to_aabb(transform))
    }

    /// States how a text control class shows the text menu of the platform for a context request
    /// (`show`, `None` when the control is not of the class) and closes a menu it keeps itself
    /// (`hide`, `false` when the control is not of the class). The class does when it is
    /// initialised, which is before a control of it can ask: `TextMenu` names no text control, so
    /// a control that asks for a context menu on behalf of every control (the context flyout of
    /// any control) does not keep the text controls in an application without them.
    pub(crate) fn register_text_control(show: ShowTextMenu, hide: Option<HideTextMenu>) {
        TEXT_CONTROLS.with(|controls| controls.borrow_mut().push(TextControl { show, hide }));
    }

    /// The text control class `index` that was initialised on this thread, if there is one.
    fn text_control(index: usize) -> Option<TextControl> {
        TEXT_CONTROLS.with(|controls| controls.borrow().get(index).copied())
    }

    /// Where the menu of a context request on `control` is shown: at the pointer, at the placement
    /// the control gave, or at `fallback` (its caret or selection) for the keyboard.
    pub(crate) fn anchor(control: &Control, e: &ContextRequestedEventArgs, fallback: Rect) -> Rect {
        match e.try_get_position(Some(control)) {
            Some(point) => Rect::new(point.x, point.y, 0.0, 0.0),
            None => e.try_get_placement_rect(control).unwrap_or(fallback),
        }
    }

    /// Shows the text menu of the platform for a context request on a text control (#1792,
    /// #1800): at the pointer, at the placement the control gave, or at its caret or selection for
    /// the keyboard; a long press is a touch request. Returns whether it is shown; the request is
    /// then handled and the control's flyout does not open.
    pub(crate) fn try_show_for_context_request(control: &Control, e: &ContextRequestedEventArgs) -> bool {
        // No text control class is initialised on this thread, so `control` is none.
        if Self::text_control(0).is_none() {
            return false;
        }
        // Nothing is read from the control (its selection, its layout) unless the platform has a
        // menu to show: reading can shape text and run application code.
        if Self::platform_menu(control).is_none() {
            return false;
        }
        let kind = if e.is_holding() { TextMenuKind::Touch } else { TextMenuKind::Context };
        // The classes are read one at a time: showing a menu may initialise another class.
        let mut index = 0;
        while let Some(text_control) = Self::text_control(index) {
            if let Some(shown) = (text_control.show)(control, e, kind) {
                return shown;
            }
            index += 1;
        }
        false
    }

    /// A context cancel on a text control: its open menu of the platform closes.
    pub(crate) fn hide_for(control: &Control) {
        let mut index = 0;
        while let Some(text_control) = Self::text_control(index) {
            if text_control.hide.is_some_and(|hide| hide(control)) {
                return;
            }
            index += 1;
        }
        let open = OPEN.with(|open| {
            let mut open = open.borrow_mut();
            let is_owner = open.as_ref().and_then(|(owner, _)| owner.upgrade()).is_some_and(|owner| std::ptr::eq(&*owner, control));
            if is_owner { open.take() } else { None }
        });
        if let Some((_, menu)) = open {
            menu.hide();
        }
    }

    /// What a read-only text control offers: Copy of its selection and Select All.
    pub(crate) fn read_only_target(
        can_copy: bool,
        selected_text: String,
        invoked: impl Fn(TextMenuCommand) + 'static,
    ) -> TextMenuTarget {
        TextMenuTarget {
            commands: TextMenuCommands::NONE
                .with(TextMenuCommands::COPY, can_copy)
                .with(TextMenuCommands::SELECT_ALL, true),
            selected_text: can_copy.then_some(selected_text),
            is_read_only: true,
            invoked: Rc::new(invoked),
        }
    }

    /// Shows the text menu of the platform for `control` with what it offers, kept as the one
    /// open menu of the thread until it closes or the control's context request is canceled.
    pub(crate) fn show(control: &Control, kind: TextMenuKind, anchor: Rect, target: TextMenuTarget) -> bool {
        let Some(menu) = Self::platform_menu(control) else {
            return false;
        };
        let Some(anchor) = Self::to_top_level(control, anchor) else {
            return false;
        };
        let owner = control.to_ref().downgrade();
        let closed = {
            let owner = owner.clone();
            Rc::new(move || {
                OPEN.with(|open| {
                    let mut open = open.borrow_mut();
                    let is_owner = open.as_ref().is_some_and(|(open_owner, _)| {
                        match (open_owner.upgrade(), owner.upgrade()) {
                            (Some(a), Some(b)) => std::ptr::eq(&*a, &*b),
                            _ => false,
                        }
                    });
                    if is_owner {
                        open.take();
                    }
                });
            }) as Rc<dyn Fn()>
        };
        let request = TextMenuRequest {
            anchor,
            kind,
            commands: target.commands,
            selected_text: target.selected_text,
            is_read_only: target.is_read_only,
            invoked: target.invoked,
            closed,
        };
        if !menu.show(request) {
            return false;
        }
        OPEN.with(|open| *open.borrow_mut() = Some((owner, menu)));
        true
    }
}

/// What a text control offers the text menu of the platform.
pub(crate) struct TextMenuTarget {
    pub(crate) commands: TextMenuCommands,
    pub(crate) selected_text: Option<String>,
    pub(crate) is_read_only: bool,
    pub(crate) invoked: Rc<dyn Fn(TextMenuCommand)>,
}

/// Shows the text menu of the platform for a context request on a control of a text control
/// class: `None` when the control is not of the class, otherwise whether the menu is shown.
pub(crate) type ShowTextMenu = fn(&Control, &ContextRequestedEventArgs, TextMenuKind) -> Option<bool>;

/// Closes the menu of the platform a control of a text control class keeps itself: `false` when
/// the control is not of the class.
pub(crate) type HideTextMenu = fn(&Control) -> bool;

/// A text control class initialised on the thread ([`TextMenu::register_text_control`]).
#[derive(Clone, Copy)]
struct TextControl {
    show: ShowTextMenu,
    hide: Option<HideTextMenu>,
}

ferroui_base::ferro_thread_local! {
    /// The text control classes initialised on the thread, in the order of their initialisation.
    static TEXT_CONTROLS: RefCell<Vec<TextControl>> = const { RefCell::new(Vec::new()) };
    /// The text control (other than a text box, which keeps its own) whose menu of the platform
    /// is open, and that menu.
    static OPEN: RefCell<Option<(WeakRef<Control>, Rc<dyn ITextMenuImpl>)>> = const { RefCell::new(None) };
}
