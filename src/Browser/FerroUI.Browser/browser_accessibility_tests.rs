use super::*;
use ferroui_base::threading::Dispatcher;
use ferroui_controls::automation::AutomationProperties;
use ferroui_controls::{Button, CheckBox, Control, TextBlock, TextBox};

fn state_of(control: &Control) -> NodeState {
    let peer = ControlAutomationPeer::create_peer_for_element(control);
    let mut state = NodeState::default();
    read_attributes(&peer, &mut state);
    state
}

fn aria(state: &NodeState, name: &str) -> String {
    state.states.iter().find(|(state_name, _)| *state_name == name).map(|(_, value)| value.clone()).unwrap_or_default()
}

#[test]
fn the_roles_of_the_common_control_types() {
    assert_eq!(aria_role(AutomationControlType::Button, false), Some("button"));
    assert_eq!(aria_role(AutomationControlType::CheckBox, true), Some("checkbox"));
    assert_eq!(aria_role(AutomationControlType::Edit, false), Some("textbox"));
    assert_eq!(aria_role(AutomationControlType::ListItem, false), Some("option"));
    assert_eq!(aria_role(AutomationControlType::MenuItem, true), Some("menuitemcheckbox"));
    assert_eq!(aria_role(AutomationControlType::TreeItem, false), Some("treeitem"));
    // A text is read by its text, without a role; so is a part of a control without one.
    assert_eq!(aria_role(AutomationControlType::Text, false), None);
    assert_eq!(aria_role(AutomationControlType::Thumb, false), None);
}

#[test]
fn a_named_custom_landmark_and_a_full_description() {
    use ferroui_controls::Border;
    let border = Border::new();
    AutomationProperties::set_landmark_type(&border, Some(AutomationLandmarkType::Custom));
    AutomationProperties::set_localized_landmark_type(&border, Some("Current viewers"));
    AutomationProperties::set_full_description(&border, Some("The people watching now"));
    let state = state_of(&border);
    assert_eq!(state.role, "region");
    assert_eq!(aria(&state, "aria-roledescription"), "Current viewers");
    assert_eq!(aria(&state, "aria-description"), "The people watching now");

    // Without a landmark, the name of one is not a role description.
    AutomationProperties::set_landmark_type(&border, None);
    assert_eq!(aria(&state_of(&border), "aria-roledescription"), "");
}

#[test]
fn a_dialog_has_a_named_dialog_role() {
    let control = Control::new();
    AutomationProperties::set_name(&control, Some("More Colors"));
    AutomationProperties::set_control_type_override(&control, Some(AutomationControlType::Window));
    assert_eq!(state_of(&control).role, "region");

    AutomationProperties::set_is_dialog(&control, true);
    let state = state_of(&control);
    assert_eq!(state.role, "dialog");
    assert_eq!(state.name, "More Colors");
}

#[test]
fn a_button_has_its_role_name_and_type() {
    let button = Button::new();
    AutomationProperties::set_name(&button, Some("Save"));
    AutomationProperties::set_automation_id(&button, Some("SaveButton"));
    let state = state_of(&button);
    assert_eq!(state.role, "button");
    assert_eq!(state.name, "Save");
    assert_eq!(state.text, "");
    assert_eq!(state.class_name, "Button");
    assert_eq!(state.automation_id, "SaveButton");
    assert_eq!(aria(&state, "aria-disabled"), "");
    assert_eq!(aria(&state, "aria-checked"), "");

    button.set_is_enabled(false);
    assert_eq!(aria(&state_of(&button), "aria-disabled"), "true");
}

#[test]
fn a_check_box_is_checked_through_its_toggle_state() {
    let check_box = CheckBox::new();
    AutomationProperties::set_name(&check_box, Some("Remember me"));
    assert_eq!(aria(&state_of(&check_box), "aria-checked"), "false");
    check_box.set_is_checked(Some(true));
    assert_eq!(aria(&state_of(&check_box), "aria-checked"), "true");
    check_box.set_is_three_state(true);
    check_box.set_is_checked(None);
    assert_eq!(aria(&state_of(&check_box), "aria-checked"), "mixed");
}

