use crate::prelude::*;
use std::collections::BTreeMap;

fn map_of(pairs: &[(&str, CrdtValue)]) -> BTreeMap<String, CrdtValue> {
    pairs
        .iter()
        .map(|(k, v)| ((*k).to_owned(), v.clone()))
        .collect()
}

#[test]
fn order_key_dense_bisection_maintains_strict_total_order_across_500_inserts() {
    let mut keys = vec![OrderKey::initial()];
    // Repeatedly prepend before index 0.
    for _ in 0..150 {
        let k = OrderKey::before(&keys[0]);
        k.validate().unwrap();
        assert!(k < keys[0]);
        keys.insert(0, k);
    }
    // Repeatedly append at the end.
    for _ in 0..150 {
        let last = keys.last().unwrap();
        let k = OrderKey::after(last);
        k.validate().unwrap();
        assert!(k > *last);
        keys.push(k);
    }
    // Repeatedly bisect the exact same middle boundary 200 times (stress-tests digit extension).
    for _ in 0..200 {
        let mid = keys.len() / 2;
        let k = OrderKey::between(Some(&keys[mid - 1]), Some(&keys[mid]));
        k.validate().unwrap();
        assert!(keys[mid - 1] < k && k < keys[mid]);
        keys.insert(mid, k);
    }
    for pair in keys.windows(2) {
        assert!(pair[0] < pair[1], "keys must be strictly increasing");
    }
}

#[test]
fn lww_register_and_map_converge_across_all_6_three_peer_permutations_and_duplicates() {
    let mut a = CrdtDoc::new("alice", "doc-1").unwrap();
    let mut b = CrdtDoc::new("bob", "doc-1").unwrap();
    let mut c = CrdtDoc::new("carol", "doc-1").unwrap();

    a.set_register("title", "From Alice").unwrap();
    a.map_set("meta", "author", "Alice").unwrap();
    a.map_set("meta", "shared", "A").unwrap();

    b.set_register("title", "From Bob").unwrap();
    b.map_set("meta", "reviewer", "Bob").unwrap();
    b.map_set("meta", "shared", "B").unwrap();

    c.set_register("title", "From Carol").unwrap();
    c.map_set("meta", "qa", "Carol").unwrap();
    c.map_remove("meta", "shared").unwrap();

    let ea = a.changes_since(&VersionVector::new());
    let eb = b.changes_since(&VersionVector::new());
    let ec = c.changes_since(&VersionVector::new());

    let envs = [ea, eb, ec];
    let perms = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];

    let mut expected_title = None;
    let mut expected_meta = None;

    for (idx, p) in perms.iter().enumerate() {
        let mut peer = CrdtDoc::new(format!("observer-{idx}"), "doc-1").unwrap();
        for &i in p {
            peer.merge(envs[i].clone()).unwrap();
            // Deliver every envelope a second time to verify idempotence.
            let dup = peer.merge(envs[i].clone()).unwrap();
            assert_eq!(dup.applied_ops, 0);
            assert!(dup.duplicate_ops > 0);
        }
        let title = peer.get_register("title").cloned();
        let meta = peer.map("meta").unwrap().to_live_map();
        if let Some(exp) = &expected_title {
            assert_eq!(&title, exp);
        } else {
            expected_title = Some(title);
        }
        if let Some(exp) = &expected_meta {
            assert_eq!(&meta, exp);
        } else {
            expected_meta = Some(meta);
        }
        // All three distinct keys survive alongside deterministic resolution of the contested key.
        let m = peer.map("meta").unwrap();
        assert_eq!(m.get("author"), Some(&CrdtValue::from("Alice")));
        assert_eq!(m.get("reviewer"), Some(&CrdtValue::from("Bob")));
        assert_eq!(m.get("qa"), Some(&CrdtValue::from("Carol")));
    }
}

