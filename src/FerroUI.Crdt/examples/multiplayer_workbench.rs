//! End-to-end multiplayer workbench demonstrating `ferroui-crdt` across:
//! - Fine-grained `ferroui-view` CRDT signals & collaborative RGA text
//! - ProDataGrid / `TableView` (`CrdtTableModel`)
//! - Flat & Hierarchical `TreeDataGrid` (`CrdtFlatGridModel`, `CrdtHierarchicalGridModel`)
//! - Real-time multi-user cursors & stable-ID grid presence
//! - Conflict-free local Undo / Redo across two synchronized peers.

use ferroui_crdt::prelude::*;
use ferroui_treedatagrid_core::GridLength;
use ferroui_view::Owner;
use std::collections::BTreeMap;

fn cells(pairs: &[(&str, CrdtValue)]) -> BTreeMap<String, CrdtValue> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

fn main() -> Result<()> {
    // 1. Connect two independent replicas over an in-memory hub (swap for WebSocket / BroadcastChannel in production).
    let hub = InMemoryHub::new();
    let owner = Owner::new_root();

    owner.with(|| -> Result<()> {
        let alice_session = MultiplayerSession::new("alice", "roadmap-2027", "Alice")?;
        let bob_session = MultiplayerSession::new("bob", "roadmap-2027", "Bob")?;
        alice_session.set_undo_capture_timeout_ms(0);
        bob_session.set_undo_capture_timeout_ms(0);

        alice_session.attach_transport(hub.connect(alice_session.actor()));
        bob_session.attach_transport(hub.connect(bob_session.actor()));

        // 2. Reactive fine-grained signals wired into ferroui-view.
        let alice_rx = ReactiveCrdtSession::from_session(alice_session.clone());
        let bob_rx = ReactiveCrdtSession::from_session(bob_session.clone());

        let alice_title = alice_rx.signal("title", "Untitled".to_string());
        let bob_title = bob_rx.signal("title", "Untitled".to_string());
        let alice_notes = alice_rx.text("notes", "Hello World");
        let bob_notes = bob_rx.text("notes", "");

        alice_title.set("FerroUI Multiplayer Roadmap".to_string());
        bob_rx.poll()?;
        assert_eq!(bob_title.get(), "FerroUI Multiplayer Roadmap");

        // Concurrent character-level RGA text edits merge without clobbering.
        alice_notes.insert(0, "[v1] ")?;
        bob_notes.insert(bob_notes.get().chars().count(), "!")?;
        alice_rx.poll()?;
        bob_rx.poll()?;
        assert_eq!(alice_notes.get(), bob_notes.get());
        println!("Merged collaborative text: {:?}", alice_notes.get());

        // 3. ProDataGrid / TableView flat CRDT table + FlatTreeDataGridSource.
        let alice_grid = CrdtFlatGridModel::new(alice_session.clone(), "tasks");
        let bob_grid = CrdtFlatGridModel::new(bob_session.clone(), "tasks");
        let alice_source = alice_grid.to_flat_source(vec![
            CrdtFlatGridModel::text_column("Task", "Title", Some(GridLength::star())),
            CrdtFlatGridModel::check_box_column("Done", "Done", Some(GridLength::auto())),
        ]);
        let _bob_source = bob_grid.to_flat_source(vec![
            CrdtFlatGridModel::text_column("Task", "Title", Some(GridLength::star())),
            CrdtFlatGridModel::check_box_column("Done", "Done", Some(GridLength::auto())),
        ]);

        let row_id = alice_grid.append_row(cells(&[
            ("Title", CrdtValue::from("Ship CRDT crate")),
            ("Done", CrdtValue::from(false)),
        ]))?;
        bob_session.poll()?;

        // Concurrent edits to DIFFERENT columns of the SAME row merge cleanly.
        alice_grid.set_cell(&row_id, "Title", "Ship first-class ferroui-crdt")?;
        bob_grid.set_cell(&row_id, "Done", true)?;
        alice_session.poll()?;
        bob_session.poll()?;
        let merged_row = alice_grid.row_by_id(&row_id).expect("row exists");
        println!(
            "Merged flat grid row: Title={:?}, Done={}",
            merged_row.get_str("Title"),
            merged_row.get_bool("Done")
        );

        // 4. Hierarchical TreeDataGrid powered by Kleppmann cycle-free MoveTree.
        let alice_tree = CrdtHierarchicalGridModel::new(alice_session.clone(), "outline");
        let bob_tree = CrdtHierarchicalGridModel::new(bob_session.clone(), "outline");
        let folder_a = alice_tree.insert_root(0, cells(&[("Name", CrdtValue::from("Design"))]))?;
        let folder_b = alice_tree.insert_root(1, cells(&[("Name", CrdtValue::from("Engine"))]))?;
        bob_session.poll()?;

        // Concurrent cyclic drag-and-drop: Alice moves A -> B, Bob moves B -> A.
        hub.set_manual_delivery(true);
        alice_tree.move_node(&folder_a, TreeParent::Node(folder_b.clone()), 0)?;
        bob_tree.move_node(&folder_b, TreeParent::Node(folder_a.clone()), 0)?;
        hub.flush_staged_reversed();
        hub.set_manual_delivery(false);
        alice_session.poll()?;
        bob_session.poll()?;
        assert_eq!(
            alice_tree.index_path_of(&folder_a),
            bob_tree.index_path_of(&folder_a)
        );
        assert_eq!(
            alice_tree.index_path_of(&folder_b),
            bob_tree.index_path_of(&folder_b)
        );
        println!(
            "Cycle-free MoveTree converged: A={:?}, B={:?}",
            alice_tree.index_path_of(&folder_a),
            alice_tree.index_path_of(&folder_b)
        );

        // 5. Real-time multi-user cursor + grid cell presence.
        bob_session.set_cursor(Some(PeerCursor::GridCell {
            grid_id: "tasks".into(),
            row_id: row_id.as_str().to_owned(),
            column_id: "Done".into(),
            editing: true,
        }))?;
        alice_session.poll()?;
        let peer_cells = alice_grid.resolve_peer_cells(&alice_source);
        assert_eq!(peer_cells.len(), 1);
        assert_eq!(peer_cells[0].column_id, "Done");
        assert!(peer_cells[0].editing);
        println!("Remote grid cursors visible to Alice: {:?}", peer_cells);

        // 6. Conflict-free undo: Alice edits Title again and undoes WITHOUT reverting Bob's Done=true!
        alice_grid.set_cell(&row_id, "Title", "Temporary draft title")?;
        bob_session.poll()?;
        assert_eq!(
            bob_grid.row_by_id(&row_id).unwrap().get_str("Title"),
            "Temporary draft title"
        );
        alice_session.undo()?;
        bob_session.poll()?;
        assert_eq!(
            bob_grid.row_by_id(&row_id).unwrap().get_str("Title"),
            "Ship first-class ferroui-crdt"
        );
        assert!(bob_grid.row_by_id(&row_id).unwrap().get_bool("Done"));
        println!("Conflict-free undo preserved Bob's concurrent cell write!");
        Ok(())
    })?;

    owner.dispose();
    Ok(())
}
