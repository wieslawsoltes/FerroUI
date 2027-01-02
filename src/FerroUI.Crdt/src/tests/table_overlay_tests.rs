use crate::prelude::*;
use ferroui_base::collections::NotifyCollectionChangedAction;
use ferroui_base::data::model::{IBindableIndexer, INotifyPropertyChanged};
use ferroui_base::{BoxedValue, Point};
use ferroui_controls::{IItemsList, TableView};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

fn cells(pairs: &[(&str, CrdtValue)]) -> BTreeMap<String, CrdtValue> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

#[test]
fn crdt_table_model_emits_incremental_collection_diffs_and_in_place_cell_inpc() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "tbl-doc", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "tbl-doc", "Bob").unwrap();
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    let a_tbl = CrdtTableModel::new(alice.clone(), "orders");
    let b_tbl = CrdtTableModel::new(bob.clone(), "orders");

    let actions: Rc<RefCell<Vec<NotifyCollectionChangedAction>>> = Default::default();
    let act_c = actions.clone();
    let items_source = b_tbl.items_source();
    let token = items_source
        .list()
        .add_collection_changed(Rc::new(move |e| {
            act_c.borrow_mut().push(e.action);
        }))
        .unwrap();

    // 1. Insert two rows on Alice -> Bob sees incremental Add events.
    let r1 = a_tbl
        .append_row(cells(&[("Sku", "A-100".into()), ("Qty", 5i64.into())]))
        .unwrap();
    let r2 = a_tbl
        .append_row(cells(&[("Sku", "B-200".into()), ("Qty", 10i64.into())]))
        .unwrap();
    bob.poll().unwrap();
    assert_eq!(b_tbl.row_count(), 2);
    assert_eq!(
        actions.borrow().as_slice(),
        &[
            NotifyCollectionChangedAction::Add,
            NotifyCollectionChangedAction::Add
        ]
    );
    actions.borrow_mut().clear();

    // Verify IKeyIndexMapping stability.
    let mapping = items_source.list().key_index_mapping().unwrap();
    assert_eq!(mapping.key_from_index(0), r1.as_str());
    assert_eq!(mapping.index_from_key(r2.as_str()), 1);

    // 2. Subscribe to INotifyPropertyChanged on Bob's row 0.
    let b_row1 = b_tbl.row_by_id(&r1).unwrap();
    let prop_events: Rc<RefCell<Vec<String>>> = Default::default();
    let pe_c = prop_events.clone();
    let _sub = b_row1.property_changed().add(Rc::new(move |name: &str| {
        pe_c.borrow_mut().push(name.to_owned());
    }));

    // Alice edits cell Qty on r1 -> Bob gets ZERO collection events and exact INPC "Qty"!
    a_tbl.set_cell(&r1, "Qty", 42i64).unwrap();
    bob.poll().unwrap();
    assert!(
        actions.borrow().is_empty(),
        "single-cell edit must not rebuild collection"
    );
    assert_eq!(b_row1.get_i64("Qty"), 42);
    assert!(prop_events.borrow().iter().any(|p| p == "Qty"));

    // 3. Test IBindableIndexer two-way cell write from Bob -> replicates to Alice!
    let col_arg: Vec<BoxedValue> = vec![Rc::new("Sku".to_string())];
    let new_val: BoxedValue = Rc::new("A-100-REV".to_string());
    assert!(b_row1.set(&col_arg, Some(&new_val)).unwrap());
    alice.poll().unwrap();
    assert_eq!(a_tbl.row_by_id(&r1).unwrap().get_str("Sku"), "A-100-REV");

    // 4. Move row -> Bob sees incremental Move notification.
    a_tbl.move_row(&r2, 0).unwrap();
    bob.poll().unwrap();
    assert_eq!(
        actions.borrow().as_slice(),
        &[NotifyCollectionChangedAction::Move]
    );
    assert_eq!(b_tbl.row_at(0).unwrap().id(), &r2);

    // 5. Remove row -> Bob sees incremental Remove notification.
    a_tbl.remove_row(&r1).unwrap();
    bob.poll().unwrap();
    assert_eq!(
        actions.borrow().last(),
        Some(&NotifyCollectionChangedAction::Remove)
    );
    assert_eq!(b_tbl.row_count(), 1);

    items_source.list().remove_collection_changed(token);
}

