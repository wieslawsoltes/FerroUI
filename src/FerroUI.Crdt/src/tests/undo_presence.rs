use crate::prelude::*;
use std::collections::BTreeMap;

fn map_of(pairs: &[(&str, CrdtValue)]) -> BTreeMap<String, CrdtValue> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

#[test]
fn conflict_free_undo_preserves_remote_overwrites_under_skip_overwritten_policy() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "undo-doc", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "undo-doc", "Bob").unwrap();
    alice.set_undo_capture_timeout_ms(0);
    bob.set_undo_capture_timeout_ms(0);
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    // Alice edits BOTH title and subtitle in one atomic transaction.
    alice
        .transact("Initial fill", |tx| {
            tx.set_register("title", "Alice Title")
                .set_register("subtitle", "Alice Subtitle");
            Ok(())
        })
        .unwrap();
    bob.poll().unwrap();

    // Bob overwrites ONLY `title`.
    bob.set_register("title", "Bob Title").unwrap();
    alice.poll().unwrap();

    // Alice hits Undo under default `SkipOverwritten`:
    // `subtitle` reverts to Null, while Bob's `title` is PRESERVED!
    let outcome = alice.undo().unwrap();
    assert_eq!(
        outcome.skipped_conflicts,
        vec!["register:title".to_string()]
    );
    assert_eq!(
        alice.get_register("title"),
        Some(CrdtValue::from("Bob Title"))
    );
    assert_eq!(alice.get_register("subtitle"), Some(CrdtValue::Null));

    // Replicate Alice's undo to Bob and verify convergence.
    bob.poll().unwrap();
    assert_eq!(
        bob.get_register("title"),
        Some(CrdtValue::from("Bob Title"))
    );
    assert_eq!(bob.get_register("subtitle"), Some(CrdtValue::Null));

    // Redo restores `subtitle` while still preserving Bob's `title`.
    alice.redo().unwrap();
    bob.poll().unwrap();
    assert_eq!(
        bob.get_register("title"),
        Some(CrdtValue::from("Bob Title"))
    );
    assert_eq!(
        bob.get_register("subtitle"),
        Some(CrdtValue::from("Alice Subtitle"))
    );

    // ForceRestore policy allows explicit unconditional revert when desired.
    alice.set_undo_policy(ConflictPolicy::ForceRestore);
    alice.set_register("title", "Alice Override").unwrap();
    bob.poll().unwrap();
    bob.set_register("title", "Bob Second").unwrap();
    alice.poll().unwrap();
    let forced = alice.undo().unwrap();
    assert!(forced.skipped_conflicts.is_empty());
    assert_eq!(
        alice.get_register("title"),
        Some(CrdtValue::from("Bob Title"))
    );
}

#[test]
fn conflict_free_undo_redo_rga_text_keeps_concurrent_remote_edits_intact() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "undo-text", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "undo-text", "Bob").unwrap();
    alice.set_undo_capture_timeout_ms(0);
    bob.set_undo_capture_timeout_ms(0);
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    alice.text_insert("body", 0, "World").unwrap();
    bob.poll().unwrap();

    // Concurrent edits: Alice prepends "Hello ", Bob appends "!".
    alice.text_insert("body", 0, "Hello ").unwrap();
    bob.text_insert("body", 5, "!").unwrap();
    alice.poll().unwrap();
    bob.poll().unwrap();
    assert_eq!(alice.get_text("body"), "Hello World!");
    assert_eq!(bob.get_text("body"), "Hello World!");

    // Alice undoes ONLY her "Hello " insertion; Bob's "!" stays intact!
    alice.undo().unwrap();
    bob.poll().unwrap();
    assert_eq!(alice.get_text("body"), "World!");
    assert_eq!(bob.get_text("body"), "World!");

    // Alice redoes her "Hello " insertion via tombstone resurrection!
    alice.redo().unwrap();
    bob.poll().unwrap();
    assert_eq!(alice.get_text("body"), "Hello World!");
    assert_eq!(bob.get_text("body"), "Hello World!");
}