#[test]
fn a_text_box_shows_its_value_as_its_text() {
    let _scope = Dispatcher::unit_test_scope();
    let text_box = TextBox::new();
    AutomationProperties::set_name(&text_box, Some("User name"));
    text_box.set_text(Some("ada"));
    let state = state_of(&text_box);
    assert_eq!(state.role, "textbox");
    assert_eq!(state.name, "User name");
    assert_eq!(state.text, "ada");
    assert_eq!(aria(&state, "aria-multiline"), "");

    text_box.set_accepts_return(true);
    assert_eq!(aria(&state_of(&text_box), "aria-multiline"), "true");
}

#[test]
fn a_text_box_that_becomes_masked_is_read_again_and_has_no_text() {
    let _scope = Dispatcher::unit_test_scope();
    let text_box = TextBox::new();
    text_box.set_text(Some("synthetic fixture"));
    let peer = ControlAutomationPeer::create_peer_for_element(&text_box);
    let mut state = NodeState::default();
    read_attributes(&peer, &mut state);
    assert_eq!(state.text, "synthetic fixture");

    // The tree reads a node again only when its peer reports a property change.
    let reported = std::rc::Rc::new(std::cell::Cell::new(false));
    let flag = reported.clone();
    let _token = peer.property_changed(move |_| flag.set(true));
    text_box.set_password_char('*');
    assert!(reported.get());
    read_attributes(&peer, &mut state);
    assert_eq!(state.text, "");
}

#[test]
fn a_text_block_is_read_by_its_text() {
    let text_block = TextBlock::new();
    text_block.set_text(Some("Hello"));
    let state = state_of(&text_block);
    assert_eq!(state.role, "");
    assert_eq!(state.name, "");
    assert_eq!(state.text, "Hello");
}

#[test]
fn a_new_element_gets_its_fields_and_no_empty_states() {
    let state = NodeState {
        role: "button".into(),
        name: "Save".into(),
        bounds: [1.0, 2.0, 30.0, 40.0],
        states: vec![("aria-disabled", String::new()), ("aria-checked", "true".into())],
        class_name: "Button".into(),
        ..NodeState::default()
    };
    let json = change_json(7, Some((3, 1)), None, &state).unwrap();
    assert_eq!(
        json,
        r#"{"i":7,"p":3,"x":1,"r":"button","n":"Save","h":"","t":"","ph":"","ct":"Button","ci":"","b":[1,2,30,40],"s":{"aria-checked":"true"}}"#
    );
}

