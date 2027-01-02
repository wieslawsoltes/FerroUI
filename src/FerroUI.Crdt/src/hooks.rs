//! Zero-boilerplate `ferroui-view` context providers and hooks for multiplayer components.
//!
//! Call [`provide_crdt_session`] at the root of an app or workspace, then consume reactive
//! CRDT signals, collaborative text, lists, maps, counters, presence, and undo/redo anywhere
//! below in a single line:
//!
//! ```ignore
//! fn editor_panel() -> Element {
//!     let title = use_crdt_signal("title", "Quarterly Plan".to_string());
//!     let notes = use_crdt_text("notes", "");
//!     let undo = use_crdt_undo();
//!     stack_panel()
//!         .child(text_box().text(title.two_way()))
//!         .child(text_box().text(notes.two_way()))
//!         .child(button().content("Undo").is_enabled(undo.can_undo).on_click(move |_| { let _ = undo.undo(); }))
//!         .into()
//! }
//! ```

use crate::presence::PeerPresence;
use crate::signals::{
    CrdtCounterSignal, CrdtListSignal, CrdtMapSignal, CrdtSignal, CrdtTextSignal, CrdtUndoHandle,
    ReactiveCrdtSession,
};
use crate::value::{FromCrdtValue, IntoCrdtValue};
use ferroui_view::{provide_context, use_context, use_hook, Signal};

/// Provides `session` to the current `ferroui-view` owner subtree so child components can call
/// [`use_crdt_session`] and `use_crdt_*` hooks.
pub fn provide_crdt_session(session: ReactiveCrdtSession) {
    provide_context(session);
}

/// Returns the [`ReactiveCrdtSession`] provided to an ancestor owner, if any.
pub fn try_use_crdt_session() -> Option<ReactiveCrdtSession> {
    use_context::<ReactiveCrdtSession>()
}

/// Returns the [`ReactiveCrdtSession`] provided by [`provide_crdt_session`].
///
/// # Panics
/// Panics if no [`ReactiveCrdtSession`] was provided in the current owner hierarchy.
pub fn use_crdt_session() -> ReactiveCrdtSession {
    try_use_crdt_session().expect(
        "no ReactiveCrdtSession found in context; call provide_crdt_session(session) in an ancestor",
    )
}

/// Hook returning a stable fine-grained [`CrdtSignal<T>`] across re-renders of a `rerender` component.
pub fn use_crdt_signal<T>(key: impl Into<String>, default: T) -> CrdtSignal<T>
where
    T: IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
{
    let key = key.into();
    use_hook(move || use_crdt_session().signal(key, default))
}

/// Hook returning a stable character-level [`CrdtTextSignal`] across re-renders.
pub fn use_crdt_text(name: impl Into<String>, initial: impl Into<String>) -> CrdtTextSignal {
    let name = name.into();
    let initial = initial.into();
    use_hook(move || use_crdt_session().text(name, initial))
}

/// Hook returning a stable conflict-free [`CrdtCounterSignal`] across re-renders.
pub fn use_crdt_counter(name: impl Into<String>) -> CrdtCounterSignal {
    let name = name.into();
    use_hook(move || use_crdt_session().counter(name))
}

/// Hook returning a stable [`CrdtListSignal<T>`] across re-renders.
pub fn use_crdt_list<T>(name: impl Into<String>) -> CrdtListSignal<T>
where
    T: IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
{
    let name = name.into();
    use_hook(move || use_crdt_session().list(name))
}

/// Hook returning a stable [`CrdtMapSignal<T>`] across re-renders.
pub fn use_crdt_map<T>(name: impl Into<String>) -> CrdtMapSignal<T>
where
    T: IntoCrdtValue + FromCrdtValue + Clone + PartialEq + 'static,
{
    let name = name.into();
    use_hook(move || use_crdt_session().map(name))
}

/// Hook returning the reactive signal of active remote peers in the current session.
pub fn use_crdt_presence() -> Signal<Vec<PeerPresence>> {
    use_hook(|| use_crdt_session().peers_signal())
}

/// Hook returning the conflict-free undo/redo handle for the current session.
pub fn use_crdt_undo() -> CrdtUndoHandle {
    use_hook(|| use_crdt_session().undo_handle())
}

/// Hook returning a stable [`crate::table_model::CrdtTableModel`] bound to `table_name` in the current session.
#[cfg(feature = "controls")]
pub fn use_crdt_table(table_name: impl Into<String>) -> crate::table_model::CrdtTableModel {
    let table_name = table_name.into();
    use_hook(move || {
        crate::table_model::CrdtTableModel::new(use_crdt_session().session().clone(), table_name)
    })
}

/// Hook returning a stable [`crate::tree_grid_model::CrdtFlatGridModel`] bound to `table_name` in the current session.
#[cfg(feature = "treedatagrid")]
pub fn use_crdt_flat_grid(
    table_name: impl Into<String>,
) -> crate::tree_grid_model::CrdtFlatGridModel {
    let table_name = table_name.into();
    use_hook(move || {
        crate::tree_grid_model::CrdtFlatGridModel::new(
            use_crdt_session().session().clone(),
            table_name,
        )
    })
}

/// Hook returning a stable [`crate::tree_grid_model::CrdtHierarchicalGridModel`] bound to `tree_name` in the current session.
#[cfg(feature = "treedatagrid")]
pub fn use_crdt_hierarchical_grid(
    tree_name: impl Into<String>,
) -> crate::tree_grid_model::CrdtHierarchicalGridModel {
    let tree_name = tree_name.into();
    use_hook(move || {
        crate::tree_grid_model::CrdtHierarchicalGridModel::new(
            use_crdt_session().session().clone(),
            tree_name,
        )
    })
}