#[test]
fn crdt_table_model_with_table_view_source_filter_and_peer_cell_presence() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "tbl-view", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "tbl-view", "Bob").unwrap();
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    let a_tbl = CrdtDataGridModel::new(alice.clone(), "inventory");
    let b_tbl = CrdtDataGridModel::new(bob.clone(), "inventory");

    let r1 = a_tbl
        .append_row(cells(&[("Name", "Apples".into()), ("Active", true.into())]))
        .unwrap();
    let r2 = a_tbl
        .append_row(cells(&[
            ("Name", "Bananas".into()),
            ("Active", false.into()),
        ]))
        .unwrap();
    let r3 = a_tbl
        .append_row(cells(&[
            ("Name", "Cherries".into()),
            ("Active", true.into()),
        ]))
        .unwrap();
    bob.poll().unwrap();

    // Bind a real TableView control and a filtered TableViewSource on Alice.
    let table_view = TableView::new();
    a_tbl.bind_table_view(&table_view);
    assert!(table_view.items_source().is_some());

    let view_source = a_tbl.table_view_source();
    view_source.filter(|item| {
        item.as_ref()
            .and_then(|b| b.downcast_ref::<CrdtTableRow>())
            .is_some_and(|row| row.get_bool("Active"))
    });
    // Only Apples (0) and Cherries (1) are visible in `view_source`.
    assert_eq!(view_source.count(), 2);

    // Bob focuses cell ("Name") on Cherries (model index 2, filtered view index 1!).
    b_tbl.set_local_cell_cursor(&r3, "Name", true).unwrap();
    alice.poll().unwrap();

    let model_cursors = a_tbl.peer_cell_cursors();
    assert_eq!(model_cursors.len(), 1);
    assert_eq!(model_cursors[0].row_index, 2);
    assert!(model_cursors[0].editing);

    let filtered_cursors = a_tbl.peer_cell_cursors_in_view(&view_source);
    assert_eq!(filtered_cursors.len(), 1);
    assert_eq!(filtered_cursors[0].row_id, r3);
    assert_eq!(filtered_cursors[0].row_index, 1);

    let _ = (r1, r2);
}

#[test]
fn presence_overlay_control_and_viewport_transform_behave_cleanly() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "ov-doc", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "ov-doc", "Bob").unwrap();
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    let overlay = PresenceOverlay::new();
    // Must never intercept local pointer clicks.
    assert!(!overlay.is_hit_test_visible());

    let xf = ViewportTransform {
        offset_x: 20.0,
        offset_y: -10.0,
        scale: 2.0,
    };
    overlay.set_viewport_transform(xf);
    let pt = xf.world_to_overlay(15.0, 25.0);
    assert_eq!(pt, Point::new(50.0, 40.0));
    assert_eq!(xf.overlay_to_world(pt), (15.0, 25.0));

    overlay.enable_interpolation(30.0);
    overlay.bind(alice.clone());

    bob.set_cursor(Some(PeerCursor::Canvas {
        x: 120.0,
        y: 240.0,
        viewport_id: None,
    }))
    .unwrap();
    alice.poll().unwrap();
    assert_eq!(overlay.active_peers().len(), 1);

    // Move Bob's cursor and step interpolation.
    bob.set_cursor(Some(PeerCursor::Canvas {
        x: 220.0,
        y: 340.0,
        viewport_id: None,
    }))
    .unwrap();
    alice.poll().unwrap();
    assert!(overlay.step_interpolation(16.0));

    // Attach cursor tracker guard on a Panel/Control and cleanly drop.
    let surface = ferroui_controls::Grid::new();
    let guard = attach_cursor_tracker(&surface.upcast(), alice, Some("canvas".into()), 16);
    drop(guard);
    overlay.detach_session();
}

#[cfg(feature = "view")]
#[test]
fn declarative_view_helpers_mount_and_react_to_presence_and_undo() {
    use ferroui_view::prelude::*;

    let hub = InMemoryHub::new();
    let owner = Owner::new_root();

    owner.with(|| {
        let alice = ReactiveCrdtSession::open("alice", "vh-doc", "Alice").unwrap();
        let bob = ReactiveCrdtSession::open("bob", "vh-doc", "Bob").unwrap();
        alice.attach_transport(hub.connect(alice.session().actor()));
        bob.attach_transport(hub.connect(bob.session().actor()));

        let ui = presence_overlay(
            alice.clone(),
            Some("main".into()),
            stack_panel()
                .child(presence_bar(alice.clone()))
                .child(undo_redo_bar(alice.clone())),
        );
        let mounted = ui.mount();

        bob.set_cursor(Some(PeerCursor::Canvas {
            x: 50.0,
            y: 75.0,
            viewport_id: Some("main".into()),
        }))
        .unwrap();
        alice.poll().unwrap();
        assert_eq!(alice.peers_signal().get().len(), 1);

        alice.session().set_register("k", "v").unwrap();
        assert!(alice.can_undo_signal().get());
        drop(mounted);
    });

    owner.dispose();
}
