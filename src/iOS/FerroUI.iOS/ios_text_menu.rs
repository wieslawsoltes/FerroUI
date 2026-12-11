//! The edit menu of iOS as the text menu of the platform (#1795, docs/porting/
//! native-text-services.md): a `UIEditMenuInteraction` on the FerroUI view from iOS 16, the shared
//! `UIMenuController` before. The system builds the menu from the responder chain: the view and
//! the text input responder answer `canPerformAction:withSender:` and run `cut:`, `copy:`,
//! `paste:`, `selectAll:` and `delete:` for the open request, so the items are the system's own,
//! in its language, with what it adds for a selection (Look Up, Translate, Share). FerroUI keeps
//! drawing the text, the selection and the handles.

// `UIMenuController` is the edit menu of iOS 13 to 15, which the port supports.
#![allow(deprecated)]

use crate::ferro_view::FerroView;
use ferroui_base::platform::{ITextMenuImpl, TextMenuCommand, TextMenuCommands, TextMenuRequest};
use ferroui_base::Rect;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, NSObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::NSObjectProtocol;
use objc2_ui_kit::{
    UIEditMenuConfiguration, UIEditMenuInteraction, UIEditMenuInteractionAnimating, UIEditMenuInteractionDelegate,
    UIMenuController, UIView,
};
use std::cell::{Cell, RefCell};

ferroui_base::ferro_thread_local! {
    /// The request of the open menu: what the responders answer and run.
    static CURRENT: RefCell<Option<TextMenuRequest>> = const { RefCell::new(None) };
}

/// The command of a standard edit action of UIKit.
fn command_of(action: Sel) -> Option<(TextMenuCommands, TextMenuCommand)> {
    let commands = [
        (sel!(cut:), TextMenuCommands::CUT, TextMenuCommand::Cut),
        (sel!(copy:), TextMenuCommands::COPY, TextMenuCommand::Copy),
        (sel!(paste:), TextMenuCommands::PASTE, TextMenuCommand::Paste),
        (sel!(selectAll:), TextMenuCommands::SELECT_ALL, TextMenuCommand::SelectAll),
        (sel!(delete:), TextMenuCommands::DELETE, TextMenuCommand::Delete),
    ];
    commands
        .into_iter()
        .find(|(selector, _, _)| *selector == action)
        .map(|(_, set, command)| (set, command))
}

/// What a responder answers to `canPerformAction:withSender:` while a menu is open: `Some` for a
/// standard edit action, `None` for any other (the superclass answers).
pub(crate) fn can_perform(action: Sel) -> Option<bool> {
    let (set, _) = command_of(action)?;
    CURRENT.with(|current| current.borrow().as_ref().map(|request| request.commands.contains(set)))
}

/// Runs a standard edit action on the control of the open menu. Returns whether it ran.
pub(crate) fn perform(action: Sel) -> bool {
    let Some((set, command)) = command_of(action) else {
        return false;
    };
    let invoked = CURRENT.with(|current| {
        current
            .borrow()
            .as_ref()
            .filter(|request| request.commands.contains(set))
            .map(|request| request.invoked.clone())
    });
    match invoked {
        Some(invoked) => {
            invoked(command);
            true
        }
        None => false,
    }
}

/// Whether a text menu is open (the context menu interaction of the view leaves the press to it,
/// #1859).
pub(crate) fn is_open() -> bool {
    CURRENT.with(|current| current.borrow().is_some())
}

/// The menu closed: the request goes, and its control is told.
fn closed() {
    let request = CURRENT.with(|current| current.borrow_mut().take());
    if let Some(request) = request {
        (request.closed)();
    }
}

fn cg_rect(rect: Rect) -> CGRect {
    CGRect::new(CGPoint::new(rect.x, rect.y), CGSize::new(rect.width.max(1.0), rect.height.max(1.0)))
}

#[derive(Default)]
pub(crate) struct MenuDelegateIvars {
    /// The anchor of the open menu, in points of the view.
    anchor: Cell<Option<CGRect>>,
}

define_class!(
    // SAFETY: `NSObject` may be subclassed; the class does not implement `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[name = "FerroTextMenuDelegate"]
    #[ivars = MenuDelegateIvars]
    pub(crate) struct MenuDelegate;

    unsafe impl NSObjectProtocol for MenuDelegate {}

    unsafe impl UIEditMenuInteractionDelegate for MenuDelegate {
        /// The selection, so that the menu opens above or below it.
        #[unsafe(method(editMenuInteraction:targetRectForConfiguration:))]
        fn target_rect(&self, _interaction: &UIEditMenuInteraction, _configuration: &UIEditMenuConfiguration) -> CGRect {
            self.ivars().anchor.get().unwrap_or(CGRect::new(CGPoint::new(0.0, 0.0), CGSize::new(1.0, 1.0)))
        }

        #[unsafe(method(editMenuInteraction:willDismissMenuForConfiguration:animator:))]
        fn will_dismiss(
            &self,
            _interaction: &UIEditMenuInteraction,
            _configuration: &UIEditMenuConfiguration,
            _animator: &ProtocolObject<dyn UIEditMenuInteractionAnimating>,
        ) {
            closed();
        }
    }
);

