//! Shows a managed print dialog: in a window owned by the top level, or, for a top level that
//! has no windows (mobile, the browser), in a popup over its content, as the managed file chooser
//! is shown.

use crate::managed_print_dialog::ManagedPrintDialog;
use crate::print_settings::PrintSettings;
use ferroui_base::layout::Layoutable;
use ferroui_base::Ref;
use ferroui_controls::primitives::Popup;
use ferroui_controls::{Control, Panel, PlacementMode, TopLevel, Window, WindowBase};
use ferroui_system::task::oneshot;
use std::cell::RefCell;
use std::io;
use std::rc::Rc;

/// The sender of the result, shared by the callbacks that may complete it.
type Completion = Rc<RefCell<Option<oneshot::Sender<()>>>>;

fn complete(completion: &Completion) {
    if let Some(sender) = completion.borrow_mut().take() {
        let _ = sender.send(());
    }
}

/// Shows `dialog` for `parent` and waits until it completes or is closed: the settings, or
/// `None` when it was canceled or closed.
pub(crate) async fn show_print_dialog(
    parent: Option<Ref<TopLevel>>,
    dialog: Ref<ManagedPrintDialog>,
) -> io::Result<Option<PrintSettings>> {
    let (sender, closed) = oneshot::channel::<()>();
    let completion: Completion = Rc::new(RefCell::new(Some(sender)));
    let windowed = parent.as_ref().is_none_or(|parent| parent.is::<Window>());

    if windowed {
        let window = Window::new();
        window.set_title(Some(dialog.title()));
        window.set_width(960.0);
        window.set_height(680.0);
        window.set_content(Some(Control::boxed(&dialog)));
        {
            let completion = completion.clone();
            window.closed(move || complete(&completion)).detach();
        }
        let weak = window.downgrade();
        let _completed = dialog.completed(move |_| {
            if let Some(window) = weak.upgrade() {
                window.close();
            }
        });
        // The result comes from the dialog, not from the window; the handle is kept while the
        // dialog is open.
        let _shown = match parent.and_then(|parent| parent.cast::<Window>()) {
            Some(owner) => Some(window.show_dialog(&owner)),
            None => {
                WindowBase::show(&window);
                None
            }
        };
        let _ = closed.await;
    } else {
        let parent = parent.expect("a top level that is not a window");
        let root_panel = parent
            .find_descendant_of_type::<Panel>(false)
            .ok_or_else(|| io::Error::other("the top level has no panel to show the print dialog in"))?;
        let popup = Popup::new();
        popup.set_placement(PlacementMode::Center);
        popup.set_is_light_dismiss_enabled(false);
        popup.set_child(dialog.clone());
        popup.set_width(Layoutable::width(&parent));
        popup.set_height(Layoutable::height(&parent));
        {
            let completion = completion.clone();
            popup.closed(move || complete(&completion)).detach();
        }
        let weak = popup.downgrade();
        let _completed = dialog.completed(move |_| {
            if let Some(popup) = weak.upgrade() {
                popup.close();
            }
        });
        root_panel.children().add(popup.clone());
        popup.open();
        let _ = closed.await;
        root_panel.children().remove(popup.clone());
    }

    // Closed without an answer: canceled.
    if dialog.result().is_none() {
        dialog.cancel();
    }
    Ok(dialog.result().flatten())
}
