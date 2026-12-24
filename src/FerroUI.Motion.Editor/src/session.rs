//! Stateful Motion Editor session: selection, drawers, popups, playback transport,
//! live playhead sampling, version switching, clipboards, context menu, transform gizmo
//! state, and complete keyboard shortcut dispatch.

use ferroui_base::input::{Key, KeyModifiers};
use ferroui_motion::{
    default_base_for_property, AutoplayMode, CompositionMode, LoopSpec, MotionAnimation,
    MotionEase, MotionEngine, MotionKeyframe, MotionObjectKind, MotionObjectRef, MotionValue,
    ParamValue, PlaybackParams, PropertyTrack, PropertyValueSpec, RandomSpec, ScrollTrigger,
    StaggerSpec, TimePosition, TimelineEntry, TimingValue,
};
use std::collections::{BTreeMap, BTreeSet};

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

/// Right-click context menu anchor on the timeline canvas.
#[derive(Clone, Debug, PartialEq)]
pub struct TimelineContextMenu {
    pub entry_index: Option<usize>,
    pub property: Option<String>,
    pub x: f64,
    pub y: f64,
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

/// Live transform pose manipulated by the on-canvas gizmo and sampled from the timeline.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GizmoPose {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub rotate_deg: f64,
    pub opacity: f64,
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
            opacity: 1.0,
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
    /// Multi-selected timeline entry indices (`Shift+click` / `Cmd+A` / marquee).
    pub selected_entries: BTreeSet<usize>,
    /// Expanded child animation indices in the timeline sidebar.
    pub expanded_entries: BTreeSet<usize>,
    /// Collapsed object groups in the Objects drawer.
    pub collapsed_groups: BTreeSet<MotionObjectKind>,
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
    pub context_menu: Option<TimelineContextMenu>,
    pub focus_add_property_requested: bool,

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
            collapsed_groups: BTreeSet::new(),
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
            context_menu: None,
            focus_add_property_requested: false,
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
        session.sync_gizmo_from_playhead();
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

    /// Returns the `(start_ms, duration_ms)` span of the active animation inside the active timeline
    /// (or `(0.0, duration)` for a standalone animation).
    pub fn active_animation_span_ms(&self) -> (f64, f64) {
        if let Some(obj) = &self.selected_object {
            if obj.kind == MotionObjectKind::Timeline {
                if let (Some(tl), Some(idx)) = (
                    self.engine.active.timelines.iter().find(|t| t.id == obj.id),
                    self.selected_entry_index,
                ) {
                    if let Some(span) = tl.resolve_spans().get(idx) {
                        return (span.start_ms, span.duration_ms.max(1.0));
                    }
                }
            }
        }
        (0.0, self.active_duration_ms().max(1.0))
    }

    /// Evaluates live sampled property values for the currently selected animation at `playhead_ms`.
    pub fn sampled_active_properties(&self) -> BTreeMap<String, MotionValue> {
        let mut out = BTreeMap::new();
        let Some(anim) = self.active_animation() else {
            return out;
        };
        let (start_ms, _) = self.active_animation_span_ms();
        let local_ms = (self.playhead_ms - start_ms).max(0.0);
        let defaults = self.active_defaults();
        let sampled = anim.sample_at(local_ms, &defaults, &BTreeMap::new(), 0);
        for (prop, (val, _)) in sampled {
            out.insert(prop, val);
        }
        out
    }

