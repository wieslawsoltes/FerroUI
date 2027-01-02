# FerroUI CRDT & Multiplayer State (`ferroui-crdt`)

Framework-level Conflict-Free Replicated Data Types (CRDTs), real-time multi-user presence & cursors, and conflict-free local undo/redo wired directly into FerroUI's fine-grained signals (`ferroui-view`), ProDataGrid-style `TableView` models, and `TreeDataGrid` (flat & hierarchical) models.

Portable across **Desktop** (macOS, Windows, Linux), **Mobile**, **Server**, and **WebAssembly** (`wasm32-unknown-unknown` & `wasm32-unknown-emscripten`) with `#![forbid(unsafe_code)]`.

## Features

| Feature | Enables |
|---|---|
| *(default)* | Pure portable CRDT core (`CrdtDoc`, `LwwRegister`, `LwwMap`, `OrderedList`, `RgaText`, `PnCounter`, Kleppmann cycle-free `MoveTree`, `UndoManager`, `PresenceStore`, `CursorInterpolator`, `SyncTransport`, `InMemoryHub`, `CallbackTransport`, `MultiplayerSession`). Zero UI or socket dependencies. |
| `signals` | `ReactiveCrdtSession`, `CrdtSignal<T>`, `CrdtTextSignal` (with relative peer caret/selection resolution), `CrdtCounterSignal`, `CrdtListSignal<T>`, `CrdtMapSignal<T>`, reactive undo/redo labels, glitch-free `batch` updates, re-entrancy-safe `TwoWay` bindings, `IntoProp`, and `provide_crdt_session` / `use_crdt_*` hooks. |
| `controls` | `CrdtTableModel` / `CrdtDataGridModel` (`IItemsList`, `IKeyIndexMapping`, `TableViewSource`, `INotifyPropertyChanged`, `IBindableIndexer`, automatic selection & in-place cell edit presence), multi-modal `PresenceOverlay` (canvas cursors, grid cells, text carets), `attach_cursor_tracker`, `attach_undo_redo_shortcuts`, and `use_crdt_table`. |
| `treedatagrid` | `CrdtFlatGridModel` (`FlatTreeDataGridSource`), `CrdtHierarchicalGridModel` (`HierarchicalTreeDataGridSource` backed by Kleppmann's cycle-free `MoveTree`), column builders, stable-ID row & cell selection presence bridges, and `use_crdt_flat_grid` / `use_crdt_hierarchical_grid`. |
| `view` | `signals` + `controls` + 1-line declarative helpers (`presence_overlay`, `with_undo_redo_shortcuts`, `presence_bar`, `undo_redo_bar`). |
| `full` | `view` + `treedatagrid`. |
| `wasm-broadcast` | Zero-server browser tab-to-tab `BroadcastChannel` transport on `wasm32`. |

## Quick Start

```rust,ignore
use ferroui_crdt::prelude::*;
use ferroui_view::prelude::*;

fn app_view(session: ReactiveCrdtSession) -> Element {
    provide_crdt_session(session.clone());
    let title = session.signal("title", "Q3 Launch Plan".to_string());
    let notes = session.text("notes", "Shared notes...");

    with_undo_redo_shortcuts(
        session.clone(),
        presence_overlay(
            session.clone(),
            Some("main".into()),
            stack_panel()
                .spacing(8.0)
                .child(presence_bar(session.clone()))
                .child(undo_redo_bar(session))
                .child(text_box().text(title.two_way()))
                .child(text_box().text(notes.two_way())),
        ),
    )
}
```

See [docs/crdt-multiplayer.md](../../docs/crdt-multiplayer.md) for the full architecture and integration guide.