#[test]
fn conflict_free_undo_counter_table_resurrection_and_move_tree() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "undo-all", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "undo-all", "Bob").unwrap();
    alice.set_undo_capture_timeout_ms(0);
    bob.set_undo_capture_timeout_ms(0);
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    // 1. Counter undo commutes with Bob's increment.
    alice.counter_add("votes", 5).unwrap();
    bob.counter_add("votes", 3).unwrap();
    alice.poll().unwrap();
    bob.poll().unwrap();
    assert_eq!(alice.get_counter("votes"), 8);
    alice.undo().unwrap();
    bob.poll().unwrap();
    assert_eq!(alice.get_counter("votes"), 3);
    assert_eq!(bob.get_counter("votes"), 3);

    // 2. Table row delete undo resurrects row WITH Bob's concurrent cell edit intact!
    let row_id = alice
        .table_insert_row(
            "grid",
            0,
            map_of(&[("Name", "Item 1".into()), ("Qty", 1i64.into())]),
        )
        .unwrap();
    bob.poll().unwrap();

    alice.table_remove_row("grid", row_id.clone()).unwrap();
    bob.table_set_cell("grid", row_id.clone(), "Qty", 99i64)
        .unwrap();
    alice.poll().unwrap();
    bob.poll().unwrap();
    assert_eq!(
        alice.with_doc(|d| d.table("grid").unwrap().live_row_ids().len()),
        0
    );

    // Alice undoes the deletion -> row reappears with Qty=99!
    alice.undo().unwrap();
    bob.poll().unwrap();
    assert_eq!(
        bob.with_doc(|d| d.table("grid").unwrap().cell(&row_id, "Qty").cloned()),
        Some(CrdtValue::Int(99))
    );

    // 3. MoveTree undo moves node back to root cycle-safely.
    let n1 = alice
        .tree_insert_node(
            "tree",
            TreeParent::Root,
            0,
            map_of(&[("Name", "Parent".into())]),
        )
        .unwrap();
    let n2 = alice
        .tree_insert_node(
            "tree",
            TreeParent::Root,
            1,
            map_of(&[("Name", "Child".into())]),
        )
        .unwrap();
    bob.poll().unwrap();

    alice
        .tree_move_node("tree", n2.clone(), TreeParent::Node(n1.clone()), 0)
        .unwrap();
    bob.poll().unwrap();
    assert_eq!(
        bob.with_doc_mut(|d| d.tree_mut("tree").index_path(&n2)),
        Some(vec![0, 0])
    );

    alice.undo().unwrap();
    bob.poll().unwrap();
    assert_eq!(
        bob.with_doc_mut(|d| d.tree_mut("tree").index_path(&n2)),
        Some(vec![1])
    );
}

#[test]
fn undo_time_window_coalescing_and_stop_capturing() {
    let session = MultiplayerSession::new("alice", "coalesce-doc", "Alice").unwrap();
    session.set_undo_capture_timeout_ms(500);
    session.set_manual_clock_ms(Some(1_000));

    session.text_insert("note", 0, "h").unwrap();
    session.set_manual_clock_ms(Some(1_100));
    session.text_insert("note", 1, "i").unwrap();
    session.set_manual_clock_ms(Some(1_200));
    session.text_insert("note", 2, "!").unwrap();
    assert_eq!(session.get_text("note"), "hi!");

    // Break group explicitly and type another word.
    session.stop_undo_capturing();
    session.set_manual_clock_ms(Some(1_250));
    session.text_insert("note", 3, " ok").unwrap();
    assert_eq!(session.get_text("note"), "hi! ok");

    // First undo reverts " ok"; second undo reverts the whole coalesced "hi!" burst!
    session.undo().unwrap();
    assert_eq!(session.get_text("note"), "hi!");
    session.undo().unwrap();
    assert_eq!(session.get_text("note"), "");
    assert!(!session.can_undo());
}

