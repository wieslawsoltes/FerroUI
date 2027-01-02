//! Live Rust <-> Lean 4 differential oracle tests, conformance replay, and end-to-end
//! FerroUI layout/focus/state-machine/XAML verification tests for `ferroui-verified`.

use crate::convergence::{
    composed_layout_extent, run_convergence, verify_layout_convergence, ConvergenceStatus, LayoutConvergenceSpec,
    LayoutPassState,
};
use crate::focus::{
    handled_events_too_fires, progpu_modifiers_to_ferro, remap_ferro_key_modifiers, remap_progpu_modifiers,
    route_key_event, tab_step_index, FocusNode, KeyRouteOutcome, KeyRoutingInput, KeyShortcutSpec,
    VerifiedFocusRouter, VerifiedModalFocusController, VerifiedNavMode,
};
use crate::layout::{
    arrange_dock, arrange_grid, arrange_stack, arrange_wrap, check_contained_in,
    check_ferro_rects_contained_and_non_overlapping, check_non_overlapping, check_non_overlapping_bool,
    try_arrange_dock, try_arrange_stack, verify_panel_children_non_overlapping, DockSide, GridCellSpec, LayoutRect,
    LayoutViolation, ProGpuClipRect,
};
use crate::state_machine::{
    attach_verified_visual_states, go_to_verified_state, visual_transition_score, CustomStateMachineSpec,
    CustomTransitionRule, OrthogonalGroupStateMap, StateMachineViolation, VerifiedCustomMachine, VerifiedMachineDriver,
};
use crate::verified_bindings::{
    find_state_machine_desc, AsyncViewEvent, AsyncViewState, CommonControlEvent, CommonControlState,
    FocusVisualEvent, FocusVisualState, ModalDialogEvent, ModalDialogState, VerifiedStateMachine, WizardFlowEvent,
    WizardFlowState, ALL_VERIFIED_STATE_MACHINES, CERTIFIED_THEOREMS, GENERATED_LAYOUT_AND_FOCUS_XAML,
    GENERATED_STATE_MACHINES_XAML, LAYOUT_MAX_PASSES, VERIFIED_XAML_NAMESPACE,
};
use crate::xaml_bindings::{LiveTreeViolation, VerifiedSpec, VerifiedXamlBinder, XamlSpecViolation};
use ferroui_base::input::{InputElement, KeyModifiers, KeyboardNavigation, KeyboardNavigationMode};
use ferroui_base::layout::{Layoutable, Orientation};
use ferroui_base::{Rect, Ref, Size, Visual};
use ferroui_controls::{
    Border, Button, ColumnDefinition, Control, Dock, DockPanel, Grid, GridLength, Panel, RowDefinition, StackPanel,
    UserControl, VisualStateManager, WrapPanel,
};
use std::io::Write;
use std::path::PathBuf;
use std::process::{Command, Stdio};

fn formal_dir() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../..").join("formal")
}

fn query_lean_oracle(queries: &[String]) -> Option<Vec<String>> {
    let dir = formal_dir();
    if !dir.join("Oracle.lean").is_file() {
        if std::env::var("FERROUI_REQUIRE_LEAN_ORACLE").ok().as_deref() == Some("1") {
            panic!("formal/Oracle.lean not found at {}", dir.display());
        }
        return None;
    }
    let mut child = match Command::new("lake")
        .args(["env", "lean", "--run", "Oracle.lean"])
        .current_dir(&dir)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
    {
        Ok(c) => c,
        Err(err) => {
            if std::env::var("FERROUI_REQUIRE_LEAN_ORACLE").ok().as_deref() == Some("1") {
                panic!("Failed to spawn Lean oracle: {err}");
            }
            return None;
        }
    };
    {
        let mut stdin = child.stdin.take().expect("oracle stdin");
        for q in queries {
            writeln!(stdin, "{q}").expect("write oracle query");
        }
    }
    let out = child.wait_with_output().expect("wait oracle");
    assert!(
        out.status.success(),
        "ferroui-oracle failed ({:?}): {}",
        out.status,
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stdout).expect("utf8 oracle output");
    let lines: Vec<String> = text.lines().map(|l| l.trim().to_string()).filter(|l| !l.is_empty()).collect();
    assert_eq!(lines.len(), queries.len(), "oracle response count mismatch");
    Some(lines)
}

