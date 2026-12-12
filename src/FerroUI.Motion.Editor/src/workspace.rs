//! Complete reusable `MotionEditorWorkspace` combining Menu Strip, Objects/Save/Settings/Status
//! drawer, live animated Stage slot with Transform Gizmo & floating visual editors, contextual
//! Inspector (live playhead values, editable fields, inheritance override/reset, per-row dirty
//! revert, inline Add Property, Children Defaults, Tween folder), and interactive bottom
//! Motion Timeline with live playback timer, marquee selection, left/right resize, draggable
//! clamp brackets, right-click context menu, and full keyboard shortcuts.

use crate::ease_editor::{EaseCurveCanvas, EaseEditorPanel};
use crate::session::{
    ActivePopup, GizmoMode, GizmoSpace, MenuDrawerTab, MotionEditorSession, TimelineContextMenu,
};
use crate::theme::{
    bind_commit_input, brush, rgb_with_alpha, studio_button, studio_heading, studio_icon_button,
    studio_input, studio_label, ACCENT_ACTIVE, ACCENT_CYAN, ACCENT_DIRTY, ACCENT_SPRING,
    BG_CHROME, BG_PANEL, BG_SELECTED, BORDER_HAIRLINE, BORDER_STRONG, TEXT_MUTED, TEXT_PRIMARY,
    TEXT_SECONDARY,
};
use crate::timeline_canvas::{
    MotionTimelineCanvas, TimelineCanvasEvent, TimelineCanvasRow, ROW_HEIGHT, RULER_HEIGHT,
};
use crate::visual_editors::{
    MotionStatsHud, RandomEditorPanel, ScrollEditorPanel, StaggerEditorPanel, TransformGizmoOverlay,
};
use ferroui_base::input::InputElement;
use ferroui_base::layout::{HorizontalAlignment, Orientation, VerticalAlignment};
use ferroui_base::media::{FontFamily, FontWeight, MatrixTransform, TextWrapping};
use ferroui_base::threading::{Dispatcher, DispatcherPriority, DispatcherTimer};
use ferroui_base::{CornerRadius, Matrix, Ref, RelativePoint, RelativeUnit, Thickness};
use ferroui_controls::{
    Border, Button, ColumnDefinitions, ContentControl, Control, Grid, RowDefinitions, ScrollViewer,
    StackPanel, TextBlock, TextBox,
};
use ferroui_motion::{
    default_base_for_property, export_animation_rust, export_animation_xaml, export_timeline_rust,
    export_timeline_xaml, AutoplayMode, LoopSpec, MotionEase, MotionEngine, MotionObjectKind,
    MotionObjectRef, MotionValue, ParamValue, PropertyValueSpec, RandomSpec, ScrollTrigger,
    StaggerSpec, TimelineEntry,
};
use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::rc::Rc;
use std::time::Duration;

type Callback = Rc<dyn Fn(&MotionEditorSession)>;
type StripAction = Box<dyn Fn(&Rc<MotionEditorWorkspace>)>;
type SessionAction = Box<dyn Fn(&mut MotionEditorSession)>;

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
    context_menu_host: Ref<ContentControl>,
    inspector_host: Ref<Border>,
    inspector_title: Ref<TextBlock>,
    inspector_content: Ref<StackPanel>,
    timeline_host: Ref<Border>,
    timeline_grid: Ref<Grid>,
    sidebar_border: Ref<Border>,
    transport_bar: Ref<Grid>,
    sidebar_rows: Ref<StackPanel>,
    canvas: Ref<MotionTimelineCanvas>,
    playhead_readout_btn: RefCell<Option<Ref<Button>>>,
    live_prop_inputs: RefCell<BTreeMap<String, Ref<TextBox>>>,
    mounted_popup_key: RefCell<Option<String>>,
    playback_timer: RefCell<Option<Rc<DispatcherTimer>>>,
    last_tick_ms: Cell<i64>,
    on_save: RefCell<Option<Callback>>,
    on_change: RefCell<Option<Callback>>,
}

