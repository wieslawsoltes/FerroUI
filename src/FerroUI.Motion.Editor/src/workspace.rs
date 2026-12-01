//! Complete reusable `MotionEditorWorkspace` combining Menu Strip, Objects/Save/Settings/Status
//! drawer, live Stage slot with Transform Gizmo & floating visual editors, contextual Inspector,
//! and interactive bottom Motion Timeline.

use crate::ease_editor::{EaseCurveCanvas, EaseEditorPanel};
use crate::session::{
    ActivePopup, GizmoMode, GizmoSpace, MenuDrawerTab, MotionEditorSession,
};
use crate::theme::{
    brush, rgb_with_alpha, studio_button, studio_heading, studio_icon_button, studio_input,
    studio_label, ACCENT_ACTIVE, ACCENT_CYAN, ACCENT_DIRTY, ACCENT_PLAYHEAD, ACCENT_SPRING,
    ACCENT_VIOLET, BG_CHROME, BG_ELEVATED, BG_INPUT, BG_PANEL, BG_SELECTED, BORDER_HAIRLINE,
    BORDER_STRONG, TEXT_MUTED, TEXT_PRIMARY, TEXT_SECONDARY,
};
use crate::timeline_canvas::{
    MotionTimelineCanvas, TimelineCanvasEvent, TimelineCanvasRow, ROW_HEIGHT, RULER_HEIGHT,
};
use crate::visual_editors::{
    MotionStatsHud, RandomEditorPanel, ScrollEditorPanel, StaggerEditorPanel, TransformGizmoOverlay,
};
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::FontWeight;
use ferroui_base::{CornerRadius, Ref, Thickness};
use ferroui_controls::{
    Border, ColumnDefinitions, ContentControl, Control, Grid, RowDefinitions, ScrollViewer,
    StackPanel, TextBlock,
};
use ferroui_motion::{
    default_base_for_property, AutoplayMode, LoopSpec, MotionEase, MotionEngine, MotionObjectKind,
    MotionObjectRef, MotionValue, ParamValue, PropertyValueSpec, RandomSpec, ScrollTrigger,
    StaggerSpec, TimelineEntry,
};
use std::cell::RefCell;
use std::rc::Rc;

type Callback = Rc<dyn Fn(&MotionEditorSession)>;

/// Reusable, embeddable FerroUI Motion Editor workspace.
///
/// Embed inside FerroUI Designer Studio or directly inside any FerroUI application.
pub struct MotionEditorWorkspace {
    root: Ref<Grid>,
    session: Rc<RefCell<MotionEditorSession>>,
    strip_host: Ref<StackPanel>,
    drawer_host: Ref<Border>,
    drawer_content: Ref<StackPanel>,
    stage_host: Ref<ContentControl>,
    gizmo: Ref<TransformGizmoOverlay>,
    stats_hud: Rc<MotionStatsHud>,
    popup_host: Ref<ContentControl>,
    inspector_host: Ref<Border>,
    inspector_title: Ref<TextBlock>,
    inspector_content: Ref<StackPanel>,
    timeline_host: Ref<Border>,
    transport_bar: Ref<Grid>,
    sidebar_rows: Ref<StackPanel>,
    canvas: Ref<MotionTimelineCanvas>,
    on_save: RefCell<Option<Callback>>,
    on_change: RefCell<Option<Callback>>,
}

impl MotionEditorWorkspace {
    pub fn new(engine: MotionEngine) -> Rc<Self> {
        let session = Rc::new(RefCell::new(MotionEditorSession::new(engine)));

        let root = Grid::new();
        root.set_background(Some(brush(BG_CHROME)));
        root.set_row_definitions(RowDefinitions::parse("*,248").unwrap());
        root.set_column_definitions(ColumnDefinitions::parse("36,220,*,284").unwrap());

        // 1. Left Menu Strip (column 0, spans top row)
        let strip_border = Border::new();
        strip_border.set_background(Some(brush(BG_PANEL)));
        strip_border.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        strip_border.set_border_thickness(Thickness::new(0.0, 0.0, 1.0, 1.0));
        let strip_host = StackPanel::new();
        strip_host.set_spacing(4.0);
        strip_host.set_margin(Thickness::symmetric(4.0, 6.0));
        strip_border.set_child(Some(strip_host.clone().upcast::<Control>()));
        root.children().add(strip_border.upcast::<Control>());

        // 2. Left Drawer (column 1, top row)
        let drawer_host = Border::new();
        drawer_host.set_background(Some(brush(BG_PANEL)));
        drawer_host.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        drawer_host.set_border_thickness(Thickness::new(0.0, 0.0, 1.0, 1.0));
        Grid::set_column(&drawer_host, 1);
        let drawer_scroll = ScrollViewer::new();
        let drawer_content = StackPanel::new();
        drawer_content.set_spacing(6.0);
        drawer_content.set_margin(Thickness::uniform(8.0));
        drawer_scroll.set_content(Some(Control::boxed(
            drawer_content.clone().upcast::<Control>(),
        )));
        drawer_host.set_child(Some(drawer_scroll.upcast::<Control>()));
        root.children().add(drawer_host.clone().upcast::<Control>());

        // 3. Center Stage Slot + Transform Gizmo + Stats HUD + Popups (column 2, top row)
        let stage_grid = Grid::new();
        stage_grid.set_background(Some(brush(0xFF13_151A)));
        Grid::set_column(&stage_grid, 2);

        let stage_host = ContentControl::new();
        stage_host.set_horizontal_content_alignment(HorizontalAlignment::Stretch);
        stage_host.set_vertical_content_alignment(VerticalAlignment::Stretch);
        stage_grid
            .children()
            .add(stage_host.clone().upcast::<Control>());

        let gizmo = TransformGizmoOverlay::new();
        stage_grid.children().add(gizmo.clone().upcast::<Control>());

        let stats_hud = MotionStatsHud::new();
        let stats_ctrl = stats_hud.control();
        stats_ctrl.set_horizontal_alignment(HorizontalAlignment::Left);
        stats_ctrl.set_vertical_alignment(VerticalAlignment::Top);
        stats_ctrl.set_margin(Thickness::uniform(10.0));
        stage_grid.children().add(stats_ctrl);

        let popup_host = ContentControl::new();
        popup_host.set_horizontal_alignment(HorizontalAlignment::Right);
        popup_host.set_vertical_alignment(VerticalAlignment::Center);
        popup_host.set_margin(Thickness::uniform(12.0));
        stage_grid
            .children()
            .add(popup_host.clone().upcast::<Control>());

        root.children().add(stage_grid.upcast::<Control>());

        // 4. Right Inspector Dock (column 3, spans both rows)
        let inspector_host = Border::new();
        inspector_host.set_background(Some(brush(BG_PANEL)));
        inspector_host.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        inspector_host.set_border_thickness(Thickness::new(1.0, 0.0, 0.0, 0.0));
        Grid::set_column(&inspector_host, 3);
        Grid::set_row_span(&inspector_host, 2);

        let inspector_grid = Grid::new();
        inspector_grid.set_row_definitions(RowDefinitions::parse("34,*").unwrap());
        let inspector_header = Border::new();
        inspector_header.set_background(Some(brush(BG_CHROME)));
        inspector_header.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        inspector_header.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
        inspector_header.set_padding(Thickness::symmetric(10.0, 6.0));
        let inspector_title = studio_heading("Motion Inspector");
        inspector_header.set_child(Some(inspector_title.clone().upcast::<Control>()));
        inspector_grid
            .children()
            .add(inspector_header.upcast::<Control>());

        let inspector_scroll = ScrollViewer::new();
        Grid::set_row(&inspector_scroll, 1);
        let inspector_content = StackPanel::new();
        inspector_content.set_spacing(8.0);
        inspector_content.set_margin(Thickness::uniform(10.0));
        inspector_scroll.set_content(Some(Control::boxed(
            inspector_content.clone().upcast::<Control>(),
        )));
        inspector_grid
            .children()
            .add(inspector_scroll.upcast::<Control>());
        inspector_host.set_child(Some(inspector_grid.upcast::<Control>()));
        root.children()
            .add(inspector_host.clone().upcast::<Control>());

        // 5. Bottom Interactive Timeline Dock (row 1, columns 0..3)
        let timeline_host = Border::new();
        timeline_host.set_background(Some(brush(BG_CHROME)));
        timeline_host.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        timeline_host.set_border_thickness(Thickness::new(0.0, 1.0, 0.0, 0.0));
        Grid::set_row(&timeline_host, 1);
        Grid::set_column_span(&timeline_host, 3);

        let timeline_grid = Grid::new();
        timeline_grid.set_row_definitions(RowDefinitions::parse("36,*").unwrap());
        timeline_grid.set_column_definitions(ColumnDefinitions::parse("216,*").unwrap());

        let transport_border = Border::new();
        transport_border.set_background(Some(brush(BG_PANEL)));
        transport_border.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        transport_border.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
        transport_border.set_padding(Thickness::symmetric(8.0, 4.0));
        Grid::set_column_span(&transport_border, 2);
        let transport_bar = Grid::new();
        transport_bar.set_column_definitions(ColumnDefinitions::parse("Auto,*,Auto").unwrap());
        transport_border.set_child(Some(transport_bar.clone().upcast::<Control>()));
        timeline_grid
            .children()
            .add(transport_border.upcast::<Control>());

        // Sidebar tree
        let sidebar_border = Border::new();
        sidebar_border.set_background(Some(brush(BG_PANEL)));
        sidebar_border.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        sidebar_border.set_border_thickness(Thickness::new(0.0, 0.0, 1.0, 0.0));
        Grid::set_row(&sidebar_border, 1);
        let sidebar_scroll = ScrollViewer::new();
        let sidebar_rows = StackPanel::new();
        sidebar_rows.set_spacing(0.0);
        sidebar_scroll.set_content(Some(Control::boxed(
            sidebar_rows.clone().upcast::<Control>(),
        )));
        sidebar_border.set_child(Some(sidebar_scroll.upcast::<Control>()));
        timeline_grid
            .children()
            .add(sidebar_border.upcast::<Control>());

        // Interactive canvas
        let canvas = MotionTimelineCanvas::new();
        let canvas_scroll = ScrollViewer::new();
        Grid::set_row(&canvas_scroll, 1);
        Grid::set_column(&canvas_scroll, 1);
        canvas_scroll.set_content(Some(Control::boxed(canvas.clone().upcast::<Control>())));
        timeline_grid
            .children()
            .add(canvas_scroll.upcast::<Control>());

        timeline_host.set_child(Some(timeline_grid.upcast::<Control>()));
        root.children()
            .add(timeline_host.clone().upcast::<Control>());

        let workspace = Rc::new(Self {
            root,
            session,
            strip_host,
            drawer_host,
            drawer_content,
            stage_host,
            gizmo,
            stats_hud,
            popup_host,
            inspector_host,
            inspector_title,
            inspector_content,
            timeline_host,
            transport_bar,
            sidebar_rows,
            canvas,
            on_save: RefCell::new(None),
            on_change: RefCell::new(None),
        });

        workspace.connect_events();
        workspace.refresh();
        workspace
    }