#[test]
fn presence_sequence_immunity_ttl_expiry_explicit_leave_and_interpolation() {
    let alice_id = PeerIdentity::new(ActorId::new("alice").unwrap(), "Alice").unwrap();
    let bob_id = PeerIdentity::new(ActorId::new("bob").unwrap(), "Bob").unwrap();

    let mut alice_store = PresenceStore::new("doc-p", alice_id).unwrap();
    alice_store.set_ttl_ms(1_000);
    let mut bob_store = PresenceStore::new("doc-p", bob_id).unwrap();

    let m1 = bob_store
        .set_local_cursor(Some(PeerCursor::Canvas {
            x: 10.0,
            y: 20.0,
            viewport_id: Some("main".into()),
        }))
        .unwrap();
    let m2 = bob_store
        .set_local_cursor(Some(PeerCursor::Canvas {
            x: 100.0,
            y: 200.0,
            viewport_id: Some("main".into()),
        }))
        .unwrap();

    // Deliver m2 first, then stale m1 -> sequence regression must be ignored!
    assert!(alice_store.apply_message(m2, 500).unwrap());
    assert!(!alice_store.apply_message(m1, 600).unwrap());
    let active = alice_store.active_peers_default(700);
    assert_eq!(active.len(), 1);
    assert_eq!(
        active[0].cursor,
        Some(PeerCursor::Canvas {
            x: 100.0,
            y: 200.0,
            viewport_id: Some("main".into()),
        })
    );

    // Reject NaN cursor coordinates.
    assert!(matches!(
        bob_store.set_local_cursor(Some(PeerCursor::Canvas {
            x: f64::NAN,
            y: 1.0,
            viewport_id: None,
        })),
        Err(CrdtError::InvalidValue(_))
    ));

    // CursorInterpolator smooth convergence.
    let mut interp = CursorInterpolator::new(40.0);
    interp.sync_targets(&active);
    let m3 = bob_store
        .set_local_cursor(Some(PeerCursor::Canvas {
            x: 300.0,
            y: 400.0,
            viewport_id: Some("main".into()),
        }))
        .unwrap();
    alice_store.apply_message(m3, 800).unwrap();
    interp.sync_targets(&alice_store.active_peers_default(800));
    assert!(interp.step(16.0));
    let mid = interp.cursors().next().unwrap().clone();
    assert!(mid.x > 100.0 && mid.x < 300.0);
    for _ in 0..40 {
        interp.step(16.0);
    }
    let final_c = interp.cursors().next().unwrap();
    assert!((final_c.x - 300.0).abs() < 0.1);
    assert!((final_c.y - 400.0).abs() < 0.1);

    // Monotonic TTL expiry: after 1_801ms (> 800 + 1_000), Bob expires.
    assert_eq!(alice_store.active_peers_default(1_801).len(), 0);
    assert_eq!(alice_store.prune_expired(1_801, 1_000), 1);

    // Explicit Leave clears immediately and blocks stale updates.
    let m4 = bob_store
        .set_local_cursor(Some(PeerCursor::Canvas {
            x: 5.0,
            y: 5.0,
            viewport_id: None,
        }))
        .unwrap();
    let leave = bob_store.local_leave_message();
    alice_store.apply_message(m4.clone(), 2_000).unwrap();
    assert_eq!(alice_store.active_peers_default(2_000).len(), 1);
    assert!(alice_store.apply_message(leave, 2_010).unwrap());
    assert_eq!(alice_store.active_peers_default(2_010).len(), 0);
    assert!(!alice_store.apply_message(m4, 2_020).unwrap());
}

#[test]
fn coalesced_lww_edits_across_register_map_table_and_tree_undo_without_false_conflicts() {
    let session = MultiplayerSession::new("alice", "coalesce-lww", "Alice").unwrap();
    session.set_undo_capture_timeout_ms(500);
    session.set_manual_clock_ms(Some(1_000));

    // Seed baseline state, then break coalescing group.
    session.set_register("r", "orig").unwrap();
    session.map_set("m", "k", "m0").unwrap();
    let row = session
        .table_insert_row("tbl", 0, map_of(&[("Name", "t0".into())]))
        .unwrap();
    let node = session
        .tree_insert_node("tr", TreeParent::Root, 0, map_of(&[("Title", "n0".into())]))
        .unwrap();
    session.stop_undo_capturing();

    // Rapidly drag/edit each LWW target 3 times inside the 500ms coalescing window.
    session.set_manual_clock_ms(Some(2_000));
    session.set_register("r", "r1").unwrap();
    session.set_manual_clock_ms(Some(2_050));
    session.set_register("r", "r2").unwrap();
    session.set_manual_clock_ms(Some(2_100));
    session.set_register("r", "r3").unwrap();
    session.stop_undo_capturing();

    session.map_set("m", "k", "m1").unwrap();
    session.map_set("m", "k", "m2").unwrap();
    session.stop_undo_capturing();

    session
        .table_set_cell("tbl", row.clone(), "Name", "t1")
        .unwrap();
    session
        .table_set_cell("tbl", row.clone(), "Name", "t2")
        .unwrap();
    session.stop_undo_capturing();

    session
        .tree_set_field("tr", node.clone(), "Title", "n1")
        .unwrap();
    session
        .tree_set_field("tr", node.clone(), "Title", "n2")
        .unwrap();

    // Each coalesced group undoes cleanly in ONE step with ZERO false SkipOverwritten conflicts!
    let o_tree = session.undo().unwrap();
    assert!(o_tree.skipped_conflicts.is_empty());
    assert_eq!(
        session.with_doc(|d| d
            .tree("tr")
            .unwrap()
            .fields(&node)
            .unwrap()
            .get("Title")
            .cloned()),
        Some(CrdtValue::from("n0"))
    );

    let o_tbl = session.undo().unwrap();
    assert!(o_tbl.skipped_conflicts.is_empty());
    assert_eq!(
        session.with_doc(|d| d.table("tbl").unwrap().cell(&row, "Name").cloned()),
        Some(CrdtValue::from("t0"))
    );

    let o_map = session.undo().unwrap();
    assert!(o_map.skipped_conflicts.is_empty());
    assert_eq!(
        session.with_doc(|d| d.map("m").unwrap().get("k").cloned()),
        Some(CrdtValue::from("m0"))
    );

    let o_reg = session.undo().unwrap();
    assert!(o_reg.skipped_conflicts.is_empty());
    assert_eq!(session.get_register("r"), Some(CrdtValue::from("orig")));
}

