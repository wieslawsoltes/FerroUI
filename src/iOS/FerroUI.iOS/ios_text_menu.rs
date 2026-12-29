//! The edit menu of iOS as the text menu of the platform (#1795, docs/porting/
//! native-text-services.md): a `UIEditMenuInteraction` on the FerroUI view from iOS 16, the shared
//! `UIMenuController` before. The system builds the menu from the responder chain: the view and
//! the text input responder answer `canPerformAction:withSender:` and run `cut:`, `copy:`,
//! `paste:`, `selectAll:` and `delete:` for the open request, so the items are the system's own,
//! in its language. FerroUI keeps drawing the text, the selection and the handles.
//!
//! UIKit adds Look Up, Translate and Share only for its own text views (their actions are private
//! to UIKit), so for a selection the menu adds Look Up and Share itself (#1807): Look Up presents
//! `UIReferenceLibraryViewController`, Share `UIActivityViewController`, both with the selected
//! text, as a popover at the selection on an iPad. Their titles are UIKit's own, from its string
//! table. Translate has no public UIKit API (docs/porting/native-text-services.md, section 9).

// `UIMenuController` is the edit menu of iOS 13 to 15, which the port supports.
#![allow(deprecated)]

use crate::ferro_view::FerroView;
use block2::RcBlock;
use ferroui_windowing_contracts::platform::{ITextMenuImpl, TextMenuCommand, TextMenuCommands, TextMenuRequest};
use ferroui_geometry::Rect;
use objc2::rc::{Retained, Weak};
use objc2::runtime::{AnyClass, AnyObject, NSObject, ProtocolObject, Sel};
use objc2::{define_class, msg_send, sel, ClassType, DefinedClass, MainThreadMarker, MainThreadOnly};
use objc2_core_foundation::{CGPoint, CGRect, CGSize};
use objc2_foundation::{NSArray, NSBundle, NSObjectProtocol, NSString};
use objc2_ui_kit::{
    UIAction, UIActivityViewController, UIApplication, UIDevice, UIEditMenuConfiguration, UIEditMenuInteraction,
    UIEditMenuInteractionAnimating, UIEditMenuInteractionDelegate, UIMenu, UIMenuController, UIMenuElement,
    UIMenuIdentifier, UIMenuItem, UIMenuLookup, UIMenuShare, UIModalPresentationStyle, UIReferenceLibraryViewController,
    UIUserInterfaceIdiom, UIView, UIViewController,
};
use std::cell::{Cell, RefCell};
use std::ptr::NonNull;

ferroui_platform_core::ferro_thread_local! {
    /// The request of the open menu: what the responders answer and run.
    static CURRENT: RefCell<Option<TextMenuRequest>> = const { RefCell::new(None) };
    /// The view and the anchor of the last menu: where Look Up and Share present their sheets,
    /// which they do after the menu closed.
    static SOURCE: RefCell<Option<(Weak<FerroView>, Rect)>> = const { RefCell::new(None) };
}

/// The actions the menu adds for a selection, which UIKit adds only for its own text views.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum SystemAction {
    LookUp,
    Share,
}

impl SystemAction {
    const ALL: [Self; 2] = [Self::LookUp, Self::Share];

    /// The selector of its `UIMenuItem` on iOS 13 to 15, which the FerroUI responders implement.
    fn selector(self) -> Sel {
        match self {
            Self::LookUp => sel!(ferroLookUp:),
            Self::Share => sel!(ferroShare:),
        }
    }

    fn of(action: Sel) -> Option<Self> {
        Self::ALL.into_iter().find(|system_action| system_action.selector() == action)
    }

    /// The title UIKit gives the action in its own text views, from UIKit's string table (the
    /// bundle of `UIApplication`), so that it is in the language of UIKit's other items; the
    /// English title where the table has no entry.
    fn title(self) -> Retained<NSString> {
        let key = NSString::from_str(match self {
            Self::LookUp => "Look Up",
            Self::Share => "Share\u{2026}",
        });
        // SAFETY: `bundleForClass:` with a class of UIKit.
        let bundle = unsafe { NSBundle::bundleForClass(UIApplication::class()) };
        bundle.localizedStringForKey_value_table(&key, Some(&key), None)
    }

    /// The identifier of the menu UIKit puts the action in, to leave the action to UIKit where it
    /// offers it.
    fn menu_identifier(self) -> &'static UIMenuIdentifier {
        // SAFETY: constants of UIKit (iOS 13).
        unsafe {
            match self {
                Self::LookUp => UIMenuLookup,
                Self::Share => UIMenuShare,
            }
        }
    }
}

/// Whether the suggested actions of UIKit already have a non-empty menu with `identifier`.
fn offers(elements: &NSArray<UIMenuElement>, identifier: &UIMenuIdentifier) -> bool {
    elements.iter().any(|element| {
        element.downcast_ref::<UIMenu>().is_some_and(|menu| {
            let children = menu.children();
            (menu.identifier().isEqualToString(identifier) && !children.is_empty()) || offers(&children, identifier)
        })
    })
}

/// The view controller to present on: the top of the presentations of the view's window.
fn presenter(view: &UIView) -> Option<Retained<UIViewController>> {
    let mut controller = view.window()?.rootViewController()?;
    while let Some(presented) = controller.presentedViewController() {
        if presented.isBeingDismissed() {
            break;
        }
        controller = presented;
    }
    Some(controller)
}

