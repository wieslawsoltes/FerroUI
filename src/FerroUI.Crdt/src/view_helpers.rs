//! Zero-boilerplate declarative `ferroui-view` builders for multiplayer UI:
//! - [`presence_overlay`]: wraps any [`Element`] with automatic pointer tracking + remote cursors
//! - [`with_undo_redo_shortcuts`]: wraps any [`Element`] with conflict-free `Ctrl/Cmd+Z` / `Ctrl+Y`
//! - [`presence_bar`]: reactive horizontal pill strip showing online peers and editing status
//! - [`undo_redo_bar`]: reactive Undo / Redo toolbar buttons wired to conflict-free undo/redo.

use crate::overlay::{attach_cursor_tracker, attach_undo_redo_shortcuts, PresenceOverlay};
use crate::presence::{PeerPresence, PeerStatus};
use crate::signals::ReactiveCrdtSession;
use ferroui_base::layout::Orientation;
use ferroui_base::media::Color;
use ferroui_base::{CornerRadius, Ref, Thickness};
use ferroui_view::prelude::*;
use ferroui_view::ViewClass;

impl ViewClass for PresenceOverlay {
    fn create() -> Ref<Self> {
        PresenceOverlay::new()
    }
}

/// Wraps `content` in a multiplayer surface that tracks the local pointer and renders remote
/// peers' live cursors and selection highlights transparently on top.
///
/// Pass `viewport_id` when an application has multiple independent collaborative surfaces so each
/// overlay shows only cursors belonging to that surface.
pub fn presence_overlay(
    session: ReactiveCrdtSession,
    viewport_id: Option<String>,
    content: impl IntoElement,
) -> Element {
    let track_session = session.session().clone();
    let track_vp = viewport_id.clone();
    let overlay_session = session.session().clone();
    let overlay_vp = viewport_id;

    grid()
        .with(move |host| {
            let guard = attach_cursor_tracker(
                &host.clone().upcast(),
                track_session.clone(),
                track_vp.clone(),
                20,
            );
            on_cleanup(move || drop(guard));
        })
        .child(content)
        .child(
            El::<PresenceOverlay>::new()
                .name("CrdtPresenceOverlay")
                .with(move |overlay| {
                    overlay.set_viewport_id(overlay_vp.clone());
                    overlay.bind(overlay_session.clone());
                }),
        )
        .into()
}

/// Wraps `content` in a container that handles `Ctrl/Cmd+Z` (conflict-free undo) and
/// `Ctrl/Cmd+Shift+Z` / `Ctrl+Y` (conflict-free redo) automatically, cleaning up listeners
/// when the `ferroui-view` owner disposes.
pub fn with_undo_redo_shortcuts(
    session: ReactiveCrdtSession,
    content: impl IntoElement,
) -> Element {
    let shortcut_session = session.session().clone();
    grid()
        .with(move |host| {
            let guard =
                attach_undo_redo_shortcuts(&host.clone().upcast(), shortcut_session.clone());
            on_cleanup(move || drop(guard));
        })
        .child(content)
        .into()
}

/// Reactive horizontal strip displaying all currently active remote peers with their avatar
/// color dot, display name, and live editing status.
pub fn presence_bar(session: ReactiveCrdtSession) -> Element {
    let peers = session.peers_signal();
    let local_identity = session.session().local_identity();

    stack_panel()
        .orientation(Orientation::Horizontal)
        .spacing(6.0)
        .child(peer_pill(
            &local_identity.display_name,
            local_identity.color_argb,
            Some("You"),
        ))
        .child(for_each(
            move || peers.get(),
            |peer: &PeerPresence| peer.identity.actor.as_str().to_owned(),
            |peer: PeerPresence| {
                let badge = match &peer.status {
                    PeerStatus::Editing(target) => Some(target.as_str()),
                    PeerStatus::Idle => Some("Idle"),
                    PeerStatus::Away => Some("Away"),
                    PeerStatus::Active => None,
                };
                peer_pill(&peer.identity.display_name, peer.identity.color_argb, badge)
            },
        ))
        .into()
}

fn peer_pill(name: &str, color_argb: u32, status: Option<&str>) -> Element {
    let label = match status {
        Some(tag) if !tag.is_empty() => format!("{name} · {tag}"),
        _ => name.to_owned(),
    };
    let dot_color = Color::from_uint32(color_argb);
    border()
        .corner_radius(CornerRadius::uniform(12.0))
        .padding(Thickness::symmetric(8.0, 3.0))
        .border_thickness(Thickness::uniform(1.0))
        .border_brush(dot_color)
        .child(
            stack_panel()
                .orientation(Orientation::Horizontal)
                .spacing(6.0)
                .child(
                    border()
                        .width(8.0)
                        .height(8.0)
                        .corner_radius(CornerRadius::uniform(4.0))
                        .background(dot_color),
                )
                .child(text_block().text(label).font_size(12.0)),
        )
        .into()
}

/// Ready-to-drop-in reactive Undo / Redo button pair wired to conflict-free local undo/redo,
/// automatically displaying the next operation label when available.
pub fn undo_redo_bar(session: ReactiveCrdtSession) -> Element {
    let undo_handle = session.undo_handle();
    let undo_click = undo_handle.clone();
    let redo_click = undo_handle.clone();
    let undo_label_sig = undo_handle.undo_label;
    let redo_label_sig = undo_handle.redo_label;

    let undo_text = memo(move |_| match undo_label_sig.get() {
        Some(label) if !label.is_empty() => format!("Undo: {label}"),
        _ => "Undo".to_owned(),
    });
    let redo_text = memo(move |_| match redo_label_sig.get() {
        Some(label) if !label.is_empty() => format!("Redo: {label}"),
        _ => "Redo".to_owned(),
    });

    stack_panel()
        .orientation(Orientation::Horizontal)
        .spacing(6.0)
        .child(
            button()
                .content(undo_text)
                .is_enabled(undo_handle.can_undo)
                .on_click(move |_| {
                    let _ = undo_click.undo();
                }),
        )
        .child(
            button()
                .content(redo_text)
                .is_enabled(undo_handle.can_redo)
                .on_click(move |_| {
                    let _ = redo_click.redo();
                }),
        )
        .into()
}
