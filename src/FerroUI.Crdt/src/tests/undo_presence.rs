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
