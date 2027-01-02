use crate::prelude::*;
use ferroui_view::prelude::*;
use std::cell::{Cell, RefCell};
use std::rc::Rc;

#[test]
fn glitch_free_batched_remote_merge_and_fine_grained_isolation() {
    let hub = InMemoryHub::new();
    let owner = Owner::new_root();

    owner.with(|| {
        let alice = ReactiveCrdtSession::open("alice", "sig-doc", "Alice").unwrap();
        let bob = ReactiveCrdtSession::open("bob", "sig-doc", "Bob").unwrap();
        alice.attach_transport(hub.connect(alice.session().actor()));
        bob.attach_transport(hub.connect(bob.session().actor()));

        let a_first = alice.signal("first", String::new());
        let a_last = alice.signal("last", String::new());
        let b_first = bob.signal("first", String::new());
        let b_last = bob.signal("last", String::new());
        let b_unrelated = bob.signal("unrelated", 0i64);

        let full_name_runs = Rc::new(Cell::new(0usize));
        let observed_pairs = Rc::new(RefCell::new(Vec::<(String, String)>::new()));
        let runs_c = full_name_runs.clone();
        let pairs_c = observed_pairs.clone();
        effect(move || {
            let f = b_first.get();
            let l = b_last.get();
            runs_c.set(runs_c.get() + 1);
            pairs_c.borrow_mut().push((f, l));
        });

        let unrelated_runs = Rc::new(Cell::new(0usize));
        let ur_c = unrelated_runs.clone();
        effect(move || {
            let _ = b_unrelated.get();
            ur_c.set(ur_c.get() + 1);
        });

        assert_eq!(full_name_runs.get(), 1);
        assert_eq!(unrelated_runs.get(), 1);

        // Alice commits BOTH first and last in ONE atomic transaction!
        alice
            .session()
            .transact("Set full name", |tx| {
                tx.set_register("first", "Ada")
                    .set_register("last", "Lovelace");
                Ok(())
            })
            .unwrap();
        assert_eq!(a_first.get(), "Ada");
        assert_eq!(a_last.get(), "Lovelace");

        // Bob merges in one batch -> full_name effect runs ONCE (never sees glitchy ("Ada", ""))
        // AND unrelated effect runs ZERO additional times!
        bob.poll().unwrap();
        assert_eq!(full_name_runs.get(), 2);
        assert_eq!(
            observed_pairs.borrow().last().unwrap(),
            &("Ada".to_string(), "Lovelace".to_string())
        );
        assert_eq!(unrelated_runs.get(), 1);
    });

    owner.dispose();
}

#[test]
fn two_way_signal_and_rga_text_binding_roundtrip_without_echo_loops() {
    let hub = InMemoryHub::new();
    let owner = Owner::new_root();

    owner.with(|| {
        let alice = ReactiveCrdtSession::open("alice", "tw-doc", "Alice").unwrap();
        let bob = ReactiveCrdtSession::open("bob", "tw-doc", "Bob").unwrap();
        alice.attach_transport(hub.connect(alice.session().actor()));
        bob.attach_transport(hub.connect(bob.session().actor()));

        let a_title = alice.signal("title", "Init".to_string());
        let b_title = bob.signal("title", "Init".to_string());

        // Wire two-way adapters on both peers (exact code path used by text_box().text(s.two_way())).
        let _a_tw = a_title.two_way();
        let _b_tw = b_title.two_way();

        let a_ops_before = alice.session().with_doc(CrdtDoc::operation_count);
        // Simulate a FerroUI control updating Alice's inner Signal directly (as TwoWay does on user input).
        a_title
            .signal()
            .set_if_changed("Edited In TextBox".to_string());
        assert_eq!(
            alice.session().with_doc(CrdtDoc::operation_count),
            a_ops_before + 1
        );

        // Bob receives the update -> Bob's inner Signal updates AND Bob emits ZERO echo ops!
        let b_ops_before = bob.session().with_doc(CrdtDoc::operation_count);
        bob.poll().unwrap();
        assert_eq!(b_title.get(), "Edited In TextBox");
        assert_eq!(
            bob.session().with_doc(CrdtDoc::operation_count),
            b_ops_before + 1,
            "remote merge must not echo a new local op back"
        );

        // Now test CrdtTextSignal two_way minimal-diff merging of two concurrent TextBox edits!
        let a_notes = alice.text("notes", "World");
        bob.poll().unwrap();
        let b_notes = bob.text("notes", "");
        let _a_ntw = a_notes.two_way();
        let _b_ntw = b_notes.two_way();

        // Simulate two users concurrently editing the same TextBox!
        a_notes.signal().set_if_changed("Hello World".to_string());
        b_notes.signal().set_if_changed("World!".to_string());

        alice.poll().unwrap();
        bob.poll().unwrap();
        assert_eq!(a_notes.get(), "Hello World!");
        assert_eq!(b_notes.get(), "Hello World!");
    });

    owner.dispose();
}