#[test]
fn replay_lean_conformance_vectors_verified_specs() {
    let json_path = formal_dir().join("conformance_vectors.json");
    let text = std::fs::read_to_string(&json_path)
        .unwrap_or_else(|e| panic!("failed to read {}: {e}", json_path.display()));
    let root: serde_json::Value = serde_json::from_str(&text).expect("valid conformance JSON");
    let vs = &root["verifiedSpecs"];
    assert!(vs.is_object(), "missing verifiedSpecs section in conformance_vectors.json");

    let stack = arrange_stack(false, 8, 120, &[30, 40, 50]);
    assert_eq!(
        check_non_overlapping_bool(stack.rects()),
        vs["stackArrangeNonOverlapping"].as_bool().unwrap()
    );

    let dock = arrange_dock(
        LayoutRect::new(0, 0, 400, 300),
        true,
        &[
            (DockSide::Top, 400, 40),
            (DockSide::Left, 100, 260),
            (DockSide::Bottom, 300, 30),
            (DockSide::Right, 80, 230),
            (DockSide::Left, 10, 10),
        ],
    );
    assert_eq!(
        check_non_overlapping_bool(dock.rects()),
        vs["dockArrangeNonOverlapping"].as_bool().unwrap()
    );
    assert_eq!(dock.rects().len() as u64, vs["dockArrangeRectCount"].as_u64().unwrap());
    assert!(check_contained_in(dock.rects(), LayoutRect::new(0, 0, 400, 300)).is_ok());

    let grid = arrange_grid(&[50, 60], &[100, 120], &[GridCellSpec::new(0, 0, 1, 1), GridCellSpec::new(0, 1, 1, 1)])
        .expect("disjoint grid cells");
    assert_eq!(
        grid.rects()[0].is_disjoint(grid.rects()[1]),
        vs["gridDisjointNonOverlapping"].as_bool().unwrap()
    );

    let wrap = arrange_wrap(4, 6, &[&[(40, 20), (50, 30)], &[(60, 25)]]);
    assert_eq!(
        check_non_overlapping_bool(wrap.rects()),
        vs["wrapArrangeNonOverlapping"].as_bool().unwrap()
    );

    let (ac_state, ac_status) = run_convergence(|_| 0, LayoutPassState::new(3, 2, LAYOUT_MAX_PASSES));
    assert_eq!(ac_status, ConvergenceStatus::Converged);
    assert_eq!(ac_state.pass_count as u64, vs["acyclicConvergedPasses"].as_u64().unwrap());

    let (desc_state, desc_status) =
        run_convergence(|n| n.saturating_sub(1), LayoutPassState::new(2, 1, LAYOUT_MAX_PASSES));
    assert_eq!(desc_status, ConvergenceStatus::Converged);
    assert_eq!(desc_state.pass_count as u64, vs["descentConvergedPasses"].as_u64().unwrap());

    let (_, cyc_status) = run_convergence(|_| 1, LayoutPassState::new(1, 0, LAYOUT_MAX_PASSES));
    assert_eq!(
        cyc_status == ConvergenceStatus::BudgetExhausted,
        vs["cyclicBudgetExhausted"].as_bool().unwrap()
    );

    assert_eq!(
        tab_step_index(VerifiedNavMode::Cycle, true, 4, Some(3)).unwrap() as u64,
        vs["cycleWrapForwardFromLast"].as_u64().unwrap()
    );
    assert_eq!(
        tab_step_index(VerifiedNavMode::Cycle, false, 4, Some(0)).unwrap() as u64,
        vs["cycleWrapBackwardFromZero"].as_u64().unwrap()
    );
    assert_eq!(
        tab_step_index(VerifiedNavMode::Contained, true, 4, Some(3)).is_none(),
        vs["containedStopAtEnd"].as_bool().unwrap()
    );

    let ime_out = route_key_event(
        &[KeyShortcutSpec { shortcut_id: 1, key_code: 9, modifier_mask: 0 }],
        KeyRoutingInput {
            is_composing: true,
            key_code: 9,
            modifier_mask: 0,
            tunnel_handled: false,
            bubble_handled: false,
            is_nav_key: true,
        },
    );
    assert_eq!(ime_out == KeyRouteOutcome::ImeProcessed, vs["imeBlocksNavigation"].as_bool().unwrap());
    assert_eq!(remap_progpu_modifiers(1) as u64, vs["progpuRemapAltToShiftBit"].as_u64().unwrap());

    assert_eq!(
        ALL_VERIFIED_STATE_MACHINES.len() as u64,
        vs["verifiedStateMachineCount"].as_u64().unwrap()
    );
    assert!(vs["allStateMachinesWellFormed"].as_bool().unwrap());

    let modal_end = ModalDialogState::initial().run_trace(&[ModalDialogEvent::BeginOpen, ModalDialogEvent::Opened]);
    assert_eq!(modal_end.is_focus_trap_active(), vs["modalOpenFocusTrap"].as_bool().unwrap());

    let wizard_end = WizardFlowState::initial().run_trace(&[
        WizardFlowEvent::Next,
        WizardFlowEvent::Next,
        WizardFlowEvent::Apply,
        WizardFlowEvent::ApplySucceeded,
    ]);
    assert_eq!(wizard_end.xaml_name(), vs["wizardCompleteTrace"].as_str().unwrap());
}

#[test]
fn differential_verified_specs_against_lean_oracle() {
    let queries = vec![
        "verified_stack_nonoverlap 0 8 100 20,30,40".to_string(),
        "verified_dock_nonoverlap 400 300 1".to_string(),
        "verified_conv_steps 3 2 0".to_string(),
        "verified_conv_steps 1 0 1".to_string(),
        "verified_tab_step 1 1 4 3".to_string(),
        "verified_tab_step 1 0 4 0".to_string(),
        "verified_tab_step 2 1 4 3".to_string(),
        "verified_key_route 1 0 0 1".to_string(),
        "verified_key_route 0 1 0 1".to_string(),
        "verified_progpu_mod 1".to_string(),
        "verified_progpu_mod 4".to_string(),
        "verified_sm_step CommonControl Disabled PointerPress".to_string(),
        "verified_sm_step CommonControl Disabled Enable".to_string(),
        "verified_sm_step ModalDialog Open BeginClose".to_string(),
        "verified_sm_step WizardFlow Review Apply".to_string(),
    ];

    if let Some(lines) = query_lean_oracle(&queries) {
        assert_eq!(lines[0], "1 3");
        assert_eq!(lines[1], "1 5");
        assert_eq!(lines[2], "1 converged");
        assert_eq!(lines[3], "10 budget_exhausted");
        assert_eq!(lines[4], "0");
        assert_eq!(lines[5], "3");
        assert_eq!(lines[6], "none");
        assert_eq!(lines[7], "ime_processed");
        assert_eq!(lines[8], "handled_in_tunnel");
        assert_eq!(lines[9], "4");
        assert_eq!(lines[10], "1");
        assert_eq!(lines[11], "none");
        assert_eq!(lines[12], "Normal");
        assert_eq!(lines[13], "Closing");
        assert_eq!(lines[14], "Applying");
    }

    // Exhaustive ProGPU 6-bit modifier involution parity across all 64 masks.
    for m in 0u8..64 {
        let remapped = remap_progpu_modifiers(m);
        assert!(remapped < 64);
        assert_eq!(remap_progpu_modifiers(remapped), m);
    }
    assert_eq!(composed_layout_extent(20, 100, 5, 4, 10), 28);
    assert!(CERTIFIED_THEOREMS.len() >= 17);
}

