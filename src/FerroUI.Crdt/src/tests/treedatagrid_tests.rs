use crate::prelude::*;
use ferroui_treedatagrid_core::models::{IRows, ListSortDirection};
use ferroui_treedatagrid_core::selection::{
    TreeDataGridCellSelectionModel, TreeDataGridRowSelectionModel,
};
use ferroui_treedatagrid_core::{CellIndex, GridLength, ITreeDataGridSourceOf, IndexPath};
use std::collections::BTreeMap;
use std::rc::Rc;

fn fields(pairs: &[(&str, CrdtValue)]) -> BTreeMap<String, CrdtValue> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

#[test]
fn flat_treedatagrid_concurrent_cell_edits_and_stable_cell_presence() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "tdg-flat", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "tdg-flat", "Bob").unwrap();
    alice.set_undo_capture_timeout_ms(0);
    bob.set_undo_capture_timeout_ms(0);
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    let a_model = CrdtFlatGridModel::new(alice.clone(), "issues");
    let b_model = CrdtFlatGridModel::new(bob.clone(), "issues");

    let a_cols = vec![
        CrdtFlatGridModel::text_column("Title", "Title", Some(GridLength::star())),
        CrdtFlatGridModel::check_box_column("Done", "Done", Some(GridLength::auto())),
    ];
    let b_cols = vec![
        CrdtFlatGridModel::text_column("Title", "Title", Some(GridLength::star())),
        CrdtFlatGridModel::check_box_column("Done", "Done", Some(GridLength::auto())),
    ];
    let a_source = a_model.to_flat_source(a_cols);
    let b_source = b_model.to_flat_source(b_cols);

    let r1 = a_model
        .append_row(fields(&[
            ("Title", "Bug #1".into()),
            ("Done", false.into()),
        ]))
        .unwrap();
    let r2 = a_model
        .append_row(fields(&[
            ("Title", "Bug #2".into()),
            ("Done", false.into()),
        ]))
        .unwrap();
    bob.poll().unwrap();
    assert_eq!(b_source.typed_rows().count(), 2);

    // Wire Bob's TreeDataGridCellSelectionModel to multiplayer presence!
    let b_source_of: Rc<dyn ITreeDataGridSourceOf<CrdtGridRow>> = b_source.clone();
    let b_cell_sel = TreeDataGridCellSelectionModel::new(&b_source_of);
    let _guard = b_model.bind_cell_selection(&b_source, &b_cell_sel);

    // Bob selects cell (col=1 "Done", row=1 "Bug #2").
    b_cell_sel.set_selected_index(CellIndex::new(1, IndexPath::new(1)));
    alice.poll().unwrap();

    // Before Alice inserts a row at 0, Bob's cursor resolves to row 1 on Alice.
    let peers_before = a_model.resolve_peer_cells(&a_source);
    assert_eq!(peers_before.len(), 1);
    assert_eq!(
        peers_before[0].cell_index,
        CellIndex::new(1, IndexPath::new(1))
    );
    assert_eq!(peers_before[0].stable_row_id, r2.as_str());

    // Now Alice inserts a brand new row at index 0!
    // Because presence tracks immutable RowId, Bob's cursor AUTOMATICALLY shifts to index 2!
    let _r0 = a_model
        .insert_row(
            0,
            fields(&[("Title", "Urgent #0".into()), ("Done", false.into())]),
        )
        .unwrap();
    let peers_after = a_model.resolve_peer_cells(&a_source);
    assert_eq!(peers_after.len(), 1);
    assert_eq!(
        peers_after[0].cell_index,
        CellIndex::new(1, IndexPath::new(2))
    );

    // Test two-way column setter writing straight into CRDT + concurrent merge!
    let title_col = a_source.columns().to_vec()[0].clone();
    if let ferroui_treedatagrid_core::models::ColumnKind::Value(val_col) = title_col.kind() {
        let row = a_model.row_by_id(&r1).unwrap();
        let boxed: ferroui_base::BoxedValue = Rc::new("Bug #1 (Fixed)".to_string());
        assert!(val_col.set_boxed_value(&row, Some(&boxed)));
    }
    b_model.set_cell(&r1, "Done", true).unwrap();
    alice.poll().unwrap();
    bob.poll().unwrap();

    let b_row1 = b_model.row_by_id(&r1).unwrap();
    assert_eq!(b_row1.get_str("Title"), "Bug #1 (Fixed)");
    assert!(b_row1.get_bool("Done"));

    // Sorting on Alice still resolves Bob's stable-ID presence!
    let col0 = a_source.columns().to_vec()[0].clone();
    a_source.sort_by_column(&col0, ListSortDirection::Descending);
    let peers_sorted = a_model.resolve_peer_cells(&a_source);
    assert_eq!(peers_sorted.len(), 1);
    assert_eq!(peers_sorted[0].stable_row_id, r2.as_str());

    // Row selection guard smoke test.
    let a_source_of: Rc<dyn ITreeDataGridSourceOf<CrdtGridRow>> = a_source.clone();
    let a_row_sel = TreeDataGridRowSelectionModel::new(&a_source_of);
    let row_guard = a_model.bind_row_selection(&a_row_sel);
    a_row_sel.base().select(&IndexPath::new(0));
    bob.poll().unwrap();
    assert_eq!(bob.active_peers()[0].selection.items.len(), 1);
    drop(row_guard);
}

