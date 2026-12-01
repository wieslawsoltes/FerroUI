//! Stateful Motion Editor session: selection, drawers, popups, playback transport,
//! version switching, clipboards, transform gizmo state, and keyboard shortcuts.

use ferroui_base::input::{Key, KeyModifiers};
use ferroui_motion::{
    MotionEase, MotionEngine, MotionKeyframe, MotionObjectKind, MotionObjectRef, MotionValue,
    ParamValue, PlaybackParams, PropertyTrack, RandomSpec, ScrollTrigger, StaggerSpec,
    TimelineEntry, TimingValue,
};
use std::collections::BTreeSet;

/// Active left-drawer tab in the Motion Editor.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum MenuDrawerTab {
    #[default]
    Objects,
    Save,
    Settings,
    Status,
}

/// Contextual floating visual editor popup.
#[derive(Clone, Debug, PartialEq)]
pub enum ActivePopup {
    None,
    EaseEditor {
        ease: MotionEase,
        target_label: String,
    },
    StaggerEditor {
        spec: StaggerSpec,
        target_label: String,
    },
    RandomEditor {
        spec: RandomSpec,
        target_label: String,
    },
    ScrollEditor {
        trigger: ScrollTrigger,
        target_label: String,
    },
}

/// Transform gizmo authoring mode (`D` key).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GizmoMode {
    #[default]
    Target,
    Pivot,
}

/// Transform gizmo projection space (`E` key).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GizmoSpace {
    #[default]
    TwoD,
    ThreeD,
}

/// Live transform pose manipulated by the on-canvas gizmo.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoPose {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotate_deg: f64,
    pub pivot_x: f64,
    pub pivot_y: f64,
}

impl Default for GizmoPose {
    fn default() -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            z: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            rotate_deg: 0.0,
            pivot_x: 0.5,
            pivot_y: 0.5,
        }
    }
}

/// Complete state controller for `MotionEditorWorkspace`.
#[derive(Clone, Debug)]
pub struct MotionEditorSession {
    pub engine: MotionEngine,
    pub selected_object: Option<MotionObjectRef>,
    /// Selected child index when viewing a `MotionTimeline`.
    pub selected_entry_index: Option<usize>,
    /// Multi-selected timeline entry indices (`Shift+click` / `Cmd+A`).
    pub selected_entries: BTreeSet<usize>,
    /// Expanded child animation indices in the timeline sidebar.
    pub expanded_entries: BTreeSet<usize>,
    /// Selected property name inside the active animation/child/setter.
    pub selected_property: Option<String>,
    /// Selected keyframe progress positions (`0.0..=1.0`) on the selected property.
    pub selected_keyframes: Vec<f64>,

    // Layout & visibility toggles
    pub editor_visible: bool,
    pub menu_expanded: bool,
    pub active_drawer: MenuDrawerTab,
    pub docked_mode: bool,
    pub inspector_visible: bool,
    pub inspector_beside_stage: bool,
    pub timeline_visible: bool,
    pub timeline_minimized: bool,
    pub timeline_sidebar_visible: bool,
    pub show_stats: bool,
    pub ui_scale: f64,
    pub active_popup: ActivePopup,

    // Playback & timeline viewport
    pub playhead_ms: f64,
    pub playing: bool,
    pub playback_rate: f64,
    pub loop_enabled: bool,
    pub snap_enabled: bool,
    pub grid_step_ms: f64,
    pub clamp_range_ms: Option<(f64, f64)>,
    pub view_start_ms: f64,
    pub view_end_ms: f64,

    // Gizmo
    pub gizmo_enabled: bool,
    pub gizmo_mode: GizmoMode,
    pub gizmo_space: GizmoSpace,
    pub gizmo_pose: GizmoPose,

    // Clipboards
    pub copied_keyframes: Vec<MotionKeyframe>,
    pub copied_params: Option<PlaybackParams>,

    // Status message
    pub status_message: String,
    pub save_enabled: bool,
}

