//! The alerts and action sheets of iOS (#1864): `UIAlertController` with
//! the `.alert` style for a text-only `ContentDialog`, and with the
//! `.actionSheet` style for `PlatformDialog::show_action_sheet`, in a
//! popover anchored at the element on the iPad.
//!
//! The buttons of an alert are the dialog's, in its order (primary,
//! secondary, close): the close button is the cancel action, the destructive
//! button (`PlatformDialog.DestructiveButton`) has the destructive style,
//! and the default button (`DefaultButton`) is the preferred action unless
//! it is the close button, as Apple's guidance keeps Cancel from being the
//! default. A disabled button is a disabled action.

use ferroui_windowing_contracts::platform::{PlatformActionSheetRequest, PlatformAlertRequest};
use ferroui_windowing_contracts::platform::{ContentDialogButton, ContentDialogResult};

/// The style of an action (`UIAlertActionStyle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[repr(isize)]
pub enum ActionStyle {
    Default = 0,
    Cancel = 1,
    Destructive = 2,
}

/// An action of an alert or an action sheet.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AlertAction<T> {
    pub title: String,
    pub style: ActionStyle,
    pub is_enabled: bool,
    /// Whether it is the preferred action, which Return chooses and the
    /// alert emphasizes.
    pub is_preferred: bool,
    /// What choosing it completes the dialog with.
    pub result: T,
}

fn text_of(text: &Option<String>) -> Option<&str> {
    text.as_deref().filter(|text| !text.is_empty())
}

/// The actions of an alert, in the order of the dialog's buttons; a button
/// without a text is left out.
pub fn alert_actions(request: &PlatformAlertRequest) -> Vec<AlertAction<ContentDialogResult>> {
    let buttons = [
        (&request.primary_button_text, ContentDialogButton::Primary, ContentDialogResult::Primary, request.is_primary_button_enabled),
        (
            &request.secondary_button_text,
            ContentDialogButton::Secondary,
            ContentDialogResult::Secondary,
            request.is_secondary_button_enabled,
        ),
        (&request.close_button_text, ContentDialogButton::Close, ContentDialogResult::None, true),
    ];
    buttons
        .into_iter()
        .filter_map(|(text, button, result, is_enabled)| {
            let title = text_of(text)?.to_string();
            let style = if button == ContentDialogButton::Close {
                ActionStyle::Cancel
            } else if request.destructive_button == button {
                ActionStyle::Destructive
            } else {
                ActionStyle::Default
            };
            let is_preferred = is_enabled && button != ContentDialogButton::Close && request.default_button == button;
            Some(AlertAction { title, style, is_enabled, is_preferred, result })
        })
        .collect()
}

/// The actions of an action sheet: its items, then the cancel item.
pub fn action_sheet_actions(request: &PlatformActionSheetRequest) -> Vec<AlertAction<Option<usize>>> {
    let mut actions: Vec<_> = request
        .items
        .iter()
        .enumerate()
        .map(|(index, item)| AlertAction {
            title: item.text.clone(),
            style: if item.is_destructive { ActionStyle::Destructive } else { ActionStyle::Default },
            is_enabled: item.is_enabled,
            is_preferred: false,
            result: Some(index),
        })
        .collect();
    if let Some(cancel) = text_of(&request.cancel_text) {
        actions.push(AlertAction {
            title: cancel.to_string(),
            style: ActionStyle::Cancel,
            is_enabled: true,
            is_preferred: false,
            result: None,
        });
    }
    actions
}

#[cfg(target_os = "ios")]
pub use uikit::IosPlatformDialog;

#[cfg(target_os = "ios")]
mod uikit {
    use super::*;
    use crate::extensions::to_cg_rect;
    use crate::ferro_view::FerroView;
    use block2::RcBlock;
    use ferroui_geometry::Rect;
    use ferroui_windowing_contracts::platform::{IPlatformDialogImpl, PlatformDialogCompletion, PlatformDialogOperation};
    use objc2::rc::{Retained, Weak};
    use objc2::MainThreadMarker;
    use objc2_foundation::NSString;
    use objc2_ui_kit::{UIAlertAction, UIAlertActionStyle, UIAlertController, UIAlertControllerStyle, UIViewController};
    use std::cell::RefCell;
    use std::ptr::NonNull;
    use std::rc::Rc;

    const _: () = {
        assert!(ActionStyle::Default as isize == UIAlertActionStyle::Default.0);
        assert!(ActionStyle::Cancel as isize == UIAlertActionStyle::Cancel.0);
        assert!(ActionStyle::Destructive as isize == UIAlertActionStyle::Destructive.0);
    };

