//! Gamepad & Remote showcase and live diagnostics page in the `Interaction` section.
//!
//! Exercises FerroUI's complete gamepad/remote stack on Desktop, Mobile, and Browser:
//! - Live `KeyDeviceType::Gamepad` / `KeyDeviceType::Remote` / `Keyboard` raw-input and focus telemetry
//! - Built-in Virtual Gamepad / Remote pad (dispatches real `RawKeyEventArgs` without stealing focus)
//! - `XYFocus` navigation modes, disambiguation strategies, explicit directional overrides, disabled skips,
//!   and `FocusVisualKind::Reveal` traveling glow toggle
//! - `ScrollViewer` vertical & horizontal scroller-first navigation (#1660)
//! - `CommandBar` overflow focus trap & `:focus-visible` restoration (#1661), plus interactive controls

use super::input_diagnostics::{
    action_button, attach_raw_input_observer, boxed_text, card, combo_box, describe_element, inject_raw_key,
    labeled_control, metric_tile, page_shell, set_badge_active, stage_box, status_badge, subtle_text, text, EventLog,
};
use ferroui_base::input::navigation::{XYFocus, XYFocusNavigationModes, XYFocusNavigationStrategy};
use ferroui_base::input::raw::{RawKeyEventArgs, RawKeyEventType};
use ferroui_base::input::{FocusChangedEventArgs, InputElement, Key, KeyDeviceType, PhysicalKey, RawInputModifiers};
use ferroui_base::interactivity::RoutingStrategies;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::FontWeight;
use ferroui_base::{Ref, Thickness};
use ferroui_controls::media::{FocusVisualKind, RevealFocus};
use ferroui_controls::primitives::ScrollBarVisibility;
use ferroui_controls::{
    Border, Button, CheckBox, ColumnDefinition, ComboBox, CommandBar, CommandBarButton, ContentPage, Control, Dock,
    DockPanel, Grid, GridLength, NumberBox, RatingControl, RowDefinition, ScrollViewer, Slider, StackPanel, TextBlock,
    ToggleSwitch, WrapPanel,
};
use std::cell::Cell;
use std::rc::Rc;