impl MotionEditorSession {
    pub fn new(engine: MotionEngine) -> Self {
        let initial_object = engine
            .active
            .timelines
            .first()
            .map(|t| MotionObjectRef::timeline(t.id.clone()))
            .or_else(|| {
                engine
                    .active
                    .animations
                    .first()
                    .map(|a| MotionObjectRef::animation(a.id.clone()))
            })
            .or_else(|| {
                engine
                    .active
                    .setters
                    .first()
                    .map(|s| MotionObjectRef::setter(s.id.clone()))
            });

        let mut session = Self {
            engine,
            selected_object: initial_object,
            selected_entry_index: Some(0),
            selected_entries: BTreeSet::from([0]),
            expanded_entries: BTreeSet::new(),
            selected_property: None,
            selected_keyframes: Vec::new(),
            editor_visible: true,
            menu_expanded: true,
            active_drawer: MenuDrawerTab::Objects,
            docked_mode: true,
            inspector_visible: true,
            inspector_beside_stage: false,
            timeline_visible: true,
            timeline_minimized: false,
            timeline_sidebar_visible: true,
            show_stats: false,
            ui_scale: 1.0,
            active_popup: ActivePopup::None,
            playhead_ms: 0.0,
            playing: false,
            playback_rate: 1.0,
            loop_enabled: true,
            snap_enabled: true,
            grid_step_ms: 50.0,
            clamp_range_ms: None,
            view_start_ms: 0.0,
            view_end_ms: 2000.0,
            gizmo_enabled: true,
            gizmo_mode: GizmoMode::Target,
            gizmo_space: GizmoSpace::TwoD,
            gizmo_pose: GizmoPose::default(),
            copied_keyframes: Vec::new(),
            copied_params: None,
            status_message: "Ready".into(),
            save_enabled: true,
        };
        session.fit_timeline_to_width();
        session
    }

    /// Returns the total duration in milliseconds of the currently active timeline or animation.
    pub fn active_duration_ms(&self) -> f64 {
        match &self.selected_object {
            Some(obj) if obj.kind == MotionObjectKind::Timeline => self
                .engine
                .active
                .timelines
                .iter()
                .find(|t| t.id == obj.id)
                .map_or(1000.0, |t| t.total_duration_ms()),
            Some(obj) if obj.kind == MotionObjectKind::Animation => self
                .engine
                .active
                .animations
                .iter()
                .find(|a| a.id == obj.id)
                .map_or(1000.0, |a| a.total_duration_ms(&self.engine.active.defaults)),
            _ => self
                .engine
                .active
                .timelines
                .first()
                .map_or(1000.0, |t| t.total_duration_ms()),
        }
        .max(100.0)
    }

    /// Fits the timeline viewport (`view_start_ms..view_end_ms`) to the active selection or full span (`;`).
    pub fn fit_timeline_to_width(&mut self) {
        let total = self.active_duration_ms();
        self.view_start_ms = 0.0;
        self.view_end_ms = (total * 1.06).max(200.0);
    }

    /// Zooms the timeline viewport around `pivot_ms`.
    pub fn zoom_timeline(&mut self, factor: f64, pivot_ms: f64) {
        let total = (self.active_duration_ms() * 1.25).max(200.0);
        let span = (self.view_end_ms - self.view_start_ms).max(50.0);
        let new_span = (span / factor).clamp(100.0, total);
        let ratio = ((pivot_ms - self.view_start_ms) / span).clamp(0.0, 1.0);
        let mut start = pivot_ms - new_span * ratio;
        let mut end = start + new_span;
        if start < 0.0 {
            end -= start;
            start = 0.0;
        }
        if end > total {
            start = (start - (end - total)).max(0.0);
            end = total;
        }
        self.view_start_ms = start;
        self.view_end_ms = end.max(start + 50.0);
    }

    /// Snaps a millisecond timestamp to `grid_step_ms` when snapping is active.
    pub fn snap_ms(&self, ms: f64, force_snap: bool) -> f64 {
        if (self.snap_enabled || force_snap) && self.grid_step_ms > 0.0 {
            ((ms / self.grid_step_ms).round() * self.grid_step_ms).max(0.0)
        } else {
            ms.max(0.0)
        }
    }