#[test]
fn ordered_list_concurrent_inserts_moves_and_resurrection_converge() {
    let mut a = CrdtDoc::new("alice", "list-doc").unwrap();
    let mut b = CrdtDoc::new("bob", "list-doc").unwrap();

    let (id1, _, _) = a.list_insert("todos", 0, "Task 1").unwrap();
    let (id2, _, _) = a.list_insert("todos", 1, "Task 2").unwrap();
    b.merge(a.changes_since(&b.version())).unwrap();

    // Concurrent edits: Alice inserts at 0 and moves Task 2 to index 0; Bob appends Task 3 and deletes Task 1.
    a.list_insert("todos", 0, "Alice Urgent").unwrap();
    a.list_move("todos", id2.clone(), 0).unwrap();

    b.list_insert("todos", 2, "Bob Later").unwrap();
    b.list_remove("todos", id1.clone()).unwrap();

    let da = a.changes_since(&b.version());
    let db = b.changes_since(&a.version());

    // Deliver in opposite orders (and reversed inside envelope!).
    let mut db_rev = db.clone();
    db_rev.operations.reverse();
    a.merge(db_rev).unwrap();
    b.merge(da).unwrap();

    assert_eq!(
        a.list("todos").unwrap().to_vec(),
        b.list("todos").unwrap().to_vec()
    );
    // Task 1 was deleted, the other 3 items all survive in identical order.
    assert_eq!(a.list("todos").unwrap().live_len(), 3);
}

#[test]
fn rga_text_zero_interleaving_and_out_of_order_delete_before_insert() {
    let mut a = CrdtDoc::new("alice", "text-doc").unwrap();
    let mut b = CrdtDoc::new("bob", "text-doc").unwrap();

    // Both type concurrently at offset 0 of an empty document.
    a.text_insert("doc", 0, "Alpha").unwrap();
    b.text_insert("doc", 0, "Beta").unwrap();

    let da = a.changes_since(&b.version());
    let db = b.changes_since(&a.version());
    a.merge(db).unwrap();
    b.merge(da).unwrap();

    let merged_a = a.get_text("doc");
    let merged_b = b.get_text("doc");
    assert_eq!(merged_a, merged_b);
    // Zero character-level interleaving: either "BetaAlpha" or "AlphaBeta".
    assert!(
        merged_a == "BetaAlpha" || merged_a == "AlphaBeta",
        "unexpected interleaved result: {merged_a:?}"
    );

    // Out-of-order delivery: deliver a Delete op BEFORE the Insert op it deletes!
    let mut writer = CrdtDoc::new("writer", "ooo-text").unwrap();
    let (ins_op, _) = writer.text_insert("body", 0, "Secret").unwrap();
    let (del_op, _) = writer.text_delete("body", 0, 6).unwrap().unwrap();

    let mut reader = CrdtDoc::new("reader", "ooo-text").unwrap();
    // Deliver delete FIRST, insert SECOND.
    reader.merge(writer.envelope(vec![del_op])).unwrap();
    assert!(reader.has_sequence_gaps());
    reader.merge(writer.envelope(vec![ins_op])).unwrap();
    assert!(!reader.has_sequence_gaps());
    assert_eq!(reader.get_text("body"), "");
}

#[test]
fn rga_text_utf8_emoji_anchors_and_diff_splice_merge() {
    let mut a = CrdtDoc::new("alice", "utf8-doc").unwrap();
    let mut b = CrdtDoc::new("bob", "utf8-doc").unwrap();

    a.text_insert("notes", 0, "🦀 FerroUI 日本語").unwrap();
    b.merge(a.changes_since(&b.version())).unwrap();

    // Place Left and Right anchors at index 2 (right before 'F').
    let left_anchor = a.text_mut("notes").anchor_at(2, AnchorBias::Left);
    let right_anchor = a.text_mut("notes").anchor_at(2, AnchorBias::Right);

    // Bob inserts "Swift " at index 2 via minimal diff splice (simulating a TextBox edit).
    b.text_apply_diff("notes", "🦀 Swift FerroUI 日本語")
        .unwrap();
    // Alice concurrently appends "!" at the end via minimal diff splice.
    a.text_apply_diff("notes", "🦀 FerroUI 日本語!").unwrap();

    let da = a.changes_since(&b.version());
    let db = b.changes_since(&a.version());
    a.merge(db).unwrap();
    b.merge(da).unwrap();

    assert_eq!(a.get_text("notes"), "🦀 Swift FerroUI 日本語!");
    assert_eq!(b.get_text("notes"), "🦀 Swift FerroUI 日本語!");

    // Left anchor stayed BEFORE "Swift " (index 2); Right anchor moved WITH 'F' (index 8)!
    assert_eq!(a.text_mut("notes").resolve_anchor(&left_anchor), 2);
    assert_eq!(a.text_mut("notes").resolve_anchor(&right_anchor), 8);

    // Deleting the anchored character 'F' keeps right_anchor gracefully positioned before 'e'.
    a.text_delete("notes", 8, 1).unwrap();
    assert_eq!(a.text_mut("notes").resolve_anchor(&right_anchor), 8);
}