/// Presents Look Up or Share for `text`, at the anchor of the last menu.
fn present(action: SystemAction, text: &str) {
    let source = SOURCE.with(|source| {
        source.borrow().as_ref().and_then(|(view, anchor)| view.load().map(|view| (view, *anchor)))
    });
    let Some((view, anchor)) = source else {
        return;
    };
    let Some(presenter) = presenter(&view) else {
        return;
    };
    let mtm = MainThreadMarker::from(&*view);
    let term = NSString::from_str(text);
    let controller: Retained<UIViewController> = match action {
        SystemAction::LookUp => {
            let controller = UIReferenceLibraryViewController::initWithTerm(UIReferenceLibraryViewController::alloc(mtm), &term);
            // A popover at the selection on an iPad, as UIKit shows it; a sheet on a phone.
            if UIDevice::currentDevice(mtm).userInterfaceIdiom() == UIUserInterfaceIdiom::Pad {
                controller.setModalPresentationStyle(UIModalPresentationStyle::Popover);
            }
            Retained::into_super(controller)
        }
        SystemAction::Share => {
            let items: Retained<NSArray<AnyObject>> = NSArray::from_retained_slice(&[Retained::into_super(Retained::into_super(term))]);
            // SAFETY: the activity items are objects (a string), no application activities.
            let controller = unsafe {
                UIActivityViewController::initWithActivityItems_applicationActivities(UIActivityViewController::alloc(mtm), &items, None)
            };
            Retained::into_super(controller)
        }
    };
    // An iPad presents both as a popover, which needs its source (a phone has no popover).
    if let Some(popover) = controller.popoverPresentationController() {
        let source_view: &UIView = &view;
        popover.setSourceView(Some(source_view));
        popover.setSourceRect(cg_rect(anchor));
    }
    presenter.presentViewController_animated_completion(&controller, true, None);
}

/// The menu element of `action` for `text` (iOS 16 and later).
fn menu_action(action: SystemAction, text: String, mtm: MainThreadMarker) -> Retained<UIMenuElement> {
    let handler = RcBlock::new(move |_action: NonNull<UIAction>| present(action, &text));
    // SAFETY: the handler is a valid block taking the action, which UIKit copies; no image, no
    // identifier.
    let element = unsafe {
        UIAction::actionWithTitle_image_identifier_handler(&action.title(), None, None, RcBlock::as_ptr(&handler), mtm)
    };
    Retained::into_super(element)
}

/// The `UIMenuItem`s of the actions (iOS 13 to 15); the responders show them for a selection.
fn menu_items(mtm: MainThreadMarker) -> Retained<NSArray<UIMenuItem>> {
    let items: Vec<Retained<UIMenuItem>> = SystemAction::ALL
        .into_iter()
        // SAFETY: a selector the FerroUI responders implement.
        .map(|action| unsafe { UIMenuItem::initWithTitle_action(UIMenuItem::alloc(mtm), &action.title(), action.selector()) })
        .collect();
    NSArray::from_retained_slice(&items)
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
/// standard edit action and for Look Up and Share, `None` for any other (the superclass answers).
pub(crate) fn can_perform(action: Sel) -> Option<bool> {
    if SystemAction::of(action).is_some() {
        return CURRENT.with(|current| current.borrow().as_ref().map(|request| request.selected_text.is_some()));
    }
    let (set, _) = command_of(action)?;
    CURRENT.with(|current| current.borrow().as_ref().map(|request| request.commands.contains(set)))
}

/// Runs a standard edit action on the control of the open menu, or Look Up or Share on its
/// selection. Returns whether it ran.
pub(crate) fn perform(action: Sel) -> bool {
    if let Some(system_action) = SystemAction::of(action) {
        let text = CURRENT.with(|current| current.borrow().as_ref().and_then(|request| request.selected_text.clone()));
        return match text {
            Some(text) => {
                present(system_action, &text);
                true
            }
            None => false,
        };
    }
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
        /// The system's suggested actions, with Look Up and Share for a selection where UIKit does
        /// not offer them; `None` (the system's menu) without a selection, as before.
        #[unsafe(method_id(editMenuInteraction:menuForConfiguration:suggestedActions:))]
        fn menu(
            &self,
            _interaction: &UIEditMenuInteraction,
            _configuration: &UIEditMenuConfiguration,
            suggested_actions: &NSArray<UIMenuElement>,
        ) -> Option<Retained<UIMenu>> {
            let text = CURRENT.with(|current| current.borrow().as_ref().and_then(|request| request.selected_text.clone()));
            text.map(|text| {
                let mtm = self.mtm();
                let mut children = suggested_actions.to_vec();
                for action in SystemAction::ALL {
                    if !offers(suggested_actions, action.menu_identifier()) {
                        children.push(menu_action(action, text.clone(), mtm));
                    }
                }
                UIMenu::menuWithChildren(&NSArray::from_retained_slice(&children), mtm)
            })
        }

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
        SOURCE.with(|source| *source.borrow_mut() = Some((self.view.clone(), anchor)));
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
            // Look Up and Share as custom items; the responders show them for a selection.
            menu.setMenuItems(Some(&menu_items(mtm)));
            menu.showMenuFromView_rect(&view, cg_rect(anchor));
        }
        true
    }

    fn update_anchor(&self, anchor: Rect) {
        if CURRENT.with(|current| current.borrow().is_none()) {
            return;
        }
        SOURCE.with(|source| {
            if let Some((_, source_anchor)) = source.borrow_mut().as_mut() {
                *source_anchor = anchor;
            }
        });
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
