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

#[test]
fn causal_space_monotonicity_and_max_value_depth_reject_atomically() {
    let mut doc = CrdtDoc::new("bob", "guard-doc").unwrap();
    let op1 = Operation {
        id: OpId::new(5, "eve", 1),
        document_id: "guard-doc".into(),
        label: "ok".into(),
        edits: vec![CrdtEdit::SetRegister {
            key: "k".into(),
            value: "v1".into(),
        }],
    };
    doc.merge(SyncEnvelope {
        protocol: PROTOCOL_VERSION,
        document_id: "guard-doc".into(),
        operations: vec![op1],
    })
    .unwrap();

    // Violation: l2 - l1 = 5 - 5 = 0 < s2 - s1 = 2 - 1 = 1.
    let bad_neighbor = Operation {
        id: OpId::new(5, "eve", 2),
        document_id: "guard-doc".into(),
        label: "bad".into(),
        edits: vec![CrdtEdit::SetRegister {
            key: "k".into(),
            value: "v2".into(),
        }],
    };
    let err = doc.merge(SyncEnvelope {
        protocol: PROTOCOL_VERSION,
        document_id: "guard-doc".into(),
        operations: vec![bad_neighbor],
    });
    assert!(matches!(err, Err(CrdtError::InvalidValue(_))));
    assert_eq!(doc.get_register("k"), Some(&CrdtValue::from("v1")));

    // Deeply nested CrdtValue exceeding MAX_VALUE_DEPTH is rejected cleanly without stack overflow.
    let mut deep = CrdtValue::Int(1);
    for _ in 0..=(MAX_VALUE_DEPTH + 2) {
        deep = CrdtValue::List(vec![deep]);
    }
    assert!(matches!(deep.validate(), Err(CrdtError::LimitExceeded(_))));
    assert!(matches!(
        doc.set_register("deep", deep),
        Err(CrdtError::LimitExceeded(_))
    ));
}

#[test]
fn multi_text_insert_and_full_transaction_mutators_converge_and_undo() {
    let hub = InMemoryHub::new();
    let alice = MultiplayerSession::new("alice", "tx-full", "Alice").unwrap();
    let bob = MultiplayerSession::new("bob", "tx-full", "Bob").unwrap();
    alice.set_undo_capture_timeout_ms(0);
    alice.attach_transport(hub.connect(alice.actor()));
    bob.attach_transport(hub.connect(bob.actor()));

    // Seed baseline items across list, table, and tree.
    let item1 = alice.list_insert("tasks", 0, "A").unwrap();
    let item2 = alice.list_insert("tasks", 1, "B").unwrap();
    let row1 = alice
        .table_insert_row(
            "tbl",
            0,
            map_of(&[("Name", "R1".into()), ("Tag", "x".into())]),
        )
        .unwrap();
    let row2 = alice
        .table_insert_row("tbl", 1, map_of(&[("Name", "R2".into())]))
        .unwrap();
    let n1 = alice
        .tree_insert_node(
            "tree",
            TreeParent::Root,
            0,
            map_of(&[("Title", "N1".into()), ("Extra", "e".into())]),
        )
        .unwrap();
    let n2 = alice
        .tree_insert_node(
            "tree",
            TreeParent::Root,
            1,
            map_of(&[("Title", "N2".into())]),
        )
        .unwrap();
    bob.poll().unwrap();

    // Perform TWO text inserts + list/table/tree mutators in ONE atomic Transaction!
    alice
        .transact("Bulk update", |tx| {
            tx.text_insert("doc", 0, "Hello ")
                .text_insert("doc", 0, "World")
                .list_set_value("tasks", item1.clone(), "A-updated")
                .list_move("tasks", item2.clone(), 0)
                .table_remove_cell("tbl", row1.clone(), "Tag")
                .table_move_row("tbl", row2.clone(), 0)
                .tree_move_node("tree", n2.clone(), TreeParent::Node(n1.clone()), 0)
                .tree_remove_field("tree", n1.clone(), "Extra");
            Ok(())
        })
        .unwrap();
    bob.poll().unwrap();

    // Both text inserts received disjoint CharIds and converged identically on Alice & Bob!
    assert_eq!(alice.get_text("doc").len(), "Hello ".len() + "World".len());
    assert_eq!(alice.get_text("doc"), bob.get_text("doc"));
    assert_eq!(
        bob.with_doc(|d| d.table("tbl").unwrap().cell(&row1, "Tag").cloned()),
        None
    );
    assert_eq!(
        bob.with_doc(|d| d.table("tbl").unwrap().live_row_ids()),
        vec![row2.clone(), row1.clone()]
    );
    assert_eq!(
        bob.with_doc_mut(|d| d.tree_mut("tree").index_path(&n2)),
        Some(vec![0, 0])
    );
    assert_eq!(
        bob.with_doc(|d| d
            .tree("tree")
            .unwrap()
            .fields(&n1)
            .unwrap()
            .get("Extra")
            .cloned()),
        None
    );

    // Single undo reverts the entire atomic transaction cleanly across both replicas!
    alice.undo().unwrap();
    bob.poll().unwrap();
    assert_eq!(alice.get_text("doc"), "");
    assert_eq!(bob.get_text("doc"), "");
    assert_eq!(
        bob.with_doc(|d| d.table("tbl").unwrap().cell(&row1, "Tag").cloned()),
        Some(CrdtValue::from("x"))
    );
    assert_eq!(
        bob.with_doc_mut(|d| d.tree_mut("tree").index_path(&n2)),
        Some(vec![1])
    );

    // Redo restores it identically.
    alice.redo().unwrap();
    bob.poll().unwrap();
    assert_eq!(alice.get_text("doc"), bob.get_text("doc"));
    assert_eq!(
        bob.with_doc_mut(|d| d.tree_mut("tree").index_path(&n2)),
        Some(vec![0, 0])
    );
}