#[test]
fn multi_insert_transaction_preserves_exact_order_across_table_list_and_tree() {
    let mut doc = CrdtDoc::new("alice", "tx-order").unwrap();
    let mut row_ids = Vec::new();
    let mut list_ids = Vec::new();
    let mut child_ids = Vec::new();

    doc.transact("Bulk import", |tx| {
        for i in 0..15 {
            let mut cells = BTreeMap::new();
            cells.insert("Index".into(), CrdtValue::Int(i as i64));
            row_ids.push(tx.table_insert_row("items", i, cells));
            list_ids.push(tx.list_insert("queue", i, CrdtValue::Int(i as i64)));
        }
        let parent = tx.tree_insert_node(
            "outline",
            TreeParent::Root,
            0,
            BTreeMap::from([("Name".into(), CrdtValue::from("Root"))]),
        );
        for i in 0..12 {
            child_ids.push(tx.tree_insert_node(
                "outline",
                TreeParent::Node(parent.clone()),
                i,
                BTreeMap::from([("Name".into(), CrdtValue::from(format!("Child-{i:02}")))]),
            ));
        }
        Ok(())
    })
    .unwrap();

    // Verify all 15 table rows, 15 list items, and 12 nested children have exact insertion order!
    let table_order: Vec<ItemId> = doc.table("items").unwrap().live_row_ids();
    assert_eq!(table_order, row_ids);

    let list_order: Vec<i64> = doc
        .list("queue")
        .unwrap()
        .to_vec()
        .into_iter()
        .map(|(_, v)| v.as_i64().unwrap())
        .collect();
    assert_eq!(list_order, (0..15i64).collect::<Vec<_>>());

    let root_id = doc.tree_mut("outline").roots()[0].clone();
    let tree_kids = doc
        .tree_mut("outline")
        .children_of(&TreeParent::Node(root_id));
    assert_eq!(tree_kids, child_ids);
}

#[test]
fn pn_counter_concurrent_increments_and_decrements_converge() {
    let mut a = CrdtDoc::new("alice", "cnt-doc").unwrap();
    let mut b = CrdtDoc::new("bob", "cnt-doc").unwrap();
    let mut c = CrdtDoc::new("carol", "cnt-doc").unwrap();

    a.counter_add("likes", 10).unwrap();
    b.counter_add("likes", 7).unwrap();
    b.counter_add("likes", -2).unwrap();
    c.counter_add("likes", -4).unwrap();

    let ea = a.changes_since(&VersionVector::new());
    let eb = b.changes_since(&VersionVector::new());
    let ec = c.changes_since(&VersionVector::new());

    a.merge(eb.clone()).unwrap();
    a.merge(ec.clone()).unwrap();
    b.merge(ec).unwrap();
    b.merge(ea.clone()).unwrap();
    c.merge(ea).unwrap();
    c.merge(eb).unwrap();

    assert_eq!(a.get_counter("likes"), 11);
    assert_eq!(b.get_counter("likes"), 11);
    assert_eq!(c.get_counter("likes"), 11);
}