#[test]
fn hierarchical_treedatagrid_concurrent_cyclic_reparenting_undo_and_presence() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "tdg-hier", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "tdg-hier", "Bob").unwrap();
    alice.set_undo_capture_timeout_ms(0);
    bob.set_undo_capture_timeout_ms(0);
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    let a_tree = CrdtHierarchicalGridModel::new(alice.clone(), "files");
    let b_tree = CrdtHierarchicalGridModel::new(bob.clone(), "files");

    let a_src = a_tree.to_hierarchical_source(vec![
        CrdtHierarchicalGridModel::expander_column(CrdtHierarchicalGridModel::text_column(
            "Name",
            "Name",
            Some(GridLength::star()),
        )),
        CrdtHierarchicalGridModel::check_box_column("Pinned", "Pinned", Some(GridLength::auto())),
    ]);
    let b_src = b_tree.to_hierarchical_source(vec![
        CrdtHierarchicalGridModel::expander_column(CrdtHierarchicalGridModel::text_column(
            "Name",
            "Name",
            Some(GridLength::star()),
        )),
        CrdtHierarchicalGridModel::check_box_column("Pinned", "Pinned", Some(GridLength::auto())),
    ]);

    let dir_a = a_tree
        .insert_root(
            0,
            fields(&[("Name", "Folder A".into()), ("Pinned", false.into())]),
        )
        .unwrap();
    let dir_b = a_tree
        .insert_root(
            1,
            fields(&[("Name", "Folder B".into()), ("Pinned", false.into())]),
        )
        .unwrap();
    let file_x = a_tree
        .insert_child(
            &dir_a,
            0,
            fields(&[("Name", "Spec.md".into()), ("Pinned", true.into())]),
        )
        .unwrap();
    bob.poll().unwrap();

    a_src.expand_all();
    b_src.expand_all();
    assert_eq!(a_src.typed_rows().count(), 3);
    assert_eq!(b_src.typed_rows().count(), 3);

    // Bob selects cell (col=1 "Pinned", node=file_x) via TreeDataGridCellSelectionModel!
    let b_src_of: Rc<dyn ITreeDataGridSourceOf<CrdtTreeRow>> = b_src.clone();
    let b_sel = TreeDataGridCellSelectionModel::new(&b_src_of);
    let _sel_guard = b_tree.bind_cell_selection(&b_src, &b_sel);
    b_sel.set_selected_index(CellIndex::new(1, a_tree.index_path_of(&file_x).unwrap()));
    alice.poll().unwrap();

    // Concurrent cyclic reparenting: Alice moves A -> B while Bob moves B -> A!
    hub.set_manual_delivery(true);
    a_tree
        .move_node(&dir_a, TreeParent::Node(dir_b.clone()), 0)
        .unwrap();
    b_tree
        .move_node(&dir_b, TreeParent::Node(dir_a.clone()), 0)
        .unwrap();
    hub.flush_staged_reversed();
    alice.poll().unwrap();
    bob.poll().unwrap();

    // Both live HierarchicalTreeDataGridSources converge acyclically to the exact same paths!
    assert_eq!(a_tree.index_path_of(&dir_a), b_tree.index_path_of(&dir_a));
    assert_eq!(a_tree.index_path_of(&dir_b), b_tree.index_path_of(&dir_b));
    assert_eq!(a_tree.index_path_of(&file_x), b_tree.index_path_of(&file_x));

    // Remote peer cursor on `file_x` automatically tracks its new hierarchical path after reparenting!
    let resolved = a_tree.resolve_peer_cells(&a_src);
    assert_eq!(resolved.len(), 1);
    assert_eq!(resolved[0].stable_row_id, file_x.as_str());
    assert_eq!(
        resolved[0].cell_index.row_index,
        a_tree.index_path_of(&file_x).unwrap()
    );

    // Live source expansion still shows all 3 nodes with zero crashes or duplicates!
    a_src.expand_all();
    b_src.expand_all();
    assert_eq!(a_src.typed_rows().count(), 3);
    assert_eq!(b_src.typed_rows().count(), 3);

    // Alice undoes her move -> A returns to root on both sources!
    hub.set_manual_delivery(false);
    alice.undo().unwrap();
    bob.poll().unwrap();
    assert_eq!(a_tree.index_path_of(&dir_a), b_tree.index_path_of(&dir_a));
    assert_eq!(a_tree.index_path_of(&dir_b), b_tree.index_path_of(&dir_b));
}

