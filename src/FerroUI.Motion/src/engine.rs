//! Global `MotionEngine`, live `MotionRegistry`, named `VersionStack` (`SAVED`, `V1`, `V2`, ...),
//! transactional undo/redo history, dirty diffing, surgical revert, and runtime telemetry.

use crate::animation::MotionAnimation;
use crate::layout::LayoutTransitionSpec;
use crate::setter::MotionSetter;
use crate::timeline::MotionTimeline;
use crate::timer::MotionDefaults;
use serde::{Deserialize, Serialize};
use std::collections::BTreeSet;

/// Category of an inspectable object registered in `MotionRegistry`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub enum MotionObjectKind {
    Setter,
    Animation,
    Timeline,
    Layout,
}

/// Unique key referencing any registered motion object.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
pub struct MotionObjectRef {
    pub kind: MotionObjectKind,
    pub id: String,
}

impl MotionObjectRef {
    pub fn setter(id: impl Into<String>) -> Self {
        Self {
            kind: MotionObjectKind::Setter,
            id: id.into(),
        }
    }

    pub fn animation(id: impl Into<String>) -> Self {
        Self {
            kind: MotionObjectKind::Animation,
            id: id.into(),
        }
    }

    pub fn timeline(id: impl Into<String>) -> Self {
        Self {
            kind: MotionObjectKind::Timeline,
            id: id.into(),
        }
    }

    pub fn layout(id: impl Into<String>) -> Self {
        Self {
            kind: MotionObjectKind::Layout,
            id: id.into(),
        }
    }
}

/// Complete serializable snapshot of all registered motion objects (used for `SAVED`, `V1`, `V2`, undo).
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct MotionSnapshot {
    pub defaults: MotionDefaults,
    pub setters: Vec<MotionSetter>,
    pub animations: Vec<MotionAnimation>,
    pub timelines: Vec<MotionTimeline>,
    pub layouts: Vec<LayoutTransitionSpec>,
}

/// Named comparison version stored in the editor version stack.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MotionVersion {
    pub label: String,
    pub snapshot: MotionSnapshot,
}

/// Live telemetry shown in the Motion Stats HUD.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MotionStats {
    pub fps: f64,
    pub active_tweens: usize,
    pub registered_objects: usize,
}

/// Global motion engine & registry managing live objects, versions, undo/redo, and dirty diffing.
#[derive(Clone, Debug)]
pub struct MotionEngine {
    pub active: MotionSnapshot,
    saved: MotionSnapshot,
    versions: Vec<MotionVersion>,
    active_version_index: Option<usize>,
    undo_stack: Vec<MotionSnapshot>,
    redo_stack: Vec<MotionSnapshot>,
    pub precision: u8,
    pub pause_on_hidden: bool,
    pub global_playback_rate: f64,
    pub stats: MotionStats,
}

impl Default for MotionEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl MotionEngine {
    pub fn new() -> Self {
        let active = MotionSnapshot::default();
        Self {
            saved: active.clone(),
            active,
            versions: Vec::new(),
            active_version_index: None,
            undo_stack: Vec::new(),
            redo_stack: Vec::new(),
            precision: 4,
            pause_on_hidden: true,
            global_playback_rate: 1.0,
            stats: MotionStats {
                fps: 60.0,
                active_tweens: 0,
                registered_objects: 0,
            },
        }
    }

    /// Creates an engine initialized with a baseline snapshot (marked clean / `SAVED`).
    pub fn from_snapshot(snapshot: MotionSnapshot) -> Self {
        let mut engine = Self::new();
        engine.active = snapshot.clone();
        engine.saved = snapshot;
        engine.refresh_stats();
        engine
    }

    pub fn register_setter(&mut self, setter: MotionSetter) {
        if let Some(existing) = self.active.setters.iter_mut().find(|s| s.id == setter.id) {
            *existing = setter;
        } else {
            self.active.setters.push(setter);
        }
        self.refresh_stats();
    }

