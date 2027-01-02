# First-Class CRDT & Multiplayer State (`ferroui-crdt`)

`ferroui-crdt` exposes a framework-level Conflict-Free Replicated Data Type (CRDT) and
multiplayer awareness layer wired directly into FerroUI's fine-grained reactive signals
(`ferroui-view`), ProDataGrid-style tabular models (`TableView` / `TableViewSource`), and
`TreeDataGrid` (`FlatTreeDataGridSource` & `HierarchicalTreeDataGridSource`).

It complements `ferroui-designer-collaboration` (which specializes in source-preserving XAML
AST replication for Designer Studio) by giving **any** FerroUI desktop, mobile, server, or
WebAssembly application real-time state sync, multi-user cursors, presence, and conflict-free
undo/redo with minimal boilerplate.

## Architecture Overview

1. **Portable Core Engine (default features, zero UI dependencies, `#![forbid(unsafe_code)]`)**
   - **`ActorId`, `OpId`, `LamportClock`, `VersionVector`, `MonotonicClock`**:
     Strictly total causal ordering `(lamport, actor, sequence)` with incremental contiguous
     version vectors (`has_sequence_gaps`), per-actor causal-space neighbor monotonicity
     (`l2 - l1 >= s2 - s1`), equivocation rejection, bounded wire/nesting limits
     (`MAX_MESSAGE_BYTES`, `MAX_SNAPSHOT_BYTES`, `MAX_OPERATIONS`, `MAX_VALUE_DEPTH = 64`), and
     cross-platform monotonic time (`std::time::Instant` on native/Emscripten, `web_time::Instant`
     on `wasm32-unknown-unknown`).
   - **7 Composable CRDT Container Families inside one atomic `CrdtDoc` + full `Transaction` builder**:
     - `LwwRegister` — Last-Writer-Wins registers backing typed signals.
     - `LwwMap` — Element-wise LWW maps with tombstones.
     - `OrderedList` — Fractional `OrderKey` + stable `ItemId` sequence CRDT supporting
       conflict-free insert, update, delete, tombstone resurrection (undo), and in-place move/reorder.
     - `RgaText` — Character-level Replicated Growable Array using a rooted `origin_left`
       causal tree with descending `CharId` sibling ordering (zero interleaving), multi-edit
       per-transaction `CharId` offset allocation, out-of-order `pending_deletes` convergence,
       relative `TextAnchor`s (`Left`/`Right` bias), and `compute_diff_splice` for minimal
       character diffs from standard `TextBox` bindings.
     - `PnCounter` — Positive-Negative conflict-free counters with overflow-safe undo.
     - `TableState` — Flat collaborative tables (`OrderedList` of stable `ItemId` rows + per-row
       `LwwMap` of cells) so concurrent edits to different columns of the same row always merge.
     - `MoveTree` — Kleppmann cycle-free replicated Move-Tree CRDT with per-node `LwwMap` fields,
       per-node structural writer tracking, and `TreeParent::Trash` soft deletion. Concurrent cyclic
       moves (`A -> B` and `B -> A`, or N-node cycles) deterministically converge to the exact same
       acyclic forest on every replica.
   - **Conflict-Free Local Undo/Redo (`UndoManager`)**:
     Tracks per-local-actor causal inverse operations with time-window coalescing (collapsing
     repeated same-target LWW edits cleanly without false conflicts) and
     `ConflictPolicy::SkipOverwritten` (default, honored across registers, maps, lists, tables,
     and `MoveTree` moves) vs `ConflictPolicy::ForceRestore`. Undoing never mutates historical
     log entries; every undo/redo commits a new causally later CRDT operation that replicates
     cleanly to peers without reverting other users' concurrent edits.
   - **Ephemeral Presence & Cursors (`PresenceStore`, `CursorInterpolator`)**:
     Non-logged awareness supporting `PeerCursor::Canvas`, `PeerCursor::GridCell` (by stable CRDT
     row/node and column IDs), and `PeerCursor::TextSelection` (by relative `TextAnchor`s).
     Enforces sequence-regression immunity, finite coordinate & anchor/status validation, bounded
     capacity (`MAX_PRESENCE_PEERS = 1024`), explicit leave messages, monotonic TTL expiry,
     cross-viewport snap without streaking, and smooth exponential cursor interpolation.
   - **Pluggable Transports (`SyncTransport`) & Re-Entrancy-Safe `MultiplayerSession`**:
     Non-blocking push/poll trait working identically on desktop event loops and single-threaded
     WASM. Ships with `InMemoryHub` / `InMemoryTransport` (with deterministic partition,
     reorder/reverse, and duplicate fault injection), `CallbackTransport` (for WebSockets,
     WebRTC DataChannels, MCP rooms, or IPC), and optional `WasmBroadcastTransport`
     (`--features wasm-broadcast` on `wasm32`, bounded inbound queue) for zero-server multi-tab
     browser sync via Web `BroadcastChannel`. `MultiplayerSession::poll()` safely ignores
     foreign-document packets on shared channels, answers `SyncRequest` using wire-budgeted
     `changes_since_bounded` pages (`set_sync_page_budget`), drops internal borrows before
     transport callbacks, and flushes valid batch updates even when a malformed packet arrives.