#[test]
fn treedatagrid_hierarchical_parity_atomic_flat_ops_and_reentrant_listeners() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "tdg-parity", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "tdg-parity", "Bob").unwrap();
    alice.set_undo_capture_timeout_ms(0);
    bob.set_undo_capture_timeout_ms(0);
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    // 1. Hierarchical numeric getters, readonly_text_column, bind_row_selection, cell_range, and re-entrancy!
    let a_tree = CrdtHierarchicalGridModel::new(alice.clone(), "outline");
    let b_tree = CrdtHierarchicalGridModel::new(bob.clone(), "outline");
    let b_tree_reent = b_tree.clone();
    let tree_tok = b_tree
        .root_models()
        .add_collection_changed(Rc::new(move |e| {
            for node in e.new_items {
                assert!(b_tree_reent.node_by_id(node.id()).is_some());
            }
            if e.action == ferroui_base::collections::NotifyCollectionChangedAction::Remove {
                for node in e.old_items {
                    assert!(b_tree_reent.node_by_id(node.id()).is_none());
                }
            }
        }))
        .unwrap();

    let a_src = a_tree.to_hierarchical_source(vec![
        CrdtHierarchicalGridModel::expander_column(
            CrdtHierarchicalGridModel::readonly_text_column(
                "Name",
                "Name",
                Some(GridLength::star()),
            ),
        ),
        CrdtHierarchicalGridModel::text_column("Notes", "Notes", Some(GridLength::auto())),
    ]);
    let n1 = a_tree
        .insert_root(
            0,
            fields(&[
                ("Name", "Root".into()),
                ("Count", 42i64.into()),
                ("Weight", 3.5f64.into()),
            ]),
        )
        .unwrap();
    bob.poll().unwrap();
    let b_node = b_tree.node_by_id(&n1).unwrap();
    assert_eq!(b_node.get_i64("Count"), 42);
    assert!((b_node.get_f64("Weight") - 3.5).abs() < 1e-9);

    let a_src_of: Rc<dyn ITreeDataGridSourceOf<CrdtTreeRow>> = a_src.clone();
    let a_row_sel = TreeDataGridRowSelectionModel::new(&a_src_of);
    let row_guard = a_tree.bind_row_selection(&a_row_sel);
    a_row_sel.base().select(&IndexPath::new(0));
    bob.poll().unwrap();
    assert_eq!(
        bob.active_peers()[0].selection.items,
        vec![n1.as_str().to_owned()]
    );
    drop(row_guard);

    let a_cell_sel = TreeDataGridCellSelectionModel::new(&a_src_of);
    let cell_guard = a_tree.bind_cell_selection(&a_src, &a_cell_sel);
    a_cell_sel.set_selected_index(CellIndex::new(1, IndexPath::new(0)));
    bob.poll().unwrap();
    let range = bob.active_peers()[0]
        .selection
        .cell_range
        .clone()
        .expect("hierarchical cell selection should publish cell_range");
    assert_eq!(range.grid_id, "outline");
    assert_eq!(range.focus_row, n1.as_str());
    assert_eq!(range.focus_column, "Notes");
    drop(cell_guard);

    a_tree.remove_node(&n1).unwrap();
    bob.poll().unwrap();
    b_tree.root_models().remove_collection_changed(tree_tok);

    // 2. Flat grid re-entrant collection listener & single-op atomic MutableModelCollection::set/insert.
    let a_flat = CrdtFlatGridModel::new(alice.clone(), "sheet");
    let b_flat = CrdtFlatGridModel::new(bob.clone(), "sheet");
    let b_flat_reent = b_flat.clone();
    let flat_tok = b_flat
        .models()
        .add_collection_changed(Rc::new(move |e| {
            for r in e.new_items {
                assert!(b_flat_reent.row_by_id(r.id()).is_some());
            }
            if e.action == ferroui_base::collections::NotifyCollectionChangedAction::Remove {
                for r in e.old_items {
                    assert!(b_flat_reent.row_by_id(r.id()).is_none());
                }
            }
        }))
        .unwrap();

    let r1 = a_flat
        .append_row(fields(&[("A", "1".into()), ("B", "2".into())]))
        .unwrap();
    let r2 = a_flat
        .append_row(fields(&[("A", "10".into()), ("B", "20".into())]))
        .unwrap();
    bob.poll().unwrap();

    let ops_before = alice.with_doc(CrdtDoc::operation_count);
    let flat_models = a_flat.models();
    let mutable = flat_models.as_mutable().unwrap();
    let replacement = a_flat.row_by_id(&r2).unwrap();
    mutable.set(0, replacement.clone());
    // Multi-cell `set` commits ONE atomic op, not one per cell!
    assert_eq!(alice.with_doc(CrdtDoc::operation_count), ops_before + 1);
    assert_eq!(a_flat.row_by_id(&r1).unwrap().get_str("A"), "10");
    assert_eq!(a_flat.row_by_id(&r1).unwrap().get_str("B"), "20");

    // Drag-and-drop move (remove_at + insert existing row) restores+moves atomically in one op.
    mutable.remove_at(1);
    let ops_before_insert = alice.with_doc(CrdtDoc::operation_count);
    mutable.insert(0, replacement);
    assert_eq!(
        alice.with_doc(CrdtDoc::operation_count),
        ops_before_insert + 1
    );
    assert_eq!(a_flat.row_at(0).unwrap().id(), &r2);
    bob.poll().unwrap();
    b_flat.models().remove_collection_changed(flat_tok);
}