impl MenuDelegate {
    fn new(mtm: MainThreadMarker) -> Retained<Self> {
        let this = Self::alloc(mtm).set_ivars(MenuDelegateIvars::default());
        // SAFETY: `init` of `NSObject`.
        unsafe { msg_send![super(this), init] }
    }
}

/// The text menu of the platform of an iOS top level.
pub(crate) struct IosTextMenu {
    view: Weak<FerroView>,
    delegate: RefCell<Option<Retained<MenuDelegate>>>,
    interaction: RefCell<Option<Retained<UIEditMenuInteraction>>>,
}

impl IosTextMenu {
    pub(crate) fn new(view: Weak<FerroView>) -> Self {
        Self { view, delegate: RefCell::new(None), interaction: RefCell::new(None) }
    }

    /// The edit menu interaction of the view (iOS 16 and later), made with the first menu.
    fn interaction(&self, view: &FerroView, mtm: MainThreadMarker) -> Option<Retained<UIEditMenuInteraction>> {
        AnyClass::get(c"UIEditMenuInteraction")?;
        if let Some(interaction) = self.interaction.borrow().clone() {
            return Some(interaction);
        }
        let delegate = MenuDelegate::new(mtm);
        let interaction = UIEditMenuInteraction::initWithDelegate(
            UIEditMenuInteraction::alloc(mtm),
            Some(ProtocolObject::from_ref(&*delegate)),
        );
        let view: &UIView = view;
        view.addInteraction(ProtocolObject::from_ref(&*interaction));
        *self.delegate.borrow_mut() = Some(delegate);
        *self.interaction.borrow_mut() = Some(interaction.clone());
        Some(interaction)
    }

    fn set_anchor(&self, anchor: Rect) {
        if let Some(delegate) = self.delegate.borrow().as_ref() {
            delegate.ivars().anchor.set(Some(cg_rect(anchor)));
        }
    }
}

impl ITextMenuImpl for IosTextMenu {
    fn show(&self, request: TextMenuRequest) -> bool {
        let Some(view) = self.view.load() else {
            return false;
        };
        let mtm = MainThreadMarker::from(&*view);
        if request.commands.is_empty() && request.selected_text.is_none() {
            return false;
        }
        let anchor = request.anchor;
        // A new request replaces the open one: the old one is told it closed.
        closed();
        CURRENT.with(|current| *current.borrow_mut() = Some(request));
        // The system asks the responder chain for the actions: when no FerroUI responder is the
        // first responder (a read-only text box has no keyboard), the view becomes it.
        if crate::text_input_responder::current_ferro_responder().is_none() {
            // SAFETY: `becomeFirstResponder` of a live view on the main thread.
            let _: bool = unsafe { msg_send![&*view, becomeFirstResponder] };
        }
        if let Some(interaction) = self.interaction(&view, mtm) {
            self.set_anchor(anchor);
            let center = CGPoint::new(anchor.x + anchor.width / 2.0, anchor.y);
            // SAFETY: a configuration without an identifier, on the main thread.
            let configuration = unsafe { UIEditMenuConfiguration::configurationWithIdentifier_sourcePoint(None, center, mtm) };
            interaction.presentEditMenuWithConfiguration(&configuration);
        } else {
            let menu = UIMenuController::sharedMenuController(mtm);
            menu.showMenuFromView_rect(&view, cg_rect(anchor));
        }
        true
    }

    fn update_anchor(&self, anchor: Rect) {
        if CURRENT.with(|current| current.borrow().is_none()) {
            return;
        }
        if let Some(interaction) = self.interaction.borrow().clone() {
            self.set_anchor(anchor);
            interaction.updateVisibleMenuPositionAnimated(false);
        } else if let Some(view) = self.view.load() {
            let menu = UIMenuController::sharedMenuController(MainThreadMarker::from(&*view));
            menu.showMenuFromView_rect(&view, cg_rect(anchor));
        }
    }

    fn hide(&self) {
        if CURRENT.with(|current| current.borrow().is_none()) {
            return;
        }
        if let Some(interaction) = self.interaction.borrow().clone() {
            interaction.dismissMenu();
        } else if let Some(view) = self.view.load() {
            UIMenuController::sharedMenuController(MainThreadMarker::from(&*view)).hideMenu();
        }
        // The delegate is told later, or never for the menu controller.
        closed();
    }

    fn is_open(&self) -> bool {
        CURRENT.with(|current| current.borrow().is_some())
    }
}

/// `canPerformAction:withSender:` of a FerroUI responder (the view, the text input responder):
/// the open menu's answer for a standard edit action, else the superclass's.
pub(crate) fn responder_can_perform(answer_of_superclass: impl FnOnce() -> bool, action: Sel) -> bool {
    can_perform(action).unwrap_or_else(answer_of_superclass)
}