#[test]
fn a_change_sends_only_the_fields_that_changed() {
    let before = NodeState {
        role: "checkbox".into(),
        name: "Remember me".into(),
        bounds: [0.0, 0.0, 100.0, 20.0],
        states: vec![("aria-disabled", String::new()), ("aria-checked", "false".into())],
        ..NodeState::default()
    };
    let mut after = before.clone();
    assert_eq!(change_json(4, None, Some(&before), &after), None);

    after.states[1].1 = "true".into();
    after.bounds = [0.0, 10.5, 100.0, 20.0];
    assert_eq!(change_json(4, None, Some(&before), &after).unwrap(), r#"{"i":4,"b":[0,10.5,100,20],"s":{"aria-checked":"true"}}"#);

    // A state that is no longer set is sent empty: the page removes the attribute.
    let cleared = NodeState { states: vec![("aria-disabled", String::new()), ("aria-checked", String::new())], ..before.clone() };
    assert_eq!(change_json(4, None, Some(&before), &cleared).unwrap(), r#"{"i":4,"s":{"aria-checked":""}}"#);
}

#[test]
fn strings_are_escaped_for_json() {
    let mut out = String::new();
    push_json_string(&mut out, "a \"quote\", a \\ and\na line\u{1}");
    assert_eq!(out, r#""a \"quote\", a \\ and\na line\u0001""#);
}

// The work of a frame (#2215). A mirror is built here without a page: it is enabled with a frame
// already requested, so it asks nothing of the page, and a test takes the batch a frame would apply.

use ferroui_controls::testing::{TestServices, UnitTestApplication, UnitTestApplicationScope};
use ferroui_controls::{StackPanel, Window};

/// A view whose root holds `a` and `outer`; `outer` holds `b` and `inner`, `inner` holds `c` and
/// `d`: six peers with an element.
struct View {
    root: Ref<StackPanel>,
    a: Ref<Button>,
    outer: Ref<StackPanel>,
    b: Ref<Button>,
    inner: Ref<StackPanel>,
    c: Ref<Button>,
    d: Ref<Button>,
    mirror: Rc<BrowserAccessibility>,
    _window: Ref<Window>,
    _app: UnitTestApplicationScope,
}

fn button(name: &str) -> Ref<Button> {
    let button = Button::new();
    AutomationProperties::set_name(&button, Some(name));
    button
}

impl View {
    fn new() -> Self {
        let app = UnitTestApplication::start(TestServices::mock_windowing_platform());
        let window = Window::new();
        let inner = StackPanel::new();
        let c = button("c");
        let d = button("d");
        inner.children().add(c.clone());
        inner.children().add(d.clone());
        let outer = StackPanel::new();
        let b = button("b");
        outer.children().add(b.clone());
        outer.children().add(inner.clone());
        let root = StackPanel::new();
        let a = button("a");
        root.children().add(a.clone());
        root.children().add(outer.clone());

        let root_peer = ControlAutomationPeer::create_peer_for_element(&root);
        let root_key = peer_key(&root_peer);
        let mirror = Rc::new_cyclic(|this| BrowserAccessibility {
            this: this.clone(),
            top_level: window.clone().upcast(),
            top_level_id: -1,
            host: JsObject::NULL,
            on_demand: false,
            enabled: Cell::new(true),
            root: RefCell::new(Some(root_peer)),
            nodes: RefCell::new(HashMap::new()),
            ids: RefCell::new(HashMap::new()),
            next_id: Cell::new(1),
            // What turning the mirror on marks, but the focus: the root has no focus provider.
            structure_dirty: RefCell::new(HashSet::from([root_key])),
            attributes_dirty: RefCell::new(HashSet::new()),
            layout_dirty: Cell::new(true),
            bounds_queue: RefCell::new(VecDeque::new()),
            bounds_queued: RefCell::new(HashSet::new()),
            layout_bounds_budget: Cell::new(LAYOUT_BOUNDS_BUDGET_PER_FRAME),
            focus_dirty: Cell::new(false),
            focused: Cell::new(0),
            requested: Cell::new(true),
            subscriptions: RefCell::new(Vec::new()),
            walked: Cell::new(0),
            ordered: Cell::new(0),
            bounds_refreshed: Cell::new(0),
        });
        let view = Self { root, a, outer, b, inner, c, d, mirror, _window: window, _app: app };
        assert!(view.mirror.frame_batch().is_some(), "the first frame sends the tree");
        assert_eq!(view.mirror.walked.get(), 6);
        assert_eq!(view.mirror.element_count(), 6);
        view.settle();
        view
    }

    /// Runs frames until one has nothing to send, so that a test starts from a mirror that is up to date.
    fn settle(&self) {
        for _ in 0..4 {
            if self.mirror.frame_batch().is_none() {
                self.reset();
                return;
            }
        }
        panic!("the mirror sends changes in every frame");
    }

    fn reset(&self) {
        self.mirror.walked.set(0);
        self.mirror.ordered.set(0);
        self.mirror.bounds_refreshed.set(0);
    }

    fn key(control: &Control) -> usize {
        peer_key(&ControlAutomationPeer::create_peer_for_element(control))
    }

    fn mark(&self, controls: &[&Control]) {
        let mut dirty = self.mirror.structure_dirty.borrow_mut();
        for control in controls {
            dirty.insert(Self::key(control));
        }
    }

    fn id(&self, control: &Control) -> u32 {
        self.mirror.nodes.borrow()[&Self::key(control)].id
    }
}

#[test]
fn a_frame_in_which_nothing_changed_does_no_work() {
    let view = View::new();
    assert!(view.mirror.frame_batch().is_none());
    assert_eq!(view.mirror.walked.get(), 0);
    assert_eq!(view.mirror.ordered.get(), 0, "an idle frame goes through the nodes of the tree");

    // A frame for the focus alone reads the focus, not the nodes.
    view.mirror.focus_dirty.set(true);
    assert!(view.mirror.frame_batch().is_none());
    assert_eq!(view.mirror.walked.get(), 0);
    assert_eq!(view.mirror.ordered.get(), 0, "a frame for the focus goes through the nodes of the tree");

    // A layout pass reads the bounds of every node, once.
    view.mirror.layout_dirty.set(true);
    view.mirror.frame_batch();
    assert_eq!(view.mirror.walked.get(), 0);
    assert_eq!(view.mirror.ordered.get(), 7);
}

#[test]
fn a_dirty_subtree_under_a_dirty_ancestor_is_walked_once() {
    let view = View::new();
    view.mark(&[&view.outer, &view.inner, &view.c]);
    view.mirror.frame_batch();
    // `outer`, `b`, `inner`, `c` and `d`: the walk of `outer` covers `inner` and `c`.
    assert_eq!(view.mirror.walked.get(), 5);
    assert_eq!(view.mirror.element_count(), 6);
    assert!(view.mirror.structure_dirty.borrow().is_empty());
}

#[test]
fn a_peer_added_under_nested_dirty_peers_is_placed_once() {
    let view = View::new();
    let e = button("e");
    view.inner.children().add(e.clone());
    view.mark(&[&view.outer, &view.inner]);
    let batch = view.mirror.frame_batch().expect("the new element is sent");
    assert_eq!(view.mirror.walked.get(), 6);
    assert_eq!(view.mirror.element_count(), 7);
    let placed = format!("{{\"i\":{},\"p\":{},\"x\":2,", view.id(&e), view.id(&view.inner));
    assert_eq!(batch.matches(&placed).count(), 1, "{batch}");
}

#[test]
fn a_dirty_subtree_removed_with_its_dirty_parent_is_released() {
    let view = View::new();
    let removed = [view.id(&view.inner), view.id(&view.c)];
    view.outer.children().remove(&view.inner);
    // `inner` changed too: it is walked by no one, its parent no longer has it.
    view.mark(&[&view.outer, &view.inner]);
    let batch = view.mirror.frame_batch().expect("the removed elements are sent");
    // `outer` and `b`.
    assert_eq!(view.mirror.walked.get(), 2);
    assert_eq!(view.mirror.element_count(), 3);
    for id in removed {
        assert!(batch.contains(&format!("{{\"i\":{id},\"d\":1}}")), "{batch}");
    }
}

#[test]
fn a_dirty_root_walks_the_tree_once() {
    let view = View::new();
    let root: &Control = &view.root;
    view.mark(&[root, &view.outer, &view.inner, &view.c]);
    view.mirror.frame_batch();
    assert_eq!(view.mirror.walked.get(), 6);
    assert_eq!(view.mirror.element_count(), 6);
}

#[test]
fn the_highest_dirty_peers_with_missing_and_inconsistent_parents() {
    // 1 is the root; 2 and 3 are its children; 4 is under 2, 5 under 4; 6 has no node; 7 has a
    // parent with no node (8); 9 and 10 are each other's recorded parent.
    let parents: HashMap<usize, usize> = HashMap::from([(4, 2), (5, 4), (7, 8), (9, 10), (10, 9), (11, 9)]);
    let parent_of = |key: usize| parents.get(&key).copied();
    let sorted = |mut keys: Vec<usize>| {
        keys.sort_unstable();
        keys
    };

    assert_eq!(highest_dirty(HashSet::new(), 1, 12, parent_of), Vec::<usize>::new());
    assert_eq!(highest_dirty(HashSet::from([5]), 1, 12, parent_of), vec![5]);
    // The root covers everything.
    assert_eq!(highest_dirty(HashSet::from([1, 3, 4, 5]), 1, 12, parent_of), vec![1]);
    // A peer under a dirty ancestor, also two levels up, is left out; siblings are not.
    assert_eq!(sorted(highest_dirty(HashSet::from([2, 3, 4, 5]), 1, 12, parent_of)), vec![2, 3]);
    assert_eq!(sorted(highest_dirty(HashSet::from([2, 5]), 1, 12, parent_of)), vec![2]);
    // Without a node, or with a parent that has none, a peer is kept.
    assert_eq!(sorted(highest_dirty(HashSet::from([2, 6, 7]), 1, 12, parent_of)), vec![2, 6, 7]);
    // Recorded parents that form a loop end the chain after `limit` steps.
    assert_eq!(sorted(highest_dirty(HashSet::from([3, 11]), 1, 12, parent_of)), vec![3, 11]);
}

#[test]
fn is_near_viewport_respects_margin_and_empty_bounds() {
    let viewport = Rect::new(0.0, 0.0, 800.0, 600.0);
    // Inside viewport.
    assert!(is_near_viewport(Rect::new(10.0, 10.0, 100.0, 32.0), viewport, 128.0));
    // Outside viewport but within margin.
    assert!(is_near_viewport(Rect::new(0.0, 700.0, 100.0, 32.0), viewport, 128.0));
    // Far outside viewport + margin.
    assert!(!is_near_viewport(Rect::new(0.0, 900.0, 100.0, 32.0), viewport, 128.0));
    // Unlaid-out zero-size peers stay prioritized so newly shown controls are not starved.
    assert!(is_near_viewport(Rect::default(), viewport, 128.0));
}

#[test]
fn layout_bounds_refresh_spreads_across_frames_within_budget() {
    let view = View::new();
    view.mirror.layout_bounds_budget.set(2);
    view.mirror.layout_dirty.set(true);

    // Frame 1: enqueues all 6 non-root peers, refreshes at most 2 within budget.
    view.mirror.frame_batch();
    assert_eq!(view.mirror.walked.get(), 0);
    assert_eq!(view.mirror.ordered.get(), 7);
    assert_eq!(view.mirror.bounds_refreshed.get(), 2);
    assert!(view.mirror.has_pending_bounds());

    // Frame 2: drains next 2 without re-walking tree order.
    view.reset();
    view.mirror.frame_batch();
    assert_eq!(view.mirror.ordered.get(), 0);
    assert_eq!(view.mirror.bounds_refreshed.get(), 2);
    assert!(view.mirror.has_pending_bounds());

    // Frame 3: drains final 2; queue is now empty.
    view.reset();
    view.mirror.frame_batch();
    assert_eq!(view.mirror.ordered.get(), 0);
    assert_eq!(view.mirror.bounds_refreshed.get(), 2);
    assert!(!view.mirror.has_pending_bounds());

    // Frame 4: completely idle.
    view.reset();
    assert!(view.mirror.frame_batch().is_none());
    assert_eq!(view.mirror.bounds_refreshed.get(), 0);
}

#[test]
fn layout_bounds_refresh_prioritizes_near_viewport_peers() {
    let view = View::new();
    // Attach `root` to the window so `get_bounding_rectangle()` resolves a real non-zero viewport.
    view._window.set_width(800.0);
    view._window.set_height(600.0);
    view._window.set_content(Some(Rc::new(view.root.clone())));
    view._window.show();
    view.root.set_bounds(Rect::new(0.0, 0.0, 800.0, 600.0));
    view.settle();
    let root_bounds = view.mirror.root.borrow().as_ref().expect("root").get_bounding_rectangle();
    assert!(root_bounds.width > 0.0 && root_bounds.height > 0.0, "root must have non-zero viewport bounds");
    // Place `a`, `outer`, `inner`, `b` far off-screen and `c`, `d` inside the viewport.
    let far_rect = Rect::new(0.0, root_bounds.y + root_bounds.height + 5000.0, 100.0, 30.0);
    let near_rect = Rect::new(root_bounds.x + 10.0, root_bounds.y + 10.0, 100.0, 30.0);
    let far_keys = [View::key(&view.a), View::key(&view.outer), View::key(&view.inner), View::key(&view.b)];
    let near_keys = [View::key(&view.c), View::key(&view.d)];
    {
        let mut nodes = view.mirror.nodes.borrow_mut();
        for (&key, node) in nodes.iter_mut() {
            if near_keys.contains(&key) {
                node.absolute = near_rect;
            } else {
                node.absolute = far_rect;
            }
        }
    }
    view.mirror.layout_bounds_budget.set(2);
    view.mirror.layout_dirty.set(true);

    // Frame 1 should consume the 2 near-viewport peers first, leaving only the 4 far peers queued.
    view.mirror.frame_batch();
    assert_eq!(view.mirror.bounds_refreshed.get(), 2);
    let remaining: HashSet<usize> = view.mirror.bounds_queue.borrow().iter().copied().collect();
    for key in near_keys {
        assert!(!remaining.contains(&key), "near-viewport peer should refresh in frame 1");
    }
    for key in far_keys {
        assert!(remaining.contains(&key), "far off-screen peer should wait behind near-viewport peers");
    }
}
