//! Product interaction patterns built with real WinUI-themed FerroUI controls.
//!
//! Each page owns its animation clock and pointer capture, and tears both down
//! when it leaves the visual tree. Physics changes only render transforms.

mod details;
mod floating_panel;
mod fulfillment;
mod inbox;
mod notifications;
mod workspace;

use crate::icons::{icon_label, Icons};
use crate::showcase_style::{page_header, selection_button, subtle_text, surface};
use ferroui_base::input::InputElement;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{MatrixTransform, TextWrapping};
use ferroui_base::threading::DispatcherTimer;
use ferroui_base::{Matrix, Rect, Ref, StyledElement, Visual};
use ferroui_controls::{Border, Canvas, Dock, StackPanel};
use ferroui_physics::prelude::*;
use ferroui_view::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::{Duration, Instant};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Interaction {
    Fulfillment,
    Notifications,
    FloatingPanel,
    Inbox,
    Details,
    Workspace,
}

/// A cohesive set of reusable, keyboard-accessible application interactions.
pub fn live_ui_tree_showcase() -> Element {
    let selected = signal(match std::env::var("FERROUI_UI_SAMPLE").as_deref() {
        Ok("dispatch") => Interaction::Fulfillment,
        Ok("notifications") => Interaction::Notifications,
        Ok("inbox") => Interaction::Inbox,
        Ok("details") => Interaction::Details,
        Ok("workspace") => Interaction::Workspace,
        Ok("inspector") => Interaction::FloatingPanel,
        _ => Interaction::Fulfillment,
    });
    let mut tabs = wrap_panel().item_spacing(8.0).line_spacing(8.0);
    for (page, label, icon) in [
        (Interaction::Fulfillment, "Dispatch queue", Icons::VEHICLE),
        (Interaction::Notifications, "Notifications", Icons::LAYERS),
        (
            Interaction::FloatingPanel,
            "Document inspector",
            Icons::UI_MOTION,
        ),
        (Interaction::Inbox, "Task inbox", Icons::LAYERS),
        (Interaction::Details, "Details drawer", Icons::SLIDER),
        (Interaction::Workspace, "Workspace actions", Icons::PERSON),
    ] {
        let key = match page {
            Interaction::Fulfillment => "Dispatch",
            Interaction::Notifications => "Notifications",
            Interaction::FloatingPanel => "Inspector",
            Interaction::Inbox => "Inbox",
            Interaction::Details => "Details",
            Interaction::Workspace => "Workspace",
        };
        tabs = tabs.child(
            selection_button(selected, page, || {})
                .name(format!("InteractionTab{key}"))
                .content(icon_label(icon, label, 16.0)),
        );
    }
    dock_panel()
        .clip_to_bounds(true)
        .child(
            stack_panel()
                .dock_panel_dock(Dock::Top)
                .margin((24.0, 24.0, 24.0, 0.0))
                .spacing(16.0)
                .child(page_header(
                    "Interactive workspace",
                    "Pack orders, resolve notifications, and edit a document with controls that stay responsive through motion and layout changes.",
                ))
                .child(tabs),
        )
        .child(dynamic(move || match selected.get() {
            Interaction::Fulfillment => fulfillment::build(),
            Interaction::Notifications => notifications::build(),
            Interaction::FloatingPanel => floating_panel::build(),
            Interaction::Inbox => inbox::build(),
            Interaction::Details => details::build(),
            Interaction::Workspace => workspace::build(),
        }))
        .into()
}