    /// Updates `gizmo_pose` from the live sampled animation values at `playhead_ms`.
    pub fn sync_gizmo_from_playhead(&mut self) {
        let sampled = self.sampled_active_properties();
        let mut pose = GizmoPose {
            pivot_x: self.gizmo_pose.pivot_x,
            pivot_y: self.gizmo_pose.pivot_y,
            ..GizmoPose::default()
        };
        if let Some(v) = sampled
            .get("x")
            .or_else(|| sampled.get("translateX"))
            .or_else(|| sampled.get("TranslateTransform.X"))
            .and_then(MotionValue::as_f64)
        {
            pose.x = v;
        }
        if let Some(v) = sampled
            .get("y")
            .or_else(|| sampled.get("translateY"))
            .or_else(|| sampled.get("TranslateTransform.Y"))
            .and_then(MotionValue::as_f64)
        {
            pose.y = v;
        }
        if let Some(v) = sampled
            .get("z")
            .or_else(|| sampled.get("translateZ"))
            .and_then(MotionValue::as_f64)
        {
            pose.z = v;
        }
        if let Some(v) = sampled.get("scale").and_then(MotionValue::as_f64) {
            pose.scale_x = v;
            pose.scale_y = v;
        }
        if let Some(v) = sampled
            .get("scaleX")
            .or_else(|| sampled.get("ScaleTransform.ScaleX"))
            .and_then(MotionValue::as_f64)
        {
            pose.scale_x = v;
        }
        if let Some(v) = sampled
            .get("scaleY")
            .or_else(|| sampled.get("ScaleTransform.ScaleY"))
            .and_then(MotionValue::as_f64)
        {
            pose.scale_y = v;
        }
        if let Some(v) = sampled
            .get("rotate")
            .or_else(|| sampled.get("rotateZ"))
            .or_else(|| sampled.get("RotateTransform.Angle"))
            .and_then(MotionValue::as_f64)
        {
            pose.rotate_deg = v;
        }
        if let Some(v) = sampled
            .get("opacity")
            .or_else(|| sampled.get("Opacity"))
            .and_then(MotionValue::as_f64)
        {
            pose.opacity = v.clamp(0.0, 1.0);
        }
        self.gizmo_pose = pose;
    }