impl MotionEditorWorkspace {
    pub fn new(engine: MotionEngine) -> Rc<Self> {
        let session = Rc::new(RefCell::new(MotionEditorSession::new(engine)));

        let root = Grid::new();
        root.set_background(Some(brush(BG_CHROME)));
        root.set_focusable(true);
        root.set_row_definitions(RowDefinitions::parse("*,248").unwrap());
        root.set_column_definitions(ColumnDefinitions::parse("36,220,*,294").unwrap());

        // 1. Left Menu Strip (column 0, top row)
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
        stage_grid.set_clip_to_bounds(true);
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
        inspector_header.set_padding(Thickness::symmetric(10.0, 5.0));
        let insp_hdr_grid = Grid::new();
        insp_hdr_grid.set_column_definitions(ColumnDefinitions::parse("*,Auto").unwrap());
        let inspector_title = studio_heading("Motion Inspector");
        insp_hdr_grid
            .children()
            .add(inspector_title.clone().upcast::<Control>());
        let close_insp_btn = studio_icon_button("×", false);
        close_insp_btn.set_width(22.0);
        close_insp_btn.set_min_width(22.0);
        close_insp_btn.set_min_height(22.0);
        close_insp_btn.set_padding(Thickness::uniform(0.0));
        Grid::set_column(&close_insp_btn, 1);
        insp_hdr_grid
            .children()
            .add(close_insp_btn.clone().upcast::<Control>());
        inspector_header.set_child(Some(insp_hdr_grid.upcast::<Control>()));
        inspector_grid
            .children()
            .add(inspector_header.upcast::<Control>());

        let inspector_scroll = ScrollViewer::new();
        Grid::set_row(&inspector_scroll, 1);
        let inspector_content = StackPanel::new();
        inspector_content.set_spacing(7.0);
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
            .add(sidebar_border.clone().upcast::<Control>());

        // Interactive canvas + floating context menu layer
        let canvas_layer = Grid::new();
        Grid::set_row(&canvas_layer, 1);
        Grid::set_column(&canvas_layer, 1);
        let canvas = MotionTimelineCanvas::new();
        let canvas_scroll = ScrollViewer::new();
        canvas_scroll.set_content(Some(Control::boxed(canvas.clone().upcast::<Control>())));
        canvas_layer.children().add(canvas_scroll.upcast::<Control>());

        let context_menu_host = ContentControl::new();
        context_menu_host.set_horizontal_alignment(HorizontalAlignment::Left);
        context_menu_host.set_vertical_alignment(VerticalAlignment::Top);
        canvas_layer
            .children()
            .add(context_menu_host.clone().upcast::<Control>());
        timeline_grid.children().add(canvas_layer.upcast::<Control>());

        timeline_host.set_child(Some(timeline_grid.clone().upcast::<Control>()));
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
            context_menu_host,
            inspector_host,
            inspector_title,
            inspector_content,
            timeline_host,
            timeline_grid,
            sidebar_border,
            transport_bar,
            sidebar_rows,
            canvas,
            playhead_readout_btn: RefCell::new(None),
            live_prop_inputs: RefCell::new(BTreeMap::new()),
            mounted_popup_key: RefCell::new(None),
            playback_timer: RefCell::new(None),
            last_tick_ms: Cell::new(0),
            on_save: RefCell::new(None),
            on_change: RefCell::new(None),
        });

        let weak = Rc::downgrade(&workspace);
        close_insp_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().inspector_visible = false;
                this.refresh();
            }
        });

        workspace.connect_events();
        workspace.start_playback_timer();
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
        self.stage_host.set_content(content.map(Control::boxed));
        self.apply_live_stage_pose();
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
        *self.mounted_popup_key.borrow_mut() = None;
        self.session.borrow_mut().active_popup = popup;
        self.refresh();
    }

    fn emit_change(&self) {
        if let Some(cb) = self.on_change.borrow().clone() {
            cb(&self.session.borrow());
        }
    }

    fn start_playback_timer(self: &Rc<Self>) {
        self.last_tick_ms.set(Dispatcher::ui_thread().now());
        let weak = Rc::downgrade(self);
        let timer = DispatcherTimer::with_callback(
            Duration::from_millis(16),
            DispatcherPriority::RENDER,
            move |timer| {
                let Some(this) = weak.upgrade() else {
                    timer.stop();
                    return;
                };
                let now = Dispatcher::ui_thread().now();
                let dt_ms = (now - this.last_tick_ms.replace(now)).clamp(1, 100) as f64;
                let playing = this.session.borrow().playing;
                if playing {
                    {
                        let mut s = this.session.borrow_mut();
                        s.tick(dt_ms);
                        s.engine.stats.fps = (1000.0 / dt_ms).clamp(1.0, 120.0);
                    }
                    this.sync_playhead_visuals();
                    this.emit_change();
                }
            },
        );
        *self.playback_timer.borrow_mut() = Some(timer);
    }

    /// Zero-teardown fast-path visual update during 60 fps playback, ruler scrubbing, zoom/pan,
    /// and gizmo drags: updates canvas viewport, transport ms badge, gizmo pose, live stage
    /// matrix/opacity, and unfocused Inspector value inputs in-place without rebuilding widgets.
    fn sync_playhead_visuals(&self) {
        let (view_start, view_end, playhead, rate, clamp, pose, mode, space, gizmo_on, stats, sampled) = {
            let s = self.session.borrow();
            (
                s.view_start_ms,
                s.view_end_ms,
                s.playhead_ms,
                s.playback_rate,
                s.clamp_range_ms,
                s.gizmo_pose,
                s.gizmo_mode,
                s.gizmo_space,
                s.gizmo_enabled,
                s.engine.stats,
                s.sampled_active_properties(),
            )
        };
        self.canvas.set_viewport(view_start, view_end, playhead);
        self.canvas.set_clamp_range(clamp);
        if let Some(btn) = self.playhead_readout_btn.borrow().as_ref() {
            btn.set_content(Some(Rc::new(format!("{playhead:.0} ms  {rate:.2}×"))));
        }
        for (prop, input) in self.live_prop_inputs.borrow().iter() {
            if !input.is_focused() {
                if let Some(val) = sampled.get(prop) {
                    input.set_text(Some(&val.display_text()));
                }
            }
        }
        self.gizmo.set_state(pose, mode, space, gizmo_on);
        self.stats_hud.update(stats.fps, stats.active_tweens);
        self.apply_live_stage_pose();
    }

    /// Zero-teardown timeline canvas row refresh during continuous segment drag/resize gestures.
    fn sync_timeline_canvas_rows_fast(&self) {
        let canvas_rows = self.collect_canvas_rows();
        self.canvas.set_rows(canvas_rows);
        self.sync_playhead_visuals();
    }

    fn collect_canvas_rows(&self) -> Vec<TimelineCanvasRow> {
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
            let spans = tl.resolve_spans();
            for (idx, (entry, span)) in tl.entries.iter().zip(spans.iter()).enumerate() {
                let is_sel =
                    s.selected_entry_index == Some(idx) || s.selected_entries.contains(&idx);
                let is_expanded = s.expanded_entries.contains(&idx);
                match entry {
                    TimelineEntry::Label { id, .. } | TimelineEntry::Callback { id, .. } => {
                        canvas_rows.push(TimelineCanvasRow::Label {
                            entry_index: idx,
                            id: id.clone(),
                            time_ms: span.start_ms,
                            selected: is_sel,
                        });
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
                        if is_expanded {
                            for track in &animation.tracks {
                                let base = default_base_for_property(&track.property);
                                let keys = track.editable_keyframes(&base);
                                let key_times: Vec<f64> = keys
                                    .iter()
                                    .map(|k| span.start_ms + k.progress * span.duration_ms)
                                    .collect();
                                let prop_sel = s.selected_entry_index == Some(idx)
                                    && s.selected_property.as_deref()
                                        == Some(track.property.as_str());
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
                            }
                        }
                    }
                }
            }
        }
        canvas_rows
    }

    /// Applies the live sampled transform & opacity pose at the playhead onto the Stage host.
    fn apply_live_stage_pose(&self) {
        let pose = self.session.borrow().gizmo_pose;
        self.stage_host.set_render_transform_origin(RelativePoint::new(
            pose.pivot_x.clamp(0.0, 1.0),
            pose.pivot_y.clamp(0.0, 1.0),
            RelativeUnit::Relative,
        ));
        let rad = pose.rotate_deg * PI / 180.0;
        let matrix = Matrix::create_scale(pose.scale_x, pose.scale_y)
            * Matrix::create_rotation(rad)
            * Matrix::create_translation(pose.x, pose.y);
        self.stage_host
            .set_render_transform(Some(MatrixTransform::with_matrix(matrix).into()));
        self.stage_host.set_opacity(pose.opacity.clamp(0.0, 1.0));
    }

    fn connect_events(self: &Rc<Self>) {
        // Complete keyboard shortcut dispatch on the workspace root
        let weak = Rc::downgrade(self);
        self.root
            .add_handler(InputElement::key_down_event(), move |_, event| {
                if let Some(this) = weak.upgrade() {
                    let key = event.key;
                    let mods = event.key_modifiers;
                    let is_save = key == ferroui_base::input::Key::S
                        && (mods.contains(ferroui_base::input::KeyModifiers::META)
                            || mods.contains(ferroui_base::input::KeyModifiers::CONTROL));
                    if is_save {
                        let save_enabled = this.session.borrow().save_enabled;
                        event.set_handled(true);
                        if save_enabled {
                            if let Some(cb) = this.on_save.borrow().clone() {
                                cb(&this.session.borrow());
                            }
                            let mut s = this.session.borrow_mut();
                            s.engine.mark_saved();
                            s.status_message = "Saved edits to source".into();
                        }
                        this.refresh();
                        return;
                    }
                    let handled = this.session.borrow_mut().handle_key(key, mods);
                    if handled {
                        event.set_handled(true);
                        this.emit_change();
                        this.refresh();
                    }
                }
            });

        // Timeline canvas pointer events (zero-teardown fast paths for continuous gestures)
        let weak = Rc::downgrade(self);
        self.canvas.on_event(move |ev| {
            let Some(this) = weak.upgrade() else { return };
            enum RefreshScope {
                PlayheadOnly,
                TimelineCanvasFast,
                Full,
            }
            let scope = {
                let mut s = this.session.borrow_mut();
                let had_ctx_menu = s.context_menu.take().is_some();
                match ev {
                    TimelineCanvasEvent::Seek(ms) => {
                        s.seek_ms(ms);
                        if had_ctx_menu {
                            RefreshScope::Full
                        } else {
                            RefreshScope::PlayheadOnly
                        }
                    }
                    TimelineCanvasEvent::SelectEntry {
                        entry_index,
                        additive,
                    } => {
                        s.selected_entry_index = Some(entry_index);
                        if !additive {
                            s.selected_entries.clear();
                        }
                        s.selected_entries.insert(entry_index);
                        s.sync_gizmo_from_playhead();
                        RefreshScope::Full
                    }
                    TimelineCanvasEvent::SelectProperty {
                        entry_index,
                        property,
                    } => {
                        s.selected_entry_index = Some(entry_index);
                        s.selected_property = Some(property);
                        RefreshScope::Full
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
                                s.sync_gizmo_from_playhead();
                            }
                        }
                        RefreshScope::TimelineCanvasFast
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
                                s.sync_gizmo_from_playhead();
                            }
                        }
                        RefreshScope::TimelineCanvasFast
                    }
                    TimelineCanvasEvent::ResizeSegmentLeft {
                        entry_index,
                        new_start_ms,
                        fixed_end_ms,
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
                                    tl.resize_entry_left(entry_index, new_start_ms, fixed_end_ms);
                                }
                                s.sync_gizmo_from_playhead();
                            }
                        }
                        RefreshScope::TimelineCanvasFast
                    }
                    TimelineCanvasEvent::MoveKeyframe {
                        entry_index,
                        property,
                        old_ms,
                        new_ms,
                        duplicate,
                    } => {
                        s.selected_entry_index = Some(entry_index);
                        let (start_ms, dur) = s.active_animation_span_ms();
                        let old_p = ((old_ms - start_ms) / dur.max(1.0)).clamp(0.0, 1.0);
                        let new_p = ((new_ms - start_ms) / dur.max(1.0)).clamp(0.0, 1.0);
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
                        s.sync_gizmo_from_playhead();
                        RefreshScope::Full
                    }
                    TimelineCanvasEvent::MarqueeSelect { entries, keyframes } => {
                        if !entries.is_empty() {
                            s.selected_entries = entries.iter().copied().collect();
                            s.selected_entry_index = entries.first().copied();
                        }
                        if let Some((entry_idx, prop, _)) = keyframes.first() {
                            s.selected_entry_index = Some(*entry_idx);
                            s.selected_property = Some(prop.clone());
                            let (start_ms, dur) = s.active_animation_span_ms();
                            s.selected_keyframes = keyframes
                                .iter()
                                .filter(|(e, p, _)| e == entry_idx && p == prop)
                                .map(|(_, _, ms)| ((ms - start_ms) / dur.max(1.0)).clamp(0.0, 1.0))
                                .collect();
                        }
                        RefreshScope::Full
                    }
                    TimelineCanvasEvent::SetClampRange(range) => {
                        s.clamp_range_ms = range;
                        let ph = s.playhead_ms;
                        s.seek_ms(ph);
                        RefreshScope::PlayheadOnly
                    }
                    TimelineCanvasEvent::ContextMenu {
                        entry_index,
                        property,
                        x,
                        y,
                    } => {
                        if let Some(idx) = entry_index {
                            s.selected_entry_index = Some(idx);
                            s.selected_entries.insert(idx);
                        }
                        if let Some(prop) = &property {
                            s.selected_property = Some(prop.clone());
                        }
                        s.context_menu = Some(TimelineContextMenu {
                            entry_index,
                            property,
                            x,
                            y,
                        });
                        RefreshScope::Full
                    }
                    TimelineCanvasEvent::Zoom { factor, pivot_ms } => {
                        s.zoom_timeline(factor, pivot_ms);
                        RefreshScope::PlayheadOnly
                    }
                    TimelineCanvasEvent::Pan(delta_ms) => {
                        let span = (s.view_end_ms - s.view_start_ms).max(50.0);
                        let max_end = (s.active_duration_ms() * 1.25).max(span);
                        let start =
                            (s.view_start_ms + delta_ms).clamp(0.0, (max_end - span).max(0.0));
                        s.view_start_ms = start;
                        s.view_end_ms = start + span;
                        RefreshScope::PlayheadOnly
                    }
                }
            };
            this.emit_change();
            match scope {
                RefreshScope::PlayheadOnly => this.sync_playhead_visuals(),
                RefreshScope::TimelineCanvasFast => this.sync_timeline_canvas_rows_fast(),
                RefreshScope::Full => this.refresh(),
            }
        });

        // Transform gizmo drags record keyframes directly at playhead using zero-teardown fast updates
        let weak = Rc::downgrade(self);
        self.gizmo.on_pose_change(move |pose| {
            let Some(this) = weak.upgrade() else { return };
            {
                let mut s = this.session.borrow_mut();
                let prev = s.gizmo_pose;
                s.gizmo_pose = pose;
                let r1 = |v: f64| (v * 10.0).round() / 10.0;
                if (pose.x - prev.x).abs() > 1e-4 {
                    s.record_keyframe_at_playhead("x", MotionValue::Number(r1(pose.x)));
                }
                if (pose.y - prev.y).abs() > 1e-4 {
                    s.record_keyframe_at_playhead("y", MotionValue::Number(r1(pose.y)));
                }
                if (pose.z - prev.z).abs() > 1e-4 {
                    s.record_keyframe_at_playhead("z", MotionValue::Number(r1(pose.z)));
                }
                if (pose.rotate_deg - prev.rotate_deg).abs() > 1e-4 {
                    s.record_keyframe_at_playhead("rotate", MotionValue::Number(r1(pose.rotate_deg)));
                }
                if (pose.scale_x - prev.scale_x).abs() > 1e-4 {
                    s.record_keyframe_at_playhead(
                        "scaleX",
                        MotionValue::Number((pose.scale_x * 100.0).round() / 100.0),
                    );
                }
                if (pose.scale_y - prev.scale_y).abs() > 1e-4 {
                    s.record_keyframe_at_playhead(
                        "scaleY",
                        MotionValue::Number((pose.scale_y * 100.0).round() / 100.0),
                    );
                }
            }
            this.emit_change();
            this.sync_playhead_visuals();
        });
    }

    /// Rebuilds all dynamic editor panels from the current `MotionEditorSession`.
    pub fn refresh(self: &Rc<Self>) {
        self.sync_layout_dimensions();
        self.rebuild_menu_strip();
        self.rebuild_drawer();
        self.rebuild_transport_and_timeline();
        self.rebuild_inspector();
        self.rebuild_overlays();
        self.apply_live_stage_pose();
    }

    fn sync_layout_dimensions(&self) {
        let (menu_expanded, insp_vis, tl_vis, tl_min, sidebar_vis) = {
            let s = self.session.borrow();
            (
                s.menu_expanded,
                s.inspector_visible,
                s.timeline_visible,
                s.timeline_minimized,
                s.timeline_sidebar_visible,
            )
        };
        let col_drawer = if menu_expanded { "220" } else { "0" };
        let col_insp = if insp_vis { "294" } else { "0" };
        let row_tl = if !tl_vis {
            "0"
        } else if tl_min {
            "38"
        } else {
            "248"
        };
        self.root.set_column_definitions(
            ColumnDefinitions::parse(&format!("36,{col_drawer},*,{col_insp}")).unwrap(),
        );
        self.root
            .set_row_definitions(RowDefinitions::parse(&format!("*,{row_tl}")).unwrap());

        let sb_w = if sidebar_vis { "216" } else { "0" };
        self.timeline_grid
            .set_column_definitions(ColumnDefinitions::parse(&format!("{sb_w},*")).unwrap());
        self.sidebar_border.set_is_visible(sidebar_vis);
    }

    fn rebuild_menu_strip(self: &Rc<Self>) {
        self.strip_host.children().clear();
        let (expanded, drawer, docked, dirty_count, show_stats, insp_vis) = {
            let s = self.session.borrow();
            (
                s.menu_expanded,
                s.active_drawer,
                s.docked_mode,
                s.engine.dirty_count(),
                s.show_stats,
                s.inspector_visible,
            )
        };

        let items: Vec<(String, bool, StripAction)> = vec![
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
            (
                "◨".into(),
                insp_vis,
                Box::new(|this| {
                    let mut s = this.session.borrow_mut();
                    s.inspector_visible = !s.inspector_visible;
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
        let (
            expanded,
            tab,
            dirty_count,
            version_labels,
            active_ver,
            can_undo,
            can_redo,
            ui_scale,
            show_stats,
            stats,
        ) = {
            let s = self.session.borrow();
            (
                s.menu_expanded,
                s.active_drawer,
                s.engine.dirty_count(),
                s.engine.version_labels(),
                s.engine.active_version_label(),
                s.engine.can_undo(),
                s.engine.can_redo(),
                s.ui_scale,
                s.show_stats,
                s.engine.stats,
            )
        };
        self.drawer_host.set_is_visible(expanded);
        if !expanded {
            return;
        }

        let title_text = match tab {
            MenuDrawerTab::Objects => "Motion Objects",
            MenuDrawerTab::Save => "Save & Export",
            MenuDrawerTab::Settings => "Editor Settings",
            MenuDrawerTab::Status => "Compositor Status",
        };
        let hdr = Grid::new();
        hdr.set_column_definitions(ColumnDefinitions::parse("*,Auto,Auto").unwrap());
        hdr.children()
            .add(studio_heading(title_text).upcast::<Control>());

        let undo_btn = studio_icon_button("↶", false);
        undo_btn.set_min_width(22.0);
        undo_btn.set_width(22.0);
        undo_btn.set_padding(Thickness::uniform(0.0));
        undo_btn.set_foreground(Some(brush(if can_undo { TEXT_PRIMARY } else { TEXT_MUTED })));
        Grid::set_column(&undo_btn, 1);
        let weak = Rc::downgrade(self);
        undo_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if this.session.borrow_mut().engine.undo() {
                    this.session.borrow_mut().sync_gizmo_from_playhead();
                    this.emit_change();
                    this.refresh();
                }
            }
        });
        hdr.children().add(undo_btn.upcast::<Control>());

        let redo_btn = studio_icon_button("↷", false);
        redo_btn.set_min_width(22.0);
        redo_btn.set_width(22.0);
        redo_btn.set_padding(Thickness::uniform(0.0));
        redo_btn.set_foreground(Some(brush(if can_redo { TEXT_PRIMARY } else { TEXT_MUTED })));
        Grid::set_column(&redo_btn, 2);
        let weak = Rc::downgrade(self);
        redo_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if this.session.borrow_mut().engine.redo() {
                    this.session.borrow_mut().sync_gizmo_from_playhead();
                    this.emit_change();
                    this.refresh();
                }
            }
        });
        hdr.children().add(redo_btn.upcast::<Control>());
        self.drawer_content.children().add(hdr.upcast::<Control>());

        // Compact Save & Version comparison bar
        let save_row = StackPanel::new();
        save_row.set_orientation(Orientation::Horizontal);
        save_row.set_spacing(3.0);
        let save_btn = studio_button(
            if dirty_count > 0 { "SAVE*" } else { "SAVE" },
            dirty_count > 0,
        );
        save_btn.set_font_size(9.5);
        save_btn.set_padding(Thickness::symmetric(6.0, 2.0));
        let weak = Rc::downgrade(self);
        save_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                if let Some(cb) = this.on_save.borrow().clone() {
                    cb(&this.session.borrow());
                }
                {
                    let mut s = this.session.borrow_mut();
                    s.engine.mark_saved();
                    s.status_message = "Saved edits to source".into();
                }
                this.refresh();
            }
        });
        save_row.children().add(save_btn.upcast::<Control>());

        let revert_btn = studio_button("REVERT", false);
        revert_btn.set_font_size(9.5);
        revert_btn.set_padding(Thickness::symmetric(5.0, 2.0));
        let weak = Rc::downgrade(self);
        revert_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                {
                    let mut s = this.session.borrow_mut();
                    s.engine.revert_all();
                    s.sync_gizmo_from_playhead();
                }
                this.emit_change();
                this.refresh();
            }
        });
        save_row.children().add(revert_btn.upcast::<Control>());

        let ver_btn = studio_button(&active_ver, active_ver != "SAVED");
        ver_btn.set_font_size(9.5);
        ver_btn.set_padding(Thickness::symmetric(5.0, 2.0));
        let weak = Rc::downgrade(self);
        ver_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                {
                    let mut s = this.session.borrow_mut();
                    s.engine.cycle_version(true);
                    s.sync_gizmo_from_playhead();
                }
                this.emit_change();
                this.refresh();
            }
        });
        save_row.children().add(ver_btn.upcast::<Control>());

        let add_ver = studio_icon_button("+", false);
        add_ver.set_font_size(10.0);
        add_ver.set_min_width(22.0);
        add_ver.set_padding(Thickness::symmetric(4.0, 2.0));
        let weak = Rc::downgrade(self);
        add_ver.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().engine.create_version();
                this.refresh();
            }
        });
        save_row.children().add(add_ver.upcast::<Control>());

        if active_ver != "SAVED" {
            let del_ver = studio_icon_button("×", false);
            del_ver.set_font_size(10.0);
            del_ver.set_min_width(20.0);
            del_ver.set_padding(Thickness::symmetric(3.0, 2.0));
            let weak = Rc::downgrade(self);
            del_ver.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.session.borrow_mut().engine.delete_active_version();
                    this.refresh();
                }
            });
            save_row.children().add(del_ver.upcast::<Control>());
        }
        self.drawer_content
            .children()
            .add(save_row.upcast::<Control>());

        match tab {
            MenuDrawerTab::Settings => {
                let scale_lbl = studio_label(
                    &format!("UI Scale: {:.0}%", ui_scale * 100.0),
                    11.0,
                    TEXT_SECONDARY,
                );
                self.drawer_content
                    .children()
                    .add(scale_lbl.upcast::<Control>());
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
                self.drawer_content
                    .children()
                    .add(scale_row.upcast::<Control>());

                let stats_btn = studio_button(
                    if show_stats {
                        "Show Stats HUD: ON"
                    } else {
                        "Show Stats HUD: OFF"
                    },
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
                self.drawer_content
                    .children()
                    .add(stats_btn.upcast::<Control>());

                let gizmo_on = self.session.borrow().gizmo_enabled;
                let gizmo_btn = studio_button(
                    if gizmo_on {
                        "Stage Gizmo: ON"
                    } else {
                        "Stage Gizmo: OFF"
                    },
                    gizmo_on,
                );
                let weak = Rc::downgrade(self);
                gizmo_btn.click(move |_, _| {
                    if let Some(this) = weak.upgrade() {
                        let mut s = this.session.borrow_mut();
                        s.gizmo_enabled = !s.gizmo_enabled;
                        drop(s);
                        this.refresh();
                    }
                });
                self.drawer_content
                    .children()
                    .add(gizmo_btn.upcast::<Control>());
            }
            MenuDrawerTab::Status => {
                self.drawer_content.children().add(
                    studio_label("Runtime: FerroUI Compositor", 11.0, ACCENT_ACTIVE)
                        .upcast::<Control>(),
                );
                self.drawer_content.children().add(
                    studio_label(
                        &format!("Registered objects: {}", stats.registered_objects),
                        10.5,
                        TEXT_SECONDARY,
                    )
                    .upcast::<Control>(),
                );
                self.drawer_content.children().add(
                    studio_label(
                        &format!("Active tracks: {}", stats.active_tweens),
                        10.5,
                        TEXT_SECONDARY,
                    )
                    .upcast::<Control>(),
                );
                self.drawer_content.children().add(
                    studio_label(
                        &format!("Versions: {}", version_labels.join(", ")),
                        10.5,
                        TEXT_MUTED,
                    )
                    .upcast::<Control>(),
                );
                let msg = self.session.borrow().status_message.clone();
                self.drawer_content
                    .children()
                    .add(studio_label(&format!("Status: {msg}"), 10.0, ACCENT_CYAN).upcast::<Control>());
            }
            MenuDrawerTab::Save => {
                self.rebuild_object_groups();
                // Code export preview for the active object
                let code_snippet = {
                    let s = self.session.borrow();
                    match &s.selected_object {
                        Some(o) if o.kind == MotionObjectKind::Timeline => s
                            .engine
                            .active
                            .timelines
                            .iter()
                            .find(|t| t.id == o.id)
                            .map(|tl| format!("// Rust\n{}\n<!-- XAML -->\n{}", export_timeline_rust(tl), export_timeline_xaml(tl)))
                            .unwrap_or_default(),
                        Some(o) if o.kind == MotionObjectKind::Animation => s
                            .engine
                            .active
                            .animations
                            .iter()
                            .find(|a| a.id == o.id)
                            .map(|a| {
                                format!(
                                    "// Rust\n{}\n<!-- XAML -->\n{}",
                                    export_animation_rust(a, &s.engine.active.defaults),
                                    export_animation_xaml(a, &s.engine.active.defaults)
                                )
                            })
                            .unwrap_or_default(),
                        _ => String::new(),
                    }
                };
                if !code_snippet.is_empty() {
                    let box_b = Border::new();
                    box_b.set_background(Some(brush(BG_CHROME)));
                    box_b.set_border_brush(Some(brush(BORDER_HAIRLINE)));
                    box_b.set_border_thickness(Thickness::uniform(1.0));
                    box_b.set_corner_radius(CornerRadius::uniform(4.0));
                    box_b.set_padding(Thickness::uniform(6.0));
                    let lbl = studio_label(&code_snippet, 9.0, TEXT_SECONDARY);
                    lbl.set_font_family(FontFamily::from("monospace"));
                    lbl.set_text_wrapping(TextWrapping::Wrap);
                    box_b.set_child(Some(lbl.upcast::<Control>()));
                    self.drawer_content
                        .children()
                        .add(studio_label("Generated Source", 10.0, TEXT_MUTED).upcast::<Control>());
                    self.drawer_content.children().add(box_b.upcast::<Control>());
                }
            }
            MenuDrawerTab::Objects => {
                self.rebuild_object_groups();
            }
        }
    }

    fn rebuild_object_groups(self: &Rc<Self>) {
        let (setters, animations, timelines, layouts, selected, dirty_set, collapsed) = {
            let s = self.session.borrow();
            (
                s.engine
                    .active
                    .setters
                    .iter()
                    .map(|x| x.id.clone())
                    .collect::<Vec<_>>(),
                s.engine
                    .active
                    .animations
                    .iter()
                    .map(|x| x.id.clone())
                    .collect::<Vec<_>>(),
                s.engine
                    .active
                    .timelines
                    .iter()
                    .map(|x| x.id.clone())
                    .collect::<Vec<_>>(),
                s.engine
                    .active
                    .layouts
                    .iter()
                    .map(|x| x.id.clone())
                    .collect::<Vec<_>>(),
                s.selected_object.clone(),
                s.engine.dirty_objects(),
                s.collapsed_groups.clone(),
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
            let is_collapsed = collapsed.contains(&kind);
            let chevron = if is_collapsed { "▸" } else { "▾" };
            let hdr_btn = studio_button(&format!("{chevron}  {title} ({})", ids.len()), false);
            hdr_btn.set_horizontal_alignment(HorizontalAlignment::Stretch);
            hdr_btn.set_horizontal_content_alignment(HorizontalAlignment::Left);
            hdr_btn.set_padding(Thickness::symmetric(2.0, 2.0));
            hdr_btn.set_font_size(10.0);
            hdr_btn.set_font_weight(FontWeight::SemiBold);
            hdr_btn.set_background(Some(brush(0x0000_0000)));
            hdr_btn.set_border_thickness(Thickness::uniform(0.0));
            hdr_btn.set_foreground(Some(brush(TEXT_MUTED)));
            let weak = Rc::downgrade(self);
            hdr_btn.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    let mut s = this.session.borrow_mut();
                    if !s.collapsed_groups.remove(&kind) {
                        s.collapsed_groups.insert(kind);
                    }
                    drop(s);
                    this.refresh();
                }
            });
            self.drawer_content
                .children()
                .add(hdr_btn.upcast::<Control>());

            if is_collapsed {
                continue;
            }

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
                            s.sync_gizmo_from_playhead();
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
                            {
                                let mut s = this.session.borrow_mut();
                                s.engine.revert_object(&revert_ref);
                                s.sync_gizmo_from_playhead();
                            }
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

        let (
            playing,
            playhead_ms,
            rate,
            loop_on,
            clamp,
            snap,
            view_start,
            view_end,
            title_id,
            sidebar_vis,
            tl_min,
        ) = {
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
                s.timeline_sidebar_visible,
                s.timeline_minimized,
            )
        };

        // Left: layout toggles + object title + expand/collapse + add segment/label
        let left = StackPanel::new();
        left.set_orientation(Orientation::Horizontal);
        left.set_spacing(4.0);
        left.set_vertical_alignment(VerticalAlignment::Center);

        let sb_btn = studio_icon_button("◧", sidebar_vis);
        sb_btn.set_min_width(22.0);
        sb_btn.set_padding(Thickness::symmetric(4.0, 2.0));
        let weak = Rc::downgrade(self);
        sb_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut s = this.session.borrow_mut();
                s.timeline_sidebar_visible = !s.timeline_sidebar_visible;
                drop(s);
                this.refresh();
            }
        });
        left.children().add(sb_btn.upcast::<Control>());

        let min_btn = studio_icon_button(if tl_min { "↑" } else { "↓" }, tl_min);
        min_btn.set_min_width(22.0);
        min_btn.set_padding(Thickness::symmetric(4.0, 2.0));
        let weak = Rc::downgrade(self);
        min_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut s = this.session.borrow_mut();
                s.timeline_minimized = !s.timeline_minimized;
                drop(s);
                this.refresh();
            }
        });
        left.children().add(min_btn.upcast::<Control>());

        left.children()
            .add(studio_heading(&format!("≡ {title_id}")).upcast::<Control>());

        let expand_all = studio_icon_button("⇅", false);
        expand_all.set_min_width(22.0);
        expand_all.set_padding(Thickness::symmetric(4.0, 2.0));
        let weak = Rc::downgrade(self);
        expand_all.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().handle_key(
                    ferroui_base::input::Key::E,
                    ferroui_base::input::KeyModifiers::CONTROL
                        | ferroui_base::input::KeyModifiers::ALT,
                );
                this.refresh();
            }
        });
        left.children().add(expand_all.upcast::<Control>());

        let add_seg = studio_button("+ Seg", false);
        add_seg.set_font_size(9.5);
        add_seg.set_padding(Thickness::symmetric(5.0, 2.0));
        let weak = Rc::downgrade(self);
        add_seg.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().add_timeline_animation();
                this.emit_change();
                this.refresh();
            }
        });
        left.children().add(add_seg.upcast::<Control>());

        let add_lbl = studio_button("+ Label", false);
        add_lbl.set_font_size(9.5);
        add_lbl.set_padding(Thickness::symmetric(5.0, 2.0));
        let weak = Rc::downgrade(self);
        add_lbl.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().add_timeline_label();
                this.emit_change();
                this.refresh();
            }
        });
        left.children().add(add_lbl.upcast::<Control>());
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
                let start = s.clamp_range_ms.map_or(0.0, |(a, _)| a);
                s.seek_ms(start);
                s.playing = true;
                drop(s);
                this.refresh();
            }
        });
        center.children().add(restart_btn.upcast::<Control>());

        let readout = studio_button(&format!("{playhead_ms:.0} ms  {rate:.2}×"), false);
        readout.set_foreground(Some(brush(ACCENT_ACTIVE)));
        readout.set_font_family(FontFamily::from("monospace"));
        *self.playhead_readout_btn.borrow_mut() = Some(readout.clone());
        let weak = Rc::downgrade(self);
        readout.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let mut s = this.session.borrow_mut();
                s.playback_rate = match s.playback_rate {
                    r if r < 0.2 => 0.25,
                    r if r < 0.4 => 0.5,
                    r if r < 0.8 => 1.0,
                    r if r < 1.5 => 2.0,
                    r if r < 3.0 => 4.0,
                    _ => 0.1,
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

        // Right: Zoom + Fit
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

        // Synchronized sidebar rows + canvas rows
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
                let is_sel =
                    s.selected_entry_index == Some(idx) || s.selected_entries.contains(&idx);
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
                                    && s.selected_property.as_deref()
                                        == Some(track.property.as_str());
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
                    s.sync_gizmo_from_playhead();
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
                                s.sync_gizmo_from_playhead();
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
        self.live_prop_inputs.borrow_mut().clear();
        let s = self.session.borrow();
        let obj_ref = s.selected_object.clone();
        let entry_idx = s.selected_entry_index;
        let obj_title = obj_ref
            .as_ref()
            .map_or_else(|| "Inspector".into(), |o| o.id.clone());
        self.inspector_title.set_text(Some(&obj_title));

        let gizmo_mode = s.gizmo_mode;
        let gizmo_space = s.gizmo_space;
        let selected_prop = s.selected_property.clone();
        let active_anim = s.active_animation().cloned();
        let sampled_props = s.sampled_active_properties();
        let active_setter = obj_ref.as_ref().and_then(|o| {
            (o.kind == MotionObjectKind::Setter)
                .then(|| s.engine.active.setters.iter().find(|st| st.id == o.id).cloned())
                .flatten()
        });
        let active_timeline = obj_ref.as_ref().and_then(|o| {
            (o.kind == MotionObjectKind::Timeline)
                .then(|| s.engine.active.timelines.iter().find(|tl| tl.id == o.id).cloned())
                .flatten()
        });
        let entry_pos_text = active_timeline
            .as_ref()
            .and_then(|tl| entry_idx.and_then(|i| tl.entries.get(i)))
            .map(|e| e.position().display_text());
        let defaults = s.active_defaults();
        let focus_add_prop = s.focus_add_property_requested;
        drop(s);

        if focus_add_prop {
            self.session.borrow_mut().focus_add_property_requested = false;
        }

        self.inspector_content
            .children()
            .add(studio_heading("▾  Target").upcast::<Control>());

        // Gizmo mode toolbar (`Target` / `Pivot` [D], `2D` / `3D` [E])
        let gizmo_row = Grid::new();
        gizmo_row.set_column_definitions(ColumnDefinitions::parse("80,*").unwrap());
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
            self.add_param_text_row("selector", &setter.selector, false, false, false);
            for (k, v) in &setter.properties {
                self.add_property_value_row(k, v, false, false);
            }
            self.add_inline_add_property_row(focus_add_prop);
            return;
        }

        if let Some(anim) = active_anim {
            let selector_dirty = obj_ref.as_ref().is_some_and(|o| {
                self.session
                    .borrow()
                    .engine
                    .is_param_dirty(o, entry_idx, "selector")
            });
            self.add_param_text_row("selector", &anim.selector, false, selector_dirty, false);

            // Animated property rows with LIVE sampled values at playhead + solid/hollow keyframe diamonds + dirty dots
            for track in &anim.tracks {
                let live_val = sampled_props.get(&track.property).cloned().unwrap_or_else(|| {
                    match &track.value {
                        PropertyValueSpec::FromTo { to, .. } | PropertyValueSpec::Literal(to) => {
                            to.clone()
                        }
                        PropertyValueSpec::Keyframes(ks) => ks
                            .last()
                            .map_or_else(MotionValue::default, |k| k.value.clone()),
                        PropertyValueSpec::Stagger(_) => {
                            MotionValue::Discrete("stagger(...)".into())
                        }
                        PropertyValueSpec::Random(_) => MotionValue::Discrete("random(...)".into()),
                        PropertyValueSpec::Relative { value, .. } => MotionValue::Number(*value),
                    }
                });
                let has_kf = self
                    .session
                    .borrow()
                    .has_keyframe_at_playhead(&track.property);
                let is_dirty = obj_ref.as_ref().is_some_and(|o| {
                    self.session
                        .borrow()
                        .engine
                        .is_track_dirty(o, entry_idx, &track.property)
                });
                self.add_property_value_row(&track.property, &live_val, has_kf, is_dirty);
            }

            self.add_inline_add_property_row(focus_add_prop);

            // Visual Editors quick launch bar (Ease, Stagger, Random, Scroll)
            let tools_row = StackPanel::new();
            tools_row.set_orientation(Orientation::Horizontal);
            tools_row.set_spacing(4.0);
            let resolved = anim.params.resolve(&defaults, 0, anim.target_count.max(1));

            let ease_open = studio_button("∿ Ease", false);
            ease_open.set_font_size(9.5);
            ease_open.set_padding(Thickness::symmetric(6.0, 2.0));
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
            stagger_open.set_font_size(9.5);
            stagger_open.set_padding(Thickness::symmetric(6.0, 2.0));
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
            rand_open.set_font_size(9.5);
            rand_open.set_padding(Thickness::symmetric(6.0, 2.0));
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
            scroll_open.set_font_size(9.5);
            scroll_open.set_padding(Thickness::symmetric(6.0, 2.0));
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

            // 2. Parameters folder (wired inputs + toggles + inheritance override/reset + dirty dot revert)
            let params_hdr = studio_heading("▾  Parameters");
            params_hdr.set_margin(Thickness::new(0.0, 6.0, 0.0, 0.0));
            self.inspector_content
                .children()
                .add(params_hdr.upcast::<Control>());

            let is_dirty = |param: &str| {
                obj_ref.as_ref().is_some_and(|o| {
                    self.session
                        .borrow()
                        .engine
                        .is_param_dirty(o, entry_idx, param)
                })
            };

            self.add_param_text_row("id", &anim.id, false, is_dirty("id"), false);
            if let Some(pos_txt) = entry_pos_text {
                self.add_position_row(&pos_txt);
            }
            self.add_param_text_row(
                "duration",
                &format!("{:.0} ms", resolved.duration_ms),
                anim.params.duration.is_inherited(),
                is_dirty("duration"),
                true,
            );
            self.add_param_text_row(
                "delay",
                &format!("{:.0} ms", resolved.delay_ms),
                anim.params.delay.is_inherited(),
                is_dirty("delay"),
                true,
            );

            // Live miniature curve button in ease row
            self.add_ease_row(
                "ease",
                resolved.ease.clone(),
                anim.params.ease.is_inherited(),
                is_dirty("ease"),
                anim.id.clone(),
            );

            let loop_str = match resolved.loop_spec {
                LoopSpec::Once => "0".into(),
                LoopSpec::Count(n) => n.to_string(),
                LoopSpec::Infinite => "∞".into(),
            };
            self.add_param_text_row(
                "loop",
                &loop_str,
                anim.params.loop_spec.is_inherited(),
                is_dirty("loop"),
                true,
            );
            self.add_param_text_row(
                "loopDelay",
                &format!("{:.0}", resolved.loop_delay_ms),
                anim.params.loop_delay_ms.is_inherited(),
                is_dirty("loopDelay"),
                true,
            );
            self.add_param_toggle_row(
                "alternate",
                resolved.alternate,
                anim.params.alternate.is_inherited(),
                is_dirty("alternate"),
            );
            self.add_param_toggle_row(
                "muted",
                resolved.muted,
                anim.params.muted.is_inherited(),
                is_dirty("muted"),
            );
            self.add_param_toggle_row(
                "reversed",
                resolved.reversed,
                anim.params.reversed.is_inherited(),
                is_dirty("reversed"),
            );

            let ap_str = match resolved.autoplay {
                AutoplayMode::True => "true",
                AutoplayMode::False => "false",
                AutoplayMode::OnScroll(_) => "onScroll",
            };
            self.add_param_cycle_row(
                "autoplay",
                ap_str,
                &["true", "false", "onScroll"],
                anim.params.autoplay.is_inherited(),
                is_dirty("autoplay"),
            );
            self.add_param_text_row(
                "playbackRate",
                &format!("{:.2}", resolved.playback_rate),
                anim.params.playback_rate.is_inherited(),
                is_dirty("playbackRate"),
                true,
            );
            self.add_param_text_row(
                "frameRate",
                &format!("{:.0}", resolved.frame_rate),
                anim.params.frame_rate.is_inherited(),
                is_dirty("frameRate"),
                true,
            );
            self.add_param_cycle_row(
                "composition",
                resolved.composition.as_str(),
                &["replace", "blend", "none"],
                anim.params.composition.is_inherited(),
                is_dirty("composition"),
            );

            // 3. Children Defaults & Timeline Stretch folder when viewing a MotionTimeline
            if let Some(tl) = active_timeline {
                let def_hdr = studio_heading("▾  Children defaults");
                def_hdr.set_margin(Thickness::new(0.0, 6.0, 0.0, 0.0));
                self.inspector_content
                    .children()
                    .add(def_hdr.upcast::<Control>());
                self.add_timeline_default_row(
                    "duration",
                    &format!("{:.0} ms", tl.defaults.duration_ms),
                );
                self.add_timeline_default_row("delay", &format!("{:.0} ms", tl.defaults.delay_ms));
                self.add_timeline_default_row("composition", tl.defaults.composition.as_str());
                // Timeline proportional stretch control
                let stretch_row = Grid::new();
                stretch_row.set_column_definitions(ColumnDefinitions::parse("82,*,36").unwrap());
                stretch_row
                    .children()
                    .add(studio_label("stretch", 10.0, TEXT_MUTED).upcast::<Control>());
                let stretch_in = studio_input(&format!("{:.0} ms", tl.total_duration_ms()), None);
                let weak = Rc::downgrade(self);
                let tl_id = tl.id.clone();
                bind_commit_input(&stretch_in, move |text| {
                    if let (Some(this), Ok(ms)) = (
                        weak.upgrade(),
                        text.trim().trim_end_matches("ms").trim().parse::<f64>(),
                    ) {
                        if ms >= 50.0 {
                            {
                                let mut s = this.session.borrow_mut();
                                s.engine.push_undo_checkpoint();
                                if let Some(t) =
                                    s.engine.active.timelines.iter_mut().find(|t| t.id == tl_id)
                                {
                                    t.stretch(ms);
                                }
                                s.fit_timeline_to_width();
                                s.sync_gizmo_from_playhead();
                            }
                            this.emit_change();
                            this.refresh();
                        }
                    }
                });
                Grid::set_column(&stretch_in, 1);
                stretch_row.children().add(stretch_in.upcast::<Control>());
                self.inspector_content
                    .children()
                    .add(stretch_row.upcast::<Control>());
            }

            // 4. Tween folder when a specific property row is selected
            if let Some(prop_name) = selected_prop {
                if let Some(track) = anim.track(&prop_name) {
                    let tween_hdr = studio_heading("▾  Tween");
                    tween_hdr.set_margin(Thickness::new(0.0, 6.0, 0.0, 0.0));
                    self.inspector_content
                        .children()
                        .add(tween_hdr.upcast::<Control>());
                    let keys =
                        track.editable_keyframes(&default_base_for_property(&track.property));
                    if let (Some(first), Some(last)) = (keys.first(), keys.last()) {
                        self.add_tween_endpoint_row(
                            &track.property,
                            "from",
                            &first.value.display_text(),
                            false,
                        );
                        self.add_tween_endpoint_row(
                            &track.property,
                            "to",
                            &last.value.display_text(),
                            true,
                        );
                    }
                    let track_ease = track.ease.resolve(&resolved.ease).clone();
                    self.add_ease_row(
                        "trackEase",
                        track_ease,
                        track.ease.is_inherited(),
                        false,
                        format!("{} · {}", anim.id, track.property),
                    );
                }
            }
        }
    }

    fn add_inline_add_property_row(self: &Rc<Self>, focus_input: bool) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("*,Auto").unwrap());
        let input = studio_input("", None);
        input.set_placeholder_text(Some("+ Add property (e.g. scaleX, #color)"));
        input.set_font_size(10.0);
        if focus_input {
            input.focus();
        }
        let weak = Rc::downgrade(self);
        bind_commit_input(&input, move |raw| {
            let trimmed = raw.trim();
            if trimmed.is_empty() {
                return;
            }
            if let Some(this) = weak.upgrade() {
                let prop = trimmed.to_owned();
                let init_val = match prop.as_str() {
                    "opacity" => MotionValue::Number(1.0),
                    "scale" | "scaleX" | "scaleY" => MotionValue::Number(1.15),
                    "rotate" => MotionValue::Number(15.0),
                    "color" | "background" | "fill" => MotionValue::color_hex("#4eb8d4"),
                    _ => MotionValue::Number(40.0),
                };
                this.session.borrow_mut().add_property(&prop, init_val);
                this.emit_change();
                this.refresh();
            }
        });
        row.children().add(input.clone().upcast::<Control>());

        let add_btn = studio_button("+", false);
        add_btn.set_min_width(24.0);
        add_btn.set_padding(Thickness::symmetric(6.0, 2.0));
        Grid::set_column(&add_btn, 1);
        let weak = Rc::downgrade(self);
        add_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                let raw = input.text().unwrap_or_default();
                let prop = if raw.trim().is_empty() {
                    "scale".to_owned()
                } else {
                    raw.trim().to_owned()
                };
                let val = default_base_for_property(&prop);
                this.session.borrow_mut().add_property(&prop, val);
                this.emit_change();
                this.refresh();
            }
        });
        row.children().add(add_btn.upcast::<Control>());
        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn add_property_value_row(
        self: &Rc<Self>,
        name: &str,
        value: &MotionValue,
        has_keyframe_here: bool,
        dirty: bool,
    ) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("72,20,*,18,18").unwrap());

        let lbl_btn = studio_button(name, false);
        lbl_btn.set_horizontal_alignment(HorizontalAlignment::Stretch);
        lbl_btn.set_horizontal_content_alignment(HorizontalAlignment::Left);
        lbl_btn.set_padding(Thickness::uniform(0.0));
        lbl_btn.set_font_size(10.5);
        lbl_btn.set_background(Some(brush(0x0000_0000)));
        lbl_btn.set_border_thickness(Thickness::uniform(0.0));
        lbl_btn.set_foreground(Some(brush(TEXT_SECONDARY)));
        let weak = Rc::downgrade(self);
        let sel_name = name.to_owned();
        lbl_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().selected_property = Some(sel_name.clone());
                this.refresh();
            }
        });
        row.children().add(lbl_btn.upcast::<Control>());

        // Solid ◆ when keyframed at playhead, hollow ◇ when interpolated
        let kf = studio_icon_button(if has_keyframe_here { "◆" } else { "◇" }, false);
        kf.set_width(18.0);
        kf.set_min_width(18.0);
        kf.set_padding(Thickness::uniform(0.0));
        kf.set_background(Some(brush(0x0000_0000)));
        kf.set_border_thickness(Thickness::uniform(0.0));
        kf.set_foreground(Some(brush(if has_keyframe_here {
            ACCENT_ACTIVE
        } else {
            TEXT_MUTED
        })));
        Grid::set_column(&kf, 1);
        let weak = Rc::downgrade(self);
        let prop_name = name.to_owned();
        let cur_val = value.clone();
        kf.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session
                    .borrow_mut()
                    .toggle_keyframe_at_playhead(&prop_name, cur_val.clone());
                this.emit_change();
                this.refresh();
            }
        });
        row.children().add(kf.upcast::<Control>());

        match value {
            MotionValue::Color(c) => {
                let c_row = StackPanel::new();
                c_row.set_orientation(Orientation::Horizontal);
                c_row.set_spacing(5.0);
                Grid::set_column(&c_row, 2);
                let swatch = Border::new();
                swatch.set_width(18.0);
                swatch.set_height(18.0);
                swatch.set_corner_radius(CornerRadius::uniform(3.0));
                swatch.set_background(Some(brush(c.to_ferroui_color().to_uint32())));
                swatch.set_border_brush(Some(brush(BORDER_STRONG)));
                swatch.set_border_thickness(Thickness::uniform(1.0));
                c_row.children().add(swatch.upcast::<Control>());
                let input = studio_input(&c.to_hex(), Some(108.0));
                let weak = Rc::downgrade(self);
                let p = name.to_owned();
                bind_commit_input(&input, move |text| {
                    if let Some(this) = weak.upgrade() {
                        this.session
                            .borrow_mut()
                            .set_property_value(&p, MotionValue::parse(&text));
                        this.emit_change();
                        this.refresh();
                    }
                });
                c_row.children().add(input.upcast::<Control>());
                row.children().add(c_row.upcast::<Control>());
            }
            _ => {
                let input = studio_input(&value.display_text(), None);
                self.live_prop_inputs
                    .borrow_mut()
                    .insert(name.to_owned(), input.clone());
                let weak = Rc::downgrade(self);
                let p = name.to_owned();
                bind_commit_input(&input, move |text| {
                    if let Some(this) = weak.upgrade() {
                        this.session
                            .borrow_mut()
                            .set_property_value(&p, MotionValue::parse(&text));
                        this.emit_change();
                        this.refresh();
                    }
                });
                Grid::set_column(&input, 2);
                row.children().add(input.upcast::<Control>());
            }
        }

        // Per-row surgical dirty dot revert
        if dirty {
            let dot = studio_icon_button("●", false);
            dot.set_width(16.0);
            dot.set_min_width(16.0);
            dot.set_padding(Thickness::uniform(0.0));
            dot.set_background(Some(brush(0x0000_0000)));
            dot.set_border_thickness(Thickness::uniform(0.0));
            dot.set_foreground(Some(brush(ACCENT_DIRTY)));
            Grid::set_column(&dot, 3);
            let weak = Rc::downgrade(self);
            let p = name.to_owned();
            dot.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    {
                        let mut s = this.session.borrow_mut();
                        if let Some(obj) = s.selected_object.clone() {
                            let idx = s.selected_entry_index;
                            s.engine.revert_track(&obj, idx, &p);
                            s.sync_gizmo_from_playhead();
                        }
                    }
                    this.emit_change();
                    this.refresh();
                }
            });
            row.children().add(dot.upcast::<Control>());
        }

        // Quick remove property button
        let del = studio_icon_button("×", false);
        del.set_width(16.0);
        del.set_min_width(16.0);
        del.set_padding(Thickness::uniform(0.0));
        del.set_font_size(10.0);
        del.set_background(Some(brush(0x0000_0000)));
        del.set_border_thickness(Thickness::uniform(0.0));
        del.set_foreground(Some(brush(TEXT_MUTED)));
        Grid::set_column(&del, 4);
        let weak = Rc::downgrade(self);
        let p = name.to_owned();
        del.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().remove_property(&p);
                this.emit_change();
                this.refresh();
            }
        });
        row.children().add(del.upcast::<Control>());

        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn add_param_text_row(
        self: &Rc<Self>,
        key: &str,
        value: &str,
        inherited: bool,
        dirty: bool,
        inheritable: bool,
    ) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("82,*,20,16").unwrap());
        let lbl = studio_label(key, 10.5, if inherited { TEXT_MUTED } else { TEXT_SECONDARY });
        row.children().add(lbl.upcast::<Control>());

        let input = studio_input(value, None);
        if inherited {
            input.set_foreground(Some(brush(TEXT_MUTED)));
            input.set_background(Some(brush(0xFF1A_1C20)));
        }
        let weak = Rc::downgrade(self);
        let param_name = key.to_owned();
        bind_commit_input(&input, move |text| {
            if let Some(this) = weak.upgrade() {
                if this.session.borrow_mut().set_animation_param(&param_name, &text) {
                    this.emit_change();
                    this.refresh();
                }
            }
        });
        Grid::set_column(&input, 1);
        row.children().add(input.upcast::<Control>());

        if inheritable {
            let badge = studio_icon_button(if inherited { "✎" } else { "↺" }, false);
            badge.set_width(18.0);
            badge.set_min_width(18.0);
            badge.set_padding(Thickness::uniform(0.0));
            badge.set_font_size(10.0);
            badge.set_background(Some(brush(0x0000_0000)));
            badge.set_border_thickness(Thickness::uniform(0.0));
            badge.set_foreground(Some(brush(TEXT_MUTED)));
            Grid::set_column(&badge, 2);
            let weak = Rc::downgrade(self);
            let param_name = key.to_owned();
            badge.click(move |_, _| {
                if let Some(this) = weak.upgrade() {
                    this.session
                        .borrow_mut()
                        .toggle_param_inheritance(&param_name);
                    this.emit_change();
                    this.refresh();
                }
            });
            row.children().add(badge.upcast::<Control>());
        }

        if dirty {
            self.add_param_dirty_dot(&row, 3, key);
        }
        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn add_param_toggle_row(self: &Rc<Self>, key: &str, value: bool, inherited: bool, dirty: bool) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("82,*,20,16").unwrap());
        let lbl = studio_label(key, 10.5, if inherited { TEXT_MUTED } else { TEXT_SECONDARY });
        row.children().add(lbl.upcast::<Control>());

        let btn = studio_button(if value { "true" } else { "false" }, value && !inherited);
        btn.set_horizontal_alignment(HorizontalAlignment::Stretch);
        btn.set_horizontal_content_alignment(HorizontalAlignment::Left);
        btn.set_font_size(10.5);
        if inherited {
            btn.set_foreground(Some(brush(TEXT_MUTED)));
            btn.set_background(Some(brush(0xFF1A_1C20)));
        }
        let weak = Rc::downgrade(self);
        let param_name = key.to_owned();
        btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session.borrow_mut().set_animation_param(
                    &param_name,
                    if value { "false" } else { "true" },
                );
                this.emit_change();
                this.refresh();
            }
        });
        Grid::set_column(&btn, 1);
        row.children().add(btn.upcast::<Control>());

        let badge = studio_icon_button(if inherited { "✎" } else { "↺" }, false);
        badge.set_width(18.0);
        badge.set_min_width(18.0);
        badge.set_padding(Thickness::uniform(0.0));
        badge.set_font_size(10.0);
        badge.set_background(Some(brush(0x0000_0000)));
        badge.set_border_thickness(Thickness::uniform(0.0));
        badge.set_foreground(Some(brush(TEXT_MUTED)));
        Grid::set_column(&badge, 2);
        let weak = Rc::downgrade(self);
        let param_name = key.to_owned();
        badge.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session
                    .borrow_mut()
                    .toggle_param_inheritance(&param_name);
                this.emit_change();
                this.refresh();
            }
        });
        row.children().add(badge.upcast::<Control>());

        if dirty {
            self.add_param_dirty_dot(&row, 3, key);
        }
        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn add_param_cycle_row(
        self: &Rc<Self>,
        key: &str,
        current: &str,
        options: &[&str],
        inherited: bool,
        dirty: bool,
    ) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("82,*,20,16").unwrap());
        let lbl = studio_label(key, 10.5, if inherited { TEXT_MUTED } else { TEXT_SECONDARY });
        row.children().add(lbl.upcast::<Control>());

        let cur_idx = options.iter().position(|o| *o == current).unwrap_or(0);
        let next_val = options[(cur_idx + 1) % options.len()].to_owned();
        let btn = studio_button(current, !inherited);
        btn.set_horizontal_alignment(HorizontalAlignment::Stretch);
        btn.set_horizontal_content_alignment(HorizontalAlignment::Left);
        btn.set_font_size(10.5);
        if inherited {
            btn.set_foreground(Some(brush(TEXT_MUTED)));
            btn.set_background(Some(brush(0xFF1A_1C20)));
        }
        let weak = Rc::downgrade(self);
        let param_name = key.to_owned();
        btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session
                    .borrow_mut()
                    .set_animation_param(&param_name, &next_val);
                this.emit_change();
                this.refresh();
            }
        });
        Grid::set_column(&btn, 1);
        row.children().add(btn.upcast::<Control>());

        let badge = studio_icon_button(if inherited { "✎" } else { "↺" }, false);
        badge.set_width(18.0);
        badge.set_min_width(18.0);
        badge.set_padding(Thickness::uniform(0.0));
        badge.set_font_size(10.0);
        badge.set_background(Some(brush(0x0000_0000)));
        badge.set_border_thickness(Thickness::uniform(0.0));
        badge.set_foreground(Some(brush(TEXT_MUTED)));
        Grid::set_column(&badge, 2);
        let weak = Rc::downgrade(self);
        let param_name = key.to_owned();
        badge.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.session
                    .borrow_mut()
                    .toggle_param_inheritance(&param_name);
                this.emit_change();
                this.refresh();
            }
        });
        row.children().add(badge.upcast::<Control>());

        if dirty {
            self.add_param_dirty_dot(&row, 3, key);
        }
        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn add_param_dirty_dot(self: &Rc<Self>, row: &Grid, col: i32, param: &str) {
        let dot = studio_icon_button("●", false);
        dot.set_width(16.0);
        dot.set_min_width(16.0);
        dot.set_padding(Thickness::uniform(0.0));
        dot.set_background(Some(brush(0x0000_0000)));
        dot.set_border_thickness(Thickness::uniform(0.0));
        dot.set_foreground(Some(brush(ACCENT_DIRTY)));
        Grid::set_column(&dot, col);
        let weak = Rc::downgrade(self);
        let p = param.to_owned();
        dot.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                {
                    let mut s = this.session.borrow_mut();
                    if let Some(obj) = s.selected_object.clone() {
                        let idx = s.selected_entry_index;
                        s.engine.revert_param(&obj, idx, &p);
                        s.sync_gizmo_from_playhead();
                    }
                }
                this.emit_change();
                this.refresh();
            }
        });
        row.children().add(dot.upcast::<Control>());
    }

    fn add_position_row(self: &Rc<Self>, value: &str) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("82,*,36").unwrap());
        row.children()
            .add(studio_label("position", 10.5, TEXT_SECONDARY).upcast::<Control>());
        let input = studio_input(value, None);
        let weak = Rc::downgrade(self);
        bind_commit_input(&input, move |text| {
            if let Some(this) = weak.upgrade() {
                if this.session.borrow_mut().set_selected_entry_position(&text) {
                    this.emit_change();
                    this.refresh();
                }
            }
        });
        Grid::set_column(&input, 1);
        row.children().add(input.upcast::<Control>());
        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn add_ease_row(
        self: &Rc<Self>,
        label: &str,
        ease: MotionEase,
        inherited: bool,
        dirty: bool,
        target_label: String,
    ) {
        let ease_row = Grid::new();
        ease_row.set_column_definitions(ColumnDefinitions::parse("82,*,20,16").unwrap());
        ease_row.children().add(
            studio_label(label, 10.5, if inherited { TEXT_MUTED } else { TEXT_SECONDARY })
                .upcast::<Control>(),
        );
        let mini_curve = EaseCurveCanvas::mini(
            ease.clone(),
            if matches!(ease, MotionEase::Spring(_)) {
                ACCENT_SPRING
            } else {
                0xE8EAEE
            },
            154.0,
            26.0,
        );
        let curve_btn = studio_button("", false);
        curve_btn.set_padding(Thickness::uniform(0.0));
        curve_btn.set_background(Some(brush(0x0000_0000)));
        curve_btn.set_border_thickness(Thickness::uniform(0.0));
        curve_btn.set_content(Some(Control::boxed(mini_curve.upcast::<Control>())));
        Grid::set_column(&curve_btn, 1);
        let weak = Rc::downgrade(self);
        curve_btn.click(move |_, _| {
            if let Some(this) = weak.upgrade() {
                this.open_popup(ActivePopup::EaseEditor {
                    ease: ease.clone(),
                    target_label: target_label.clone(),
                });
            }
        });
        ease_row.children().add(curve_btn.upcast::<Control>());
        if dirty {
            self.add_param_dirty_dot(&ease_row, 3, "ease");
        }
        self.inspector_content
            .children()
            .add(ease_row.upcast::<Control>());
    }

    fn add_timeline_default_row(self: &Rc<Self>, field: &str, value: &str) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("82,*,36").unwrap());
        row.children()
            .add(studio_label(field, 10.0, TEXT_MUTED).upcast::<Control>());
        let input = studio_input(value, None);
        let weak = Rc::downgrade(self);
        let f = field.to_owned();
        bind_commit_input(&input, move |text| {
            if let Some(this) = weak.upgrade() {
                if this.session.borrow_mut().set_timeline_default(&f, &text) {
                    this.emit_change();
                    this.refresh();
                }
            }
        });
        Grid::set_column(&input, 1);
        row.children().add(input.upcast::<Control>());
        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn add_tween_endpoint_row(
        self: &Rc<Self>,
        property: &str,
        label: &str,
        value: &str,
        is_end: bool,
    ) {
        let row = Grid::new();
        row.set_column_definitions(ColumnDefinitions::parse("82,*,36").unwrap());
        row.children()
            .add(studio_label(label, 10.5, TEXT_SECONDARY).upcast::<Control>());
        let input = studio_input(value, None);
        let weak = Rc::downgrade(self);
        let prop = property.to_owned();
        bind_commit_input(&input, move |text| {
            if let Some(this) = weak.upgrade() {
                this.session
                    .borrow_mut()
                    .set_tween_endpoint(&prop, is_end, MotionValue::parse(&text));
                this.emit_change();
                this.refresh();
            }
        });
        Grid::set_column(&input, 1);
        row.children().add(input.upcast::<Control>());
        self.inspector_content.children().add(row.upcast::<Control>());
    }

    fn rebuild_overlays(self: &Rc<Self>) {
        let (pose, mode, space, gizmo_on, show_stats, stats, popup, ctx_menu, insp_vis, tl_vis) = {
            let s = self.session.borrow();
            (
                s.gizmo_pose,
                s.gizmo_mode,
                s.gizmo_space,
                s.gizmo_enabled,
                s.show_stats,
                s.engine.stats,
                s.active_popup.clone(),
                s.context_menu.clone(),
                s.inspector_visible,
                s.timeline_visible,
            )
        };
        self.inspector_host.set_is_visible(insp_vis);
        self.timeline_host.set_is_visible(tl_vis);
        self.gizmo.set_state(pose, mode, space, gizmo_on);
        self.stats_hud.control().set_is_visible(show_stats);
        self.stats_hud.update(stats.fps, stats.active_tweens);

        // Floating timeline right-click context menu
        if let Some(menu) = ctx_menu {
            let card = Border::new();
            card.set_background(Some(brush(BG_PANEL)));
            card.set_border_brush(Some(brush(BORDER_STRONG)));
            card.set_border_thickness(Thickness::uniform(1.0));
            card.set_corner_radius(CornerRadius::uniform(6.0));
            card.set_padding(Thickness::uniform(4.0));
            card.set_margin(Thickness::new(menu.x.max(4.0), menu.y.max(4.0), 0.0, 0.0));
            let stack = StackPanel::new();
            stack.set_spacing(2.0);
            let menu_actions: [(&str, SessionAction); 6] = [
                (
                    "+ Add Label at Playhead",
                    Box::new(|s| s.add_timeline_label()),
                ),
                (
                    "Copy Parameters",
                    Box::new(|s| {
                        s.copy_active_parameters();
                    }),
                ),
                (
                    "Paste Parameters",
                    Box::new(|s| {
                        s.paste_parameters();
                    }),
                ),
                (
                    "Clamp Playback to Segment",
                    Box::new(|s| s.toggle_clamp_to_selection()),
                ),
                (
                    "Duplicate Segment",
                    Box::new(|s| s.duplicate_selected_entry()),
                ),
                (
                    "Delete Selected",
                    Box::new(|s| {
                        s.delete_selected();
                    }),
                ),
            ];
            for (lbl, act) in menu_actions {
                let b = studio_button(lbl, false);
                b.set_font_size(10.0);
                b.set_horizontal_alignment(HorizontalAlignment::Stretch);
                b.set_horizontal_content_alignment(HorizontalAlignment::Left);
                b.set_background(Some(brush(0x0000_0000)));
                b.set_border_thickness(Thickness::uniform(0.0));
                let weak = Rc::downgrade(self);
                b.click(move |_, _| {
                    if let Some(this) = weak.upgrade() {
                        {
                            let mut s = this.session.borrow_mut();
                            s.context_menu = None;
                            act(&mut s);
                        }
                        this.emit_change();
                        this.refresh();
                    }
                });
                stack.children().add(b.upcast::<Control>());
            }
            card.set_child(Some(stack.upcast::<Control>()));
            self.context_menu_host
                .set_content(Some(Control::boxed(card.upcast::<Control>())));
        } else {
            self.context_menu_host.set_content(None);
        }

        // Visual Editor Popups (preserve already-mounted popup to avoid rebuilding 44-preset galleries)
        let desired_key = match &popup {
            ActivePopup::None => None,
            ActivePopup::EaseEditor { target_label, .. } => Some(format!("ease:{target_label}")),
            ActivePopup::StaggerEditor { target_label, .. } => Some(format!("stagger:{target_label}")),
            ActivePopup::RandomEditor { target_label, .. } => Some(format!("random:{target_label}")),
            ActivePopup::ScrollEditor { target_label, .. } => Some(format!("scroll:{target_label}")),
        };
        if *self.mounted_popup_key.borrow() == desired_key {
            return;
        }
        *self.mounted_popup_key.borrow_mut() = desired_key;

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
                        this.sync_playhead_visuals();
                        this.emit_change();
                    }
                });
                let weak = Rc::downgrade(self);
                panel.on_close(move || {
                    if let Some(this) = weak.upgrade() {
                        this.session.borrow_mut().active_popup = ActivePopup::None;
                        this.refresh();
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
                let weak = Rc::downgrade(self);
                panel.on_close(move || {
                    if let Some(this) = weak.upgrade() {
                        this.session.borrow_mut().active_popup = ActivePopup::None;
                        this.refresh();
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
                let weak = Rc::downgrade(self);
                panel.on_close(move || {
                    if let Some(this) = weak.upgrade() {
                        this.session.borrow_mut().active_popup = ActivePopup::None;
                        this.refresh();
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
                let weak = Rc::downgrade(self);
                panel.on_close(move || {
                    if let Some(this) = weak.upgrade() {
                        this.session.borrow_mut().active_popup = ActivePopup::None;
                        this.refresh();
                    }
                });
                self.popup_host
                    .set_content(Some(Control::boxed(panel.control())));
            }
        }
    }
}