    pub fn control(&self) -> Ref<Control> {
        self.root.clone().upcast::<Control>()
    }

    pub fn session(&self) -> Rc<RefCell<MotionEditorSession>> {
        self.session.clone()
    }

    /// Mounts any live FerroUI control or preview canvas into the center stage slot.
    pub fn set_stage_content(&self, content: Option<Ref<Control>>) {
        self.stage_host
            .set_content(content.map(Control::boxed));
    }

    pub fn on_save(&self, cb: impl Fn(&MotionEditorSession) + 'static) {
        *self.on_save.borrow_mut() = Some(Rc::new(cb));
    }

    pub fn on_change(&self, cb: impl Fn(&MotionEditorSession) + 'static) {
        *self.on_change.borrow_mut() = Some(Rc::new(cb));
    }

    /// Replaces the engine snapshot (e.g. when the host Designer document reloads).
    pub fn set_engine(self: &Rc<Self>, engine: MotionEngine) {
        *self.session.borrow_mut() = MotionEditorSession::new(engine);
        self.refresh();
    }

    /// Opens one of the dedicated visual editor popups programmatically.
    pub fn open_popup(self: &Rc<Self>, popup: ActivePopup) {
        self.session.borrow_mut().active_popup = popup;
        self.refresh();
    }

    fn emit_change(&self) {
        if let Some(cb) = self.on_change.borrow().clone() {
            cb(&self.session.borrow());
        }
    }

    fn connect_events(self: &Rc<Self>) {
        // Timeline canvas events
        let weak = Rc::downgrade(self);
        self.canvas.on_event(move |ev| {
            let Some(this) = weak.upgrade() else { return };
            {
                let mut s = this.session.borrow_mut();
                match ev {
                    TimelineCanvasEvent::Seek(ms) => s.seek_ms(ms),
                    TimelineCanvasEvent::SelectEntry {
                        entry_index,
                        additive,
                    } => {
                        s.selected_entry_index = Some(entry_index);
                        if !additive {
                            s.selected_entries.clear();
                        }
                        s.selected_entries.insert(entry_index);
                    }
                    TimelineCanvasEvent::SelectProperty {
                        entry_index,
                        property,
                    } => {
                        s.selected_entry_index = Some(entry_index);
                        s.selected_property = Some(property);
                    }
                    TimelineCanvasEvent::MoveSegment {
                        entry_index,
                        new_start_ms,
                    } => {
                        if let Some(obj) = s.selected_object.clone() {
                            if obj.kind == MotionObjectKind::Timeline {
                                s.engine.push_undo_checkpoint();
                                if let Some(tl) = s
                                    .engine
                                    .active
                                    .timelines
                                    .iter_mut()
                                    .find(|t| t.id == obj.id)
                                {
                                    tl.move_entry(entry_index, new_start_ms);
                                }
                            }
                        }
                    }
                    TimelineCanvasEvent::ResizeSegment {
                        entry_index,
                        new_duration_ms,
                    } => {
                        if let Some(obj) = s.selected_object.clone() {
                            if obj.kind == MotionObjectKind::Timeline {
                                s.engine.push_undo_checkpoint();
                                if let Some(tl) = s
                                    .engine
                                    .active
                                    .timelines
                                    .iter_mut()
                                    .find(|t| t.id == obj.id)
                                {
                                    tl.resize_entry(entry_index, new_duration_ms);
                                }
                            }
                        }
                    }
                    TimelineCanvasEvent::MoveKeyframe {
                        entry_index,
                        property,
                        old_ms,
                        new_ms,
                        duplicate,
                    } => {
                        s.selected_entry_index = Some(entry_index);
                        let dur = s.active_duration_ms().max(1.0);
                        let old_p = (old_ms / dur).clamp(0.0, 1.0);
                        let new_p = (new_ms / dur).clamp(0.0, 1.0);
                        s.engine.push_undo_checkpoint();
                        if let Some(anim) = s.active_animation_mut() {
                            if let Some(track) = anim.track_mut(&property) {
                                let keys =
                                    track.editable_keyframes(&default_base_for_property(&property));
                                if let Some(found) = keys
                                    .iter()
                                    .find(|k| (k.progress - old_p).abs() < 0.03)
                                    .cloned()
                                {
                                    if !duplicate {
                                        track.remove_keyframe_near(old_p, 0.03);
                                    }
                                    track.upsert_keyframe(new_p, found.value, found.ease);
                                }
                            }
                        }
                    }
                    TimelineCanvasEvent::Zoom { factor, pivot_ms } => {
                        s.zoom_timeline(factor, pivot_ms);
                    }
                    TimelineCanvasEvent::Pan(delta_ms) => {
                        let span = (s.view_end_ms - s.view_start_ms).max(50.0);
                        let max_end = (s.active_duration_ms() * 1.25).max(span);
                        let start = (s.view_start_ms + delta_ms).clamp(0.0, (max_end - span).max(0.0));
                        s.view_start_ms = start;
                        s.view_end_ms = start + span;
                    }
                }
            }
            this.emit_change();
            this.refresh();
        });

        // Transform gizmo drags write keyframes directly at playhead
        let weak = Rc::downgrade(self);
        self.gizmo.on_pose_change(move |pose| {
            let Some(this) = weak.upgrade() else { return };
            {
                let mut s = this.session.borrow_mut();
                s.gizmo_pose = pose;
                s.record_keyframe_at_playhead("x", MotionValue::Number((pose.x * 10.0).round() / 10.0));
                s.record_keyframe_at_playhead("y", MotionValue::Number((pose.y * 10.0).round() / 10.0));
                s.record_keyframe_at_playhead(
                    "rotate",
                    MotionValue::Number((pose.rotate_deg * 10.0).round() / 10.0),
                );
            }
            this.emit_change();
            this.refresh();
        });
    }

