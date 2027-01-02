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
    let _table_guard = a_tbl.bind_table_view(&table_view);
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
fn table_view_bind_publishes_selection_and_edit_presence_and_handles_reentrant_listener() {
    use ferroui_controls::{
        TableViewBeginningEditEventArgs, TableViewCellEditEndingEventArgs, TableViewColumn,
        TableViewEditAction,
    };

    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "tv-pres", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "tv-pres", "Bob").unwrap();
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    let a_tbl = CrdtTableModel::new(alice.clone(), "orders");
    let b_tbl = CrdtTableModel::new(bob.clone(), "orders");

    // Re-entrant collection listener reading `b_tbl.row_by_id(...)` must NEVER panic!
    let b_tbl_reent = b_tbl.clone();
    let reent_hits = Rc::new(std::cell::Cell::new(0usize));
    let rh = reent_hits.clone();
    let tok = b_tbl.rows_list().add_collection_changed(Rc::new(move |e| {
        rh.set(rh.get() + 1);
        for item in e.new_items {
            assert!(b_tbl_reent.row_by_id(item.id()).is_some());
        }
        if e.action == NotifyCollectionChangedAction::Remove {
            for item in e.old_items {
                assert!(b_tbl_reent.row_by_id(item.id()).is_none());
            }
        }
    }));

    let r1 = a_tbl.append_row(cells(&[("Sku", "A1".into())])).unwrap();
    let r2 = a_tbl.append_row(cells(&[("Sku", "B2".into())])).unwrap();
    bob.poll().unwrap();
    assert!(reent_hits.get() >= 2);
    a_tbl.remove_row(&r1).unwrap();
    bob.poll().unwrap();
    b_tbl.rows_list().remove_collection_changed(tok);

    // Wire real TableView and verify automatic selection + BeginningEdit / CellEditEnding presence!
    let tv = TableView::new();
    let col = TableViewColumn::new();
    col.set_sort_member_path(Some("Sku".to_owned()));
    tv.columns().add(col.clone());
    let guard = a_tbl.bind_table_view(&tv);

    tv.set_selected_index(0);
    bob.poll().unwrap();
    let peers_after_sel = bob.active_peers();
    assert_eq!(peers_after_sel.len(), 1);
    assert_eq!(
        peers_after_sel[0].selection.items,
        vec![r2.as_str().to_owned()]
    );

    // Raise BeginningEdit on row r2, column Sku.
    let row_obj: BoxedValue = a_tbl.row_by_id(&r2).unwrap();
    let begin_args = TableViewBeginningEditEventArgs::new(
        Some(TableView::beginning_edit_event()),
        Some(row_obj.clone()),
        col.clone(),
    );
    tv.raise_event(&begin_args);
    bob.poll().unwrap();
    let p_edit = bob.active_peers();
    assert_eq!(
        p_edit[0].cursor,
        Some(PeerCursor::GridCell {
            grid_id: "orders".into(),
            row_id: r2.as_str().to_owned(),
            column_id: "Sku".into(),
            editing: true,
        })
    );
    assert_eq!(p_edit[0].status, PeerStatus::Editing("orders.Sku".into()));

    // Raise CellEditEnding -> editing flips to false and status returns to Active.
    let end_args = TableViewCellEditEndingEventArgs::new(
        Some(TableView::cell_edit_ending_event()),
        Some(row_obj),
        col,
        TableViewEditAction::Commit,
    );
    tv.raise_event(&end_args);
    bob.poll().unwrap();
    let p_done = bob.active_peers();
    assert_eq!(
        p_done[0].cursor,
        Some(PeerCursor::GridCell {
            grid_id: "orders".into(),
            row_id: r2.as_str().to_owned(),
            column_id: "Sku".into(),
            editing: false,
        })
    );
    assert_eq!(p_done[0].status, PeerStatus::Active);

    // Dropping guard detaches handlers cleanly.
    drop(guard);
}