2. **Fine-Grained Signals & Hooks (`feature = "signals"`)**
   - `ReactiveCrdtSession` binds `MultiplayerSession` into `ferroui-view`'s reactive runtime,
     including `merge_snapshot`, `request_sync`, `snapshot`, `undo_label_signal`, and
     `redo_label_signal`.
   - Remote merges coalesce every touched `CrdtSignal<T>`, `CrdtTextSignal`, `CrdtCounterSignal`,
     `CrdtListSignal<T>`, and `CrdtMapSignal<T>` inside a single glitch-free `ferroui_view::batch`.
   - Unrelated signals are never notified when another key changes.
   - `CrdtSignal::try_set` / `set` and `two_way()` keep signal state synchronized with `CrdtDoc`
     even if validation rejects a write (e.g. `f64::NAN`).
   - `CrdtTextSignal::set_local_selection` & `peer_selections()` broadcast and resolve remote
     peer carets/selections (`ResolvedTextPeerSelection`) through concurrent edits.
   - `CrdtSignal::two_way()` and `CrdtTextSignal::two_way()` bind directly to `TextBox`,
     `CheckBox`, `Slider`, etc., with re-entrancy guards (zero echo loops).
   - `IntoProp` implementations allow passing `CrdtSignal<T>`, `CrdtTextSignal`, and
     `CrdtCounterSignal` directly to builder setters and `rsx!` attributes.
   - Context & hooks: `provide_crdt_session`, `use_crdt_session`, `use_crdt_signal`,
     `use_crdt_text`, `use_crdt_counter`, `use_crdt_list`, `use_crdt_map`, `use_crdt_presence`,
     `use_crdt_undo`, plus `use_crdt_table` (`controls`), `use_crdt_flat_grid`, and
     `use_crdt_hierarchical_grid` (`treedatagrid`). All watchers automatically detach via
     `ferroui_view::on_cleanup`.

3. **ProDataGrid (`TableView`) & `TreeDataGrid` Models (`features = ["controls", "treedatagrid"]`)**
   - `CrdtTableModel` (aliased as `CrdtDataGridModel`): exposes `ItemsSource` (`IItemsList` +
     `IKeyIndexMapping`) and `TableViewSource` (filtering, sorting, grouping) backed by
     `CrdtTableRow` implementing `INotifyPropertyChanged` and `IBindableIndexer`. Structural
     edits emit incremental `Add`/`Remove`/`Move` notifications without holding internal borrows
     across listeners; cell edits update in-place via `INotifyPropertyChanged` without rebuilding
     row visuals. `bind_table_view` / `bind_table_view_source` return a
     `TableSelectionPresenceGuard` that automatically broadcasts row selections and active
     in-place cell editing (`BeginningEdit` / `CellEditEnding`) into multiplayer presence.
   - `CrdtFlatGridModel`: implements `ModelCollection<CrdtGridRow>` + atomic
     `MutableModelCollection` for `FlatTreeDataGridSource`, with `text_column`,
     `readonly_text_column`, `check_box_column`, `bind_row_selection`, `bind_cell_selection`,
     and `resolve_peer_cells`.
   - `CrdtHierarchicalGridModel`: reconciles Kleppmann's cycle-free `MoveTree` via two-phase
     re-entrancy-safe removal-before-insertion diffing into `HierarchicalTreeDataGridSource<CrdtTreeRow>`,
     exposing `expander_column`, `text_column`, `readonly_text_column`, `check_box_column`,
     `bind_row_selection`, `bind_cell_selection` (with range selection), live `IndexPath`
     resolution, and stable-ID peer cell tracking that survives concurrent reparenting.

4. **Multi-User Cursors, Shortcuts & Declarative Helpers (`features = ["controls", "view"]`)**
   - `PresenceOverlay`: hit-test-transparent FerroUI `Control` rendering vector canvas cursor
     arrows, luminance-contrasted name pill badges, selection bounding boxes, color-coded remote
     `GridCell` focus/editing highlights (`set_grid_cell_resolver`), and collaborative
     `TextSelection` carets/ranges (`set_text_cursor_resolver`, `TextPresenceGeometry`) with
     optional `ViewportTransform` and `CursorInterpolator`.
   - `attach_cursor_tracker`: hooks `pointer_moved` / `pointer_exited` (with
     `handled_events_too = true`) on any FerroUI `Control` with throttling.
   - `attach_undo_redo_shortcuts`: hooks `Ctrl/Cmd+Z` (undo) and `Ctrl/Cmd+Shift+Z` / `Ctrl/Cmd+Y`
     (redo) onto any FerroUI `Control`, returning an RAII `UndoShortcutGuard`.
   - Declarative 1-line helpers: `presence_overlay(session, viewport_id, content)`,
     `with_undo_redo_shortcuts(session, content)`, `presence_bar(session)`, and
     `undo_redo_bar(session)` (with reactive next-operation labels).

## Running Examples, Tests, and Benchmarks

```sh
# Full test suite across all features (signals, controls, view, treedatagrid)
cargo test -p ferroui-crdt --features full

# Verify pure WebAssembly portability (desktop + WASM)
cargo check -p ferroui-crdt --target wasm32-unknown-unknown
cargo check -p ferroui-crdt --target wasm32-unknown-unknown --features wasm-broadcast

# Run the end-to-end multiplayer workbench example
cargo run -p ferroui-crdt --features full --example multiplayer_workbench

# Run the dependency-free throughput benchmark
cargo bench -p ferroui-crdt --bench crdt_throughput
```