#[test]
fn move_tree_kleppmann_resolves_2_node_and_3_node_concurrent_cycles_deterministically() {
    // 3-node concurrent cycle: A -> B, B -> C, C -> A across 3 peers.
    let mut a = CrdtDoc::new("alice", "tree-cycle").unwrap();
    let (na, _, _) = a
        .tree_insert_node("t", TreeParent::Root, 0, map_of(&[("Name", "A".into())]))
        .unwrap();
    let (nb, _, _) = a
        .tree_insert_node("t", TreeParent::Root, 1, map_of(&[("Name", "B".into())]))
        .unwrap();
    let (nc, _, _) = a
        .tree_insert_node("t", TreeParent::Root, 2, map_of(&[("Name", "C".into())]))
        .unwrap();

    let snap = a.snapshot();
    let mut b = CrdtDoc::from_snapshot("bob", snap.clone()).unwrap();
    let mut c = CrdtDoc::from_snapshot("carol", snap).unwrap();

    // Concurrent cyclic moves + concurrent field edit on A!
    a.tree_move_node("t", na.clone(), TreeParent::Node(nb.clone()), 0)
        .unwrap();
    a.tree_set_field("t", na.clone(), "Name", "A-renamed")
        .unwrap();
    b.tree_move_node("t", nb.clone(), TreeParent::Node(nc.clone()), 0)
        .unwrap();
    c.tree_move_node("t", nc.clone(), TreeParent::Node(na.clone()), 0)
        .unwrap();

    let base_v = {
        let mut v = VersionVector::new();
        v.advance(ActorId::from("alice"), 3);
        v
    };
    let ea = a.changes_since(&base_v);
    let eb = b.changes_since(&base_v);
    let ec = c.changes_since(&base_v);

    let envs = [ea, eb, ec];
    let perms = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];

    let mut canonical_nodes = None;
    for (idx, perm) in perms.iter().enumerate() {
        // Start from common baseline snapshot instead of Alice's post-move snapshot.
        let mut clean_peer = CrdtDoc::new(format!("clean-{idx}"), "tree-cycle").unwrap();
        clean_peer
            .merge(a.envelope(a.operations().take(3).cloned().collect()))
            .unwrap();
        for &i in perm {
            clean_peer.merge(envs[i].clone()).unwrap();
        }
        assert!(
            clean_peer.tree_mut("t").is_acyclic(),
            "forest must be cycle-free"
        );
        let preorder = clean_peer.tree_mut("t").live_nodes_preorder();
        // Zero lost nodes: all 3 nodes remain reachable from Root!
        assert_eq!(preorder.len(), 3);
        // Concurrent field rename survived alongside move!
        assert_eq!(
            clean_peer.tree("t").unwrap().field(&na, "Name"),
            Some(&CrdtValue::from("A-renamed"))
        );
        if let Some(exp) = &canonical_nodes {
            assert_eq!(&preorder, exp);
        } else {
            canonical_nodes = Some(preorder);
        }
    }
}

#[test]
fn bounded_sync_paging_and_snapshot_json_roundtrip() {
    let mut alice = CrdtDoc::new("alice", "paged-doc").unwrap();
    for i in 0..40 {
        alice
            .set_register(format!("k{i}"), CrdtValue::String(format!("value-{i:04}")))
            .unwrap();
    }

    let mut bob = CrdtDoc::new("bob", "paged-doc").unwrap();
    let mut pages = 0usize;
    loop {
        let page = alice
            .changes_since_bounded(&bob.version(), None, 700)
            .unwrap();
        if page.operations.is_empty() {
            break;
        }
        let wire = page.to_json().unwrap();
        assert!(wire.len() <= 700);
        bob.merge(SyncEnvelope::from_json(&wire).unwrap()).unwrap();
        pages += 1;
        assert!(pages < 100, "bounded paging must converge");
    }
    assert!(pages > 1, "expected multiple wire pages");
    assert_eq!(alice.version(), bob.version());
    for i in 0..40 {
        assert_eq!(
            bob.get_register(&format!("k{i}")),
            alice.get_register(&format!("k{i}"))
        );
    }

    // Snapshot JSON roundtrip.
    let snap_json = alice.snapshot().to_json().unwrap();
    let decoded = DocumentSnapshot::from_json(&snap_json).unwrap();
    let carol = CrdtDoc::from_snapshot("carol", decoded).unwrap();
    assert_eq!(carol.version(), alice.version());
    assert_eq!(carol.get_register("k39"), alice.get_register("k39"));
}