#[test]
fn live_ferroui_panels_satisfy_verified_layout_and_convergence() {
    let _scope = ferroui_base::threading::Dispatcher::unit_test_scope();
    // 1. Live StackPanel convergence & pairwise non-overlap
    let stack = StackPanel::new();
    stack.set_orientation(Orientation::Vertical);
    stack.set_spacing(6.0);
    for h in [24.0, 32.0, 40.0] {
        let item = Border::new();
        item.set_width(120.0);
        item.set_height(h);
        stack.children().add(item.upcast::<Control>());
    }
    let stack_lay: Ref<Layoutable> = stack.clone().upcast();
    let report = verify_layout_convergence(&stack_lay, Size::new(200.0, 200.0), LayoutConvergenceSpec::default());
    assert_eq!(report.status, ConvergenceStatus::Converged);
    assert!(report.fixed_point_verified);
    assert!(report.passes_executed <= LAYOUT_MAX_PASSES);
    let stack_panel: Ref<Panel> = stack.upcast();
    let witness = verify_panel_children_non_overlapping(&stack_panel).expect("StackPanel children non-overlapping");
    assert_eq!(witness.rect_count(), 3);

    // 2. Live DockPanel convergence & pairwise non-overlap
    let dock = DockPanel::new();
    dock.set_last_child_fill(true);
    let top = Border::new();
    top.set_height(30.0);
    DockPanel::set_dock(&top.clone().upcast(), Dock::Top);
    let left = Border::new();
    left.set_width(60.0);
    DockPanel::set_dock(&left.clone().upcast(), Dock::Left);
    let center = Border::new();
    dock.children().add(top.upcast::<Control>());
    dock.children().add(left.upcast::<Control>());
    dock.children().add(center.upcast::<Control>());
    let dock_lay: Ref<Layoutable> = dock.clone().upcast();
    let dock_rep = verify_layout_convergence(&dock_lay, Size::new(320.0, 240.0), LayoutConvergenceSpec::default());
    assert_eq!(dock_rep.status, ConvergenceStatus::Converged);
    let dock_panel: Ref<Panel> = dock.upcast();
    let dock_w = verify_panel_children_non_overlapping(&dock_panel).expect("DockPanel children non-overlapping");
    assert_eq!(dock_w.rect_count(), 3);

    // 3. Live Grid convergence & disjoint cell non-overlap
    let grid = Grid::new();
    grid.row_definitions().add(RowDefinition::with_height(GridLength::from_pixels(40.0)));
    grid.row_definitions().add(RowDefinition::with_height(GridLength::from_pixels(60.0)));
    grid.column_definitions().add(ColumnDefinition::with_width(GridLength::from_pixels(80.0)));
    grid.column_definitions().add(ColumnDefinition::with_width(GridLength::from_pixels(120.0)));
    let c00 = Border::new();
    Grid::set_row(&c00.clone().upcast(), 0);
    Grid::set_column(&c00.clone().upcast(), 0);
    let c01 = Border::new();
    Grid::set_row(&c01.clone().upcast(), 0);
    Grid::set_column(&c01.clone().upcast(), 1);
    let c10 = Border::new();
    Grid::set_row(&c10.clone().upcast(), 1);
    Grid::set_column(&c10.clone().upcast(), 0);
    Grid::set_column_span(&c10.clone().upcast(), 2);
    grid.children().add(c00.upcast::<Control>());
    grid.children().add(c01.upcast::<Control>());
    grid.children().add(c10.upcast::<Control>());
    let grid_lay: Ref<Layoutable> = grid.clone().upcast();
    let grid_rep = verify_layout_convergence(&grid_lay, Size::new(200.0, 100.0), LayoutConvergenceSpec::default());
    assert_eq!(grid_rep.status, ConvergenceStatus::Converged);
    let grid_panel: Ref<Panel> = grid.upcast();
    let grid_w = verify_panel_children_non_overlapping(&grid_panel).expect("Grid cells non-overlapping");
    assert_eq!(grid_w.rect_count(), 3);

    // 4. Negative check: overlapping rects rejected cleanly
    let bad = check_non_overlapping(&[LayoutRect::new(0, 0, 50, 50), LayoutRect::new(25, 25, 50, 50)]);
    assert!(matches!(bad, Err(LayoutViolation::OverlappingChildren { first_index: 0, second_index: 1, .. })));
}