#[test]
fn move_tree_undo_honors_skip_overwritten_and_force_restore() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "tree-undo-conflict", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "tree-undo-conflict", "Bob").unwrap();
    alice.set_undo_capture_timeout_ms(0);
    bob.set_undo_capture_timeout_ms(0);
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    let a = alice
        .tree_insert_node("t", TreeParent::Root, 0, map_of(&[("Name", "A".into())]))
        .unwrap();
    let b = alice
        .tree_insert_node("t", TreeParent::Root, 1, map_of(&[("Name", "B".into())]))
        .unwrap();
    let c = alice
        .tree_insert_node("t", TreeParent::Root, 2, map_of(&[("Name", "C".into())]))
        .unwrap();
    bob.poll().unwrap();

    // Alice moves B under A, then Bob moves B under C.
    alice
        .tree_move_node("t", b.clone(), TreeParent::Node(a.clone()), 0)
        .unwrap();
    bob.poll().unwrap();
    bob.tree_move_node("t", b.clone(), TreeParent::Node(c.clone()), 0)
        .unwrap();
    alice.poll().unwrap();

    // Under default SkipOverwritten, Alice's undo skips moving B so Bob's placement under C survives!
    let skipped = alice.undo().unwrap();
    assert!(!skipped.skipped_conflicts.is_empty());
    assert_eq!(
        alice.with_doc_mut(|d| d.tree_mut("t").location(&b).map(|(p, _)| p)),
        Some(TreeParent::Node(c.clone()))
    );

    // Move B back to Root, then under ForceRestore: Alice moves B -> A, Bob moves B -> C,
    // and Alice's ForceRestore undo restores B back to Root!
    alice
        .tree_move_node("t", b.clone(), TreeParent::Root, 1)
        .unwrap();
    bob.poll().unwrap();

    alice.set_undo_policy(ConflictPolicy::ForceRestore);
    alice
        .tree_move_node("t", b.clone(), TreeParent::Node(a.clone()), 0)
        .unwrap();
    bob.poll().unwrap();
    bob.tree_move_node("t", b.clone(), TreeParent::Node(c.clone()), 0)
        .unwrap();
    alice.poll().unwrap();
    let forced = alice.undo().unwrap();
    assert!(forced.skipped_conflicts.is_empty());
    assert_eq!(
        alice.with_doc_mut(|d| d.tree_mut("t").location(&b).map(|(p, _)| p)),
        Some(TreeParent::Root)
    );
}

#[test]
fn counter_i64_min_undo_presence_validation_and_viewport_snap() {
    let session = MultiplayerSession::new("alice", "edge-presence", "Alice").unwrap();
    session.set_undo_capture_timeout_ms(0);

    // i64::MIN counter undo saturates safely without overflow panic.
    session.counter_add("big", i64::MIN).unwrap();
    session.undo().unwrap();

    // Invalid PeerStatus::Editing("") and invalid TextAnchor OpId are rejected.
    assert!(matches!(
        session.set_status(PeerStatus::Editing(String::new())),
        Err(CrdtError::InvalidIdentifier(_))
    ));
    let bad_anchor = TextAnchor {
        char_id: Some(CharId::new(OpId::new(0, "bob", 0), 0)),
        bias: AnchorBias::Left,
    };
    assert!(matches!(
        session.set_cursor(Some(PeerCursor::TextSelection {
            target_id: "notes".into(),
            anchor: bad_anchor.clone(),
            focus: bad_anchor,
        })),
        Err(CrdtError::InvalidValue(_))
    ));

    // CursorInterpolator snaps immediately when a peer switches viewports (zero cross-viewport streaking).
    let bob = PeerIdentity::new(ActorId::new("bob").unwrap(), "Bob").unwrap();
    let mut interp = CursorInterpolator::new(100.0);
    let p1 = PeerPresence {
        identity: bob.clone(),
        sequence: 1,
        cursor: Some(PeerCursor::Canvas {
            x: 10.0,
            y: 10.0,
            viewport_id: Some("vp-1".into()),
        }),
        selection: PeerSelection::default(),
        status: PeerStatus::Active,
        custom: BTreeMap::new(),
    };
    interp.sync_targets(&[p1]);
    let p2 = PeerPresence {
        identity: bob,
        sequence: 2,
        cursor: Some(PeerCursor::Canvas {
            x: 900.0,
            y: 700.0,
            viewport_id: Some("vp-2".into()),
        }),
        selection: PeerSelection::default(),
        status: PeerStatus::Active,
        custom: BTreeMap::new(),
    };
    interp.sync_targets(&[p2]);
    let snapped = interp.cursors().next().unwrap();
    assert_eq!(snapped.x, 900.0);
    assert_eq!(snapped.y, 700.0);
    assert_eq!(snapped.viewport_id.as_deref(), Some("vp-2"));
}