    /// Seeks the playhead to `ms` (respecting clamp range if set).
    pub fn seek_ms(&mut self, ms: f64) {
        let max_ms = self.active_duration_ms();
        self.playhead_ms = match self.clamp_range_ms {
            Some((a, b)) => ms.clamp(a, b),
            None => ms.clamp(0.0, max_ms),
        };
    }

    /// Advances playback by `dt_ms` when playing.
    pub fn tick(&mut self, dt_ms: f64) {
        if !self.playing {
            return;
        }
        let total = self.active_duration_ms();
        let (start, end) = self.clamp_range_ms.unwrap_or((0.0, total));
        let span = (end - start).max(1.0);
        let next = self.playhead_ms + dt_ms * self.playback_rate;
        if next >= end {
            if self.loop_enabled || self.clamp_range_ms.is_some() {
                self.playhead_ms = start + ((next - start).rem_euclid(span));
            } else {
                self.playhead_ms = end;
                self.playing = false;
            }
        } else if next < start {
            if self.loop_enabled || self.clamp_range_ms.is_some() {
                self.playhead_ms = start + ((next - start).rem_euclid(span));
            } else {
                self.playhead_ms = start;
                self.playing = false;
            }
        } else {
            self.playhead_ms = next;
        }
    }

    /// Toggles playback clamping to the currently selected timeline segment (`Shift+C`).
    pub fn toggle_clamp_to_selection(&mut self) {
        if self.clamp_range_ms.is_some() {
            self.clamp_range_ms = None;
            self.status_message = "Released playback clamp".into();
            return;
        }
        if let (Some(obj), Some(idx)) = (&self.selected_object, self.selected_entry_index) {
            if obj.kind == MotionObjectKind::Timeline {
                if let Some(tl) = self.engine.active.timelines.iter().find(|t| t.id == obj.id) {
                    let spans = tl.resolve_spans();
                    if let Some(span) = spans.get(idx) {
                        if span.duration_ms > 0.0 {
                            self.clamp_range_ms = Some((span.start_ms, span.end_ms));
                            self.seek_ms(self.playhead_ms);
                            self.status_message = format!(
                                "Clamped to {} ({:.0}–{:.0} ms)",
                                span.id, span.start_ms, span.end_ms
                            );
                            return;
                        }
                    }
                }
            }
        }
        let total = self.active_duration_ms();
        self.clamp_range_ms = Some((total * 0.2, total * 0.8));
        self.status_message = "Clamped playback range".into();
    }