#[test]
fn live_ferroui_focus_routing_modal_trap_and_ime_guards() {
    let _scope = ferroui_base::threading::Dispatcher::unit_test_scope();
    let b1 = Button::new();
    b1.set_focusable(true);
    b1.set_is_tab_stop(true);
    b1.set_tab_index(1);
    let b2 = Button::new();
    b2.set_focusable(true);
    b2.set_is_tab_stop(true);
    b2.set_tab_index(0);
    let b_disabled = Button::new();
    b_disabled.set_focusable(true);
    b_disabled.set_is_tab_stop(true);
    b_disabled.set_is_enabled(false);

    let elems: Vec<Ref<InputElement>> = vec![b1.upcast(), b2.upcast(), b_disabled.upcast()];
    let router = VerifiedFocusRouter::from_ferroui_elements(&elems, 1, 42, Some(true));
    let candidates = router.eligible_tab_candidates(Some(42));
    assert_eq!(candidates.len(), 2);
    assert_eq!(candidates[0].id, 1, "tab_index=0 sorts before tab_index=1");
    assert_eq!(candidates[1].id, 0);
    assert!(router.verify_cycle_reversibility(Some(42)));
    assert_eq!(router.step_tab(VerifiedNavMode::Cycle, true, Some(42), Some(0)), Some(1));
    assert_eq!(router.step_tab(VerifiedNavMode::Cycle, false, Some(42), Some(1)), Some(0));
    // Background modal ID cannot be reached while modal 42 is active.
    assert!(router.eligible_tab_candidates(Some(99)).is_empty());

    // Modal containment across mixed-modal tree
    let mixed = VerifiedFocusRouter::new(vec![
        FocusNode {
            id: 10,
            tab_index: 0,
            tree_order: 0,
            focusable: true,
            is_tab_stop: true,
            enabled: true,
            visible: true,
            in_tree: true,
            scope_id: 1,
            modal_id: 1,
        },
        FocusNode {
            id: 20,
            tab_index: 1,
            tree_order: 1,
            focusable: true,
            is_tab_stop: true,
            enabled: true,
            visible: true,
            in_tree: true,
            scope_id: 2,
            modal_id: 2,
        },
    ]);
    assert_eq!(mixed.step_tab(VerifiedNavMode::Cycle, true, Some(2), Some(20)), Some(20));
    assert!(!handled_events_too_fires(KeyRoutingInput {
        is_composing: true,
        key_code: 9,
        modifier_mask: 0,
        tunnel_handled: false,
        bubble_handled: false,
        is_nav_key: true,
    }));
}

#[test]
fn live_ferroui_visual_state_manager_driven_by_verified_state_machines() {
    let _scope = ferroui_base::threading::Dispatcher::unit_test_scope();
    // Build a UserControl with a Border content root hosting orthogonal CommonStates + FocusStates.
    let uc = UserControl::new();
    let root = Border::new();
    let root_ctrl: Ref<Control> = root.clone().upcast();
    uc.set_content(Some(Control::boxed(root)));
    let uc_ctrl: Ref<Control> = uc.upcast();

    let common_desc = find_state_machine_desc("CommonControl").expect("CommonControl spec");
    let focus_desc = find_state_machine_desc("FocusVisual").expect("FocusVisual spec");
    let common_group = attach_verified_visual_states(&root_ctrl, common_desc);
    let focus_group = attach_verified_visual_states(&root_ctrl, focus_desc);

    let mut common_state = CommonControlState::initial();
    assert!(VisualStateManager::go_to_state(&uc_ctrl, common_state.xaml_name(), false));
    assert_eq!(common_group.current_state().map(|s| s.name()).as_deref(), Some("Normal"));

    // Drive Normal -> PointerOver -> Pressed -> Disabled via proof-generated state machine
    let next = go_to_verified_state(&uc_ctrl, common_desc, common_state.xaml_name(), "PointerEnter", false)
        .expect("PointerEnter valid");
    common_state = CommonControlState::from_xaml_name(next).unwrap();
    assert_eq!(common_state, CommonControlState::PointerOver);
    assert_eq!(common_group.current_state().map(|s| s.name()).as_deref(), Some("PointerOver"));

    // Orthogonal FocusStates transition leaves CommonStates completely untouched
    let mut focus_state = FocusVisualState::initial();
    assert!(VisualStateManager::go_to_state(&uc_ctrl, focus_state.xaml_name(), false));
    let f_next = go_to_verified_state(&uc_ctrl, focus_desc, focus_state.xaml_name(), "FocusKeyboard", false)
        .expect("FocusKeyboard valid");
    focus_state = FocusVisualState::from_xaml_name(f_next).unwrap();
    assert_eq!(focus_state, FocusVisualState::Focused);
    assert_eq!(focus_group.current_state().map(|s| s.name()).as_deref(), Some("Focused"));
    assert_eq!(
        common_group.current_state().map(|s| s.name()).as_deref(),
        Some("PointerOver"),
        "orthogonal FocusStates transition must preserve CommonStates"
    );

    // Disabled absorbs PointerPress (rejected by proof table)
    let dis = go_to_verified_state(&uc_ctrl, common_desc, common_state.xaml_name(), "Disable", false).unwrap();
    assert_eq!(dis, "Disabled");
    assert!(go_to_verified_state(&uc_ctrl, common_desc, "Disabled", "PointerPress", false).is_none());
    assert_eq!(CommonControlState::Disabled.step(CommonControlEvent::PointerPress), None);
    assert_eq!(AsyncViewState::Submitting.step(AsyncViewEvent::Validate), None);
    assert_eq!(FocusVisualState::Unfocused.step(FocusVisualEvent::FocusPointer), Some(FocusVisualState::PointerFocused));

    // OrthogonalGroupStateMap + WinUI specificity score check
    let mut map = OrthogonalGroupStateMap::new();
    map.set_group_state("CommonStates", "PointerOver");
    map.set_group_state("FocusStates", "Focused");
    map.set_group_state("CommonStates", "Pressed");
    assert_eq!(map.get_group_state("FocusStates"), Some("Focused"));
    assert!(visual_transition_score(false, false) < visual_transition_score(true, false));
    assert!(visual_transition_score(true, false) < visual_transition_score(false, true));
    assert!(visual_transition_score(false, true) < visual_transition_score(true, true));

    // Custom runtime verifier catches unreachable & non-deterministic specs
    let bad_custom = VerifiedCustomMachine::try_new(CustomStateMachineSpec {
        spec_id: "Bad".into(),
        group_name: "BadGroup".into(),
        states: vec!["A".into(), "B".into(), "Orphan".into()],
        events: vec!["Go".into()],
        initial: "A".into(),
        terminal_states: vec!["B".into()],
        transitions: vec![
            CustomTransitionRule { from: "A".into(), event: "Go".into(), to: "B".into(), duration_ms: 50 },
            CustomTransitionRule { from: "A".into(), event: "Go".into(), to: "A".into(), duration_ms: 50 },
        ],
    });
    let errs = bad_custom.unwrap_err();
    assert!(errs.contains(&StateMachineViolation::NonDeterministicTransition {
        from: "A".into(),
        event: "Go".into(),
    }));
    assert!(errs.contains(&StateMachineViolation::UnreachableState("Orphan".into())));
}