#[test]
fn counter_list_map_key_signal_undo_and_presence_signals() {
    let hub = InMemoryHub::new();
    let owner = Owner::new_root();

    owner.with(|| {
        let alice = ReactiveCrdtSession::open("alice", "multi-sig", "Alice").unwrap();
        let bob = ReactiveCrdtSession::open("bob", "multi-sig", "Bob").unwrap();
        alice.session().set_undo_capture_timeout_ms(0);
        alice.attach_transport(hub.connect(alice.session().actor()));
        bob.attach_transport(hub.connect(bob.session().actor()));

        let a_cnt = alice.counter("score");
        let b_cnt = bob.counter("score");
        let a_list = alice.list::<String>("items");
        let b_list = bob.list::<String>("items");
        let a_map = alice.map::<i64>("settings");
        let b_map = bob.map::<i64>("settings");
        let b_zoom = b_map.key_signal("zoom", 100);
        let b_fps = b_map.key_signal("fps", 60);

        let fps_runs = Rc::new(Cell::new(0usize));
        let fps_c = fps_runs.clone();
        effect(move || {
            let _ = b_fps.get();
            fps_c.set(fps_c.get() + 1);
        });
        assert_eq!(fps_runs.get(), 1);

        a_cnt.increment(5).unwrap();
        b_cnt.increment(3).unwrap();
        let item_id = a_list.push("First".to_string()).unwrap();
        a_map.set("zoom", 150).unwrap();

        alice.poll().unwrap();
        bob.poll().unwrap();

        assert_eq!(b_cnt.get(), 8);
        assert_eq!(b_list.values(), vec!["First".to_string()]);
        assert_eq!(b_zoom.get(), 150);
        // Fine-grained per-key isolation: changing "zoom" did NOT wake "fps"!
        assert_eq!(fps_runs.get(), 1);

        // Undo reactivity.
        assert!(alice.can_undo_signal().get());
        assert!(!alice.can_redo_signal().get());
        alice.undo().unwrap(); // undoes map.set("zoom", 150)
        assert!(alice.can_redo_signal().get());
        bob.poll().unwrap();
        assert_eq!(b_zoom.get(), 100);

        // Presence reactivity & peer_count memo.
        let count_memo = bob.peer_count();
        assert_eq!(count_memo.get(), 0);
        alice
            .set_cursor(Some(PeerCursor::Canvas {
                x: 42.0,
                y: 84.0,
                viewport_id: None,
            }))
            .unwrap();
        bob.poll().unwrap();
        assert_eq!(count_memo.get(), 1);
        assert_eq!(bob.peers_signal().get()[0].identity.display_name, "Alice");

        let _ = item_id;
    });

    owner.dispose();
}

#[test]
fn owner_disposal_detaches_watchers_and_context_hooks_work() {
    let session = MultiplayerSession::new("alice", "hook-doc", "Alice").unwrap();
    let root = Owner::new_root();

    let rx = root.with(|| {
        let rx = ReactiveCrdtSession::from_session(session.clone());
        provide_crdt_session(rx.clone());
        rx
    });

    // Mount a child scope using context + hooks, then dispose it.
    let child = root.with(Owner::new);
    child.with(|| {
        let ctx = use_crdt_session();
        let s = ctx.signal("ephemeral", 1i64);
        s.set(2);
        assert_eq!(s.get(), 2);
    });
    child.dispose();

    // Subsequent mutations on the underlying session must not panic on disposed child signals!
    session.set_register("ephemeral", 99i64).unwrap();
    assert_eq!(
        rx.session().get_register("ephemeral"),
        Some(CrdtValue::Int(99))
    );

    // Verify use_crdt_* hooks inside a real `rerender` component!
    let rendered_titles = Rc::new(RefCell::new(Vec::<String>::new()));
    let rt = rendered_titles.clone();
    let el = root.with(move || {
        rerender(move || {
            let title = use_crdt_signal("comp_title", "Hello".to_string());
            let _notes = use_crdt_text("comp_notes", "");
            let _cnt = use_crdt_counter("comp_cnt");
            let _peers = use_crdt_presence();
            let _undo = use_crdt_undo();
            rt.borrow_mut().push(title.get());
            text_block().text(title)
        })
    });
    let mounted = root.with(|| el.mount());
    assert_eq!(rendered_titles.borrow().as_slice(), &["Hello"]);
    session.set_register("comp_title", "Updated").unwrap();
    assert_eq!(rendered_titles.borrow().as_slice(), &["Hello", "Updated"]);
    drop(mounted);

    root.dispose();
}