    pub fn register_animation(&mut self, animation: MotionAnimation) {
        if let Some(existing) = self
            .active
            .animations
            .iter_mut()
            .find(|a| a.id == animation.id)
        {
            *existing = animation;
        } else {
            self.active.animations.push(animation);
        }
        self.refresh_stats();
    }

    pub fn register_timeline(&mut self, timeline: MotionTimeline) {
        if let Some(existing) = self
            .active
            .timelines
            .iter_mut()
            .find(|t| t.id == timeline.id)
        {
            *existing = timeline;
        } else {
            self.active.timelines.push(timeline);
        }
        self.refresh_stats();
    }

    pub fn register_layout(&mut self, layout: LayoutTransitionSpec) {
        if let Some(existing) = self.active.layouts.iter_mut().find(|l| l.id == layout.id) {
            *existing = layout;
        } else {
            self.active.layouts.push(layout);
        }
        self.refresh_stats();
    }

    /// Marks the current active snapshot as the clean `SAVED` baseline.
    pub fn mark_saved(&mut self) {
        self.saved = self.active.clone();
        self.active_version_index = None;
    }

    /// Snapshots the current state onto the undo stack before applying a mutation.
    pub fn push_undo_checkpoint(&mut self) {
        self.undo_stack.push(self.active.clone());
        if self.undo_stack.len() > 200 {
            self.undo_stack.remove(0);
        }
        self.redo_stack.clear();
    }