#[test]
fn proof_generated_xaml_bindings_validate_and_reject_violations() {
    let _scope = ferroui_base::threading::Dispatcher::unit_test_scope();
    // 1. Committed XAML files match Lean-generated Rust constants byte-for-byte
    let xaml_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("xaml");
    let sm_file = std::fs::read_to_string(xaml_dir.join("VerifiedStateMachines.xaml")).expect("read sm xaml");
    let lf_file = std::fs::read_to_string(xaml_dir.join("VerifiedLayoutAndFocus.xaml")).expect("read lf xaml");
    assert_eq!(sm_file, GENERATED_STATE_MACHINES_XAML);
    assert_eq!(lf_file, GENERATED_LAYOUT_AND_FOCUS_XAML);

    // 2. Both proof-generated XAML documents pass VerifiedXamlBinder with zero violations
    let rep_sm = VerifiedXamlBinder::validate_xaml_document(&sm_file).expect("sm xaml valid");
    assert_eq!(rep_sm.visual_state_groups_checked, 5);
    assert_eq!(rep_sm.state_machine_specs_checked, 1);

    let rep_lf = VerifiedXamlBinder::validate_xaml_document(&lf_file).expect("lf xaml valid");
    assert_eq!(rep_lf.layout_specs_checked, 3);
    assert_eq!(rep_lf.focus_specs_checked, 2);
    assert_eq!(rep_lf.grid_cells_checked, 3);
    assert_eq!(rep_lf.visual_state_groups_checked, 1);

    // 3. Negative XAML checks: overlapping Grid cells, >10 passes, incompatible TabNavigation,
    //    dangling VisualTransition, missing state, disallowed transition, panel mismatch, bad grid attrs
    let bad_xaml = r#"
<UserControl xmlns="https://github.com/ferroui"
             xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
             VerifiedSpec.StateMachine="ModalDialog">
  <Grid VerifiedSpec.LayoutInvariant="NonOverlappingGrid"
        VerifiedSpec.MaxLayoutPasses="99"
        VerifiedSpec.FocusRouting="ModalContainedCycle"
        KeyboardNavigation.TabNavigation="Continue">
    <Grid.RowDefinitions>
      <RowDefinition Height="40" />
      <RowDefinition Height="40" />
    </Grid.RowDefinitions>
    <Grid.ColumnDefinitions>
      <ColumnDefinition Width="40" />
      <ColumnDefinition Width="40" />
    </Grid.ColumnDefinitions>
    <VisualStateManager.VisualStateGroups>
      <VisualStateGroup x:Name="DialogStates">
        <VisualState x:Name="Closed" />
        <VisualState x:Name="Open" />
        <VisualStateGroup.Transitions>
          <VisualTransition From="Closed" To="GhostState" />
          <VisualTransition From="Closed" To="Open" />
        </VisualStateGroup.Transitions>
      </VisualStateGroup>
    </VisualStateManager.VisualStateGroups>
    <Border Grid.Row="0" Grid.Column="0" Grid.RowSpan="2" Grid.ColumnSpan="2" />
    <Border Grid.Row="1" Grid.Column="1" Grid.RowSpan="1" Grid.ColumnSpan="1" />
    <Border Grid.Row="2" Grid.Column="0" Grid.RowSpan="0" Grid.ColumnSpan="1" />
  </Grid>
</UserControl>
"#;
    let errs = VerifiedXamlBinder::validate_xaml_document(bad_xaml).unwrap_err();
    assert!(errs.contains(&XamlSpecViolation::InvalidMaxLayoutPasses("99".into())));
    assert!(errs.contains(&XamlSpecViolation::OverlappingGridCells { first_index: 0, second_index: 1 }));
    assert!(errs.contains(&XamlSpecViolation::InvalidGridCellAttribute {
        attribute: "Grid.RowSpan".into(),
        value: "0".into(),
    }));
    assert!(errs.contains(&XamlSpecViolation::GridCellOutOfBounds {
        cell_index: 2,
        row_end: 3,
        col_end: 1,
        rows: 2,
        cols: 2,
    }));
    assert!(errs.contains(&XamlSpecViolation::IncompatibleTabNavigationMode {
        spec_id: "ModalContainedCycle".into(),
        found_mode: Some("Continue".into()),
    }));
    assert!(errs.contains(&XamlSpecViolation::UndeclaredVisualTransitionEndpoint {
        group_name: "DialogStates".into(),
        endpoint: "GhostState".into(),
    }));
    assert!(errs.contains(&XamlSpecViolation::DisallowedVisualTransition {
        spec_id: "ModalDialog".into(),
        group_name: "DialogStates".into(),
        from: "Closed".into(),
        to: "Open".into(),
    }));
    assert!(errs.contains(&XamlSpecViolation::MissingRequiredVisualState {
        spec_id: "ModalDialog".into(),
        group_name: "DialogStates".into(),
        state_name: "Opening".into(),
    }));

    // 3b. Missing VisualStateGroup & panel-type mismatch MUST be rejected (never silently pass)
    let missing_group_xaml = r#"
<UserControl xmlns="https://github.com/ferroui"
             xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml"
             VerifiedSpec.StateMachine="ModalDialog">
  <StackPanel VerifiedSpec.LayoutInvariant="NonOverlappingGrid" />
</UserControl>
"#;
    let missing_errs = VerifiedXamlBinder::validate_xaml_document(missing_group_xaml).unwrap_err();
    assert!(missing_errs.contains(&XamlSpecViolation::MissingVisualStateGroup {
        spec_id: "ModalDialog".into(),
        group_name: "DialogStates".into(),
    }));
    assert!(missing_errs.contains(&XamlSpecViolation::IncompatibleLayoutElement {
        spec_id: "NonOverlappingGrid".into(),
        element_tag: "StackPanel".into(),
    }));
    assert_eq!(VERIFIED_XAML_NAMESPACE, "https://github.com/ferroui");

    // 4. VerifiedSpec attached property round-trip on live FerroUI Control
    let ctrl = Border::new();
    let ctrl_ref: Ref<Control> = ctrl.upcast();
    VerifiedSpec::set_layout_invariant(&ctrl_ref, Some("NonOverlappingGrid".into()));
    VerifiedSpec::set_max_layout_passes(&ctrl_ref, 8);
    VerifiedSpec::set_focus_routing(&ctrl_ref, Some("ModalContainedCycle".into()));
    VerifiedSpec::set_state_machine(&ctrl_ref, Some("ModalDialog".into()));
    assert_eq!(VerifiedSpec::get_layout_invariant(&ctrl_ref).as_deref(), Some("NonOverlappingGrid"));
    assert_eq!(VerifiedSpec::get_max_layout_passes(&ctrl_ref), 8);
    assert_eq!(VerifiedSpec::get_focus_routing(&ctrl_ref).as_deref(), Some("ModalContainedCycle"));
    assert_eq!(VerifiedSpec::get_state_machine(&ctrl_ref).as_deref(), Some("ModalDialog"));
}