pub(crate) fn page() -> Ref<ContentPage> {
    let body = StackPanel::new();
    body.set_spacing(14.0);
    body.set_name(Some("GamepadPageRoot".to_owned()));

    // -------------------------------------------------------------------------
    // 1. Live Diagnostics Dashboard + Button State Badges
    // -------------------------------------------------------------------------
    let (key_tile, key_val) = metric_tile("Last Key", "Waiting...");
    let (device_tile, device_val) = metric_tile("Device Type", "None");
    let (phys_tile, phys_val) = metric_tile("Physical Key", "None");
    let (state_tile, state_val) = metric_tile("Key State / Handled", "Idle");
    let (focus_tile, focus_val) = metric_tile("Focused Control", "None");
    let (vis_tile, vis_val) = metric_tile("Focus Visual / Method", "HighVisibility");

    key_val.set_name(Some("GamepadDiagLastKey".to_owned()));
    device_val.set_name(Some("GamepadDiagDeviceType".to_owned()));
    focus_val.set_name(Some("GamepadDiagFocused".to_owned()));
    vis_val.set_name(Some("GamepadDiagFocusVisual".to_owned()));

    let metrics_wrap = WrapPanel::new();
    metrics_wrap.set_item_spacing(8.0);
    metrics_wrap.set_line_spacing(8.0);
    for tile in [key_tile, device_tile, phys_tile, state_tile, focus_tile, vis_tile] {
        metrics_wrap.children().add(tile);
    }

    let badge_specs: &[(Key, &str)] = &[
        (Key::Up, "D-Up"),
        (Key::Down, "D-Down"),
        (Key::Left, "D-Left"),
        (Key::Right, "D-Right"),
        (Key::Enter, "A · Enter"),
        (Key::Escape, "B · Esc"),
        (Key::Space, "X · Space"),
        (Key::Apps, "Y · Menu"),
        (Key::PageUp, "LB · PgUp"),
        (Key::PageDown, "RB · PgDn"),
        (Key::BrowserBack, "Back"),
        (Key::MediaPlayPause, "Start"),
    ];
    let badges_wrap = WrapPanel::new();
    badges_wrap.set_item_spacing(6.0);
    badges_wrap.set_line_spacing(6.0);
    let mut badges: Vec<(Key, Ref<Border>, Ref<TextBlock>)> = Vec::with_capacity(badge_specs.len());
    for &(key, label) in badge_specs {
        let (border, lbl) = status_badge(label);
        badges_wrap.children().add(border.clone());
        badges.push((key, border, lbl));
    }
    let badges = Rc::new(badges);

    let diag_stack = StackPanel::new();
    diag_stack.set_spacing(10.0);
    diag_stack.children().add(metrics_wrap);
    diag_stack.children().add(badges_wrap);
    body.children().add(card(
        "Live Gamepad & Focus Diagnostics",
        Some("Connect a controller (Desktop, Android, iOS, or Browser Gamepad API) or use the virtual pad below."),
        &diag_stack.upcast(),
    ));

    // Rolling event log (created early so controls below can append to it).
    let (log_card, log) = EventLog::new(28, "No gamepad, remote, or focus events captured yet.");

    // -------------------------------------------------------------------------
    // 2. Virtual Gamepad / Remote Pad (non-focusable so it never steals focus!)
    // -------------------------------------------------------------------------
    let sim_device = Rc::new(Cell::new(KeyDeviceType::Gamepad));
    let device_picker = combo_box(&["Gamepad (KeyDeviceType::Gamepad)", "Remote (KeyDeviceType::Remote)"], 0);
    device_picker.set_name(Some("GamepadSimDevicePicker".to_owned()));
    {
        let sim_device = sim_device.clone();
        let log = log.clone();
        device_picker.selection_changed(move |sender, _| {
            let idx = sender.downcast_ref::<ComboBox>().map_or(0, |c| c.selected_index());
            let next = if idx == 1 { KeyDeviceType::Remote } else { KeyDeviceType::Gamepad };
            sim_device.set(next);
            log.push(format!("Simulator device set to {next:?}"));
        });
    }

    let make_pad_btn = |name: &str, label: &str, key: Key, physical: PhysicalKey| -> Ref<Button> {
        let btn = action_button(label);
        btn.set_name(Some(name.to_owned()));
        btn.set_min_width(64.0);
        btn.set_focusable(false);
        let sim_device = sim_device.clone();
        btn.click(move |sender, _| {
            inject_raw_key(sender, key, physical, sim_device.get(), RawInputModifiers::NONE);
        });
        btn
    };

    // D-Pad 3x3 cluster
    let dpad = Grid::new();
    dpad.set_column_spacing(4.0);
    dpad.set_row_spacing(4.0);
    for _ in 0..3 {
        let col = ColumnDefinition::new();
        col.set_width(GridLength::AUTO);
        dpad.column_definitions().add(col);
        let row = RowDefinition::new();
        row.set_height(GridLength::AUTO);
        dpad.row_definitions().add(row);
    }
    let btn_up = make_pad_btn("SimDpadUp", "▲ Up", Key::Up, PhysicalKey::ArrowUp);
    let btn_left = make_pad_btn("SimDpadLeft", "◄ Left", Key::Left, PhysicalKey::ArrowLeft);
    let btn_center = make_pad_btn("SimDpadA", "A · OK", Key::Enter, PhysicalKey::Enter);
    let btn_right = make_pad_btn("SimDpadRight", "► Right", Key::Right, PhysicalKey::ArrowRight);
    let btn_down = make_pad_btn("SimDpadDown", "▼ Down", Key::Down, PhysicalKey::ArrowDown);
    Grid::set_row(&btn_up, 0);
    Grid::set_column(&btn_up, 1);
    Grid::set_row(&btn_left, 1);
    Grid::set_column(&btn_left, 0);
    Grid::set_row(&btn_center, 1);
    Grid::set_column(&btn_center, 1);
    Grid::set_row(&btn_right, 1);
    Grid::set_column(&btn_right, 2);
    Grid::set_row(&btn_down, 2);
    Grid::set_column(&btn_down, 1);
    for b in [&btn_up, &btn_left, &btn_center, &btn_right, &btn_down] {
        dpad.children().add(b.clone());
    }

    let action_cluster = WrapPanel::new();
    action_cluster.set_item_spacing(6.0);
    action_cluster.set_line_spacing(6.0);
    action_cluster.set_vertical_alignment(VerticalAlignment::Center);
    for btn in [
        make_pad_btn("SimBtnA", "A (Enter)", Key::Enter, PhysicalKey::Enter),
        make_pad_btn("SimBtnB", "B (Escape)", Key::Escape, PhysicalKey::Escape),
        make_pad_btn("SimBtnX", "X (Space)", Key::Space, PhysicalKey::Space),
        make_pad_btn("SimBtnY", "Y (Menu)", Key::Apps, PhysicalKey::ContextMenu),
        make_pad_btn("SimBtnLB", "LB (PgUp)", Key::PageUp, PhysicalKey::PageUp),
        make_pad_btn("SimBtnRB", "RB (PgDn)", Key::PageDown, PhysicalKey::PageDown),
        make_pad_btn("SimBtnBack", "Back", Key::BrowserBack, PhysicalKey::BrowserBack),
        make_pad_btn("SimBtnStart", "Start", Key::MediaPlayPause, PhysicalKey::MediaPlayPause),
    ] {
        action_cluster.children().add(btn);
    }

    let pad_row = WrapPanel::new();
    pad_row.set_item_spacing(18.0);
    pad_row.set_line_spacing(10.0);
    pad_row.children().add(dpad);
    pad_row.children().add(action_cluster);

    let sim_toolbar = WrapPanel::new();
    sim_toolbar.set_item_spacing(12.0);
    sim_toolbar.set_line_spacing(8.0);
    sim_toolbar.children().add(labeled_control("Inject as:", &device_picker.upcast()));

    let sim_stack = StackPanel::new();
    sim_stack.set_spacing(10.0);
    sim_stack.children().add(&sim_toolbar);
    sim_stack.children().add(pad_row);

    // -------------------------------------------------------------------------
    // 3. XYFocus & RevealFocus Playground
    // -------------------------------------------------------------------------
    let playground = StackPanel::new();
    playground.set_spacing(10.0);
    playground.set_name(Some("XYFocusPlayground".to_owned()));
    XYFocus::set_navigation_modes(&playground, XYFocusNavigationModes::GAMEPAD | XYFocusNavigationModes::REMOTE);

    let mode_picker = combo_box(
        &[
            "Gamepad | Remote (Default)",
            "Enabled (+ Keyboard Arrows)",
            "Gamepad Only",
            "Remote Only",
            "Disabled",
        ],
        0,
    );
    mode_picker.set_name(Some("XYFocusModePicker".to_owned()));
    {
        let playground_weak = playground.downgrade();
        let log = log.clone();
        mode_picker.selection_changed(move |sender, _| {
            let idx = sender.downcast_ref::<ComboBox>().map_or(0, |c| c.selected_index());
            let mode = match idx {
                1 => XYFocusNavigationModes::ENABLED,
                2 => XYFocusNavigationModes::GAMEPAD,
                3 => XYFocusNavigationModes::REMOTE,
                4 => XYFocusNavigationModes::DISABLED,
                _ => XYFocusNavigationModes::GAMEPAD | XYFocusNavigationModes::REMOTE,
            };
            if let Some(pg) = playground_weak.upgrade() {
                XYFocus::set_navigation_modes(&pg, mode);
            }
            log.push(format!("XYFocus.NavigationModes -> {mode:?}"));
        });
    }

    let strategy_picker = combo_box(
        &["Projection", "NavigationDirectionDistance", "RectilinearDistance", "Auto"],
        0,
    );
    strategy_picker.set_name(Some("XYFocusStrategyPicker".to_owned()));
    {
        let playground_weak = playground.downgrade();
        let log = log.clone();
        strategy_picker.selection_changed(move |sender, _| {
            let idx = sender.downcast_ref::<ComboBox>().map_or(0, |c| c.selected_index());
            let strategy = match idx {
                1 => XYFocusNavigationStrategy::NavigationDirectionDistance,
                2 => XYFocusNavigationStrategy::RectilinearDistance,
                3 => XYFocusNavigationStrategy::Auto,
                _ => XYFocusNavigationStrategy::Projection,
            };
            if let Some(pg) = playground_weak.upgrade() {
                XYFocus::set_up_navigation_strategy(&pg, strategy);
                XYFocus::set_down_navigation_strategy(&pg, strategy);
                XYFocus::set_left_navigation_strategy(&pg, strategy);
                XYFocus::set_right_navigation_strategy(&pg, strategy);
            }
            log.push(format!("XYFocus.*NavigationStrategy -> {strategy:?}"));
        });
    }

    let initial_focus_visual = RevealFocus::focus_visual_kind();
    let visual_index = match initial_focus_visual {
        FocusVisualKind::DottedLine => 2,
        FocusVisualKind::Reveal => 1,
        FocusVisualKind::HighVisibility => 0,
    };
    let visual_picker = combo_box(&["HighVisibility", "Reveal (Traveling Glow)", "DottedLine"], visual_index);
    visual_picker.set_name(Some("FocusVisualKindPicker".to_owned()));
    {
        let vis_val = vis_val.clone();
        let log = log.clone();
        visual_picker.selection_changed(move |sender, _| {
            let idx = sender.downcast_ref::<ComboBox>().map_or(0, |c| c.selected_index());
            let kind = match idx {
                1 => FocusVisualKind::Reveal,
                2 => FocusVisualKind::DottedLine,
                _ => FocusVisualKind::HighVisibility,
            };
            RevealFocus::set_focus_visual_kind(kind);
            vis_val.set_text(Some(&format!("{kind:?}")));
            log.push(format!("FocusVisualKind -> {kind:?}"));
        });
    }

    let xy_controls = WrapPanel::new();
    xy_controls.set_item_spacing(12.0);
    xy_controls.set_line_spacing(8.0);
    xy_controls.children().add(labeled_control("Modes:", &mode_picker.upcast()));
    xy_controls.children().add(labeled_control("Strategy:", &strategy_picker.upcast()));
    xy_controls.children().add(labeled_control("Focus Visual:", &visual_picker.upcast()));

    // Asymmetric 3x3 target grid + directional override + disabled skip
    let grid = Grid::new();
    grid.set_column_spacing(10.0);
    grid.set_row_spacing(10.0);
    for _ in 0..4 {
        let col = ColumnDefinition::new();
        col.set_width(GridLength::AUTO);
        grid.column_definitions().add(col);
    }
    for _ in 0..3 {
        let row = RowDefinition::new();
        row.set_height(GridLength::AUTO);
        grid.row_definitions().add(row);
    }

    let make_target = |name: &str, label: &str, w: f64, h: f64| -> Ref<Button> {
        let btn = action_button(label);
        btn.set_name(Some(name.to_owned()));
        btn.set_min_width(w);
        btn.set_min_height(h);
        let log = log.clone();
        let name_owned = name.to_owned();
        btn.click(move |_, _| {
            log.push(format!("Activated target: {name_owned}"));
        });
        btn
    };

    let t_start = make_target("XYTargetStart", "Start (A1)\nRight → Far", 128.0, 56.0);
    let t_top_mid = make_target("XYTargetTopMid", "Top Mid", 104.0, 42.0);
    let t_far = make_target("XYTargetFar", "Far Override\n(Left → Start)", 128.0, 56.0);
    let t_mid_left = make_target("XYTargetMidLeft", "Mid Left", 96.0, 46.0);
    let t_disabled = make_target("XYTargetDisabled", "Disabled\n(Skipped)", 104.0, 46.0);
    t_disabled.set_is_enabled(false);
    let t_mid_right = make_target("XYTargetMidRight", "Mid Right", 112.0, 46.0);
    let t_bot_wide = make_target("XYTargetBottomWide", "Wide Bottom Bar", 220.0, 44.0);
    let t_bot_right = make_target("XYTargetBottomRight", "Bottom Corner", 120.0, 44.0);

    // Wire explicit XYFocus directional overrides
    XYFocus::set_right(&t_start, Some(t_far.clone().upcast()));
    XYFocus::set_left(&t_far, Some(t_start.clone().upcast()));

    Grid::set_row(&t_start, 0);
    Grid::set_column(&t_start, 0);
    Grid::set_row(&t_top_mid, 0);
    Grid::set_column(&t_top_mid, 1);
    Grid::set_row(&t_far, 0);
    Grid::set_column(&t_far, 3);
    Grid::set_row(&t_mid_left, 1);
    Grid::set_column(&t_mid_left, 0);
    Grid::set_row(&t_disabled, 1);
    Grid::set_column(&t_disabled, 1);
    Grid::set_row(&t_mid_right, 1);
    Grid::set_column(&t_mid_right, 2);
    Grid::set_row(&t_bot_wide, 2);
    Grid::set_column(&t_bot_wide, 0);
    Grid::set_column_span(&t_bot_wide, 2);
    Grid::set_row(&t_bot_right, 2);
    Grid::set_column(&t_bot_right, 3);

    for b in [&t_start, &t_top_mid, &t_far, &t_mid_left, &t_disabled, &t_mid_right, &t_bot_wide, &t_bot_right] {
        grid.children().add(b.clone());
    }

    // Add a quick "Focus Start" button to the Virtual Pad toolbar now that `t_start` exists.
    let focus_start = action_button("Focus Start Target");
    focus_start.set_name(Some("SimFocusStart".to_owned()));
    focus_start.set_focusable(false);
    {
        let start_weak = t_start.downgrade();
        focus_start.click(move |_, _| {
            if let Some(target) = start_weak.upgrade() {
                target.focus_with(ferroui_base::input::NavigationMethod::Directional, ferroui_base::input::KeyModifiers::NONE);
            }
        });
    }
    sim_toolbar.children().add(focus_start);

    body.children().add(card(
        "Virtual Gamepad / Remote Pad",
        Some("Non-focusable buttons inject real RawKeyEventArgs into the active focused control without stealing focus."),
        &sim_stack.upcast(),
    ));

    // Isolated XYFocus=Disabled sub-box
    let excluded_row = StackPanel::new();
    excluded_row.set_orientation(Orientation::Horizontal);
    excluded_row.set_spacing(8.0);
    XYFocus::set_navigation_modes(&excluded_row, XYFocusNavigationModes::DISABLED);
    let excluded_note = subtle_text("XYFocus.NavigationModes=Disabled zone:", 12.0);
    excluded_note.set_vertical_alignment(VerticalAlignment::Center);
    let excluded_btn = make_target("XYExcludedButton", "Excluded Control", 136.0, 34.0);
    excluded_row.children().add(excluded_note);
    excluded_row.children().add(excluded_btn);

    let grid_stage = stage_box(&grid.upcast(), Thickness::uniform(12.0));
    playground.children().add(xy_controls);
    playground.children().add(grid_stage);
    playground.children().add(excluded_row);

    body.children().add(card(
        "XYFocus & RevealFocus Playground",
        Some("Test directional strategies, explicit XYFocus.Right/Left overrides, disabled-control skipping, and RevealFocus glow."),
        &playground.upcast(),
    ));

    // -------------------------------------------------------------------------
    // 4. ScrollViewer Scroller-First Navigation (#1660)
    // -------------------------------------------------------------------------
    let scroll_section = StackPanel::new();
    scroll_section.set_spacing(10.0);

    let scroll_offset_label = subtle_text("Vertical Offset Y: 0.0  ·  Horizontal Offset X: 0.0", 12.0);
    scroll_offset_label.set_name(Some("GamepadScrollOffsetLabel".to_owned()));
    let v_off = Rc::new(Cell::new(0.0_f64));
    let h_off = Rc::new(Cell::new(0.0_f64));

    let v_header = make_target("ScrollHeaderBtn", "Header Above Vertical Scroller", 240.0, 34.0);
    let v_footer = make_target("ScrollFooterBtn", "Footer Below Vertical Scroller", 240.0, 34.0);
    let v_items = StackPanel::new();
    v_items.set_spacing(6.0);
    for i in 0..12 {
        let row_btn = make_target(&format!("ScrollRow{i}"), &format!("Scrollable Row {i:02}"), 220.0, 34.0);
        row_btn.set_horizontal_alignment(HorizontalAlignment::Stretch);
        v_items.children().add(row_btn);
    }
    let v_scroller = ScrollViewer::new();
    v_scroller.set_name(Some("GamepadVerticalScroller".to_owned()));
    v_scroller.set_height(168.0);
    v_scroller.set_width(280.0);
    v_scroller.set_horizontal_alignment(HorizontalAlignment::Left);
    v_scroller.set_content(Some(Control::boxed(v_items)));
    {
        let v_off = v_off.clone();
        let h_off = h_off.clone();
        let lbl = scroll_offset_label.clone();
        v_scroller.scroll_changed(move |sender, _| {
            if let Some(sv) = sender.downcast_ref::<ScrollViewer>() {
                v_off.set(sv.offset().y);
            }
            lbl.set_text(Some(&format!(
                "Vertical Offset Y: {:.1}  ·  Horizontal Offset X: {:.1}",
                v_off.get(),
                h_off.get()
            )));
        });
    }

    let v_col = StackPanel::new();
    v_col.set_spacing(6.0);
    v_col.children().add(text("Vertical Scroller", 13.0, FontWeight::SemiBold));
    v_col.children().add(v_header);
    v_col.children().add(stage_box(&v_scroller.upcast(), Thickness::uniform(6.0)));
    v_col.children().add(v_footer);

    // Horizontal scroller with left dock button
    let h_sidebar = make_target("HorizontalSidebarBtn", "Left Dock", 92.0, 44.0);
    let h_items = StackPanel::new();
    h_items.set_orientation(Orientation::Horizontal);
    h_items.set_spacing(8.0);
    for i in 0..8 {
        let col_btn = make_target(&format!("ScrollCol{i}"), &format!("Tile {i}"), 96.0, 44.0);
        h_items.children().add(col_btn);
    }
    let h_scroller = ScrollViewer::new();
    h_scroller.set_name(Some("GamepadHorizontalScroller".to_owned()));
    h_scroller.set_width(300.0);
    h_scroller.set_height(66.0);
    h_scroller.set_horizontal_scroll_bar_visibility(ScrollBarVisibility::Auto);
    h_scroller.set_vertical_scroll_bar_visibility(ScrollBarVisibility::Disabled);
    h_scroller.set_content(Some(Control::boxed(h_items)));
    {
        let v_off = v_off.clone();
        let h_off = h_off.clone();
        let lbl = scroll_offset_label.clone();
        h_scroller.scroll_changed(move |sender, _| {
            if let Some(sv) = sender.downcast_ref::<ScrollViewer>() {
                h_off.set(sv.offset().x);
            }
            lbl.set_text(Some(&format!(
                "Vertical Offset Y: {:.1}  ·  Horizontal Offset X: {:.1}",
                v_off.get(),
                h_off.get()
            )));
        });
    }

    let h_row = StackPanel::new();
    h_row.set_orientation(Orientation::Horizontal);
    h_row.set_spacing(8.0);
    h_row.children().add(h_sidebar);
    h_row.children().add(stage_box(&h_scroller.upcast(), Thickness::uniform(6.0)));

    let h_col = StackPanel::new();
    h_col.set_spacing(6.0);
    h_col.children().add(text("Horizontal Scroller", 13.0, FontWeight::SemiBold));
    h_col.children().add(h_row);

    let scrollers_wrap = WrapPanel::new();
    scrollers_wrap.set_item_spacing(20.0);
    scrollers_wrap.set_line_spacing(12.0);
    scrollers_wrap.children().add(v_col);
    scrollers_wrap.children().add(h_col);

    scroll_section.children().add(scroll_offset_label);
    scroll_section.children().add(scrollers_wrap);

    body.children().add(card(
        "ScrollViewer Scroller-First Navigation",
        Some("D-Pad Up/Down (or Left/Right) stays inside the active scroller and reveals clipped rows until reaching the boundary."),
        &scroll_section.upcast(),
    ));

    // -------------------------------------------------------------------------
    // 5. CommandBar Overflow Trap (#1661) & Gamepad-Friendly Controls
    // -------------------------------------------------------------------------
    let overflow_section = StackPanel::new();
    overflow_section.set_spacing(12.0);

    let left_pane = make_target("OverflowLeftPane", "Left Pane", 96.0, 36.0);
    DockPanel::set_dock(&left_pane, Dock::Left);
    let right_pane = make_target("OverflowRightPane", "Right Pane", 96.0, 36.0);
    DockPanel::set_dock(&right_pane, Dock::Right);

    let bar = CommandBar::new();
    bar.set_name(Some("GamepadCommandBar".to_owned()));
    for (name, lbl) in [("CmdSave", "Save"), ("CmdShare", "Share")] {
        let cmd = CommandBarButton::new();
        cmd.set_name(Some(name.to_owned()));
        cmd.set_label(Some(lbl));
        let log = log.clone();
        let lbl_owned = lbl.to_owned();
        cmd.click(move |_, _| log.push(format!("CommandBar primary: {lbl_owned}")));
        bar.primary_commands().add(cmd.as_command_bar_element());
    }
    for (name, lbl) in [("CmdExport", "Export Report"), ("CmdDiag", "Copy Diagnostics"), ("CmdReset", "Reset State")] {
        let cmd = CommandBarButton::new();
        cmd.set_name(Some(name.to_owned()));
        cmd.set_label(Some(lbl));
        let log = log.clone();
        let lbl_owned = lbl.to_owned();
        cmd.click(move |_, _| log.push(format!("CommandBar overflow: {lbl_owned}")));
        bar.secondary_commands().add(cmd.as_command_bar_element());
    }

    let bar_dock = DockPanel::new();
    bar_dock.set_horizontal_spacing(8.0);
    bar_dock.children().add(left_pane);
    bar_dock.children().add(right_pane);
    bar_dock.children().add(bar);

    let controls_wrap = WrapPanel::new();
    controls_wrap.set_item_spacing(14.0);
    controls_wrap.set_line_spacing(10.0);

    let check = CheckBox::new();
    check.set_name(Some("GamepadCheckBox".to_owned()));
    check.set_content(Some(boxed_text("CheckBox (A/Space)")));

    let toggle = ToggleSwitch::new();
    toggle.set_name(Some("GamepadToggle".to_owned()));
    toggle.set_on_content(Some(boxed_text("Haptics On")));
    toggle.set_off_content(Some(boxed_text("Haptics Off")));

    let slider = Slider::new();
    slider.set_name(Some("GamepadSlider".to_owned()));
    slider.set_width(140.0);
    slider.set_minimum(0.0);
    slider.set_maximum(100.0);
    slider.set_range_value(50.0);
    XYFocus::set_is_focus_engagement_enabled(&slider, true);

    let number = NumberBox::new();
    number.set_name(Some("GamepadNumberBox".to_owned()));
    number.set_width(120.0);
    number.set_numeric_value(42.0);

    let rating = RatingControl::new();
    rating.set_name(Some("GamepadRating".to_owned()));
    rating.set_rating_value(3.0);

    controls_wrap.children().add(check);
    controls_wrap.children().add(toggle);
    controls_wrap.children().add(labeled_control("Slider (Engage A/B):", &slider.upcast()));
    controls_wrap.children().add(labeled_control("NumberBox:", &number.upcast()));
    controls_wrap.children().add(labeled_control("Rating:", &rating.upcast()));

    overflow_section.children().add(stage_box(&bar_dock.upcast(), Thickness::uniform(8.0)));
    overflow_section.children().add(controls_wrap);

    body.children().add(card(
        "CommandBar Overflow & Interactive Controls",
        Some("Open the overflow (...) with A/Enter, verify Left/Right stay inside the popup, and press B/Escape to close with :focus-visible restored."),
        &overflow_section.upcast(),
    ));

    // -------------------------------------------------------------------------
    // 5. Dynamic <InputGlyph>, 4-Channel Impulse Triggers & Virtual Cursor (E5)
    // -------------------------------------------------------------------------
    {
        use ferroui_gaming_input::{
            ActiveInputDeviceTracker, ControllerGlyphFamily, DeadzoneConfig, GamepadDeviceInfo,
            HapticMotorCommand, HapticTimeoutScheduler, InputActionMap, InputGlyphControl,
            MockGamepadBackend, PlayerSlot, UiAction, VirtualGamepadCursor,
        };
        use std::cell::RefCell;

        let gaming_stack = StackPanel::new();
        gaming_stack.set_spacing(10.0);

        let action_map = Rc::new(InputActionMap::default_console_and_pc());
        let tracker = ActiveInputDeviceTracker::new(ControllerGlyphFamily::Xbox);

        let glyph_row = WrapPanel::new();
        glyph_row.set_item_spacing(10.0);
        glyph_row.set_line_spacing(8.0);
        let confirm_glyph = InputGlyphControl::new(UiAction::UiConfirm, &tracker, action_map.clone());
        let cancel_glyph = InputGlyphControl::new(UiAction::UiCancel, &tracker, action_map.clone());
        let secondary_glyph = InputGlyphControl::new(UiAction::UiSecondary, &tracker, action_map.clone());
        let tab_prev_glyph = InputGlyphControl::new(UiAction::UiTabPrev, &tracker, action_map.clone());
        let tab_next_glyph = InputGlyphControl::new(UiAction::UiTabNext, &tracker, action_map.clone());

        glyph_row.children().add(labeled_control("Confirm:", &confirm_glyph.visual().upcast()));
        glyph_row.children().add(labeled_control("Cancel:", &cancel_glyph.visual().upcast()));
        glyph_row.children().add(labeled_control("Secondary:", &secondary_glyph.visual().upcast()));
        glyph_row.children().add(labeled_control("Prev Tab:", &tab_prev_glyph.visual().upcast()));
        glyph_row.children().add(labeled_control("Next Tab:", &tab_next_glyph.visual().upcast()));

        let family_picker = combo_box(
            &["Xbox Series", "PlayStation DualSense", "Nintendo Switch", "Steam Deck", "Keyboard + Mouse"],
            0,
        );
        family_picker.set_name(Some("InputGlyphFamilyPicker".to_owned()));
        {
            let tracker = tracker.clone();
            let log = log.clone();
            family_picker.selection_changed(move |sender, _| {
                let idx = sender.downcast_ref::<ComboBox>().map_or(0, |c| c.selected_index());
                let family = match idx {
                    1 => ControllerGlyphFamily::PlayStation,
                    2 => ControllerGlyphFamily::NintendoSwitch,
                    3 => ControllerGlyphFamily::SteamDeck,
                    4 => ControllerGlyphFamily::KeyboardMouse,
                    _ => ControllerGlyphFamily::Xbox,
                };
                tracker.notify_input_from(family);
                log.push(format!("[InputGlyph] Active device family -> {family:?}"));
            });
        }

        let mock_backend = Rc::new(RefCell::new(MockGamepadBackend::default()));
        mock_backend.borrow_mut().connect(
            GamepadDeviceInfo::from_usb_ids(1, 0x045E, 0x0B12, "Xbox Wireless Controller"),
            PlayerSlot::new(0, 1, 1),
        );
        let haptic_sched = Rc::new(RefCell::new(HapticTimeoutScheduler::default()));
        let impulse_btn = action_button("Test 4-Ch Impulse Triggers");
        impulse_btn.set_name(Some("GamepadImpulseTriggerTestBtn".to_owned()));
        {
            let mock_backend = mock_backend.clone();
            let haptic_sched = haptic_sched.clone();
            let log = log.clone();
            impulse_btn.click(move |_, _| {
                let cmd = HapticMotorCommand {
                    low_frequency: 0.45,
                    high_frequency: 0.30,
                    left_trigger_impulse: 0.75,
                    right_trigger_impulse: 0.85,
                    duration_ms: 90,
                };
                let ok = haptic_sched.borrow_mut().trigger(&mut *mock_backend.borrow_mut(), 1, cmd, 0);
                let stick = DeadzoneConfig::default().shape_stick(0.62, -0.35);
                log.push(format!(
                    "[Haptics] 4-Ch Impulse pulse dispatched={ok} (LT=0.75, RT=0.85, 90ms) | Stick=({:.2}, {:.2})",
                    stick.x, stick.y
                ));
            });
        }

        let virtual_cursor = Rc::new(RefCell::new(VirtualGamepadCursor::new(1920.0, 1080.0)));
        let vcursor_toggle = ToggleSwitch::new();
        vcursor_toggle.set_name(Some("VirtualGamepadCursorToggle".to_owned()));
        vcursor_toggle.set_on_content(Some(boxed_text("Virtual Cursor On")));
        vcursor_toggle.set_off_content(Some(boxed_text("Virtual Cursor Off")));
        {
            let virtual_cursor = virtual_cursor.clone();
            let log = log.clone();
            vcursor_toggle.click(move |sender, _| {
                let on = sender
                    .downcast_ref::<ToggleSwitch>()
                    .and_then(|t| t.is_checked())
                    .unwrap_or(false);
                virtual_cursor.borrow_mut().enabled = on;
                log.push(format!("[VirtualCursor] Magnetism enabled={on}"));
            });
        }

        let controls_bar = WrapPanel::new();
        controls_bar.set_item_spacing(12.0);
        controls_bar.set_line_spacing(8.0);
        controls_bar.children().add(labeled_control("Glyph Family:", &family_picker.upcast()));
        controls_bar.children().add(impulse_btn);
        controls_bar.children().add(vcursor_toggle);

        gaming_stack.children().add(controls_bar);
        gaming_stack.children().add(glyph_row);

        body.children().add(card(
            "Gaming Input: Dynamic <InputGlyph>, Impulse Triggers & Virtual Cursor",
            Some("Switch controller glyph packs in 1 frame, test 4-channel Xbox Impulse Trigger haptics, and toggle the magnetic Virtual Gamepad Cursor."),
            &gaming_stack.upcast(),
        ));
    }

    body.children().add(log_card);

    // -------------------------------------------------------------------------
    // Live Raw Input & Focus Event Observers (Zero-Leak Attach/Detach)
    // -------------------------------------------------------------------------
    {
        let key_val = key_val.clone();
        let device_val = device_val.clone();
        let phys_val = phys_val.clone();
        let state_val = state_val.clone();
        let badges = badges.clone();
        let log = log.clone();

        attach_raw_input_observer(&body, move |raw| {
            let Some(args) = raw.downcast_ref::<RawKeyEventArgs>() else {
                return;
            };
            let is_down = args.type_() == RawKeyEventType::KeyDown;
            let key = args.key();
            let dev = args.key_device_type();
            let phys = args.physical_key();
            let handled = args.handled();

            key_val.set_text(Some(&format!("{key:?}")));
            device_val.set_text(Some(&format!("{dev:?}")));
            phys_val.set_text(Some(&format!("{phys:?}")));
            state_val.set_text(Some(&format!(
                "{} · {}",
                if is_down { "KeyDown" } else { "KeyUp" },
                if handled { "Handled" } else { "Unhandled" }
            )));

            for (badge_key, border, lbl) in badges.iter() {
                if *badge_key == key {
                    set_badge_active(border, lbl, is_down);
                }
            }

            if is_down {
                log.push(format!(
                    "[{dev:?}] KeyDown {key:?} (Phys: {phys:?}, Handled: {handled})"
                ));
            }
        });
    }

    // Focus tracking via bubbling GotFocus on the page body (captures all descendants).
    {
        let focus_val = focus_val.clone();
        let vis_val = vis_val.clone();
        let log = log.clone();
        body.add_handler_with(
            InputElement::got_focus_event(),
            move |_, args: &FocusChangedEventArgs| {
                let source_el = args.source().and_then(|s| s.cast::<InputElement>());
                let desc = describe_element(source_el.as_deref());
                let focus_visible = source_el.as_ref().is_some_and(|e| e.classes().contains(":focus-visible"));
                focus_val.set_text(Some(&desc));
                vis_val.set_text(Some(&format!(
                    "{:?} · {:?}{}",
                    RevealFocus::focus_visual_kind(),
                    args.navigation_method,
                    if focus_visible { " · :focus-visible" } else { "" }
                )));
                log.push(format!(
                    "[Focus] -> {desc} ({:?}{})",
                    args.navigation_method,
                    if focus_visible { ", :focus-visible" } else { "" }
                ));
            },
            RoutingStrategies::DIRECT | RoutingStrategies::BUBBLE,
            true,
        );
    }

    // Restore global FocusVisualKind if the user leaves this page.
    body.detached_from_visual_tree(move |_| {
        RevealFocus::set_focus_visual_kind(initial_focus_visual);
    })
    .detach();

    page_shell(
        "Gamepad",
        "Test gamepad and remote navigation, XYFocus modes and strategies, RevealFocus glow, scroller-first focus retention, and CommandBar overflow traps with live diagnostics.",
        body,
    )
}