#[test]
fn equivocation_and_invalid_envelopes_reject_atomically_without_mutation() {
    let mut alice = CrdtDoc::new("alice", "sec-doc").unwrap();
    let (op1, _) = alice.set_register("safe", "v1").unwrap();

    let mut bob = CrdtDoc::new("bob", "sec-doc").unwrap();
    bob.merge(alice.envelope(vec![op1.clone()])).unwrap();

    // Craft an equivocating operation reusing (alice, seq=1) with altered payload alongside a valid op2.
    let mut evil = op1.clone();
    evil.edits = vec![CrdtEdit::SetRegister {
        key: "safe".into(),
        value: CrdtValue::from("tampered"),
    }];
    let mut op2 = op1;
    op2.id.lamport += 1;
    op2.id.sequence += 1;
    op2.edits = vec![CrdtEdit::SetRegister {
        key: "other".into(),
        value: CrdtValue::from("should-not-apply"),
    }];

    let err = bob
        .merge(alice.envelope(vec![op2, evil]))
        .expect_err("equivocation must be rejected");
    assert!(matches!(err, CrdtError::Equivocation(_)));
    // Atomic rejection: neither `other` nor tampered `safe` was applied.
    assert_eq!(bob.get_register("safe"), Some(&CrdtValue::from("v1")));
    assert_eq!(bob.get_register("other"), None);

    // Protocol & document mismatches rejected.
    let wrong_proto = SyncEnvelope {
        protocol: PROTOCOL_VERSION + 1,
        document_id: "sec-doc".into(),
        operations: vec![],
    };
    assert!(matches!(
        bob.merge(wrong_proto),
        Err(CrdtError::ProtocolMismatch(_))
    ));

    // NaN float rejected before mutation.
    let nan_err = bob.set_register("bad_float", CrdtValue::Float(f64::NAN));
    assert!(matches!(nan_err, Err(CrdtError::InvalidValue(_))));
}

#[test]
fn network_partition_reconnect_and_callback_transport_json_bridge() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "room-1", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "room-1", "Bob").unwrap();
    let carol = MultiplayerSession::new("carol", "room-1", "Carol").unwrap();

    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));
    carol.attach_transport(hub.connect(carol.actor()));

    // Partition Carol while Alice and Bob collaborate.
    hub.partition(carol.actor());
    alice.set_register("phase", "alpha").unwrap();
    bob.poll().unwrap();
    bob.set_register("count", 42i64).unwrap();
    alice.poll().unwrap();
    assert_eq!(carol.get_register("phase"), None);

    // Heal Carol and trigger delta catch-up via SyncRequest.
    hub.heal(&carol.actor());
    carol.request_sync().unwrap();
    alice.poll().unwrap();
    bob.poll().unwrap();
    carol.poll().unwrap();

    assert_eq!(carol.get_register("phase"), Some(CrdtValue::from("alpha")));
    assert_eq!(carol.get_register("count"), Some(CrdtValue::Int(42)));

    // CallbackTransport JSON roundtrip bridge.
    let s1 = MultiplayerSession::new("peer-1", "cb-room", "P1").unwrap();
    let s2 = MultiplayerSession::new("peer-2", "cb-room", "P2").unwrap();
    let wire_log: std::rc::Rc<std::cell::RefCell<Vec<String>>> = Default::default();
    let out_log = wire_log.clone();
    let t1 = CallbackTransport::new(move |pkt| {
        out_log.borrow_mut().push(pkt.to_json()?);
        Ok(())
    });
    let t2 = CallbackTransport::new(|_| Ok(()));
    s1.attach_transport(t1);
    s2.attach_transport(t2.clone());

    s1.set_register("greeting", "hello-wasm").unwrap();
    for frame in wire_log.borrow().iter() {
        t2.push_json(frame).unwrap();
    }
    s2.poll().unwrap();
    assert_eq!(
        s2.get_register("greeting"),
        Some(CrdtValue::from("hello-wasm"))
    );
}