#[test]
fn subpixel_overflow_progpu_scissor_wrap_panel_and_typed_drivers() {
    let _scope = ferroui_base::threading::Dispatcher::unit_test_scope();

    // 1. Subpixel overlap detection (catches overlaps that integer .round() would miss)
    let sub_err = check_ferro_rects_contained_and_non_overlapping(
        &[Rect::new(0.0, 0.0, 10.4, 20.0), Rect::new(10.1, 0.0, 10.0, 20.0)],
        Rect::new(0.0, 0.0, 50.0, 50.0),
    )
    .unwrap_err();
    assert!(matches!(sub_err, LayoutViolation::SubpixelOverlap { first_index: 0, second_index: 1, .. }));

    // Touching fractional rects [0, 10.5) and [10.5, 20) are cleanly disjoint
    let touching = check_ferro_rects_contained_and_non_overlapping(
        &[Rect::new(0.0, 0.0, 10.5, 20.0), Rect::new(10.5, 0.0, 9.5, 20.0)],
        Rect::new(0.0, 0.0, 20.0, 20.0),
    )
    .expect("touching fractional rects are disjoint");
    assert_eq!(touching.rect_count(), 2);

    // True outward snapping encloses fractional rect
    let snapped = LayoutRect::from_ferro_rect_outward(Rect::new(1.7, 2.3, 10.4, 5.1)).unwrap();
    assert_eq!(snapped, LayoutRect::new(1, 2, 12, 6));

    // Overflow & invalid grid span guards
    assert!(matches!(
        try_arrange_stack(true, 1, 10, &[u64::MAX, 1]),
        Err(LayoutViolation::CoordinateOverflow { .. })
    ));
    assert!(matches!(
        try_arrange_dock(LayoutRect::new(u64::MAX, 0, 10, 10), false, &[]),
        Err(LayoutViolation::CoordinateOverflow { .. })
    ));
    assert!(matches!(
        arrange_grid(&[10], &[10], &[GridCellSpec::new(0, 0, 0, 1)]),
        Err(LayoutViolation::InvalidGridSpan { cell_index: 0, .. })
    ));

    // Overflow-free composed_layout_extent near u32::MAX preserves lower bound & monotonicity
    let ext_lo = composed_layout_extent(10, u32::MAX, 100, 8, u32::MAX - 1);
    let ext_hi = composed_layout_extent(10, u32::MAX, 100, 8, u32::MAX);
    assert!(ext_lo >= (u32::MAX - 1) as u64 + 100);
    assert!(ext_lo <= ext_hi);
    assert_eq!(ext_hi % 8, 0);

    // InvalidConstraint guards on verify_layout_convergence
    let dummy = Border::new();
    let dummy_lay: Ref<Layoutable> = dummy.upcast();
    assert_eq!(
        verify_layout_convergence(&dummy_lay, Size::new(f64::NAN, 100.0), LayoutConvergenceSpec::default()).status,
        ConvergenceStatus::InvalidConstraint
    );
    assert_eq!(
        verify_layout_convergence(
            &dummy_lay,
            Size::new(100.0, 100.0),
            LayoutConvergenceSpec { max_passes: 0, verify_fixed_point: true }
        )
        .status,
        ConvergenceStatus::InvalidConstraint
    );
    assert_eq!(
        verify_layout_convergence(
            &dummy_lay,
            Size::new(100.0, 100.0),
            LayoutConvergenceSpec { max_passes: LAYOUT_MAX_PASSES + 1, verify_fixed_point: true }
        )
        .status,
        ConvergenceStatus::InvalidConstraint
    );

    // 2. ProGPU Scissor/Clip hit-test disjointness bridge
    let vp = ProGpuClipRect::new(0, 0, 800, 600);
    let dock = arrange_dock(LayoutRect::new(0, 0, 800, 600), true, &[(DockSide::Top, 800, 48), (DockSide::Left, 200, 552), (DockSide::Left, 0, 0)]);
    let c0 = vp.intersect(dock.rects()[0].to_progpu_clip());
    let c1 = vp.intersect(dock.rects()[1].to_progpu_clip());
    assert!(c0.strict_interior(100, 24));
    assert!(!c1.strict_interior(100, 24));
    assert!(c1.strict_interior(100, 100));
    assert!(!c0.strict_interior(100, 100));

    // 3. Live FerroUI WrapPanel convergence & pairwise non-overlap
    let wrap = WrapPanel::new();
    wrap.set_orientation(Orientation::Horizontal);
    for _ in 0..5 {
        let tile = Border::new();
        tile.set_width(70.0);
        tile.set_height(30.0);
        wrap.children().add(tile.upcast::<Control>());
    }
    let wrap_lay: Ref<Layoutable> = wrap.clone().upcast();
    let wrap_rep = verify_layout_convergence(&wrap_lay, Size::new(160.0, 200.0), LayoutConvergenceSpec::default());
    assert_eq!(wrap_rep.status, ConvergenceStatus::Converged);
    assert!(wrap_rep.descendants_verified >= 5);
    let wrap_panel: Ref<Panel> = wrap.upcast();
    let wrap_w = verify_panel_children_non_overlapping(&wrap_panel).expect("live WrapPanel non-overlapping");
    assert_eq!(wrap_w.rect_count(), 5);

    // 4. Live KeyModifiers <-> ProGPU modifier involution & VerifiedModalFocusController
    for raw in 0..=15i32 {
        let km = KeyModifiers::from_bits_truncate(raw);
        assert_eq!(progpu_modifiers_to_ferro(remap_ferro_key_modifiers(km)), km);
    }
    assert_eq!(remap_ferro_key_modifiers(KeyModifiers::ALT), 4);
    assert_eq!(remap_ferro_key_modifiers(KeyModifiers::SHIFT), 1);

    let nodes = vec![
        FocusNode { id: 1, tab_index: 0, tree_order: 0, focusable: true, is_tab_stop: true, enabled: true, visible: true, in_tree: true, scope_id: 1, modal_id: 0 },
        FocusNode { id: 2, tab_index: 0, tree_order: 1, focusable: true, is_tab_stop: true, enabled: true, visible: true, in_tree: true, scope_id: 2, modal_id: 7 },
        FocusNode { id: 3, tab_index: 1, tree_order: 2, focusable: true, is_tab_stop: true, enabled: true, visible: true, in_tree: true, scope_id: 2, modal_id: 7 },
    ];
    let mut modal_ctrl = VerifiedModalFocusController::new(7, VerifiedFocusRouter::new(nodes));
    assert_eq!(modal_ctrl.active_modal(), None);
    assert_eq!(modal_ctrl.step_tab(VerifiedNavMode::Continue, true), Some(1));
    assert_eq!(modal_ctrl.dispatch_dialog_event(ModalDialogEvent::BeginOpen), Some(ModalDialogState::Opening));
    assert_eq!(modal_ctrl.active_modal(), None);
    assert_eq!(modal_ctrl.dispatch_dialog_event(ModalDialogEvent::Opened), Some(ModalDialogState::Open));
    assert_eq!(modal_ctrl.active_modal(), Some(7));
    assert_eq!(modal_ctrl.focused_id(), Some(2));
    assert_eq!(modal_ctrl.step_tab(VerifiedNavMode::Continue, true), Some(3));
    assert_eq!(modal_ctrl.step_tab(VerifiedNavMode::Continue, true), Some(2));
    assert_eq!(modal_ctrl.step_tab(VerifiedNavMode::Continue, false), Some(3));

    // 5. Generic VerifiedMachineDriver + live VisualStateManager + CustomMachine XAML emission
    let uc = UserControl::new();
    let root = Border::new();
    let root_ctrl: Ref<Control> = root.clone().upcast();
    uc.set_content(Some(Control::boxed(root)));
    let uc_ctrl: Ref<Control> = uc.upcast();

    let mut driver = VerifiedMachineDriver::<WizardFlowState>::new();
    driver.attach_visual_states(&root_ctrl);
    assert_eq!(<WizardFlowState as VerifiedStateMachine>::SPEC_ID, "WizardFlow");
    assert_eq!(<WizardFlowState as VerifiedStateMachine>::GROUP_NAME, "WizardStates");
    assert_eq!(driver.step_visual_state(&uc_ctrl, WizardFlowEvent::Next, false), Some(WizardFlowState::Configure));
    assert_eq!(driver.step_visual_state(&uc_ctrl, WizardFlowEvent::Apply, false), None);
    assert_eq!(driver.step_visual_state(&uc_ctrl, WizardFlowEvent::Next, false), Some(WizardFlowState::Review));
    assert_eq!(driver.step_visual_state(&uc_ctrl, WizardFlowEvent::Apply, false), Some(WizardFlowState::Applying));
    assert_eq!(driver.step_visual_state(&uc_ctrl, WizardFlowEvent::ApplySucceeded, false), Some(WizardFlowState::Complete));
    assert!(driver.is_terminal());
    assert_eq!(driver.history().len(), 4);

    // Custom machine checked XAML generation + XML identifier guard
    let mut custom = VerifiedCustomMachine::try_new(CustomStateMachineSpec {
        spec_id: "ToastBanner".into(),
        group_name: "ToastStates".into(),
        states: vec!["Hidden".into(), "Visible".into()],
        events: vec!["Show".into(), "Hide".into()],
        initial: "Hidden".into(),
        terminal_states: vec![],
        transitions: vec![
            CustomTransitionRule { from: "Hidden".into(), event: "Show".into(), to: "Visible".into(), duration_ms: 150 },
            CustomTransitionRule { from: "Visible".into(), event: "Hide".into(), to: "Hidden".into(), duration_ms: 120 },
        ],
    })
    .expect("valid custom machine");
    let custom_group_xaml = custom.to_xaml_visual_state_group();
    let wrapped_xaml = format!(
        "<UserControl xmlns=\"https://github.com/ferroui\" xmlns:x=\"http://schemas.microsoft.com/winfx/2006/xaml\"><Grid><VisualStateManager.VisualStateGroups>{custom_group_xaml}</VisualStateManager.VisualStateGroups></Grid></UserControl>"
    );
    VerifiedXamlBinder::validate_xaml_document(&wrapped_xaml).expect("custom machine XAML valid");
    custom.attach_visual_states(&root_ctrl);
    assert_eq!(custom.step_visual_state(&uc_ctrl, "Show", false), Some("Visible"));

    let bad_id_err = VerifiedCustomMachine::try_new(CustomStateMachineSpec {
        spec_id: "".into(),
        group_name: "Bad\"Group".into(),
        states: vec!["Ok".into()],
        events: vec![],
        initial: "Ok".into(),
        terminal_states: vec!["Ok".into()],
        transitions: vec![],
    })
    .unwrap_err();
    assert!(bad_id_err.iter().any(|e| matches!(e, StateMachineViolation::InvalidIdentifier { kind: "spec_id", .. })));
    assert!(bad_id_err.iter().any(|e| matches!(e, StateMachineViolation::InvalidIdentifier { kind: "group_name", .. })));

    // 6. Live control-tree verifier catches mismatched live KeyboardNavigation mode & missing group
    let bad_panel = StackPanel::new();
    let bad_ctrl: Ref<Control> = bad_panel.clone().upcast();
    let bad_input: Ref<InputElement> = bad_panel.upcast();
    KeyboardNavigation::set_tab_navigation(&bad_input, KeyboardNavigationMode::Continue);
    VerifiedSpec::set_focus_routing(&bad_ctrl, Some("ModalContainedCycle".into()));
    VerifiedSpec::set_state_machine(&bad_ctrl, Some("ModalDialog".into()));
    let live_errs = VerifiedXamlBinder::verify_live_control_tree(&bad_ctrl, Size::new(200.0, 100.0)).unwrap_err();
    assert!(live_errs.iter().any(|e| matches!(e, LiveTreeViolation::FocusModeIncompatible { .. })));
    assert!(live_errs.iter().any(|e| matches!(e, LiveTreeViolation::StateMachineGroupMissing { .. })));

    // Also test VerifiedFocusRouter::from_visual_tree on live subtree
    let scope_panel = StackPanel::new();
    let btn_a = Button::new();
    btn_a.set_focusable(true);
    btn_a.set_is_tab_stop(true);
    btn_a.set_tab_index(1);
    let btn_b = Button::new();
    btn_b.set_focusable(true);
    btn_b.set_is_tab_stop(true);
    btn_b.set_tab_index(0);
    scope_panel.children().add(btn_a.upcast::<Control>());
    scope_panel.children().add(btn_b.upcast::<Control>());
    let scope_vis: Ref<Visual> = scope_panel.upcast();
    let tree_router = VerifiedFocusRouter::from_visual_tree(&scope_vis, 1, 1, Some(true));
    assert!(tree_router.verify_cycle_reversibility(Some(1)));
    assert_eq!(tree_router.eligible_tab_candidates(Some(1)).len(), 2);
}