#[test]
fn presence_overlay_control_headless_render_and_undo_redo_shortcuts() {
    use ferroui_base::input::{InputElement, Key, KeyEventArgs, KeyModifiers};
    use ferroui_base::media::text_formatting::testing::TextTestScope;
    use ferroui_base::media::DrawingContext;
    use ferroui_base::rendering::composition::drawing::RenderDataDrawingContext;
    use ferroui_base::{Rect, VisualImpl};

    let _render_scope = TextTestScope::new();
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "ov-doc", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "ov-doc", "Bob").unwrap();
    let carol = MultiplayerSession::new("carol", "ov-doc", "Carol").unwrap();
    let dave = MultiplayerSession::new("dave", "ov-doc", "Dave").unwrap();
    alice.set_undo_capture_timeout_ms(0);
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));
    carol.attach_transport(hub.connect(carol.actor()));
    dave.attach_transport(hub.connect(dave.actor()));

    let overlay = PresenceOverlay::new();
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

    let grid_resolved = Rc::new(std::cell::Cell::new(false));
    let gr = grid_resolved.clone();
    overlay.set_grid_cell_resolver(move |grid, row, col| {
        if grid == "orders" && row == "r1" && col == "Qty" {
            gr.set(true);
            Some(Rect::new(40.0, 80.0, 120.0, 28.0))
        } else {
            None
        }
    });
    let text_resolved = Rc::new(std::cell::Cell::new(false));
    let tr = text_resolved.clone();
    overlay.set_text_cursor_resolver(move |target, _anchor, _focus| {
        if target == "notes" {
            tr.set(true);
            Some(TextPresenceGeometry {
                selection_rects: vec![Rect::new(10.0, 30.0, 85.0, 18.0)],
                caret_rect: Rect::new(95.0, 30.0, 2.0, 18.0),
            })
        } else {
            None
        }
    });

    overlay.enable_interpolation(30.0);
    overlay.bind(alice.clone());

    // Peer 1 (Bob): Canvas cursor + selection bounds.
    bob.set_selection(PeerSelection {
        items: vec!["shape-1".into()],
        cell_range: None,
        bounds: vec![[10.0, 20.0, 100.0, 50.0]],
    })
    .unwrap();
    bob.set_cursor(Some(PeerCursor::Canvas {
        x: 120.0,
        y: 240.0,
        viewport_id: None,
    }))
    .unwrap();

    // Peer 2 (Carol): GridCell editing cursor.
    carol
        .set_cursor(Some(PeerCursor::GridCell {
            grid_id: "orders".into(),
            row_id: "r1".into(),
            column_id: "Qty".into(),
            editing: true,
        }))
        .unwrap();

    // Peer 3 (Dave): TextSelection cursor.
    dave.set_cursor(Some(PeerCursor::TextSelection {
        target_id: "notes".into(),
        anchor: TextAnchor {
            char_id: None,
            bias: AnchorBias::Left,
        },
        focus: TextAnchor {
            char_id: None,
            bias: AnchorBias::Right,
        },
    }))
    .unwrap();

    alice.poll().unwrap();
    assert_eq!(overlay.active_peers().len(), 3);

    // Move Bob's cursor and step interpolation.
    bob.set_cursor(Some(PeerCursor::Canvas {
        x: 220.0,
        y: 340.0,
        viewport_id: None,
    }))
    .unwrap();
    alice.poll().unwrap();
    assert!(overlay.step_interpolation(16.0));

    // Execute real headless PresenceOverlay::render across Canvas + GridCell + TextSelection + Bounds!
    let mut recorder = RenderDataDrawingContext::new(None);
    {
        let mut ctx = DrawingContext::new(&mut recorder);
        <PresenceOverlay as VisualImpl>::render(&overlay, &mut ctx);
    }
    assert!(
        grid_resolved.get(),
        "GridCell resolver must run during render"
    );
    assert!(
        text_resolved.get(),
        "TextSelection resolver must run during render"
    );

    // Verify attach_undo_redo_shortcuts handles Ctrl+Z, Ctrl+Y, and Cmd+Shift+Z.
    let surface = ferroui_controls::Grid::new();
    let ctrl: ferroui_base::Ref<ferroui_controls::Control> = surface.clone().upcast();
    let tracker_guard = attach_cursor_tracker(&ctrl, alice.clone(), Some("canvas".into()), 16);
    let shortcut_guard = attach_undo_redo_shortcuts(&ctrl, alice.clone());

    alice.set_register("doc_title", "v1").unwrap();
    alice.set_register("doc_title", "v2").unwrap();
    assert_eq!(alice.get_register("doc_title"), Some(CrdtValue::from("v2")));

    let mut ctrl_z = KeyEventArgs::default();
    ctrl_z.set_routed_event(Some(InputElement::key_down_event()));
    ctrl_z.key = Key::Z;
    ctrl_z.key_modifiers = KeyModifiers::CONTROL;
    ctrl.raise_event(&ctrl_z);
    assert!(ctrl_z.handled());
    assert_eq!(alice.get_register("doc_title"), Some(CrdtValue::from("v1")));

    let mut ctrl_y = KeyEventArgs::default();
    ctrl_y.set_routed_event(Some(InputElement::key_down_event()));
    ctrl_y.key = Key::Y;
    ctrl_y.key_modifiers = KeyModifiers::CONTROL;
    ctrl.raise_event(&ctrl_y);
    assert!(ctrl_y.handled());
    assert_eq!(alice.get_register("doc_title"), Some(CrdtValue::from("v2")));

    // Undo again then redo with Meta+Shift+Z (macOS Cmd+Shift+Z).
    ctrl_z.set_handled(false);
    ctrl.raise_event(&ctrl_z);
    assert_eq!(alice.get_register("doc_title"), Some(CrdtValue::from("v1")));

    let mut cmd_shift_z = KeyEventArgs::default();
    cmd_shift_z.set_routed_event(Some(InputElement::key_down_event()));
    cmd_shift_z.key = Key::Z;
    cmd_shift_z.key_modifiers = KeyModifiers::META | KeyModifiers::SHIFT;
    ctrl.raise_event(&cmd_shift_z);
    assert!(cmd_shift_z.handled());
    assert_eq!(alice.get_register("doc_title"), Some(CrdtValue::from("v2")));

    drop(shortcut_guard);
    drop(tracker_guard);
    overlay.clear_grid_cell_resolver();
    overlay.clear_text_cursor_resolver();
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

        let ui = with_undo_redo_shortcuts(
            alice.clone(),
            presence_overlay(
                alice.clone(),
                Some("main".into()),
                stack_panel()
                    .child(presence_bar(alice.clone()))
                    .child(undo_redo_bar(alice.clone())),
            ),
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
        assert_eq!(alice.undo_label_signal().get().as_deref(), Some("Set k"));
        drop(mounted);
    });

    owner.dispose();
}