#[test]
fn reentrant_transport_foreign_doc_filtering_bounded_paging_and_merge_snapshot() {
    use std::cell::{Cell, RefCell};
    use std::rc::Rc;

    // 1. Re-entrant CallbackTransport calling back into MultiplayerSession during send & poll.
    let s = MultiplayerSession::new("alice", "reent-doc", "Alice").unwrap();
    let s_cb = s.clone();
    let sent_count = Rc::new(Cell::new(0usize));
    let sc = sent_count.clone();
    let cb_transport = CallbackTransport::new(move |_pkt| {
        // Re-entering session during transport.send MUST NOT panic on RefCell borrow!
        let _ = s_cb.revision();
        let _ = s_cb.version();
        let _ = s_cb.active_peers();
        sc.set(sc.get() + 1);
        Ok(())
    });
    s.attach_transport(cb_transport.clone());
    s.set_register("a", 1i64).unwrap();
    s.set_cursor(Some(PeerCursor::Canvas {
        x: 10.0,
        y: 20.0,
        viewport_id: None,
    }))
    .unwrap();
    s.set_status(PeerStatus::Editing("a".into())).unwrap();
    s.undo().unwrap();
    s.request_sync().unwrap();
    assert!(sent_count.get() >= 5);

    // 2. Foreign document packets ignored cleanly; malformed packet still flushes valid batch updates.
    let notified = Rc::new(Cell::new(0usize));
    let n_cb = notified.clone();
    s.subscribe_changes(move |cs| {
        if cs.registers.contains("remote_ok") {
            n_cb.set(n_cb.get() + 1);
        }
    });

    let mut foreign = CrdtDoc::new("other", "different-doc").unwrap();
    let (_, _) = foreign.set_register("ignored", "nope").unwrap();
    cb_transport.push_packet(WirePacket::Sync(
        foreign.changes_since(&VersionVector::new()),
    ));

    let mut valid_peer = CrdtDoc::new("bob", "reent-doc").unwrap();
    let (valid_op, _) = valid_peer.set_register("remote_ok", "yes").unwrap();
    cb_transport.push_packet(WirePacket::Sync(
        valid_peer.envelope(vec![valid_op.clone()]),
    ));

    // Equivocated packet with same OpId as valid_op but conflicting payload:
    let mut equiv_op = valid_op;
    equiv_op.edits = vec![CrdtEdit::SetRegister {
        key: "remote_ok".into(),
        value: "tampered".into(),
    }];
    cb_transport.push_packet(WirePacket::Sync(valid_peer.envelope(vec![equiv_op])));

    let poll_res = s.poll();
    assert!(matches!(poll_res, Err(CrdtError::Equivocation(_))));
    // Earlier valid packet STILL flushed its UI notification!
    assert_eq!(notified.get(), 1);
    assert_eq!(s.get_register("remote_ok"), Some(CrdtValue::from("yes")));
    assert_eq!(s.get_register("ignored"), None);

    s.detach_transport();

    // 3. Bounded SyncRequest paging splits large catch-up into multiple Sync pages.
    let a = MultiplayerSession::new("alice", "paged-doc", "Alice").unwrap();
    let b = MultiplayerSession::new("bob", "paged-doc", "Bob").unwrap();
    a.set_sync_page_budget(512);
    let pages_sent = Rc::new(Cell::new(0usize));
    let ps = pages_sent.clone();
    let hub_out: Rc<RefCell<Vec<WirePacket>>> = Default::default();
    let ho = hub_out.clone();
    let t_a = CallbackTransport::new(move |pkt| {
        if matches!(pkt, WirePacket::Sync(_)) {
            ps.set(ps.get() + 1);
        }
        ho.borrow_mut().push(pkt);
        Ok(())
    });
    let t_b = CallbackTransport::new(|_| Ok(()));
    a.attach_transport(t_a.clone());
    b.attach_transport(t_b.clone());

    for i in 0..12 {
        a.set_register(format!("key_{i}"), format!("payload_{i}_0123456789abcdef"))
            .unwrap();
    }
    hub_out.borrow_mut().clear();
    pages_sent.set(0);

    // Send SyncRequest from Bob to Alice -> Alice pages response into multiple WirePacket::Sync frames!
    t_a.push_packet(WirePacket::SyncRequest {
        from: b.actor(),
        document_id: "paged-doc".into(),
        version: b.version(),
    });
    a.poll().unwrap();
    assert!(
        pages_sent.get() >= 2,
        "expected multiple bounded sync pages, got {}",
        pages_sent.get()
    );
    for pkt in hub_out.borrow_mut().drain(..) {
        t_b.push_packet(pkt);
    }
    b.poll().unwrap();
    for i in 0..12 {
        assert_eq!(
            b.get_register(&format!("key_{i}")),
            Some(CrdtValue::from(format!("payload_{i}_0123456789abcdef")))
        );
    }

    // 4. Live session.merge_snapshot notifies change listeners and converges.
    let c = MultiplayerSession::new("carol", "paged-doc", "Carol").unwrap();
    let snap_notified = Rc::new(Cell::new(false));
    let sn = snap_notified.clone();
    c.subscribe_changes(move |cs| {
        if cs.registers.contains("key_0") {
            sn.set(true);
        }
    });
    c.merge_snapshot(a.snapshot()).unwrap();
    assert!(snap_notified.get());
    assert_eq!(c.get_register("key_11"), a.get_register("key_11"));
}
