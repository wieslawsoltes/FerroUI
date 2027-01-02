//! **FerroUI CRDT & Multiplayer State Engine (`ferroui-crdt`)**
//!
//! A framework-level Conflict-Free Replicated Data Type (CRDT) and multiplayer state crate
//! portable across Desktop, Mobile, Server, and WebAssembly (`wasm32-unknown-unknown` &
//! `wasm32-unknown-emscripten`), wired directly into:
//!
//! - **Fine-grained FerroUI signals (`feature = "signals"`)**: [`CrdtSignal`], [`CrdtTextSignal`],
//!   [`CrdtCounterSignal`], [`CrdtListSignal`], [`CrdtMapSignal`], glitch-free batched remote merges,
//!   re-entrancy-safe `TwoWay` control bindings, `IntoProp` ergonomics, and `use_crdt_*` hooks.
//! - **ProDataGrid / `TableView` models (`feature = "controls"`)**: [`CrdtTableModel`]
//!   (alias [`CrdtDataGridModel`]) exposing `IItemsList`, `IKeyIndexMapping`, `TableViewSource`,
//!   and `INotifyPropertyChanged` / `IBindableIndexer` rows with incremental `Add`/`Remove`/`Move`
//!   notifications and stable-ID peer cell presence.
//! - **`TreeDataGrid` models (`feature = "treedatagrid"`)**: [`CrdtFlatGridModel`] for
//!   `FlatTreeDataGridSource` and [`CrdtHierarchicalGridModel`] (powered by Kleppmann's
//!   cycle-free [`MoveTree`] CRDT) for `HierarchicalTreeDataGridSource`, including stable-ID
//!   row/cell selection presence bridges.
//! - **Real-time multi-user cursors & presence (`feature = "controls"`, `"view"`)**:
//!   [`PresenceStore`], [`CursorInterpolator`], [`PresenceOverlay`] control,
//!   [`attach_cursor_tracker`], and 1-line [`presence_overlay`] / [`presence_bar`] /
//!   [`undo_redo_bar`] builders.
//! - **Conflict-free local Undo/Redo**: [`UndoManager`] with per-actor causal inverses,
//!   time-window coalescing, and configurable [`ConflictPolicy`] (`SkipOverwritten` or
//!   `ForceRestore`) across all 7 CRDT container families.

#![forbid(unsafe_code)]

pub mod clock;
pub mod doc;
pub mod error;
pub mod order_key;
pub mod presence;
pub mod session;
pub mod transport;
pub mod types;
pub mod undo;
pub mod value;

#[cfg(feature = "signals")]
pub mod hooks;
#[cfg(feature = "signals")]
pub mod signals;

#[cfg(feature = "controls")]
pub mod overlay;
#[cfg(feature = "controls")]
pub mod table_model;

#[cfg(feature = "treedatagrid")]
pub mod tree_grid_model;

#[cfg(feature = "view")]
pub mod view_helpers;

#[cfg(test)]
mod tests;

/// Common CRDT, multiplayer session, signal, grid, and presence exports.
pub mod prelude {
    pub use crate::clock::{ActorId, LamportClock, MonotonicClock, OpId, VersionVector};
    pub use crate::doc::{
        ChangeSet, CrdtDoc, CrdtEdit, DocumentSnapshot, Operation, SyncEnvelope, TableDelta,
        TableState, Transaction, TreeDelta,
    };
    pub use crate::error::{
        CrdtError, Result, MAX_EDITS_PER_TRANSACTION, MAX_MESSAGE_BYTES, MAX_OPERATIONS,
        MAX_PRESENCE_PEERS, MAX_SNAPSHOT_BYTES, MAX_VALUE_DEPTH, PROTOCOL_VERSION,
    };
    pub use crate::order_key::OrderKey;
    pub use crate::presence::{
        AwarenessMessage, AwarenessPayload, CursorInterpolator, GridSelectionRange,
        InterpolatedCursor, PeerCursor, PeerIdentity, PeerPresence, PeerSelection, PeerStatus,
        PresenceStore,
    };
    pub use crate::session::{ListenerToken, MultiplayerSession};
    pub use crate::transport::{
        CallbackTransport, InMemoryHub, InMemoryTransport, NetworkFaults, SyncTransport, WirePacket,
    };
    pub use crate::types::{
        AnchorBias, CharId, ItemId, ListEntry, LwwMap, LwwRegister, MoveTree, NodeId, OrderedList,
        PnCounter, RgaText, TextAnchor, TextOpSpan, TreeMoveOp, TreeNodeRecord, TreeParent,
    };
    pub use crate::undo::{ConflictPolicy, PreCommitCapture, UndoManager, UndoOutcome};
    pub use crate::value::{CrdtValue, FromCrdtValue, IntoCrdtValue, JsonCrdt};

    #[cfg(all(feature = "signals", feature = "controls"))]
    pub use crate::hooks::use_crdt_table;
    #[cfg(feature = "signals")]
    pub use crate::hooks::{
        provide_crdt_session, try_use_crdt_session, use_crdt_counter, use_crdt_list, use_crdt_map,
        use_crdt_presence, use_crdt_session, use_crdt_signal, use_crdt_text, use_crdt_undo,
    };
    #[cfg(all(feature = "signals", feature = "treedatagrid"))]
    pub use crate::hooks::{use_crdt_flat_grid, use_crdt_hierarchical_grid};
    #[cfg(feature = "signals")]
    pub use crate::signals::{
        CrdtCounterSignal, CrdtListSignal, CrdtMapSignal, CrdtSignal, CrdtTextSignal,
        CrdtUndoHandle, FromCrdtCounter, FromCrdtSignal, FromCrdtText, ReactiveCrdtSession,
        ResolvedTextPeerSelection,
    };

    #[cfg(feature = "controls")]
    pub use crate::overlay::{
        attach_cursor_tracker, attach_undo_redo_shortcuts, CursorTrackerGuard, PresenceOverlay,
        TextPresenceGeometry, UndoShortcutGuard, ViewportTransform,
    };
    #[cfg(feature = "controls")]
    pub use crate::table_model::{
        register_table_row_model_type, CrdtDataGridModel, CrdtTableModel, CrdtTableRow,
        ResolvedTablePeerCursor, TableSelectionPresenceGuard,
    };

    #[cfg(feature = "treedatagrid")]
    pub use crate::tree_grid_model::{
        register_treedatagrid_model_types, CrdtFlatGridModel, CrdtGridRow,
        CrdtHierarchicalGridModel, CrdtTreeRow, GridSelectionPresenceGuard,
        ResolvedTreeDataGridPeerCell,
    };

    #[cfg(feature = "view")]
    pub use crate::view_helpers::{
        presence_bar, presence_overlay, undo_redo_bar, with_undo_redo_shortcuts,
    };
}

pub use prelude::*;