    pub fn can_undo(&self) -> bool {
        !self.undo_stack.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo_stack.is_empty()
    }

    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo_stack.pop() else {
            return false;
        };
        self.redo_stack.push(self.active.clone());
        self.active = previous;
        self.refresh_stats();
        true
    }

    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo_stack.pop() else {
            return false;
        };
        self.undo_stack.push(self.active.clone());
        self.active = next;
        self.refresh_stats();
        true
    }

    /// Creates a new numbered comparison version (`V1`, `V2`, ...) from the current active state.
    pub fn create_version(&mut self) -> String {
        let next_num = self.versions.len() + 1;
        let label = format!("V{next_num}");
        self.versions.push(MotionVersion {
            label: label.clone(),
            snapshot: self.active.clone(),
        });
        self.active_version_index = Some(self.versions.len() - 1);
        label
    }

    /// Lists all selectable version labels (`SAVED`, `V1`, `V2`, ...).
    pub fn version_labels(&self) -> Vec<String> {
        let mut labels = vec!["SAVED".to_owned()];
        for v in &self.versions {
            labels.push(v.label.clone());
        }
        labels
    }

    /// Currently selected version label (`SAVED` or `V1`..`Vn`).
    pub fn active_version_label(&self) -> String {
        match self.active_version_index {
            None => "SAVED".to_owned(),
            Some(i) => self
                .versions
                .get(i)
                .map_or_else(|| "SAVED".to_owned(), |v| v.label.clone()),
        }
    }

    /// Switches to `SAVED` (index `0`) or `V1..Vn` (`index >= 1`).
    pub fn select_version(&mut self, index: usize) -> bool {
        self.push_undo_checkpoint();
        if index == 0 {
            self.active = self.saved.clone();
            self.active_version_index = None;
            self.refresh_stats();
            return true;
        }
        if let Some(version) = self.versions.get(index - 1).cloned() {
            self.active = version.snapshot;
            self.active_version_index = Some(index - 1);
            self.refresh_stats();
            true
        } else {
            false
        }
    }

    /// Cycles to the next or previous comparison version (`Shift+V` / `Shift+Alt+V`).
    pub fn cycle_version(&mut self, forward: bool) -> String {
        let total = self.versions.len() + 1;
        if total <= 1 {
            return "SAVED".to_owned();
        }
        let current = self.active_version_index.map_or(0, |i| i + 1);
        let next = if forward {
            (current + 1) % total
        } else {
            (current + total - 1) % total
        };
        self.select_version(next);
        self.active_version_label()
    }

    /// Deletes the currently active comparison version (never deletes `SAVED`).
    pub fn delete_active_version(&mut self) -> bool {
        let Some(idx) = self.active_version_index else {
            return false;
        };
        if idx < self.versions.len() {
            self.versions.remove(idx);
            self.active_version_index = None;
            true
        } else {
            false
        }
    }

    /// Reverts every object back to the `SAVED` baseline.
    pub fn revert_all(&mut self) {
        self.push_undo_checkpoint();
        self.active = self.saved.clone();
        self.active_version_index = None;
        self.refresh_stats();
    }

    /// Reverts a single object back to its `SAVED` state (one-click dirty dot revert).
    pub fn revert_object(&mut self, obj: &MotionObjectRef) -> bool {
        self.push_undo_checkpoint();
        let changed = match obj.kind {
            MotionObjectKind::Setter => {
                if let Some(saved) = self.saved.setters.iter().find(|s| s.id == obj.id).cloned() {
                    self.register_setter(saved);
                    true
                } else {
                    let before = self.active.setters.len();
                    self.active.setters.retain(|s| s.id != obj.id);
                    self.active.setters.len() != before
                }
            }
            MotionObjectKind::Animation => {
                if let Some(saved) = self
                    .saved
                    .animations
                    .iter()
                    .find(|a| a.id == obj.id)
                    .cloned()
                {
                    self.register_animation(saved);
                    true
                } else {
                    let before = self.active.animations.len();
                    self.active.animations.retain(|a| a.id != obj.id);
                    self.active.animations.len() != before
                }
            }
            MotionObjectKind::Timeline => {
                if let Some(saved) = self
                    .saved
                    .timelines
                    .iter()
                    .find(|t| t.id == obj.id)
                    .cloned()
                {
                    self.register_timeline(saved);
                    true
                } else {
                    let before = self.active.timelines.len();
                    self.active.timelines.retain(|t| t.id != obj.id);
                    self.active.timelines.len() != before
                }
            }
            MotionObjectKind::Layout => {
                if let Some(saved) = self.saved.layouts.iter().find(|l| l.id == obj.id).cloned() {
                    self.register_layout(saved);
                    true
                } else {
                    let before = self.active.layouts.len();
                    self.active.layouts.retain(|l| l.id != obj.id);
                    self.active.layouts.len() != before
                }
            }
        };
        self.refresh_stats();
        changed
    }

    /// Returns the set of all objects that differ from the `SAVED` baseline.
    pub fn dirty_objects(&self) -> BTreeSet<MotionObjectRef> {
        let mut dirty = BTreeSet::new();
        for s in &self.active.setters {
            if self.saved.setters.iter().find(|o| o.id == s.id) != Some(s) {
                dirty.insert(MotionObjectRef::setter(s.id.clone()));
            }
        }
        for a in &self.active.animations {
            if self.saved.animations.iter().find(|o| o.id == a.id) != Some(a) {
                dirty.insert(MotionObjectRef::animation(a.id.clone()));
            }
        }
        for t in &self.active.timelines {
            if self.saved.timelines.iter().find(|o| o.id == t.id) != Some(t) {
                dirty.insert(MotionObjectRef::timeline(t.id.clone()));
            }
        }
        for l in &self.active.layouts {
            if self.saved.layouts.iter().find(|o| o.id == l.id) != Some(l) {
                dirty.insert(MotionObjectRef::layout(l.id.clone()));
            }
        }
        dirty
    }

    /// Total count of unsaved modified objects (displayed as the Save badge count) with zero allocations.
    pub fn dirty_count(&self) -> usize {
        let mut count = 0usize;
        for s in &self.active.setters {
            if self.saved.setters.iter().find(|o| o.id == s.id) != Some(s) {
                count += 1;
            }
        }
        for a in &self.active.animations {
            if self.saved.animations.iter().find(|o| o.id == a.id) != Some(a) {
                count += 1;
            }
        }
        for t in &self.active.timelines {
            if self.saved.timelines.iter().find(|o| o.id == t.id) != Some(t) {
                count += 1;
            }
        }
        for l in &self.active.layouts {
            if self.saved.layouts.iter().find(|o| o.id == l.id) != Some(l) {
                count += 1;
            }
        }
        count
    }

    pub fn is_object_dirty(&self, obj: &MotionObjectRef) -> bool {
        self.dirty_objects().contains(obj)
    }

    /// Returns the clean `SAVED` baseline snapshot (for surgical per-row diffing & revert).
    pub fn saved_snapshot(&self) -> &MotionSnapshot {
        &self.saved
    }

    /// Looks up the saved baseline version of a standalone animation or timeline child animation.
    pub fn saved_animation(
        &self,
        obj: &MotionObjectRef,
        entry_index: Option<usize>,
    ) -> Option<&MotionAnimation> {
        match obj.kind {
            MotionObjectKind::Animation => self.saved.animations.iter().find(|a| a.id == obj.id),
            MotionObjectKind::Timeline => {
                let idx = entry_index?;
                let tl = self.saved.timelines.iter().find(|t| t.id == obj.id)?;
                match tl.entries.get(idx)? {
                    crate::timeline::TimelineEntry::Animation { animation, .. } => {
                        Some(animation.as_ref())
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// Checks whether a specific named parameter on the active animation differs from `SAVED`.
    pub fn is_param_dirty(
        &self,
        obj: &MotionObjectRef,
        entry_index: Option<usize>,
        param: &str,
    ) -> bool {
        let cur = match obj.kind {
            MotionObjectKind::Animation => self.active.animations.iter().find(|a| a.id == obj.id),
            MotionObjectKind::Timeline => entry_index.and_then(|idx| {
                self.active
                    .timelines
                    .iter()
                    .find(|t| t.id == obj.id)
                    .and_then(|tl| match tl.entries.get(idx) {
                        Some(crate::timeline::TimelineEntry::Animation { animation, .. }) => {
                            Some(animation.as_ref())
                        }
                        _ => None,
                    })
            }),
            _ => None,
        };
        let Some(cur) = cur else { return false };
        let Some(saved) = self.saved_animation(obj, entry_index) else {
            return true;
        };
        match param {
            "id" => cur.id != saved.id,
            "selector" => cur.selector != saved.selector,
            "duration" => cur.params.duration != saved.params.duration,
            "delay" => cur.params.delay != saved.params.delay,
            "ease" => cur.params.ease != saved.params.ease,
            "loop" => cur.params.loop_spec != saved.params.loop_spec,
            "loopDelay" => cur.params.loop_delay_ms != saved.params.loop_delay_ms,
            "alternate" => cur.params.alternate != saved.params.alternate,
            "muted" => cur.params.muted != saved.params.muted,
            "reversed" => cur.params.reversed != saved.params.reversed,
            "autoplay" => cur.params.autoplay != saved.params.autoplay,
            "playbackRate" => cur.params.playback_rate != saved.params.playback_rate,
            "frameRate" => cur.params.frame_rate != saved.params.frame_rate,
            "composition" => cur.params.composition != saved.params.composition,
            _ => false,
        }
    }

    /// Surgically reverts a single parameter on an animation or timeline child back to `SAVED`.
    pub fn revert_param(
        &mut self,
        obj: &MotionObjectRef,
        entry_index: Option<usize>,
        param: &str,
    ) -> bool {
        let Some(saved) = self.saved_animation(obj, entry_index).cloned() else {
            return false;
        };
        self.push_undo_checkpoint();
        let target = match obj.kind {
            MotionObjectKind::Animation => self.active.animations.iter_mut().find(|a| a.id == obj.id),
            MotionObjectKind::Timeline => entry_index.and_then(|idx| {
                self.active
                    .timelines
                    .iter_mut()
                    .find(|t| t.id == obj.id)
                    .and_then(|tl| match tl.entries.get_mut(idx) {
                        Some(crate::timeline::TimelineEntry::Animation { animation, .. }) => {
                            Some(animation.as_mut())
                        }
                        _ => None,
                    })
            }),
            _ => None,
        };
        let Some(cur) = target else { return false };
        match param {
            "id" => cur.id = saved.id,
            "selector" => cur.selector = saved.selector,
            "duration" => cur.params.duration = saved.params.duration,
            "delay" => cur.params.delay = saved.params.delay,
            "ease" => cur.params.ease = saved.params.ease,
            "loop" => cur.params.loop_spec = saved.params.loop_spec,
            "loopDelay" => cur.params.loop_delay_ms = saved.params.loop_delay_ms,
            "alternate" => cur.params.alternate = saved.params.alternate,
            "muted" => cur.params.muted = saved.params.muted,
            "reversed" => cur.params.reversed = saved.params.reversed,
            "autoplay" => cur.params.autoplay = saved.params.autoplay,
            "playbackRate" => cur.params.playback_rate = saved.params.playback_rate,
            "frameRate" => cur.params.frame_rate = saved.params.frame_rate,
            "composition" => cur.params.composition = saved.params.composition,
            _ => return false,
        }
        self.refresh_stats();
        true
    }

    /// Checks whether a specific property track differs from the `SAVED` baseline.
    pub fn is_track_dirty(
        &self,
        obj: &MotionObjectRef,
        entry_index: Option<usize>,
        property: &str,
    ) -> bool {
        let cur = match obj.kind {
            MotionObjectKind::Animation => self
                .active
                .animations
                .iter()
                .find(|a| a.id == obj.id)
                .and_then(|a| a.track(property)),
            MotionObjectKind::Timeline => entry_index.and_then(|idx| {
                self.active
                    .timelines
                    .iter()
                    .find(|t| t.id == obj.id)
                    .and_then(|tl| match tl.entries.get(idx) {
                        Some(crate::timeline::TimelineEntry::Animation { animation, .. }) => {
                            animation.track(property)
                        }
                        _ => None,
                    })
            }),
            _ => None,
        };
        let saved = self
            .saved_animation(obj, entry_index)
            .and_then(|a| a.track(property));
        cur != saved
    }

    /// Surgically reverts a single property track back to its `SAVED` state (or removes it if added).
    pub fn revert_track(
        &mut self,
        obj: &MotionObjectRef,
        entry_index: Option<usize>,
        property: &str,
    ) -> bool {
        let saved_track = self
            .saved_animation(obj, entry_index)
            .and_then(|a| a.track(property))
            .cloned();
        self.push_undo_checkpoint();
        let target = match obj.kind {
            MotionObjectKind::Animation => self.active.animations.iter_mut().find(|a| a.id == obj.id),
            MotionObjectKind::Timeline => entry_index.and_then(|idx| {
                self.active
                    .timelines
                    .iter_mut()
                    .find(|t| t.id == obj.id)
                    .and_then(|tl| match tl.entries.get_mut(idx) {
                        Some(crate::timeline::TimelineEntry::Animation { animation, .. }) => {
                            Some(animation.as_mut())
                        }
                        _ => None,
                    })
            }),
            _ => None,
        };
        let Some(cur) = target else { return false };
        match saved_track {
            Some(track) => cur.add_or_update_track(track),
            None => {
                cur.remove_track(property);
            }
        }
        self.refresh_stats();
        true
    }

    pub fn refresh_stats(&mut self) {
        let anim_tweens: usize = self.active.animations.iter().map(|a| a.tracks.len()).sum();
        let tl_tweens: usize = self
            .active
            .timelines
            .iter()
            .flat_map(|t| t.entries.iter())
            .map(|e| match e {
                crate::timeline::TimelineEntry::Animation { animation, .. } => {
                    animation.tracks.len()
                }
                _ => 0,
            })
            .sum();
        self.stats.active_tweens = anim_tweens + tl_tweens;
        self.stats.registered_objects = self.active.setters.len()
            + self.active.animations.len()
            + self.active.timelines.len()
            + self.active.layouts.len();
    }
}