    /// The open dialog: the controller, and what closes it without a
    /// choice.
    struct OpenDialog {
        controller: Retained<UIAlertController>,
        /// Completes the operation with no choice, unless an action did.
        cancel: Box<dyn Fn()>,
        /// Whether the operation is still waiting.
        is_open: Box<dyn Fn() -> bool>,
    }

    /// The alerts and action sheets of a view.
    pub struct IosPlatformDialog {
        view: Weak<FerroView>,
        open: RefCell<Option<OpenDialog>>,
    }

    impl IosPlatformDialog {
        /// The dialogs of `view`; nothing is created before one is shown.
        pub fn new(view: Weak<FerroView>) -> Rc<Self> {
            Rc::new(Self { view, open: RefCell::new(None) })
        }

        /// The controller to present from: the one on top of the root
        /// controller of the view's window.
        fn presenter(view: &FerroView) -> Option<Retained<UIViewController>> {
            let mut controller = view.window()?.rootViewController()?;
            while let Some(presented) = controller.presentedViewController() {
                if presented.isBeingDismissed() {
                    break;
                }
                controller = presented;
            }
            Some(controller)
        }

        /// Shows a controller of `style` with `actions`; the operation of
        /// its result, or nothing when it cannot be shown.
        fn show<T: Default + Clone + 'static>(
            &self,
            style: UIAlertControllerStyle,
            title: Option<&str>,
            message: Option<&str>,
            actions: Vec<AlertAction<T>>,
            anchor: Option<Rect>,
        ) -> Option<PlatformDialogOperation<T>> {
            let mtm = MainThreadMarker::new()?;
            if actions.is_empty() {
                return None;
            }
            // One dialog at a time: the open one closes with no choice.
            self.dismiss();
            let view = self.view.load()?;
            let presenter = Self::presenter(&view)?;

            let text = |text: Option<&str>| text.filter(|text| !text.is_empty()).map(NSString::from_str);
            let controller = UIAlertController::alertControllerWithTitle_message_preferredStyle(
                text(title).as_deref(),
                text(message).as_deref(),
                style,
                mtm,
            );
            let (operation, completion) = PlatformDialogOperation::<T>::new();
            let completion: Rc<RefCell<Option<PlatformDialogCompletion<T>>>> = Rc::new(RefCell::new(Some(completion)));
            for action in actions {
                let slot = completion.clone();
                let result = action.result.clone();
                let handler = RcBlock::new(move |_action: NonNull<UIAlertAction>| {
                    let completion = slot.borrow_mut().take();
                    if let Some(completion) = completion {
                        completion.complete(result.clone());
                    }
                });
                let ui_action = UIAlertAction::actionWithTitle_style_handler(
                    Some(&NSString::from_str(&action.title)),
                    UIAlertActionStyle(action.style as isize),
                    Some(&handler),
                    mtm,
                );
                ui_action.setEnabled(action.is_enabled);
                controller.addAction(&ui_action);
                if action.is_preferred {
                    controller.setPreferredAction(Some(&ui_action));
                }
            }
            // An action sheet is a popover at the element on the iPad.
            if let (Some(anchor), Some(popover)) = (anchor, controller.popoverPresentationController()) {
                popover.setSourceView(Some(&view));
                popover.setSourceRect(to_cg_rect(Rect::new(anchor.x, anchor.y, anchor.width.max(1.0), anchor.height.max(1.0))));
            }

            let cancel_slot = completion.clone();
            let open_slot = completion;
            *self.open.borrow_mut() = Some(OpenDialog {
                controller: controller.clone(),
                // Dropping the completion completes it with no choice.
                cancel: Box::new(move || drop(cancel_slot.borrow_mut().take())),
                is_open: Box::new(move || open_slot.borrow().is_some()),
            });
            let controller: Retained<UIViewController> = Retained::into_super(controller);
            presenter.presentViewController_animated_completion(&controller, true, None);
            Some(operation)
        }
    }

    impl IPlatformDialogImpl for IosPlatformDialog {
        fn show_alert(&self, request: PlatformAlertRequest) -> Option<PlatformDialogOperation<ContentDialogResult>> {
            let actions = alert_actions(&request);
            self.show(UIAlertControllerStyle::Alert, request.title.as_deref(), request.message.as_deref(), actions, None)
        }

        fn show_action_sheet(&self, request: PlatformActionSheetRequest) -> Option<PlatformDialogOperation<Option<usize>>> {
            let actions = action_sheet_actions(&request);
            self.show(
                UIAlertControllerStyle::ActionSheet,
                request.title.as_deref(),
                request.message.as_deref(),
                actions,
                Some(request.anchor),
            )
        }

        fn dismiss(&self) {
            let open = self.open.borrow_mut().take();
            if let Some(open) = open {
                if (open.is_open)() {
                    if open.controller.presentingViewController().is_some() {
                        open.controller.dismissViewControllerAnimated_completion(true, None);
                    }
                    (open.cancel)();
                }
            }
        }

        fn is_open(&self) -> bool {
            self.open.borrow().as_ref().is_some_and(|open| (open.is_open)())
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_windowing_contracts::platform::PlatformActionSheetItem;

    fn request() -> PlatformAlertRequest {
        PlatformAlertRequest {
            title: Some("Delete the file?".to_string()),
            message: Some("It cannot be restored.".to_string()),
            primary_button_text: Some("Delete".to_string()),
            secondary_button_text: Some("Archive".to_string()),
            close_button_text: Some("Cancel".to_string()),
            is_primary_button_enabled: true,
            is_secondary_button_enabled: true,
            default_button: ContentDialogButton::Primary,
            destructive_button: ContentDialogButton::None,
        }
    }

    #[test]
    fn the_buttons_are_actions_in_their_order_and_the_close_button_cancels() {
        let actions = alert_actions(&request());
        let titles: Vec<_> = actions.iter().map(|action| action.title.as_str()).collect();
        assert_eq!(vec!["Delete", "Archive", "Cancel"], titles);
        let results: Vec<_> = actions.iter().map(|action| action.result).collect();
        assert_eq!(vec![ContentDialogResult::Primary, ContentDialogResult::Secondary, ContentDialogResult::None], results);
        assert_eq!(ActionStyle::Cancel, actions[2].style);
        assert!(actions[0].is_preferred && !actions[1].is_preferred && !actions[2].is_preferred);
    }

    #[test]
    fn a_button_without_text_is_left_out() {
        let request = PlatformAlertRequest {
            secondary_button_text: None,
            close_button_text: Some(String::new()),
            ..request()
        };
        let titles: Vec<_> = alert_actions(&request).into_iter().map(|action| action.title).collect();
        assert_eq!(vec!["Delete"], titles);
    }

    #[test]
    fn the_destructive_button_is_destructive_and_cancel_is_never_preferred() {
        let request = PlatformAlertRequest {
            destructive_button: ContentDialogButton::Primary,
            default_button: ContentDialogButton::Close,
            ..request()
        };
        let actions = alert_actions(&request);
        assert_eq!(ActionStyle::Destructive, actions[0].style);
        assert_eq!(ActionStyle::Default, actions[1].style);
        assert!(actions.iter().all(|action| !action.is_preferred));
    }

    #[test]
    fn a_disabled_button_is_a_disabled_action_and_not_preferred() {
        let request = PlatformAlertRequest { is_primary_button_enabled: false, ..request() };
        let actions = alert_actions(&request);
        assert!(!actions[0].is_enabled && !actions[0].is_preferred);
        assert!(actions[1].is_enabled);
        // The close button is always enabled.
        assert!(actions[2].is_enabled);
    }

    #[test]
    fn an_action_sheet_lists_its_items_then_the_cancel_item() {
        let request = PlatformActionSheetRequest {
            title: None,
            message: None,
            items: vec![
                PlatformActionSheetItem::new("Share"),
                PlatformActionSheetItem { text: "Delete".to_string(), is_destructive: true, is_enabled: true },
                PlatformActionSheetItem { text: "Print".to_string(), is_destructive: false, is_enabled: false },
            ],
            cancel_text: Some("Cancel".to_string()),
            anchor: ferroui_geometry::Rect::default(),
        };
        let actions = action_sheet_actions(&request);
        let results: Vec<_> = actions.iter().map(|action| action.result).collect();
        assert_eq!(vec![Some(0), Some(1), Some(2), None], results);
        assert_eq!(ActionStyle::Destructive, actions[1].style);
        assert!(!actions[2].is_enabled);
        assert_eq!(ActionStyle::Cancel, actions[3].style);
        let without_cancel = PlatformActionSheetRequest { cancel_text: None, ..request };
        assert_eq!(3, action_sheet_actions(&without_cancel).len());
    }
}
