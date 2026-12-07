//! `TextMenu`: the choice between the text menu of the platform and the menus of the framework
//! (docs/porting/native-text-services.md, #1792). Not in the original: there a text control
//! always shows its `ContextFlyout` or `SelectionFlyout`.

use crate::{Control, RichEditBox, RichTextBlock, SelectableTextBlock, TextBox, TopLevel};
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

    /// Shows the text menu of the platform for a context request on a text control (#1792,
    /// #1800): at the pointer, at the placement the control gave, or at its caret or selection for
    /// the keyboard; a long press is a touch request. Returns whether it is shown; the request is
    /// then handled and the control's flyout does not open.
    pub(crate) fn try_show_for_context_request(control: &Control, e: &ContextRequestedEventArgs) -> bool {
        // Nothing is read from the control (its selection, its layout) unless the platform has a
        // menu to show: reading can shape text and run application code.
        if Self::platform_menu(control).is_none() {
            return false;
        }
        let kind = if e.is_holding() { TextMenuKind::Touch } else { TextMenuKind::Context };
        let anchor = |fallback: Rect| match e.try_get_position(Some(control)) {
            Some(point) => Rect::new(point.x, point.y, 0.0, 0.0),
            None => e.try_get_placement_rect(control).unwrap_or(fallback),
        };
        if let Some(text_box) = control.downcast_ref::<TextBox>() {
            return text_box.try_show_system_text_menu(kind, anchor(text_box.caret_rect()));
        }
        let whole = Rect::from_size(control.bounds().size());
        let target = if let Some(block) = control.downcast_ref::<SelectableTextBlock>() {
            Self::read_only_target(block.can_copy(), block.selected_text(), {
                let weak = block.to_ref().downgrade();
                move |command| {
                    let Some(block) = weak.upgrade() else { return };
                    match command {
                        TextMenuCommand::Copy => block.copy(),
                        TextMenuCommand::SelectAll => block.select_all(),
                        _ => {}
                    }
                }
            })
        } else if let Some(block) = control.downcast_ref::<RichTextBlock>() {
            Self::read_only_target(block.can_copy(), block.selected_text(), {
                let weak = block.to_ref().downgrade();
                move |command| {
                    let Some(block) = weak.upgrade() else { return };
                    match command {
                        TextMenuCommand::Copy => block.copy(),
                        TextMenuCommand::SelectAll => block.select_all(),
                        _ => {}
                    }
                }
            })
        } else if let Some(editor) = control.downcast_ref::<RichEditBox>() {
            let has_selection = editor.can_copy();
            let commands = TextMenuCommands::NONE
                .with(TextMenuCommands::CUT, editor.can_cut())
                .with(TextMenuCommands::COPY, editor.can_copy())
                .with(TextMenuCommands::PASTE, editor.can_paste())
                .with(TextMenuCommands::SELECT_ALL, !editor.text().is_empty())
                .with(TextMenuCommands::UNDO, editor.can_undo())
                .with(TextMenuCommands::REDO, editor.can_redo());
            let weak = editor.to_ref().downgrade();
            Target {
                commands,
                selected_text: has_selection.then(|| editor.selected_text()),
                is_read_only: editor.is_read_only(),
                invoked: Rc::new(move |command| {
                    let Some(editor) = weak.upgrade() else { return };
                    match command {
                        TextMenuCommand::Cut => editor.cut(),
                        TextMenuCommand::Copy => editor.copy(),
                        TextMenuCommand::Paste => editor.paste(),
                        TextMenuCommand::SelectAll => editor.select_all(),
                        TextMenuCommand::Undo => {
                            let _ = editor.undo();
                        }
                        TextMenuCommand::Redo => {
                            let _ = editor.redo();
                        }
                        TextMenuCommand::Replace(text) if !editor.is_read_only() => {
                            let _ = editor.insert_text(&text);
                        }
                        _ => {}
                    }
                }),
            }
        } else {
            return false;
        };
        Self::show(control, kind, anchor(whole), target)
    }

    /// Shows the text menu of the platform for `target`, a text control of another crate (#1812),
    /// at `anchor` (in the coordinates of `control`) or, without one, at its selection or caret.
    /// `control` is the control the choice applies to: its `TextMenu.UseSystemMenu`, its own
    /// `ContextFlyout` and its top level. Returns whether the menu is shown; otherwise the caller
    /// shows its own menu.
    pub fn try_show_for_target(
        control: &Control,
        target: &dyn ITextMenuTarget,
        kind: TextMenuKind,
        anchor: Option<Rect>,
    ) -> bool {
        // Nothing is read from the target unless the platform has a menu to show.
        if Self::platform_menu(control).is_none() {
            return false;
        }
        let anchor = anchor.unwrap_or_else(|| target.text_menu_anchor());
        Self::show(control, kind, anchor, Target::of(target))
    }

    /// Shows the text menu of the platform for a context request on `target` (#1812): at the
    /// pointer, at the placement the request gives, or at its selection or caret for the
    /// keyboard; a long press is a touch request. Returns whether it is shown; the caller then
    /// marks the request handled.
    pub fn try_show_for_target_context_request(
        control: &Control,
        target: &dyn ITextMenuTarget,
        e: &ContextRequestedEventArgs,
    ) -> bool {
        if Self::platform_menu(control).is_none() {
            return false;
        }
        let kind = if e.is_holding() { TextMenuKind::Touch } else { TextMenuKind::Context };
        let anchor = match e.try_get_position(Some(control)) {
            Some(point) => Rect::new(point.x, point.y, 0.0, 0.0),
            None => e.try_get_placement_rect(control).unwrap_or_else(|| target.text_menu_anchor()),
        };
        Self::show(control, kind, anchor, Target::of(target))
    }

    /// Whether the text menu of the platform is open for `control` (other than a text box).
    pub fn is_open_for(control: &Control) -> bool {
        OPEN.with(|open| {
            open.borrow().as_ref().is_some_and(|(owner, menu)| {
                owner.upgrade().is_some_and(|owner| std::ptr::eq(&*owner, control)) && menu.is_open()
            })
        })
    }

    /// Moves the open text menu of the platform of `control` to `anchor`, in the coordinates of
    /// `control` (the selection moved or was scrolled).
    pub fn update_anchor_for(control: &Control, anchor: Rect) {
        let menu = OPEN.with(|open| {
            open.borrow().as_ref().and_then(|(owner, menu)| {
                owner.upgrade().is_some_and(|owner| std::ptr::eq(&*owner, control)).then(|| menu.clone())
            })
        });
        if let (Some(menu), Some(anchor)) = (menu, Self::to_top_level(control, anchor)) {
            menu.update_anchor(anchor);
        }
    }

    /// A context cancel on a text control: its open menu of the platform closes.
    pub fn hide_for(control: &Control) {
        if let Some(text_box) = control.downcast_ref::<TextBox>() {
            text_box.hide_system_text_menu();
            return;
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

    fn read_only_target(can_copy: bool, selected_text: String, invoked: impl Fn(TextMenuCommand) + 'static) -> Target {
        Target {
            commands: TextMenuCommands::NONE
                .with(TextMenuCommands::COPY, can_copy)
                .with(TextMenuCommands::SELECT_ALL, true),
            selected_text: can_copy.then_some(selected_text),
            is_read_only: true,
            invoked: Rc::new(invoked),
        }
    }

    fn show(control: &Control, kind: TextMenuKind, anchor: Rect, target: Target) -> bool {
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

/// A text control of another crate that offers the text menu of the platform (the code editor,
/// #1812), through [`TextMenu::try_show_for_target`] and
/// [`TextMenu::try_show_for_target_context_request`]. It is asked only when the platform has a
/// menu to show.
pub trait ITextMenuTarget {
    /// The commands it can run now.
    fn text_menu_commands(&self) -> TextMenuCommands;
    /// The selected text, for the actions of the platform on it; `None` without a selection.
    fn text_menu_selected_text(&self) -> Option<String>;
    fn text_menu_is_read_only(&self) -> bool;
    /// The selection, or the caret without one, in the coordinates of the control the menu is
    /// shown for.
    fn text_menu_anchor(&self) -> Rect;
    /// Runs the commands of the menu, on the UI thread, while the menu is open or later: it holds
    /// the control weakly.
    fn text_menu_invoker(&self) -> Rc<dyn Fn(TextMenuCommand)>;
}

/// What a text control offers the text menu of the platform.
struct Target {
    commands: TextMenuCommands,
    selected_text: Option<String>,
    is_read_only: bool,
    invoked: Rc<dyn Fn(TextMenuCommand)>,
}

impl Target {
    fn of(target: &dyn ITextMenuTarget) -> Self {
        Self {
            commands: target.text_menu_commands(),
            selected_text: target.text_menu_selected_text(),
            is_read_only: target.text_menu_is_read_only(),
            invoked: target.text_menu_invoker(),
        }
    }
}

ferroui_base::ferro_thread_local! {
    /// The text control (other than a text box, which keeps its own) whose menu of the platform
    /// is open, and that menu.
    static OPEN: RefCell<Option<(WeakRef<Control>, Rc<dyn ITextMenuImpl>)>> = const { RefCell::new(None) };
}