    /// Returns mutable access to the active `MotionAnimation` (either standalone or selected timeline child).
    pub fn active_animation_mut(&mut self) -> Option<&mut ferroui_motion::MotionAnimation> {
        let obj = self.selected_object.as_ref()?;
        match obj.kind {
            MotionObjectKind::Animation => self
                .engine
                .active
                .animations
                .iter_mut()
                .find(|a| a.id == obj.id),
            MotionObjectKind::Timeline => {
                let idx = self.selected_entry_index?;
                let tl = self
                    .engine
                    .active
                    .timelines
                    .iter_mut()
                    .find(|t| t.id == obj.id)?;
                match tl.entries.get_mut(idx)? {
                    TimelineEntry::Animation { animation, .. } => Some(animation),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Returns read-only access to the active `MotionAnimation`.
    pub fn active_animation(&self) -> Option<&ferroui_motion::MotionAnimation> {
        let obj = self.selected_object.as_ref()?;
        match obj.kind {
            MotionObjectKind::Animation => self
                .engine
                .active
                .animations
                .iter()
                .find(|a| a.id == obj.id),
            MotionObjectKind::Timeline => {
                let idx = self.selected_entry_index?;
                let tl = self
                    .engine
                    .active
                    .timelines
                    .iter()
                    .find(|t| t.id == obj.id)?;
                match tl.entries.get(idx)? {
                    TimelineEntry::Animation { animation, .. } => Some(animation),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Records a keyframe at the current playhead on `property` (adding the track if absent).
    pub fn record_keyframe_at_playhead(&mut self, property: &str, value: MotionValue) {
        self.engine.push_undo_checkpoint();
        let total = self.active_duration_ms().max(1.0);
        let progress = (self.playhead_ms / total).clamp(0.0, 1.0);
        if let Some(anim) = self.active_animation_mut() {
            if let Some(track) = anim.track_mut(property) {
                track.upsert_keyframe(progress, value, None);
            } else {
                let mut track = PropertyTrack::from_to(
                    property,
                    ferroui_motion::default_base_for_property(property),
                    value.clone(),
                );
                track.upsert_keyframe(progress, value, None);
                anim.tracks.push(track);
            }
            self.status_message = format!("Keyframed {property} at {:.0} ms", self.playhead_ms);
        }
        self.engine.refresh_stats();
    }

    /// Adds a new property track to the active animation or setter.
    pub fn add_property(&mut self, property: &str, initial_value: MotionValue) {
        let prop = property.trim();
        if prop.is_empty() {
            return;
        }
        self.engine.push_undo_checkpoint();
        if let Some(obj) = self.selected_object.clone() {
            if obj.kind == MotionObjectKind::Setter {
                if let Some(setter) = self.engine.active.setters.iter_mut().find(|s| s.id == obj.id)
                {
                    setter.set(prop, initial_value);
                    self.selected_property = Some(prop.to_owned());
                    self.status_message = format!("Added setter property {prop}");
                }
                self.engine.refresh_stats();
                return;
            }
        }
        if let Some(anim) = self.active_animation_mut() {
            let base = ferroui_motion::default_base_for_property(prop);
            anim.add_or_update_track(PropertyTrack::from_to(prop, base, initial_value));
            self.selected_property = Some(prop.to_owned());
            self.status_message = format!("Added property {prop}");
        }
        self.engine.refresh_stats();
    }

    /// Applies an ease edit from the interactive Ease Editor popup back to the selected target.
    pub fn apply_popup_ease(&mut self, ease: MotionEase) {
        self.engine.push_undo_checkpoint();
        let selected_prop = self.selected_property.clone();
        if let Some(anim) = self.active_animation_mut() {
            if let Some(prop) = selected_prop {
                if let Some(track) = anim.track_mut(&prop) {
                    track.ease = ParamValue::Override(ease.clone());
                } else {
                    anim.params.ease = ParamValue::Override(ease.clone());
                }
            } else {
                anim.params.ease = ParamValue::Override(ease.clone());
            }
            self.status_message = format!("Applied ease {}", ease.display_name());
        }
    }

    /// Applies a stagger edit from the Stagger Editor popup to the active animation's delay.
    pub fn apply_popup_stagger(&mut self, spec: StaggerSpec) {
        self.engine.push_undo_checkpoint();
        if let Some(anim) = self.active_animation_mut() {
            anim.params.delay = ParamValue::Override(TimingValue::Stagger(spec));
            self.status_message = "Applied stagger delay".into();
        }
    }

    /// Applies a random distribution from the Random Editor popup to the selected property or duration.
    pub fn apply_popup_random(&mut self, spec: RandomSpec) {
        self.engine.push_undo_checkpoint();
        let prop = self.selected_property.clone();
        if let Some(anim) = self.active_animation_mut() {
            if let Some(prop_name) = prop {
                if let Some(track) = anim.track_mut(&prop_name) {
                    track.value = ferroui_motion::PropertyValueSpec::Random(spec);
                    self.status_message = format!("Applied random distribution to {prop_name}");
                    return;
                }
            }
            anim.params.delay = ParamValue::Override(TimingValue::Random(spec));
            self.status_message = "Applied random delay".into();
        }
    }

    /// Applies a scroll trigger from the Scroll Trigger Editor popup to the active animation's autoplay.
    pub fn apply_popup_scroll(&mut self, trigger: ScrollTrigger) {
        self.engine.push_undo_checkpoint();
        if let Some(anim) = self.active_animation_mut() {
            anim.params.autoplay =
                ParamValue::Override(ferroui_motion::AutoplayMode::OnScroll(trigger));
            self.status_message = "Applied scroll trigger".into();
        }
    }

    /// Copies parameters of the active animation (`Cmd+Alt+C`).
    pub fn copy_active_parameters(&mut self) -> bool {
        let copied = self
            .active_animation()
            .map(|anim| (anim.params.clone(), anim.id.clone()));
        if let Some((params, id)) = copied {
            self.copied_params = Some(params);
            self.status_message = format!("Copied parameters from {id}");
            true
        } else {
            false
        }
    }

    /// Pastes copied parameters onto all selected timeline entries (`Cmd+Alt+V`).
    pub fn paste_parameters(&mut self) -> bool {
        let Some(params) = self.copied_params.clone() else {
            return false;
        };
        self.engine.push_undo_checkpoint();
        if let Some(obj) = self.selected_object.clone() {
            if obj.kind == MotionObjectKind::Timeline {
                if let Some(tl) = self
                    .engine
                    .active
                    .timelines
                    .iter_mut()
                    .find(|t| t.id == obj.id)
                {
                    let targets: Vec<usize> = if self.selected_entries.is_empty() {
                        self.selected_entry_index.into_iter().collect()
                    } else {
                        self.selected_entries.iter().copied().collect()
                    };
                    for idx in targets {
                        if let Some(TimelineEntry::Animation { animation, .. }) =
                            tl.entries.get_mut(idx)
                        {
                            animation.params = params.clone();
                        }
                    }
                    self.status_message = "Pasted parameters to selected segments".into();
                    return true;
                }
            } else if let Some(anim) = self.active_animation_mut() {
                anim.params = params;
                self.status_message = "Pasted parameters".into();
                return true;
            }
        }
        false
    }

    /// Full keyboard shortcut dispatcher implementing every Motion Editor shortcut.
    /// Returns `true` if the key event was handled.
    pub fn handle_key(&mut self, key: Key, mods: KeyModifiers) -> bool {
        let cmd = mods.contains(KeyModifiers::META) || mods.contains(KeyModifiers::CONTROL);
        let shift = mods.contains(KeyModifiers::SHIFT);
        let alt = mods.contains(KeyModifiers::ALT);

        match key {
            Key::Space if shift => {
                self.playhead_ms = self.clamp_range_ms.map_or(0.0, |(a, _)| a);
                self.playing = true;
                self.status_message = "Restarted playback".into();
                true
            }
            Key::Space if !cmd && !alt => {
                self.playing = !self.playing;
                self.status_message = if self.playing { "Playing" } else { "Paused" }.into();
                true
            }
            Key::Escape => {
                if self.active_popup != ActivePopup::None {
                    self.active_popup = ActivePopup::None;
                } else {
                    self.selected_property = None;
                    self.selected_keyframes.clear();
                }
                true
            }
            Key::OemSemicolon if cmd => {
                self.editor_visible = !self.editor_visible;
                true
            }
            Key::OemSemicolon if !cmd && !shift && !alt => {
                self.fit_timeline_to_width();
                true
            }
            Key::S if cmd => {
                if self.save_enabled {
                    self.engine.mark_saved();
                    self.status_message = "Saved edits to source".into();
                }
                true
            }
            Key::S if shift && !cmd => {
                self.playback_rate = if (self.playback_rate - 1.0).abs() < 0.05 {
                    0.25
                } else {
                    1.0
                };
                self.status_message = format!("Playback speed {:.2}×", self.playback_rate);
                true
            }
            Key::L if shift && !cmd => {
                self.loop_enabled = !self.loop_enabled;
                self.status_message = if self.loop_enabled {
                    "Loop enabled"
                } else {
                    "Loop disabled"
                }
                .into();
                true
            }
            Key::C if cmd && alt => self.copy_active_parameters(),
            Key::V if cmd && alt => self.paste_parameters(),
            Key::C if shift && !cmd => {
                self.toggle_clamp_to_selection();
                true
            }
            Key::G if shift && !cmd => {
                self.snap_enabled = !self.snap_enabled;
                self.status_message = if self.snap_enabled {
                    "Grid snap enabled"
                } else {
                    "Grid snap disabled"
                }
                .into();
                true
            }
            Key::E if cmd && alt => {
                if let Some(obj) = &self.selected_object {
                    if obj.kind == MotionObjectKind::Timeline {
                        if let Some(tl) = self.engine.active.timelines.iter().find(|t| t.id == obj.id) {
                            if self.expanded_entries.is_empty() {
                                for i in 0..tl.entries.len() {
                                    self.expanded_entries.insert(i);
                                }
                            } else {
                                self.expanded_entries.clear();
                            }
                        }
                    }
                }
                true
            }
            Key::E if shift && !cmd => {
                if let Some(idx) = self.selected_entry_index {
                    if !self.expanded_entries.remove(&idx) {
                        self.expanded_entries.insert(idx);
                    }
                }
                true
            }
            Key::E if !cmd && !shift && !alt => {
                self.gizmo_space = match self.gizmo_space {
                    GizmoSpace::TwoD => GizmoSpace::ThreeD,
                    GizmoSpace::ThreeD => GizmoSpace::TwoD,
                };
                true
            }
            Key::D if !cmd && !shift && !alt => {
                self.gizmo_mode = match self.gizmo_mode {
                    GizmoMode::Target => GizmoMode::Pivot,
                    GizmoMode::Pivot => GizmoMode::Target,
                };
                true
            }
            Key::A if cmd => {
                if let Some(obj) = &self.selected_object {
                    if obj.kind == MotionObjectKind::Timeline {
                        if let Some(tl) = self.engine.active.timelines.iter().find(|t| t.id == obj.id) {
                            self.selected_entries = (0..tl.entries.len()).collect();
                        }
                    }
                }
                true
            }
            Key::K if shift && !cmd => {
                let prop = self
                    .selected_property
                    .clone()
                    .unwrap_or_else(|| "x".to_owned());
                self.record_keyframe_at_playhead(&prop, MotionValue::Number(self.gizmo_pose.x));
                true
            }
            Key::Z if cmd && shift => {
                self.engine.redo();
                true
            }
            Key::Z if cmd => {
                self.engine.undo();
                true
            }
            Key::V if shift && !cmd => {
                let label = self.engine.cycle_version(!alt);
                self.status_message = format!("Switched to version {label}");
                true
            }
            Key::D0 if shift && !cmd => {
                self.engine.select_version(0);
                self.status_message = "Switched to SAVED".into();
                true
            }
            Key::D1 | Key::D2 | Key::D3 | Key::D4 | Key::D5 | Key::D6 | Key::D7 | Key::D8 | Key::D9
                if shift && !cmd =>
            {
                let idx = match key {
                    Key::D1 => 1,
                    Key::D2 => 2,
                    Key::D3 => 3,
                    Key::D4 => 4,
                    Key::D5 => 5,
                    Key::D6 => 6,
                    Key::D7 => 7,
                    Key::D8 => 8,
                    Key::D9 => 9,
                    _ => 0,
                };
                if self.engine.select_version(idx) {
                    self.status_message = format!("Switched to V{idx}");
                }
                true
            }
            Key::Left | Key::Right => {
                let dir = if key == Key::Left { -1.0 } else { 1.0 };
                let step = if shift {
                    self.grid_step_ms * 10.0
                } else if alt {
                    self.grid_step_ms * 0.1
                } else {
                    self.grid_step_ms
                };
                self.seek_ms(self.playhead_ms + dir * step);
                true
            }
            Key::OemPlus | Key::Add if cmd => {
                self.ui_scale = (self.ui_scale + 0.1).clamp(0.75, 1.5);
                true
            }
            Key::OemMinus | Key::Subtract if cmd => {
                self.ui_scale = (self.ui_scale - 0.1).clamp(0.75, 1.5);
                true
            }
            Key::D0 if cmd => {
                self.ui_scale = 1.0;
                true
            }
            _ => false,
        }
    }
}