    /// Rebuilds all dynamic editor panels from the current `MotionEditorSession`.
    pub fn refresh(self: &Rc<Self>) {
        self.rebuild_menu_strip();
        self.rebuild_drawer();
        self.rebuild_transport_and_timeline();
        self.rebuild_inspector();
        self.rebuild_overlays();
    }

    fn rebuild_menu_strip(self: &Rc<Self>) {
        self.strip_host.children().clear();
        let (expanded, drawer, docked, dirty_count, show_stats) = {
            let s = self.session.borrow();
            (
                s.menu_expanded,
                s.active_drawer,
                s.docked_mode,
                s.engine.dirty_count(),
                s.show_stats,
            )
        };

        let items: Vec<(String, bool, Box<dyn Fn(&Rc<Self>)>)> = vec![
            (
                if expanded { "◀".into() } else { "▶".into() },
                expanded,
                Box::new(|this| {
                    let mut s = this.session.borrow_mut();
                    s.menu_expanded = !s.menu_expanded;
                }),
            ),
            (
                if docked { "⊞".into() } else { "❐".into() },
                docked,
                Box::new(|this| {
                    let mut s = this.session.borrow_mut();
                    s.docked_mode = !s.docked_mode;
                }),
            ),
            (
                if dirty_count > 0 {
                    format!("{dirty_count}")
                } else {
                    "●".into()
                },
                drawer == MenuDrawerTab::Save && expanded,
                Box::new(|this| {
                    let mut s = this.session.borrow_mut();
                    s.menu_expanded = true;
                    s.active_drawer = MenuDrawerTab::Save;
                }),
            ),
            (
                "⚙".into(),
                drawer == MenuDrawerTab::Settings && expanded,
                Box::new(|this| {
                    let mut s = this.session.borrow_mut();
                    s.menu_expanded = true;
                    s.active_drawer = MenuDrawerTab::Settings;
                }),
            ),
            (
                "∿".into(),
                drawer == MenuDrawerTab::Status && expanded || show_stats,
                Box::new(|this| {
                    let mut s = this.session.borrow_mut();
                    s.menu_expanded = true;
                    s.active_drawer = MenuDrawerTab::Status;
                }),
            ),
            (
                "▤".into(),
                drawer == MenuDrawerTab::Objects && expanded,
                Box::new(|this| {
                    let mut s = this.session.borrow_mut();
                    s.menu_expanded = true;
                    s.active_drawer = MenuDrawerTab::Objects;
                }),
            ),
        ];

        for (symbol, active, action) in items {
            let btn = studio_icon_button(&symbol, active);
            btn.set_width(26.0);
            btn.set_height(26.0);
            if dirty_count > 0 && symbol == format!("{dirty_count}") {
                btn.set_foreground(Some(brush(ACCENT_DIRTY)));
                btn.set_border_brush(Some(brush(ACCENT_DIRTY)));
            }
            let weak = Rc::downgrade(self);
            btn.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    action(&this);
                    this.refresh();
                }
            });
            self.strip_host.children().add(btn.upcast::<Control>());
        }
    }

    fn rebuild_drawer(self: &Rc<Self>) {
        self.drawer_content.children().clear();
        let (expanded, tab, dirty_count, version_labels, active_ver, ui_scale, show_stats, stats) = {
            let s = self.session.borrow();
            (
                s.menu_expanded,
                s.active_drawer,
                s.engine.dirty_count(),
                s.engine.version_labels(),
                s.engine.active_version_label(),
                s.ui_scale,
                s.show_stats,
                s.engine.stats,
            )
        };
        self.drawer_host.set_is_visible(expanded);
        if !expanded {
            return;
        }

        // Save / Versions bar (always accessible in Save tab or compact header)
        let title_text = match tab {
            MenuDrawerTab::Objects => "Motion Objects",
            MenuDrawerTab::Save => "Save & Versions",
            MenuDrawerTab::Settings => "Editor Settings",
            MenuDrawerTab::Status => "Compositor Status",
        };
        self.drawer_content
            .children()
            .add(studio_heading(title_text).upcast::<Control>());

        // Compact Save & Version comparison bar
        let save_row = StackPanel::new();
        save_row.set_orientation(Orientation::Horizontal);
        save_row.set_spacing(4.0);
        let save_btn = studio_button(
            if dirty_count > 0 { "SAVE*" } else { "SAVE" },
            dirty_count > 0,
        );
        save_btn.set_font_size(10.0);
        let weak = Rc::downgrade(self);
        save_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().engine.mark_saved();
                if let Some(cb) = this.on_save.borrow().clone() {
                    cb(&this.session.borrow());
                }
                this.refresh();
            }
        });
        save_row.children().add(save_btn.upcast::<Control>());

        let revert_btn = studio_button("REVERT", false);
        revert_btn.set_font_size(10.0);
        let weak = Rc::downgrade(self);
        revert_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().engine.revert_all();
                this.emit_change();
                this.refresh();
            }
        });
        save_row.children().add(revert_btn.upcast::<Control>());

        let ver_btn = studio_button(&active_ver, false);
        ver_btn.set_font_size(10.0);
        let weak = Rc::downgrade(self);
        ver_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().engine.cycle_version(true);
                this.emit_change();
                this.refresh();
            }
        });
        save_row.children().add(ver_btn.upcast::<Control>());

        let add_ver = studio_icon_button("+", false);
        add_ver.set_font_size(10.5);
        let weak = Rc::downgrade(self);
        add_ver.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().engine.create_version();
                this.refresh();
            }
        });
        save_row.children().add(add_ver.upcast::<Control>());
        self.drawer_content
            .children()
            .add(save_row.upcast::<Control>());

        match tab {
            MenuDrawerTab::Settings => {
                let scale_lbl = studio_label(&format!("UI Scale: {:.0}%", ui_scale * 100.0), 11.0, TEXT_SECONDARY);
                self.drawer_content.children().add(scale_lbl.upcast::<Control>());
                let scale_row = StackPanel::new();
                scale_row.set_orientation(Orientation::Horizontal);
                scale_row.set_spacing(4.0);
                for (lbl, delta) in [("-", -0.1), ("Reset", 0.0), ("+", 0.1)] {
                    let b = studio_button(lbl, false);
                    let weak = Rc::downgrade(self);
                    b.click(move |_, _| {
                        if let Some(this) = weak.upgrade() {
                            let mut s = this.session.borrow_mut();
                            s.ui_scale = if delta == 0.0 {
                                1.0
                            } else {
                                (s.ui_scale + delta).clamp(0.75, 1.5)
                            };
                            drop(s);
                            this.refresh();
                        }
                    });
                    scale_row.children().add(b.upcast::<Control>());
                }
                self.drawer_content.children().add(scale_row.upcast::<Control>());

                let stats_btn = studio_button(
                    if show_stats { "Show Stats HUD: ON" } else { "Show Stats HUD: OFF" },
                    show_stats,
                );
                let weak = Rc::downgrade(self);
                stats_btn.click(move |_, _| {
                    if let Some(this) = weak.upgrade() {
                        let mut s = this.session.borrow_mut();
                        s.show_stats = !s.show_stats;
                        drop(s);
                        this.refresh();
                    }
                });
                self.drawer_content.children().add(stats_btn.upcast::<Control>());
            }
            MenuDrawerTab::Status => {
                self.drawer_content
                    .children()
                    .add(studio_label("Runtime: FerroUI Compositor", 11.0, ACCENT_ACTIVE).upcast::<Control>());
                self.drawer_content.children().add(
                    studio_label(&format!("Registered objects: {}", stats.registered_objects), 10.5, TEXT_SECONDARY)
                        .upcast::<Control>(),
                );
                self.drawer_content.children().add(
                    studio_label(&format!("Active tracks: {}", stats.active_tweens), 10.5, TEXT_SECONDARY)
                        .upcast::<Control>(),
                );
                self.drawer_content.children().add(
                    studio_label(&format!("Versions: {}", version_labels.join(", ")), 10.5, TEXT_MUTED)
                        .upcast::<Control>(),
                );
            }
            MenuDrawerTab::Objects | MenuDrawerTab::Save => {
                self.rebuild_object_groups();
            }
        }
    }

    fn rebuild_object_groups(self: &Rc<Self>) {
        let (setters, animations, timelines, layouts, selected, dirty_set) = {
            let s = self.session.borrow();
            (
                s.engine.active.setters.iter().map(|x| x.id.clone()).collect::<Vec<_>>(),
                s.engine.active.animations.iter().map(|x| x.id.clone()).collect::<Vec<_>>(),
                s.engine.active.timelines.iter().map(|x| x.id.clone()).collect::<Vec<_>>(),
                s.engine.active.layouts.iter().map(|x| x.id.clone()).collect::<Vec<_>>(),
                s.selected_object.clone(),
                s.engine.dirty_objects(),
            )
        };

        let groups = [
            ("Setters", "⊕", MotionObjectKind::Setter, setters),
            ("Animations", "▷", MotionObjectKind::Animation, animations),
            ("Timelines", "≡", MotionObjectKind::Timeline, timelines),
            ("Layouts", "⊞", MotionObjectKind::Layout, layouts),
        ];

        for (title, icon, kind, ids) in groups {
            if ids.is_empty() {
                continue;
            }
            let header = studio_label(&format!("▾  {title}"), 10.5, TEXT_MUTED);
            header.set_font_weight(FontWeight::SemiBold);
            header.set_margin(Thickness::new(2.0, 6.0, 0.0, 2.0));
            self.drawer_content.children().add(header.upcast::<Control>());

            for id in ids {
                let obj_ref = MotionObjectRef {
                    kind,
                    id: id.clone(),
                };
                let is_sel = selected.as_ref() == Some(&obj_ref);
                let is_dirty = dirty_set.contains(&obj_ref);

                let row = Grid::new();
                row.set_column_definitions(ColumnDefinitions::parse("*,Auto").unwrap());
                let btn = studio_button(&format!("{icon}  {id}"), is_sel);
                btn.set_horizontal_alignment(HorizontalAlignment::Stretch);
                btn.set_horizontal_content_alignment(HorizontalAlignment::Left);
                btn.set_padding(Thickness::symmetric(6.0, 3.0));
                btn.set_background(Some(brush(if is_sel { BG_SELECTED } else { 0x0000_0000 })));
                btn.set_border_thickness(Thickness::uniform(if is_sel { 1.0 } else { 0.0 }));
                let weak = Rc::downgrade(self);
                let target_ref = obj_ref.clone();
                btn.click(move |_, _| {
                    if let Some(this) = weak.upgrade() {
                        {
                            let mut s = this.session.borrow_mut();
                            s.selected_object = Some(target_ref.clone());
                            s.selected_entry_index = Some(0);
                            s.selected_property = None;
                            s.fit_timeline_to_width();
                        }
                        this.refresh();
                    }
                });
                row.children().add(btn.upcast::<Control>());

                if is_dirty {
                    let dot = studio_icon_button("●", false);
                    dot.set_width(20.0);
                    dot.set_min_width(20.0);
                    dot.set_padding(Thickness::uniform(0.0));
                    dot.set_background(Some(brush(0x0000_0000)));
                    dot.set_border_thickness(Thickness::uniform(0.0));
                    dot.set_foreground(Some(brush(ACCENT_DIRTY)));
                    Grid::set_column(&dot, 1);
                    let weak = Rc::downgrade(self);
                    let revert_ref = obj_ref.clone();
                    dot.click(move |_, _| {
                        if let Some(this) = weak.upgrade() {
                            this.session.borrow_mut().engine.revert_object(&revert_ref);
                            this.emit_change();
                            this.refresh();
                        }
                    });
                    row.children().add(dot.upcast::<Control>());
                }
                self.drawer_content.children().add(row.upcast::<Control>());
            }
        }
    }

    fn rebuild_transport_and_timeline(self: &Rc<Self>) {
        self.transport_bar.children().clear();
        self.sidebar_rows.children().clear();

        let (playing, playhead_ms, rate, loop_on, clamp, snap, view_start, view_end, title_id) = {
            let s = self.session.borrow();
            let id = s
                .selected_object
                .as_ref()
                .map_or_else(|| "Timeline".to_owned(), |o| o.id.clone());
            (
                s.playing,
                s.playhead_ms,
                s.playback_rate,
                s.loop_enabled,
                s.clamp_range_ms,
                s.snap_enabled,
                s.view_start_ms,
                s.view_end_ms,
                id,
            )
        };

        // Left: object title + expand/collapse
        let left = StackPanel::new();
        left.set_orientation(Orientation::Horizontal);
        left.set_spacing(6.0);
        left.set_vertical_alignment(VerticalAlignment::Center);
        left.children()
            .add(studio_heading(&format!("≡  {title_id}")).upcast::<Control>());
        let expand_all = studio_icon_button("⇅", false);
        let weak = Rc::downgrade(self);
        expand_all.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().handle_key(
                    ferroui_base::input::Key::E,
                    ferroui_base::input::KeyModifiers::CONTROL | ferroui_base::input::KeyModifiers::ALT,
                );
                this.refresh();
            }
        });
        left.children().add(expand_all.upcast::<Control>());
        self.transport_bar.children().add(left.upcast::<Control>());

        // Center: Transport controls
        let center = StackPanel::new();
        center.set_orientation(Orientation::Horizontal);
        center.set_spacing(4.0);
        center.set_horizontal_alignment(HorizontalAlignment::Center);
        center.set_vertical_alignment(VerticalAlignment::Center);
        Grid::set_column(&center, 1);

        let to_start = studio_icon_button("|<", false);
        let weak = Rc::downgrade(self);
        to_start.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().seek_ms(0.0);
                this.refresh();
            }
        });
        center.children().add(to_start.upcast::<Control>());

        let play_btn = studio_icon_button(if playing { "❚❚" } else { "▷" }, playing);
        let weak = Rc::downgrade(self);
        play_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut s = this.session.borrow_mut();
                s.playing = !s.playing;
                drop(s);
                this.refresh();
            }
        });
        center.children().add(play_btn.upcast::<Control>());

        let restart_btn = studio_icon_button("↻", false);
        let weak = Rc::downgrade(self);
        restart_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut s = this.session.borrow_mut();
                s.playhead_ms = s.clamp_range_ms.map_or(0.0, |(a, _)| a);
                s.playing = true;
                drop(s);
                this.refresh();
            }
        });
        center.children().add(restart_btn.upcast::<Control>());

        // Playhead ms & speed badge
        let readout = studio_button(&format!("{playhead_ms:.0} ms  {rate:.2}×"), false);
        readout.set_foreground(Some(brush(ACCENT_ACTIVE)));
        readout.set_font_family(ferroui_base::media::FontFamily::from("monospace"));
        let weak = Rc::downgrade(self);
        readout.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut s = this.session.borrow_mut();
                s.playback_rate = match s.playback_rate {
                    r if r < 0.3 => 0.5,
                    r if r < 0.8 => 1.0,
                    r if r < 1.5 => 2.0,
                    _ => 0.25,
                };
                drop(s);
                this.refresh();
            }
        });
        center.children().add(readout.upcast::<Control>());

        let loop_btn = studio_icon_button("∞", loop_on);
        let weak = Rc::downgrade(self);
        loop_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut s = this.session.borrow_mut();
                s.loop_enabled = !s.loop_enabled;
                drop(s);
                this.refresh();
            }
        });
        center.children().add(loop_btn.upcast::<Control>());

        let clamp_btn = studio_button("[ ]", clamp.is_some());
        let weak = Rc::downgrade(self);
        clamp_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().toggle_clamp_to_selection();
                this.refresh();
            }
        });
        center.children().add(clamp_btn.upcast::<Control>());

        let snap_btn = studio_icon_button("#", snap);
        let weak = Rc::downgrade(self);
        snap_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut s = this.session.borrow_mut();
                s.snap_enabled = !s.snap_enabled;
                drop(s);
                this.refresh();
            }
        });
        center.children().add(snap_btn.upcast::<Control>());
        self.transport_bar.children().add(center.upcast::<Control>());

        // Right: Visual editor shortcuts + Zoom + Fit
        let right = StackPanel::new();
        right.set_orientation(Orientation::Horizontal);
        right.set_spacing(4.0);
        right.set_vertical_alignment(VerticalAlignment::Center);
        Grid::set_column(&right, 2);

        for (lbl, factor) in [("−", 0.8), ("+", 1.25), ("Fit", 0.0)] {
            let b = studio_button(lbl, false);
            b.set_padding(Thickness::symmetric(6.0, 2.0));
            let weak = Rc::downgrade(self);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut s = this.session.borrow_mut();
                    if factor == 0.0 {
                        s.fit_timeline_to_width();
                    } else {
                        let pivot = s.playhead_ms;
                        s.zoom_timeline(factor, pivot);
                    }
                    drop(s);
                    this.refresh();
                }
            });
            right.children().add(b.upcast::<Control>());
        }
        self.transport_bar.children().add(right.upcast::<Control>());

        // Sidebar ruler spacer
        let spacer = Border::new();
        spacer.set_height(RULER_HEIGHT);
        spacer.set_border_brush(Some(brush(BORDER_HAIRLINE)));
        spacer.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
        spacer.set_padding(Thickness::symmetric(8.0, 4.0));
        spacer.set_child(Some(
            studio_label("Hierarchy / Tracks", 10.0, TEXT_MUTED).upcast::<Control>(),
        ));
        self.sidebar_rows.children().add(spacer.upcast::<Control>());

        // Populate synchronized sidebar rows + canvas rows
        let mut canvas_rows = Vec::new();
        let s = self.session.borrow();
        let active_tl = match &s.selected_object {
            Some(obj) if obj.kind == MotionObjectKind::Timeline => s
                .engine
                .active
                .timelines
                .iter()
                .find(|t| t.id == obj.id),
            _ => s.engine.active.timelines.first(),
        };

        if let Some(tl) = active_tl {
            let total = tl.total_duration_ms();
            let infinite = matches!(
                tl.params.loop_spec.resolve(&s.engine.active.defaults.loop_spec),
                LoopSpec::Infinite
            );
            canvas_rows.push(TimelineCanvasRow::RootSummary {
                id: tl.id.clone(),
                start_ms: 0.0,
                end_ms: total,
                color_rgb: tl.color_rgb,
                infinite,
            });
            self.add_sidebar_row(&format!("≡  {}", tl.id), TEXT_PRIMARY, false, false, None, None);

            let spans = tl.resolve_spans();
            for (idx, (entry, span)) in tl.entries.iter().zip(spans.iter()).enumerate() {
                let is_sel = s.selected_entry_index == Some(idx) || s.selected_entries.contains(&idx);
                let is_expanded = s.expanded_entries.contains(&idx);
                match entry {
                    TimelineEntry::Label { id, .. } => {
                        canvas_rows.push(TimelineCanvasRow::Label {
                            entry_index: idx,
                            id: id.clone(),
                            time_ms: span.start_ms,
                            selected: is_sel,
                        });
                        self.add_sidebar_row(
                            &format!("  ◈  label {id}"),
                            ACCENT_DIRTY,
                            is_sel,
                            false,
                            Some(idx),
                            None,
                        );
                    }
                    TimelineEntry::Callback { id, .. } => {
                        canvas_rows.push(TimelineCanvasRow::Label {
                            entry_index: idx,
                            id: id.clone(),
                            time_ms: span.start_ms,
                            selected: is_sel,
                        });
                        self.add_sidebar_row(
                            &format!("  ◆  call {id}"),
                            ACCENT_CYAN,
                            is_sel,
                            false,
                            Some(idx),
                            None,
                        );
                    }
                    TimelineEntry::Animation { animation, .. } => {
                        let child_inf = matches!(
                            animation.params.loop_spec.resolve(&tl.defaults.loop_spec),
                            LoopSpec::Infinite
                        );
                        canvas_rows.push(TimelineCanvasRow::Segment {
                            entry_index: idx,
                            id: animation.id.clone(),
                            start_ms: span.start_ms,
                            end_ms: span.end_ms,
                            color_rgb: animation.color_rgb,
                            selected: is_sel,
                            muted: span.muted,
                            infinite: child_inf,
                        });
                        let chevron = if is_expanded { "▾" } else { "▸" };
                        self.add_sidebar_row(
                            &format!("  {chevron}  {}", animation.id),
                            if span.muted {
                                TEXT_MUTED
                            } else {
                                rgb_with_alpha(animation.color_rgb, 0xFF)
                            },
                            is_sel,
                            span.muted,
                            Some(idx),
                            None,
                        );
                        if is_expanded {
                            for track in &animation.tracks {
                                let base = default_base_for_property(&track.property);
                                let keys = track.editable_keyframes(&base);
                                let key_times: Vec<f64> = keys
                                    .iter()
                                    .map(|k| span.start_ms + k.progress * span.duration_ms)
                                    .collect();
                                let prop_sel = s.selected_entry_index == Some(idx)
                                    && s.selected_property.as_deref() == Some(track.property.as_str());
                                canvas_rows.push(TimelineCanvasRow::PropertyTrack {
                                    entry_index: idx,
                                    property: track.property.clone(),
                                    start_ms: span.start_ms,
                                    end_ms: span.end_ms,
                                    color_rgb: animation.color_rgb,
                                    keyframe_times_ms: key_times,
                                    selected_keyframes: if prop_sel {
                                        s.selected_keyframes
                                            .iter()
                                            .map(|p| span.start_ms + p * span.duration_ms)
                                            .collect()
                                    } else {
                                        Vec::new()
                                    },
                                    selected: prop_sel,
                                    muted: track.muted || span.muted,
                                });
                                self.add_sidebar_row(
                                    &format!("        └  {}", track.property),
                                    if track.muted { TEXT_MUTED } else { TEXT_SECONDARY },
                                    prop_sel,
                                    track.muted,
                                    Some(idx),
                                    Some(track.property.clone()),
                                );
                            }
                        }
                    }
                }
            }
        }
        drop(s);

        self.canvas.set_rows(canvas_rows);
        self.canvas.set_viewport(view_start, view_end, playhead_ms);
        self.canvas.set_clamp_range(clamp);
        self.canvas
            .set_snap_step(snap.then_some(self.session.borrow().grid_step_ms));
    }

    fn add_sidebar_row(
        self: &Rc<Self>,
        label: &str,
        color: u32,
        selected: bool,
        muted: bool,
        entry_index: Option<usize>,
        property: Option<String>,
    ) {
        let row = Border::new();
        row.set_height(ROW_HEIGHT);
        row.set_background(Some(brush(if selected { BG_SELECTED } else { BG_PANEL })));
        row.set_border_brush(Some(brush(0xFF22_252B)));
        row.set_border_thickness(Thickness::new(0.0, 0.0, 0.0, 1.0));
        row.set_padding(Thickness::symmetric(6.0, 0.0));

        let g = Grid::new();
        g.set_column_definitions(ColumnDefinitions::parse("*,24").unwrap());

        let btn = studio_button(label, false);
        btn.set_horizontal_alignment(HorizontalAlignment::Stretch);
        btn.set_horizontal_content_alignment(HorizontalAlignment::Left);
        btn.set_padding(Thickness::symmetric(2.0, 2.0));
        btn.set_background(Some(brush(0x0000_0000)));
        btn.set_border_thickness(Thickness::uniform(0.0));
        btn.set_foreground(Some(brush(color)));
        let weak = Rc::downgrade(self);
        let prop_clone = property.clone();
        btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if let Some(idx) = entry_index {
                    let mut s = this.session.borrow_mut();
                    s.selected_entry_index = Some(idx);
                    s.selected_entries.clear();
                    s.selected_entries.insert(idx);
                    if let Some(prop) = &prop_clone {
                        s.selected_property = Some(prop.clone());
                    } else if !s.expanded_entries.remove(&idx) {
                        s.expanded_entries.insert(idx);
                    }
                }
                this.refresh();
            }
        });
        g.children().add(btn.upcast::<Control>());

        if let Some(idx) = entry_index {
            let eye = studio_icon_button(if muted { "○" } else { "◉" }, false);
            eye.set_width(22.0);
            eye.set_min_width(22.0);
            eye.set_padding(Thickness::uniform(0.0));
            eye.set_background(Some(brush(0x0000_0000)));
            eye.set_border_thickness(Thickness::uniform(0.0));
            eye.set_foreground(Some(brush(if muted { TEXT_MUTED } else { ACCENT_ACTIVE })));
            Grid::set_column(&eye, 1);
            let weak = Rc::downgrade(self);
            let prop_mute = property;
            eye.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    {
                        let mut s = this.session.borrow_mut();
                        if let Some(obj) = s.selected_object.clone() {
                            if obj.kind == MotionObjectKind::Timeline {
                                s.engine.push_undo_checkpoint();
                                if let Some(tl) = s
                                    .engine
                                    .active
                                    .timelines
                                    .iter_mut()
                                    .find(|t| t.id == obj.id)
                                {
                                    if let Some(TimelineEntry::Animation { animation, .. }) =
                                        tl.entries.get_mut(idx)
                                    {
                                        if let Some(prop) = &prop_mute {
                                            if let Some(track) = animation.track_mut(prop) {
                                                track.muted = !track.muted;
                                            }
                                        } else {
                                            let cur = *animation
                                                .params
                                                .muted
                                                .resolve(&tl.defaults.muted);
                                            animation.params.muted = ParamValue::Override(!cur);
                                        }
                                    }
                                }
                            }
                        }
                    }
                    this.emit_change();
                    this.refresh();
                }
            });
            g.children().add(eye.upcast::<Control>());
        }

        row.set_child(Some(g.upcast::<Control>()));
        self.sidebar_rows.children().add(row.upcast::<Control>());
    }

    fn rebuild_inspector(self: &Rc<Self>) {
        self.inspector_content.children().clear();
        let s = self.session.borrow();
        let obj_title = s
            .selected_object
            .as_ref()
            .map_or_else(|| "Inspector".into(), |o| o.id.clone());
        self.inspector_title.set_text(Some(&obj_title));

        // 1. Target folder (gizmo controls + selector + property rows + Add property)
        let gizmo_mode = s.gizmo_mode;
        let gizmo_space = s.gizmo_space;
        let selected_prop = s.selected_property.clone();
        let active_anim = s.active_animation().cloned();
        let active_setter = s.selected_object.as_ref().and_then(|o| {
            (o.kind == MotionObjectKind::Setter)
                .then(|| s.engine.active.setters.iter().find(|st| st.id == o.id).cloned())
                .flatten()
        });
        let defaults = s.engine.active.defaults.clone();
        drop(s);

        self.inspector_content
            .children()
            .add(studio_heading("▾  Target").upcast::<Control>());

        // Gizmo mode toolbar (`Target` / `Pivot` [D], `2D` / `3D` [E])
        let gizmo_row = Grid::new();
        gizmo_row.set_column_definitions(ColumnDefinitions::parse("84,*").unwrap());
        gizmo_row
            .children()
            .add(studio_label("controls", 10.5, TEXT_MUTED).upcast::<Control>());
        let btns = StackPanel::new();
        btns.set_orientation(Orientation::Horizontal);
        btns.set_spacing(4.0);
        Grid::set_column(&btns, 1);
        for (lbl, is_active, action) in [
            (
                "Target",
                gizmo_mode == GizmoMode::Target,
                Box::new(|s: &mut MotionEditorSession| s.gizmo_mode = GizmoMode::Target)
                    as Box<dyn Fn(&mut MotionEditorSession)>,
            ),
            (
                "Pivot",
                gizmo_mode == GizmoMode::Pivot,
                Box::new(|s: &mut MotionEditorSession| s.gizmo_mode = GizmoMode::Pivot),
            ),
            (
                "2D",
                gizmo_space == GizmoSpace::TwoD,
                Box::new(|s: &mut MotionEditorSession| s.gizmo_space = GizmoSpace::TwoD),
            ),
            (
                "3D",
                gizmo_space == GizmoSpace::ThreeD,
                Box::new(|s: &mut MotionEditorSession| s.gizmo_space = GizmoSpace::ThreeD),
            ),
        ] {
            let b = studio_button(lbl, is_active);
            b.set_font_size(9.5);
            b.set_padding(Thickness::symmetric(6.0, 2.0));
            let weak = Rc::downgrade(self);
            b.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    action(&mut this.session.borrow_mut());
                    this.refresh();
                }
            });
            btns.children().add(b.upcast::<Control>());
        }
        gizmo_row.children().add(btns.upcast::<Control>());
        self.inspector_content
            .children()
            .add(gizmo_row.upcast::<Control>());

        if let Some(setter) = active_setter {
            self.add_inspector_row("selector", &setter.selector, false);
            for (k, v) in &setter.properties {
                self.add_property_value_row(k, v);
            }
            return;
        }

        if let Some(anim) = active_anim {
            self.add_inspector_row("selector", &anim.selector, false);
            for track in &anim.tracks {
                let val_text = match &track.value {
                    PropertyValueSpec::FromTo { to, .. } | PropertyValueSpec::Literal(to) => {
                        to.clone()
                    }
                    PropertyValueSpec::Keyframes(ks) => ks
                        .last()
                        .map_or_else(MotionValue::default, |k| k.value.clone()),
                    PropertyValueSpec::Stagger(_) => MotionValue::Discrete("stagger(...)".into()),
                    PropertyValueSpec::Random(_) => MotionValue::Discrete("random(...)".into()),
                    PropertyValueSpec::Relative { value, .. } => MotionValue::Number(*value),
                };
                self.add_property_value_row(&track.property, &val_text);
            }

            // Visual Editors quick launch bar (Ease, Stagger, Random, Scroll)
            let tools_row = StackPanel::new();
            tools_row.set_orientation(Orientation::Horizontal);
            tools_row.set_spacing(4.0);
            let resolved = anim.params.resolve(&defaults, 0, anim.target_count.max(1));

            let ease_open = studio_button("∿ Ease", false);
            ease_open.set_font_size(10.0);
            let weak = Rc::downgrade(self);
            let cur_ease = resolved.ease.clone();
            let anim_id = anim.id.clone();
            ease_open.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.open_popup(ActivePopup::EaseEditor {
                        ease: cur_ease.clone(),
                        target_label: anim_id.clone(),
                    });
                }
            });
            tools_row.children().add(ease_open.upcast::<Control>());

            let stagger_open = studio_button("▥ Stagger", false);
            stagger_open.set_font_size(10.0);
            let weak = Rc::downgrade(self);
            let anim_id2 = anim.id.clone();
            stagger_open.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.open_popup(ActivePopup::StaggerEditor {
                        spec: StaggerSpec::range(0.0, 700.0),
                        target_label: anim_id2.clone(),
                    });
                }
            });
            tools_row.children().add(stagger_open.upcast::<Control>());

            let rand_open = studio_button("⚄ Random", false);
            rand_open.set_font_size(10.0);
            let weak = Rc::downgrade(self);
            let anim_id3 = anim.id.clone();
            rand_open.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.open_popup(ActivePopup::RandomEditor {
                        spec: RandomSpec::new(-80.0, 80.0).with_seed(Some(42)),
                        target_label: anim_id3.clone(),
                    });
                }
            });
            tools_row.children().add(rand_open.upcast::<Control>());

            let scroll_open = studio_button("⇅ Scroll", false);
            scroll_open.set_font_size(10.0);
            let weak = Rc::downgrade(self);
            let anim_id4 = anim.id.clone();
            scroll_open.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.open_popup(ActivePopup::ScrollEditor {
                        trigger: ScrollTrigger::default(),
                        target_label: anim_id4.clone(),
                    });
                }
            });
            tools_row.children().add(scroll_open.upcast::<Control>());
            self.inspector_content
                .children()
                .add(tools_row.upcast::<Control>());

            // 2. Parameters folder (showing dimmed inherited rows vs overridden rows)
            let params_hdr = studio_heading("▾  Parameters");
            params_hdr.set_margin(Thickness::new(0.0, 6.0, 0.0, 0.0));
            self.inspector_content
                .children()
                .add(params_hdr.upcast::<Control>());

            self.add_inspector_row("id", &anim.id, false);
            self.add_inspector_row(
                "duration",
                &format!("{:.0} ms", resolved.duration_ms),
                anim.params.duration.is_inherited(),
            );
            self.add_inspector_row(
                "delay",
                &format!("{:.0} ms", resolved.delay_ms),
                anim.params.delay.is_inherited(),
            );

            // Live miniature curve button in ease row
            let ease_row = Grid::new();
            ease_row.set_column_definitions(ColumnDefinitions::parse("84,*").unwrap());
            ease_row.children().add(
                studio_label(
                    "ease",
                    10.5,
                    if anim.params.ease.is_inherited() {
                        TEXT_MUTED
                    } else {
                        TEXT_SECONDARY
                    },
                )
                .upcast::<Control>(),
            );
            let mini_curve = EaseCurveCanvas::mini(
                resolved.ease.clone(),
                if matches!(resolved.ease, MotionEase::Spring(_)) {
                    ACCENT_SPRING
                } else {
                    0xE8EAEE
                },
                168.0,
                28.0,
            );
            let curve_btn = studio_button("", false);
            curve_btn.set_padding(Thickness::uniform(0.0));
            curve_btn.set_background(Some(brush(0x0000_0000)));
            curve_btn.set_border_thickness(Thickness::uniform(0.0));
            curve_btn.set_content(Some(Control::boxed(mini_curve.upcast::<Control>())));
            Grid::set_column(&curve_btn, 1);
            let weak = Rc::downgrade(self);
            let cur_ease2 = resolved.ease.clone();
            let anim_id5 = anim.id.clone();
            curve_btn.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.open_popup(ActivePopup::EaseEditor {
                        ease: cur_ease2.clone(),
                        target_label: anim_id5.clone(),
                    });
                }
            });
            ease_row.children().add(curve_btn.upcast::<Control>());
            self.inspector_content
                .children()
                .add(ease_row.upcast::<Control>());

            let loop_str = match resolved.loop_spec {
                LoopSpec::Once => "0".into(),
                LoopSpec::Count(n) => n.to_string(),
                LoopSpec::Infinite => "∞".into(),
            };
            self.add_inspector_row("loop", &loop_str, anim.params.loop_spec.is_inherited());
            self.add_inspector_row(
                "loopDelay",
                &format!("{:.0}", resolved.loop_delay_ms),
                anim.params.loop_delay_ms.is_inherited(),
            );
            self.add_inspector_row(
                "alternate",
                if resolved.alternate { "true" } else { "false" },
                anim.params.alternate.is_inherited(),
            );
            self.add_inspector_row(
                "muted",
                if resolved.muted { "true" } else { "false" },
                anim.params.muted.is_inherited(),
            );
            self.add_inspector_row(
                "reversed",
                if resolved.reversed { "true" } else { "false" },
                anim.params.reversed.is_inherited(),
            );
            let ap_str = match resolved.autoplay {
                AutoplayMode::True => "true",
                AutoplayMode::False => "false",
                AutoplayMode::OnScroll(_) => "onScroll",
            };
            self.add_inspector_row("autoplay", ap_str, anim.params.autoplay.is_inherited());
            self.add_inspector_row(
                "playbackRate",
                &format!("{:.2}", resolved.playback_rate),
                anim.params.playback_rate.is_inherited(),
            );
            self.add_inspector_row(
                "frameRate",
                &format!("{:.0}", resolved.frame_rate),
                anim.params.frame_rate.is_inherited(),
            );
            self.add_inspector_row(
                "composition",
                resolved.composition.as_str(),
                anim.params.composition.is_inherited(),
            );

            // 3. Tween folder when a specific property row is selected
            if let Some(prop_name) = selected_prop {
                if let Some(track) = anim.track(&prop_name) {
                    let tween_hdr = studio_heading("▾  Tween");
                    tween_hdr.set_margin(Thickness::new(0.0, 6.0, 0.0, 0.0));
                    self.inspector_content
                        .children()
                        .add(tween_hdr.upcast::<Control>());
                    self.add_inspector_row("property", &track.property, false);
                    let keys = track.editable_keyframes(&default_base_for_property(&track.property));
                    if let (Some(first), Some(last)) = (keys.first(), keys.last()) {
                        self.add_inspector_row("from", &first.value.display_text(), false);
                        self.add_inspector_row("to", &last.value.display_text(), false);
                    }
                    self.add_inspector_row(
                        "composition",
                        track.composition.resolve(&resolved.composition).as_str(),
                        track.composition.is_inherited(),
                    );
                }
            }
        }
    }

    fn add_property_value_row(self: &Rc<Self>, name: &str, value: &MotionValue) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("78,22,*").unwrap());
        let lbl = studio_label(name, 10.5, TEXT_SECONDARY);
        row.children().add(lbl.upcast::<Control>());

        // Keyframe diamond toggle button
        let kf = studio_icon_button("◇", false);
        kf.set_width(20.0);
        kf.set_min_width(20.0);
        kf.set_padding(Thickness::uniform(0.0));
        kf.set_background(Some(brush(0x0000_0000)));
        kf.set_border_thickness(Thickness::uniform(0.0));
        Grid::set_column(&kf, 1);
        let weak = Rc::downgrade(self);
        let prop_name = name.to_owned();
        let cur_val = value.clone();
        kf.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session
                    .borrow_mut()
                    .record_keyframe_at_playhead(&prop_name, cur_val.clone());
                this.emit_change();
                this.refresh();
            }
        });
        row.children().add(kf.upcast::<Control>());

        match value {
            MotionValue::Color(c) => {
                let c_row = StackPanel::new();
                c_row.set_orientation(Orientation::Horizontal);
                c_row.set_spacing(6.0);
                Grid::set_column(&c_row, 2);
                let swatch = Border::new();
                swatch.set_width(20.0);
                swatch.set_height(20.0);
                swatch.set_corner_radius(CornerRadius::uniform(3.0));
                swatch.set_background(Some(brush(c.to_ferroui_color().to_uint32())));
                swatch.set_border_brush(Some(brush(BORDER_STRONG)));
                swatch.set_border_thickness(Thickness::uniform(1.0));
                c_row.children().add(swatch.upcast::<Control>());
                let input = studio_input(&c.to_hex(), Some(128.0));
                c_row.children().add(input.upcast::<Control>());
                row.children().add(c_row.upcast::<Control>());
            }
            _ => {
                let input = studio_input(&value.display_text(), None);
                Grid::set_column(&input, 2);
                row.children().add(input.upcast::<Control>());
            }
        }
        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn add_inspector_row(&self, key: &str, value: &str, inherited: bool) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("84,*,20").unwrap());
        let lbl = studio_label(key, 10.5, if inherited { TEXT_MUTED } else { TEXT_SECONDARY });
        row.children().add(lbl.upcast::<Control>());

        let input = studio_input(value, None);
        if inherited {
            input.set_foreground(Some(brush(TEXT_MUTED)));
            input.set_background(Some(brush(0xFF1A_1C20)));
        }
        Grid::set_column(&input, 1);
        row.children().add(input.upcast::<Control>());

        let badge = studio_label(if inherited { "✎" } else { "≡" }, 10.0, TEXT_MUTED);
        badge.set_horizontal_alignment(HorizontalAlignment::Center);
        Grid::set_column(&badge, 2);
        row.children().add(badge.upcast::<Control>());
        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn rebuild_overlays(self: &Rc<Self>) {
        let (pose, mode, space, gizmo_on, show_stats, stats, popup, insp_vis, tl_vis) = {
            let s = self.session.borrow();
            (
                s.gizmo_pose,
                s.gizmo_mode,
                s.gizmo_space,
                s.gizmo_enabled,
                s.show_stats,
                s.engine.stats,
                s.active_popup.clone(),
                s.inspector_visible,
                s.timeline_visible,
            )
        };
        self.inspector_host.set_is_visible(insp_vis);
        self.timeline_host.set_is_visible(tl_vis);
        self.gizmo.set_state(pose, mode, space, gizmo_on);
        self.stats_hud.control().set_is_visible(show_stats);
        self.stats_hud.update(stats.fps, stats.active_tweens);

        match popup {
            ActivePopup::None => {
                self.popup_host.set_content(None);
            }
            ActivePopup::EaseEditor { ease, .. } => {
                let panel = EaseEditorPanel::new(ease);
                let weak = Rc::downgrade(self);
                panel.on_change(move |updated| {
                    if let Some(this) = weak.upgrade() {
                        this.session.borrow_mut().apply_popup_ease(updated);
                        this.emit_change();
                    }
                });
                self.popup_host
                    .set_content(Some(Control::boxed(panel.control())));
            }
            ActivePopup::StaggerEditor { spec, .. } => {
                let panel = StaggerEditorPanel::new(spec);
                let weak = Rc::downgrade(self);
                panel.on_change(move |updated| {
                    if let Some(this) = weak.upgrade() {
                        this.session.borrow_mut().apply_popup_stagger(updated);
                        this.emit_change();
                    }
                });
                self.popup_host
                    .set_content(Some(Control::boxed(panel.control())));
            }
            ActivePopup::RandomEditor { spec, .. } => {
                let panel = RandomEditorPanel::new(spec);
                let weak = Rc::downgrade(self);
                panel.on_change(move |updated| {
                    if let Some(this) = weak.upgrade() {
                        this.session.borrow_mut().apply_popup_random(updated);
                        this.emit_change();
                    }
                });
                self.popup_host
                    .set_content(Some(Control::boxed(panel.control())));
            }
            ActivePopup::ScrollEditor { trigger, .. } => {
                let panel = ScrollEditorPanel::new(trigger);
                let weak = Rc::downgrade(self);
                panel.on_change(move |updated| {
                    if let Some(this) = weak.upgrade() {
                        this.session.borrow_mut().apply_popup_scroll(updated);
                        this.emit_change();
                    }
                });
                self.popup_host
                    .set_content(Some(Control::boxed(panel.control())));
            }
        }
        let _ = (ACCENT_PLAYHEAD, ACCENT_VIOLET, BG_ELEVATED, BG_INPUT, BORDER_STRONG);
    }
}
