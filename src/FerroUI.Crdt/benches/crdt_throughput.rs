//! Dependency-free throughput benchmark for `ferroui-crdt`.
//!
//! Run with: `cargo bench -p ferroui-crdt --bench crdt_throughput`

use ferroui_crdt::prelude::*;
use std::collections::BTreeMap;
use std::time::Instant;

fn main() {
    println!("benchmark,ops,elapsed_ms,ops_per_sec");

    // 1. LWW register commits + remote delta merge.
    let mut alice = CrdtDoc::new("alice", "bench-reg").unwrap();
    let mut bob = CrdtDoc::new("bob", "bench-reg").unwrap();
    let n_reg = 2_000usize;
    let t0 = Instant::now();
    for i in 0..n_reg {
        alice
            .set_register(format!("key_{}", i % 64), CrdtValue::Int(i as i64))
            .unwrap();
    }
    let delta = alice.changes_since(&bob.version());
    bob.merge(delta).unwrap();
    let dt = t0.elapsed().as_secs_f64();
    println!(
        "lww_register_sync,{},{:.3},{:.0}",
        n_reg,
        dt * 1000.0,
        n_reg as f64 / dt.max(1e-9)
    );

    // 2. RGA collaborative text sequential typing + concurrent peer merge.
    let mut t_alice = CrdtDoc::new("alice", "bench-text").unwrap();
    let mut t_bob = CrdtDoc::new("bob", "bench-text").unwrap();
    let n_chars = 1_000usize;
    let t0 = Instant::now();
    for i in 0..n_chars {
        t_alice.text_insert("body", i, "a").unwrap();
    }
    for i in 0..200 {
        t_bob.text_insert("body", i, "b").unwrap();
    }
    let da = t_alice.changes_since(&t_bob.version());
    let db = t_bob.changes_since(&t_alice.version());
    t_alice.merge(db).unwrap();
    t_bob.merge(da).unwrap();
    assert_eq!(t_alice.get_text("body"), t_bob.get_text("body"));
    let dt = t0.elapsed().as_secs_f64();
    println!(
        "rga_text_concurrent_merge,{},{:.3},{:.0}",
        n_chars + 200,
        dt * 1000.0,
        (n_chars + 200) as f64 / dt.max(1e-9)
    );

    // 3. Flat table 1,000-row insert + cell updates + remote merge.
    let mut g_alice = CrdtDoc::new("alice", "bench-grid").unwrap();
    let mut g_bob = CrdtDoc::new("bob", "bench-grid").unwrap();
    let n_rows = 1_000usize;
    let t0 = Instant::now();
    for i in 0..n_rows {
        let mut cells = BTreeMap::new();
        cells.insert("Name".into(), CrdtValue::String(format!("Row {i}")));
        cells.insert("Qty".into(), CrdtValue::Int(i as i64));
        g_alice.table_insert_row("items", i, cells).unwrap();
    }
    let delta = g_alice.changes_since(&g_bob.version());
    g_bob.merge(delta).unwrap();
    assert_eq!(g_bob.table("items").unwrap().live_row_ids().len(), n_rows);
    let dt = t0.elapsed().as_secs_f64();
    println!(
        "flat_grid_1k_rows_sync,{},{:.3},{:.0}",
        n_rows,
        dt * 1000.0,
        n_rows as f64 / dt.max(1e-9)
    );

    // 4. Kleppmann MoveTree concurrent reparenting.
    let mut tr_a = CrdtDoc::new("alice", "bench-tree").unwrap();
    let mut tr_b = CrdtDoc::new("bob", "bench-tree").unwrap();
    let n_nodes = 200usize;
    let t0 = Instant::now();
    let mut ids = Vec::with_capacity(n_nodes);
    for i in 0..n_nodes {
        let mut f = BTreeMap::new();
        f.insert("Name".into(), CrdtValue::String(format!("Node {i}")));
        let (id, _, _) = tr_a
            .tree_insert_node("outline", TreeParent::Root, i, f)
            .unwrap();
        ids.push(id);
    }
    tr_b.merge(tr_a.changes_since(&tr_b.version())).unwrap();
    for i in 0..(n_nodes / 2) {
        tr_a.tree_move_node(
            "outline",
            ids[i].clone(),
            TreeParent::Node(ids[n_nodes - 1 - i].clone()),
            0,
        )
        .unwrap();
        tr_b.tree_move_node(
            "outline",
            ids[n_nodes - 1 - i].clone(),
            TreeParent::Node(ids[i].clone()),
            0,
        )
        .unwrap();
    }
    let da = tr_a.changes_since(&tr_b.version());
    let db = tr_b.changes_since(&tr_a.version());
    tr_a.merge(db).unwrap();
    tr_b.merge(da).unwrap();
    assert!(tr_a.tree_mut("outline").is_acyclic());
    assert_eq!(
        tr_a.tree_mut("outline").live_nodes_preorder(),
        tr_b.tree_mut("outline").live_nodes_preorder()
    );
    let dt = t0.elapsed().as_secs_f64();
    println!(
        "move_tree_concurrent_cycles,{},{:.3},{:.0}",
        n_nodes * 2,
        dt * 1000.0,
        (n_nodes * 2) as f64 / dt.max(1e-9)
    );
}