    /// Returns the defaults inherited by the active animation (timeline defaults or engine defaults).
    pub fn active_defaults(&self) -> ferroui_motion::MotionDefaults {
        if let Some(obj) = &self.selected_object {
            if obj.kind == MotionObjectKind::Timeline {
                if let Some(tl) = self.engine.active.timelines.iter().find(|t| t.id == obj.id) {
                    return tl.defaults.clone();
                }
            }
        }
        self.engine.active.defaults.clone()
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

    /// Seeks the playhead to `ms` (respecting clamp range if set) and updates the live gizmo pose.
    pub fn seek_ms(&mut self, ms: f64) {
        let max_ms = self.active_duration_ms();
        self.playhead_ms = match self.clamp_range_ms {
            Some((a, b)) => ms.clamp(a, b),
            None => ms.clamp(0.0, max_ms),
        };
        self.sync_gizmo_from_playhead();
    }

    /// Advances playback by `dt_ms` when playing and updates live pose.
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
        self.sync_gizmo_from_playhead();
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
    pub fn active_animation_mut(&mut self) -> Option<&mut MotionAnimation> {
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
                    TimelineEntry::Animation { animation, .. } => Some(animation.as_mut()),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Returns read-only access to the active `MotionAnimation`.
    pub fn active_animation(&self) -> Option<&MotionAnimation> {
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
                    TimelineEntry::Animation { animation, .. } => Some(animation.as_ref()),
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Returns whether `property` has a keyframe within tolerance of the current playhead.
    pub fn has_keyframe_at_playhead(&self, property: &str) -> bool {
        let Some(anim) = self.active_animation() else {
            return false;
        };
        let Some(track) = anim.track(property) else {
            return false;
        };
        let (start_ms, dur_ms) = self.active_animation_span_ms();
        let progress = ((self.playhead_ms - start_ms) / dur_ms.max(1.0)).clamp(0.0, 1.0);
        let keys = track.editable_keyframes(&default_base_for_property(property));
        keys.iter().any(|k| (k.progress - progress).abs() < 0.025)
    }

    /// Toggles (adds or removes) a keyframe at the current playhead on `property`.
    pub fn toggle_keyframe_at_playhead(&mut self, property: &str, value: MotionValue) {
        let (start_ms, dur_ms) = self.active_animation_span_ms();
        let progress = ((self.playhead_ms - start_ms) / dur_ms.max(1.0)).clamp(0.0, 1.0);
        self.engine.push_undo_checkpoint();
        if let Some(anim) = self.active_animation_mut() {
            if let Some(track) = anim.track_mut(property) {
                let keys = track.editable_keyframes(&default_base_for_property(property));
                if keys.len() > 2 && keys.iter().any(|k| (k.progress - progress).abs() < 0.025) {
                    track.remove_keyframe_near(progress, 0.025);
                    self.status_message =
                        format!("Removed keyframe on {property} at {:.0} ms", self.playhead_ms);
                    self.engine.refresh_stats();
                    self.sync_gizmo_from_playhead();
                    return;
                }
                track.upsert_keyframe(progress, value, None);
            } else {
                let mut track =
                    PropertyTrack::from_to(property, default_base_for_property(property), value.clone());
                track.upsert_keyframe(progress, value, None);
                anim.tracks.push(track);
            }
            self.status_message = format!("Keyframed {property} at {:.0} ms", self.playhead_ms);
        }
        self.engine.refresh_stats();
        self.sync_gizmo_from_playhead();
    }

    /// Records a keyframe at the current playhead on `property` (adding the track if absent).
    pub fn record_keyframe_at_playhead(&mut self, property: &str, value: MotionValue) {
        self.engine.push_undo_checkpoint();
        let (start_ms, dur_ms) = self.active_animation_span_ms();
        let progress = ((self.playhead_ms - start_ms) / dur_ms.max(1.0)).clamp(0.0, 1.0);
        if let Some(anim) = self.active_animation_mut() {
            if let Some(track) = anim.track_mut(property) {
                track.upsert_keyframe(progress, value, None);
            } else {
                let mut track =
                    PropertyTrack::from_to(property, default_base_for_property(property), value.clone());
                track.upsert_keyframe(progress, value, None);
                anim.tracks.push(track);
            }
            self.status_message = format!("Keyframed {property} at {:.0} ms", self.playhead_ms);
        }
        self.engine.refresh_stats();
    }

    /// Sets a property's value from an Inspector text edit (handles setters & animation tracks).
    pub fn set_property_value(&mut self, property: &str, value: MotionValue) {
        if let Some(obj) = self.selected_object.clone() {
            if obj.kind == MotionObjectKind::Setter {
                self.engine.push_undo_checkpoint();
                if let Some(setter) = self.engine.active.setters.iter_mut().find(|s| s.id == obj.id)
                {
                    setter.set(property, value);
                    self.status_message = format!("Updated setter {property}");
                }
                return;
            }
        }
        self.record_keyframe_at_playhead(property, value);
        self.sync_gizmo_from_playhead();
    }

    /// Removes a property track from the active animation or setter.
    pub fn remove_property(&mut self, property: &str) {
        self.engine.push_undo_checkpoint();
        if let Some(obj) = self.selected_object.clone() {
            if obj.kind == MotionObjectKind::Setter {
                if let Some(setter) = self.engine.active.setters.iter_mut().find(|s| s.id == obj.id)
                {
                    setter.properties.remove(property);
                }
                if self.selected_property.as_deref() == Some(property) {
                    self.selected_property = None;
                }
                self.engine.refresh_stats();
                return;
            }
        }
        if let Some(anim) = self.active_animation_mut() {
            anim.remove_track(property);
            if self.selected_property.as_deref() == Some(property) {
                self.selected_property = None;
            }
            self.status_message = format!("Removed property {property}");
        }
        self.engine.refresh_stats();
        self.sync_gizmo_from_playhead();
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
            let base = default_base_for_property(prop);
            anim.add_or_update_track(PropertyTrack::from_to(prop, base, initial_value));
            self.selected_property = Some(prop.to_owned());
            self.status_message = format!("Added property {prop}");
        }
        self.engine.refresh_stats();
        self.sync_gizmo_from_playhead();
    }

    /// Edits a parameter on the active animation from the Inspector.
    pub fn set_animation_param(&mut self, param: &str, raw: &str) -> bool {
        let text = raw.trim();
        self.engine.push_undo_checkpoint();
        let Some(anim) = self.active_animation_mut() else {
            return false;
        };
        let clean_ms = |s: &str| s.trim().trim_end_matches("ms").trim().parse::<f64>().ok();
        let changed = match param {
            "id" if !text.is_empty() => {
                anim.id = text.to_owned();
                true
            }
            "selector" if !text.is_empty() => {
                anim.selector = text.to_owned();
                true
            }
            "duration" => {
                if let Some(ms) = clean_ms(text) {
                    anim.params.duration = ParamValue::Override(TimingValue::Number(ms.max(10.0)));
                    true
                } else {
                    false
                }
            }
            "delay" => {
                if let Some(ms) = clean_ms(text) {
                    anim.params.delay = ParamValue::Override(TimingValue::Number(ms.max(0.0)));
                    true
                } else {
                    false
                }
            }
            "loop" => {
                let lower = text.to_ascii_lowercase();
                if lower == "∞" || lower == "inf" || lower == "infinite" || lower == "true" {
                    anim.params.loop_spec = ParamValue::Override(LoopSpec::Infinite);
                    true
                } else if let Ok(n) = lower.parse::<u32>() {
                    anim.params.loop_spec = ParamValue::Override(if n == 0 {
                        LoopSpec::Once
                    } else {
                        LoopSpec::Count(n)
                    });
                    true
                } else {
                    false
                }
            }
            "loopDelay" => {
                if let Some(ms) = clean_ms(text) {
                    anim.params.loop_delay_ms = ParamValue::Override(ms.max(0.0));
                    true
                } else {
                    false
                }
            }
            "alternate" => {
                if let Some(b) = parse_bool(text) {
                    anim.params.alternate = ParamValue::Override(b);
                    true
                } else {
                    false
                }
            }
            "muted" => {
                if let Some(b) = parse_bool(text) {
                    anim.params.muted = ParamValue::Override(b);
                    true
                } else {
                    false
                }
            }
            "reversed" => {
                if let Some(b) = parse_bool(text) {
                    anim.params.reversed = ParamValue::Override(b);
                    true
                } else {
                    false
                }
            }
            "autoplay" => {
                let mode = match text.to_ascii_lowercase().as_str() {
                    "true" => AutoplayMode::True,
                    "false" => AutoplayMode::False,
                    "onscroll" | "scroll" => AutoplayMode::OnScroll(ScrollTrigger::default()),
                    _ => return false,
                };
                anim.params.autoplay = ParamValue::Override(mode);
                true
            }
            "playbackRate" => {
                if let Ok(r) = text.trim_end_matches('×').trim_end_matches('x').parse::<f64>() {
                    anim.params.playback_rate = ParamValue::Override(r.clamp(0.05, 16.0));
                    true
                } else {
                    false
                }
            }
            "frameRate" => {
                if let Ok(fr) = text.trim_end_matches("fps").trim().parse::<f64>() {
                    anim.params.frame_rate = ParamValue::Override(fr.clamp(1.0, 240.0));
                    true
                } else {
                    false
                }
            }
            "composition" => {
                let mode = match text.to_ascii_lowercase().as_str() {
                    "replace" => CompositionMode::Replace,
                    "none" => CompositionMode::None,
                    "blend" => CompositionMode::Blend,
                    _ => return false,
                };
                anim.params.composition = ParamValue::Override(mode);
                true
            }
            _ => false,
        };
        if changed {
            self.status_message = format!("Updated {param} = {text}");
            self.engine.refresh_stats();
            self.sync_gizmo_from_playhead();
        }
        changed
    }

    /// Toggles inheritance on a parameter row (`Inherited` -> `Override(default)`, or `Override` -> `Inherited`).
    pub fn toggle_param_inheritance(&mut self, param: &str) {
        let defaults = self.active_defaults();
        self.engine.push_undo_checkpoint();
        let Some(anim) = self.active_animation_mut() else {
            return;
        };
        match param {
            "duration" => {
                anim.params.duration = if anim.params.duration.is_inherited() {
                    ParamValue::Override(TimingValue::Number(defaults.duration_ms))
                } else {
                    ParamValue::Inherited
                };
            }
            "delay" => {
                anim.params.delay = if anim.params.delay.is_inherited() {
                    ParamValue::Override(TimingValue::Number(defaults.delay_ms))
                } else {
                    ParamValue::Inherited
                };
            }
            "ease" => {
                anim.params.ease = if anim.params.ease.is_inherited() {
                    ParamValue::Override(defaults.ease)
                } else {
                    ParamValue::Inherited
                };
            }
            "loop" => {
                anim.params.loop_spec = if anim.params.loop_spec.is_inherited() {
                    ParamValue::Override(defaults.loop_spec)
                } else {
                    ParamValue::Inherited
                };
            }
            "loopDelay" => {
                anim.params.loop_delay_ms = if anim.params.loop_delay_ms.is_inherited() {
                    ParamValue::Override(defaults.loop_delay_ms)
                } else {
                    ParamValue::Inherited
                };
            }
            "alternate" => {
                anim.params.alternate = if anim.params.alternate.is_inherited() {
                    ParamValue::Override(!defaults.alternate)
                } else {
                    ParamValue::Inherited
                };
            }
            "muted" => {
                anim.params.muted = if anim.params.muted.is_inherited() {
                    ParamValue::Override(!defaults.muted)
                } else {
                    ParamValue::Inherited
                };
            }
            "reversed" => {
                anim.params.reversed = if anim.params.reversed.is_inherited() {
                    ParamValue::Override(!defaults.reversed)
                } else {
                    ParamValue::Inherited
                };
            }
            "autoplay" => {
                anim.params.autoplay = if anim.params.autoplay.is_inherited() {
                    ParamValue::Override(defaults.autoplay)
                } else {
                    ParamValue::Inherited
                };
            }
            "playbackRate" => {
                anim.params.playback_rate = if anim.params.playback_rate.is_inherited() {
                    ParamValue::Override(defaults.playback_rate)
                } else {
                    ParamValue::Inherited
                };
            }
            "frameRate" => {
                anim.params.frame_rate = if anim.params.frame_rate.is_inherited() {
                    ParamValue::Override(defaults.frame_rate)
                } else {
                    ParamValue::Inherited
                };
            }
            "composition" => {
                anim.params.composition = if anim.params.composition.is_inherited() {
                    ParamValue::Override(defaults.composition)
                } else {
                    ParamValue::Inherited
                };
            }
            _ => {}
        }
        self.engine.refresh_stats();
        self.sync_gizmo_from_playhead();
    }

    /// Updates a timeline-level child default (`Children defaults` folder in Inspector).
    pub fn set_timeline_default(&mut self, field: &str, raw: &str) -> bool {
        let Some(obj) = self.selected_object.clone() else {
            return false;
        };
        if obj.kind != MotionObjectKind::Timeline {
            return false;
        }
        self.engine.push_undo_checkpoint();
        let Some(tl) = self
            .engine
            .active
            .timelines
            .iter_mut()
            .find(|t| t.id == obj.id)
        else {
            return false;
        };
        let text = raw.trim();
        let clean_ms = |s: &str| s.trim().trim_end_matches("ms").trim().parse::<f64>().ok();
        let ok = match field {
            "duration" => clean_ms(text).is_some_and(|ms| {
                tl.defaults.duration_ms = ms.max(10.0);
                true
            }),
            "delay" => clean_ms(text).is_some_and(|ms| {
                tl.defaults.delay_ms = ms.max(0.0);
                true
            }),
            "composition" => match text.to_ascii_lowercase().as_str() {
                "replace" => {
                    tl.defaults.composition = CompositionMode::Replace;
                    true
                }
                "none" => {
                    tl.defaults.composition = CompositionMode::None;
                    true
                }
                "blend" => {
                    tl.defaults.composition = CompositionMode::Blend;
                    true
                }
                _ => false,
            },
            _ => false,
        };
        if ok {
            self.status_message = format!("Updated children default {field}");
            self.sync_gizmo_from_playhead();
        }
        ok
    }

    /// Updates the `TimePosition` of the currently selected timeline entry.
    pub fn set_selected_entry_position(&mut self, expr: &str) -> bool {
        let Some(pos) = TimePosition::parse(expr) else {
            return false;
        };
        let Some(obj) = self.selected_object.clone() else {
            return false;
        };
        let Some(idx) = self.selected_entry_index else {
            return false;
        };
        if obj.kind != MotionObjectKind::Timeline {
            return false;
        }
        self.engine.push_undo_checkpoint();
        if let Some(tl) = self
            .engine
            .active
            .timelines
            .iter_mut()
            .find(|t| t.id == obj.id)
        {
            if let Some(entry) = tl.entries.get_mut(idx) {
                *entry.position_mut() = pos;
                self.status_message = format!("Updated position to {expr}");
                self.sync_gizmo_from_playhead();
                return true;
            }
        }
        false
    }

    /// Edits a property track's `from` or `to` endpoint in the Tween inspector folder.
    pub fn set_tween_endpoint(&mut self, property: &str, is_end: bool, value: MotionValue) {
        self.engine.push_undo_checkpoint();
        if let Some(anim) = self.active_animation_mut() {
            if let Some(track) = anim.track_mut(property) {
                let mut keys = track.editable_keyframes(&default_base_for_property(property));
                if is_end {
                    if let Some(last) = keys.last_mut() {
                        last.value = value;
                    }
                } else if let Some(first) = keys.first_mut() {
                    first.value = value;
                }
                track.value = PropertyValueSpec::Keyframes(keys);
                self.status_message = format!(
                    "Updated {property} {}",
                    if is_end { "to" } else { "from" }
                );
            }
        }
        self.sync_gizmo_from_playhead();
    }

    /// Adds a new animation segment to the active timeline at the playhead.
    pub fn add_timeline_animation(&mut self) {
        let Some(obj) = self.selected_object.clone() else {
            return;
        };
        if obj.kind != MotionObjectKind::Timeline {
            return;
        }
        self.engine.push_undo_checkpoint();
        let playhead = self.snap_ms(self.playhead_ms, false);
        if let Some(tl) = self
            .engine
            .active
            .timelines
            .iter_mut()
            .find(|t| t.id == obj.id)
        {
            let idx = tl.entries.len();
            let palette = [0x67C568, 0x4EB8D4, 0x9D7CE8, 0xE8A849, 0xE86A8C];
            let anim = MotionAnimation::new(format!("Segment {}", idx + 1), "Border#HeroCard")
                .with_duration(600.0)
                .with_ease(MotionEase::cubic_bezier(0.22, 1.0, 0.36, 1.0))
                .with_color(palette[idx % palette.len()])
                .with_track(PropertyTrack::from_to(
                    "opacity",
                    MotionValue::Number(0.0),
                    MotionValue::Number(1.0),
                ));
            tl.add_animation(anim, TimePosition::Absolute(playhead));
            self.selected_entry_index = Some(idx);
            self.selected_entries = BTreeSet::from([idx]);
            self.status_message = format!("Added Segment {} at {:.0} ms", idx + 1, playhead);
        }
        self.engine.refresh_stats();
        self.fit_timeline_to_width();
    }

    /// Adds a named gold Label marker to the active timeline at the playhead.
    pub fn add_timeline_label(&mut self) {
        let Some(obj) = self.selected_object.clone() else {
            return;
        };
        if obj.kind != MotionObjectKind::Timeline {
            return;
        }
        self.engine.push_undo_checkpoint();
        let playhead = self.snap_ms(self.playhead_ms, false);
        if let Some(tl) = self
            .engine
            .active
            .timelines
            .iter_mut()
            .find(|t| t.id == obj.id)
        {
            let count = tl
                .entries
                .iter()
                .filter(|e| matches!(e, TimelineEntry::Label { .. }))
                .count()
                + 1;
            let idx = tl.entries.len();
            tl.add_label(format!("Cue {count}"), TimePosition::Absolute(playhead));
            self.selected_entry_index = Some(idx);
            self.selected_entries = BTreeSet::from([idx]);
            self.status_message = format!("Added label Cue {count} at {:.0} ms", playhead);
        }
        self.engine.refresh_stats();
    }

    /// Duplicates the currently selected entry inside the active timeline.
    pub fn duplicate_selected_entry(&mut self) {
        let (Some(obj), Some(idx)) = (self.selected_object.clone(), self.selected_entry_index) else {
            return;
        };
        if obj.kind != MotionObjectKind::Timeline {
            return;
        }
        self.engine.push_undo_checkpoint();
        if let Some(tl) = self
            .engine
            .active
            .timelines
            .iter_mut()
            .find(|t| t.id == obj.id)
        {
            if let Some(new_idx) = tl.duplicate_entry(idx) {
                self.selected_entry_index = Some(new_idx);
                self.selected_entries = BTreeSet::from([new_idx]);
                self.status_message = "Duplicated timeline entry".into();
            }
        }
        self.engine.refresh_stats();
    }

    /// Deletes selected keyframes, selected property track, or selected timeline entry (`Backspace`/`Delete`).
    pub fn delete_selected(&mut self) -> bool {
        if !self.selected_keyframes.is_empty() {
            if let Some(prop) = self.selected_property.clone() {
                let to_remove = self.selected_keyframes.clone();
                self.engine.push_undo_checkpoint();
                if let Some(anim) = self.active_animation_mut() {
                    if let Some(track) = anim.track_mut(&prop) {
                        for p in to_remove {
                            track.remove_keyframe_near(p, 0.03);
                        }
                    }
                }
                self.selected_keyframes.clear();
                self.status_message = format!("Deleted selected keyframes on {prop}");
                self.engine.refresh_stats();
                return true;
            }
        }
        if let Some(prop) = self.selected_property.clone() {
            self.remove_property(&prop);
            return true;
        }
        if let (Some(obj), Some(idx)) = (self.selected_object.clone(), self.selected_entry_index) {
            if obj.kind == MotionObjectKind::Timeline {
                self.engine.push_undo_checkpoint();
                if let Some(tl) = self
                    .engine
                    .active
                    .timelines
                    .iter_mut()
                    .find(|t| t.id == obj.id)
                {
                    if tl.entries.len() > 1 && tl.remove_entry(idx) {
                        let next_idx = idx.min(tl.entries.len().saturating_sub(1));
                        self.selected_entry_index = Some(next_idx);
                        self.selected_entries = BTreeSet::from([next_idx]);
                        self.status_message = "Deleted timeline entry".into();
                        self.engine.refresh_stats();
                        return true;
                    }
                }
            }
        }
        false
    }

    /// Copies selected keyframes (or keyframe at playhead) into the keyframe clipboard (`Cmd+C`).
    pub fn copy_selected_keyframes(&mut self) -> bool {
        let Some(prop) = self.selected_property.clone() else {
            return false;
        };
        let (start_ms, dur_ms) = self.active_animation_span_ms();
        let playhead_p = ((self.playhead_ms - start_ms) / dur_ms.max(1.0)).clamp(0.0, 1.0);
        let Some(anim) = self.active_animation() else {
            return false;
        };
        let Some(track) = anim.track(&prop) else {
            return false;
        };
        let keys = track.editable_keyframes(&default_base_for_property(&prop));
        let selected: Vec<MotionKeyframe> = if !self.selected_keyframes.is_empty() {
            keys.into_iter()
                .filter(|k| {
                    self.selected_keyframes
                        .iter()
                        .any(|&p| (k.progress - p).abs() < 0.03)
                })
                .collect()
        } else {
            keys.into_iter()
                .min_by(|a, b| {
                    (a.progress - playhead_p)
                        .abs()
                        .total_cmp(&(b.progress - playhead_p).abs())
                })
                .into_iter()
                .collect()
        };
        if selected.is_empty() {
            return false;
        }
        self.copied_keyframes = selected;
        self.status_message = format!("Copied {} keyframe(s)", self.copied_keyframes.len());
        true
    }

    /// Pastes copied keyframes onto the selected property starting at the playhead (`Cmd+V`).
    pub fn paste_keyframes_at_playhead(&mut self) -> bool {
        if self.copied_keyframes.is_empty() {
            return false;
        }
        let Some(prop) = self.selected_property.clone() else {
            return false;
        };
        let (start_ms, dur_ms) = self.active_animation_span_ms();
        let base_p = ((self.playhead_ms - start_ms) / dur_ms.max(1.0)).clamp(0.0, 1.0);
        let origin_p = self.copied_keyframes[0].progress;
        let to_paste = self.copied_keyframes.clone();
        self.engine.push_undo_checkpoint();
        if let Some(anim) = self.active_animation_mut() {
            if let Some(track) = anim.track_mut(&prop) {
                for kf in &to_paste {
                    let target_p = (base_p + (kf.progress - origin_p)).clamp(0.0, 1.0);
                    track.upsert_keyframe(target_p, kf.value.clone(), kf.ease.clone());
                }
                self.status_message = format!(
                    "Pasted {} keyframe(s) at {:.0} ms",
                    to_paste.len(),
                    self.playhead_ms
                );
                self.engine.refresh_stats();
                self.sync_gizmo_from_playhead();
                return true;
            }
        }
        false
    }

    /// Jumps the playhead to the next or previous keyframe or segment edge (`Cmd+Shift+Left/Right`).
    pub fn jump_to_adjacent_marker(&mut self, forward: bool) {
        let mut markers: Vec<f64> = vec![0.0, self.active_duration_ms()];
        if let Some(obj) = &self.selected_object {
            if obj.kind == MotionObjectKind::Timeline {
                if let Some(tl) = self.engine.active.timelines.iter().find(|t| t.id == obj.id) {
                    let spans = tl.resolve_spans();
                    for (entry, span) in tl.entries.iter().zip(spans.iter()) {
                        markers.push(span.start_ms);
                        markers.push(span.end_ms);
                        if let TimelineEntry::Animation { animation, .. } = entry {
                            for track in &animation.tracks {
                                let keys =
                                    track.editable_keyframes(&default_base_for_property(&track.property));
                                for k in keys {
                                    markers.push(span.start_ms + k.progress * span.duration_ms);
                                }
                            }
                        }
                    }
                }
            }
        }
        markers.sort_by(|a, b| a.total_cmp(b));
        markers.dedup_by(|a, b| (*a - *b).abs() < 1.0);
        let target = if forward {
            markers.into_iter().find(|&m| m > self.playhead_ms + 1.0)
        } else {
            markers.into_iter().rev().find(|&m| m < self.playhead_ms - 1.0)
        };
        if let Some(ms) = target {
            self.seek_ms(ms);
        }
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
        self.sync_gizmo_from_playhead();
    }

    /// Applies a stagger edit from the Stagger Editor popup to the active animation's delay.
    pub fn apply_popup_stagger(&mut self, spec: StaggerSpec) {
        self.engine.push_undo_checkpoint();
        if let Some(anim) = self.active_animation_mut() {
            anim.params.delay = ParamValue::Override(TimingValue::Stagger(spec));
            self.status_message = "Applied stagger delay".into();
        }
    }

    /// Applies a random distribution from the Random Editor popup to the selected property or delay.
    pub fn apply_popup_random(&mut self, spec: RandomSpec) {
        self.engine.push_undo_checkpoint();
        let prop = self.selected_property.clone();
        if let Some(anim) = self.active_animation_mut() {
            if let Some(prop_name) = prop {
                if let Some(track) = anim.track_mut(&prop_name) {
                    track.value = PropertyValueSpec::Random(spec);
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
            anim.params.autoplay = ParamValue::Override(AutoplayMode::OnScroll(trigger));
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
                self.sync_gizmo_from_playhead();
                self.status_message = "Restarted playback".into();
                true
            }
            Key::Space if !cmd && !alt => {
                self.playing = !self.playing;
                self.status_message = if self.playing { "Playing" } else { "Paused" }.into();
                true
            }
            Key::Escape => {
                if self.context_menu.is_some() {
                    self.context_menu = None;
                } else if self.active_popup != ActivePopup::None {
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
            Key::C if cmd && !alt && !shift => self.copy_selected_keyframes(),
            Key::V if cmd && !alt && !shift => self.paste_keyframes_at_playhead(),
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
            Key::N if shift && !cmd => {
                self.focus_add_property_requested = true;
                self.inspector_visible = true;
                self.status_message = "Add property ready".into();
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
                let cur = self
                    .sampled_active_properties()
                    .get(&prop)
                    .cloned()
                    .unwrap_or(MotionValue::Number(self.gizmo_pose.x));
                self.record_keyframe_at_playhead(&prop, cur);
                true
            }
            Key::Back | Key::Delete if !cmd => self.delete_selected(),
            Key::Z if cmd && shift => {
                let ok = self.engine.redo();
                self.sync_gizmo_from_playhead();
                ok
            }
            Key::Z if cmd => {
                let ok = self.engine.undo();
                self.sync_gizmo_from_playhead();
                ok
            }
            Key::V if shift && !cmd => {
                let label = self.engine.cycle_version(!alt);
                self.sync_gizmo_from_playhead();
                self.status_message = format!("Switched to version {label}");
                true
            }
            Key::D0 if shift && !cmd => {
                self.engine.select_version(0);
                self.sync_gizmo_from_playhead();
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
                    self.sync_gizmo_from_playhead();
                    self.status_message = format!("Switched to V{idx}");
                }
                true
            }
            Key::Left | Key::Right if cmd && shift => {
                self.jump_to_adjacent_marker(key == Key::Right);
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

fn parse_bool(s: &str) -> Option<bool> {
    match s.to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Some(true),
        "false" | "0" | "no" | "off" => Some(false),
        _ => None,
    }
}