#[cfg(feature = "xaml")]
#[test]
fn live_runtime_xaml_loader_loads_proof_generated_xaml_bindings() {
    let _scope = ferroui_base::threading::Dispatcher::unit_test_scope();

    // End-to-end: static XAML check -> FerroRuntimeXamlLoader -> live Measure/Arrange convergence ->
    // live DockPanel/StackPanel/Grid non-overlap + live KeyboardNavigation + live VisualStateManager!
    let (ctrl, static_rep, live_rep) =
        crate::load_and_verify_xaml_with_layout(GENERATED_LAYOUT_AND_FOCUS_XAML, Size::new(400.0, 300.0))
            .expect("proof-generated XAML loads AND passes full live tree verification");
    assert_eq!(static_rep.layout_specs_checked, 3);
    assert_eq!(live_rep.panels_verified, 3);
    assert_eq!(live_rep.focus_scopes_verified, 2);
    assert_eq!(live_rep.state_machines_verified, 1);
    assert!(live_rep.root_passes_executed <= LAYOUT_MAX_PASSES);
    assert_eq!(VerifiedSpec::get_state_machine(&ctrl).as_deref(), Some("ModalDialog"));
    assert!(VisualStateManager::go_to_state(&ctrl, ModalDialogState::Opening.xaml_name(), false));
    assert!(VisualStateManager::go_to_state(&ctrl, ModalDialogState::Open.xaml_name(), false));

    let (sm_ctrl, sm_report, sm_live) =
        crate::load_and_verify_xaml_with_layout(GENERATED_STATE_MACHINES_XAML, Size::new(400.0, 300.0))
            .expect("proof-generated state machines XAML loads & verifies live");
    assert_eq!(sm_report.visual_state_groups_checked, 5);
    assert_eq!(sm_live.state_machines_verified, 1);
    assert_eq!(VerifiedSpec::get_state_machine(&sm_ctrl).as_deref(), Some("CommonControl"));
    assert!(VisualStateManager::go_to_state(&sm_ctrl, CommonControlState::PointerOver.xaml_name(), false));
    assert!(VisualStateManager::go_to_state(&sm_ctrl, FocusVisualState::Focused.xaml_name(), false));
    assert!(VisualStateManager::go_to_state(&sm_ctrl, WizardFlowState::Configure.xaml_name(), false));

    // Verify Display impl on VerifiedXamlLoadError
    let err = crate::load_and_verify_xaml("<Bad").unwrap_err();
    assert!(err.to_string().contains("XAML"));
}
