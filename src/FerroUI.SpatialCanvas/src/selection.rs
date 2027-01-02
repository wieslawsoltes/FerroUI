//! Multi-selection model, directional window/crossing marquee, alignment, and distribution.

use crate::camera::SpatialCamera;
use crate::geometry::{ScreenPoint, ScreenRect, ScreenSize, SpatialId, WorldPoint, WorldRect};
use crate::spatial_index::SpatialIndex;
use indexmap::IndexSet;
use rustc_hash::FxHashSet;

/// Set combination rule when clicking or marquee-selecting items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SelectionMode {
    /// Replace current selection with the hit items.
    #[default]
    Replace,
    /// Union hit items with the original selection.
    Add,
    /// Subtract hit items from the original selection.
    Remove,
    /// Symmetric difference (toggle) hit items relative to the original selection.
    Toggle,
}

/// Keyboard-modifier convention mapping `(shift, ctrl_or_cmd)` to [`SelectionMode`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum SelectionModifierScheme {
    /// CAD / Rhino / Grasshopper (`ferroui-nodegraph`) convention:
    /// plain = Replace, Shift = Add, Ctrl/Cmd = Remove, Ctrl+Shift = Toggle.
    #[default]
    CadGrasshopper,
    /// Figma / Blender / Designer convention:
    /// plain = Replace, Shift = Toggle, Ctrl/Cmd = Add, Ctrl+Shift = Remove.
    FigmaBlender,
}

impl SelectionMode {
    /// Resolves a [`SelectionMode`] from `(shift, ctrl_or_meta)` flags.
    #[inline]
    pub const fn from_modifier_flags(
        shift: bool,
        ctrl_or_meta: bool,
        scheme: SelectionModifierScheme,
    ) -> Self {
        match scheme {
            SelectionModifierScheme::CadGrasshopper => match (shift, ctrl_or_meta) {
                (false, false) => Self::Replace,
                (true, false) => Self::Add,
                (false, true) => Self::Remove,
                (true, true) => Self::Toggle,
            },
            SelectionModifierScheme::FigmaBlender => match (shift, ctrl_or_meta) {
                (false, false) => Self::Replace,
                (true, false) => Self::Toggle,
                (false, true) => Self::Add,
                (true, true) => Self::Remove,
            },
        }
    }

    /// Applies this selection mode to `original` with `hits` and returns the resulting set.
    pub fn apply_to_set<T: Copy + Eq + std::hash::Hash>(
        self,
        original: &FxHashSet<T>,
        hits: impl IntoIterator<Item = T>,
    ) -> FxHashSet<T> {
        let mut result = if self == Self::Replace {
            FxHashSet::default()
        } else {
            original.clone()
        };
        for id in hits {
            match self {
                Self::Replace | Self::Add => {
                    result.insert(id);
                }
                Self::Remove => {
                    result.remove(&id);
                }
                Self::Toggle => {
                    if !result.remove(&id) {
                        result.insert(id);
                    }
                }
            }
        }
        result
    }
}

/// How marquee rectangles match items.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum MarqueeMode {
    /// CAD / Rhino / Grasshopper / PCB directional marquee:
    /// dragging left-to-right selects strictly contained items (window);
    /// dragging right-to-left selects any intersecting item (crossing).
    #[default]
    Directional,
    /// Figma / Blender style: any drag direction selects intersecting items.
    AlwaysIntersect,
    /// Strict containment regardless of drag direction.
    AlwaysContain,
}

impl MarqueeMode {
    #[inline]
    pub const fn is_crossing(self, start_x: f64, current_x: f64) -> bool {
        match self {
            Self::Directional => current_x < start_x,
            Self::AlwaysIntersect => true,
            Self::AlwaysContain => false,
        }
    }
}

/// Insertion-ordered multi-selection store with active/primary item tracking and revision counter.
#[derive(Clone, Debug, Default)]
pub struct SelectionModel {
    selected: IndexSet<SpatialId>,
    revision: u64,
}

impl SelectionModel {
    pub fn new() -> Self {
        Self::default()
    }

    #[inline]
    pub fn len(&self) -> usize {
        self.selected.len()
    }

    #[inline]
    pub fn is_empty(&self) -> bool {
        self.selected.is_empty()
    }

    #[inline]
    pub fn revision(&self) -> u64 {
        self.revision
    }

    #[inline]
    pub fn contains(&self, id: SpatialId) -> bool {
        self.selected.contains(&id)
    }

    /// The most recently selected ("active") item, matching Blender/Figma inspector semantics.
    #[inline]
    pub fn primary(&self) -> Option<SpatialId> {
        self.selected.last().copied()
    }

    #[inline]
    pub fn iter(&self) -> impl Iterator<Item = SpatialId> + '_ {
        self.selected.iter().copied()
    }

    pub fn to_vec(&self) -> Vec<SpatialId> {
        self.selected.iter().copied().collect()
    }

    pub fn to_fx_set(&self) -> FxHashSet<SpatialId> {
        self.selected.iter().copied().collect()
    }

    pub fn clear(&mut self) -> bool {
        if self.selected.is_empty() {
            return false;
        }
        self.selected.clear();
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn set_from_iter(&mut self, ids: impl IntoIterator<Item = SpatialId>) -> bool {
        let next: IndexSet<SpatialId> = ids.into_iter().collect();
        if next.len() == self.selected.len() && next.iter().all(|id| self.selected.contains(id)) {
            return false;
        }
        self.selected = next;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    pub fn select_one(&mut self, id: SpatialId, mode: SelectionMode) -> bool {
        self.apply_relative(&self.selected.clone(), [id], mode)
    }

    /// Computes a new selection relative to `baseline` using `mode` and `hits`.
    /// Returns `true` if the selected set changed.
    pub fn apply_relative(
        &mut self,
        baseline: &IndexSet<SpatialId>,
        hits: impl IntoIterator<Item = SpatialId>,
        mode: SelectionMode,
    ) -> bool {
        let mut next = if mode == SelectionMode::Replace {
            IndexSet::new()
        } else {
            baseline.clone()
        };
        for id in hits {
            match mode {
                SelectionMode::Replace | SelectionMode::Add => {
                    next.insert(id);
                }
                SelectionMode::Remove => {
                    next.shift_remove(&id);
                }
                SelectionMode::Toggle => {
                    if !next.shift_remove(&id) {
                        next.insert(id);
                    }
                }
            }
        }
        if next.len() == self.selected.len() && next.iter().all(|id| self.selected.contains(id)) {
            return false;
        }
        self.selected = next;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Selects every selectable item in `index`.
    pub fn select_all(&mut self, index: &SpatialIndex) -> bool {
        let mut items: Vec<_> = index
            .iter()
            .filter(|it| it.is_selectable() && index.is_layer_visible(it.layer))
            .collect();
        items.sort_unstable_by_key(|it| it.painter_sort_key());
        self.set_from_iter(items.into_iter().map(|it| it.id))
    }

    /// Inverts selection over all selectable visible items in `index`.
    pub fn invert(&mut self, index: &SpatialIndex) -> bool {
        let mut next = IndexSet::new();
        for item in index.iter() {
            if item.is_selectable()
                && index.is_layer_visible(item.layer)
                && !self.selected.contains(&item.id)
            {
                next.insert(item.id);
            }
        }
        if next.len() == self.selected.len() && next.iter().all(|id| self.selected.contains(id)) {
            return false;
        }
        self.selected = next;
        self.revision = self.revision.wrapping_add(1);
        true
    }

    /// Removes any IDs that no longer exist in `index`.
    pub fn prune_missing(&mut self, index: &SpatialIndex) -> bool {
        let before = self.selected.len();
        self.selected.retain(|id| index.get(*id).is_some());
        if self.selected.len() != before {
            self.revision = self.revision.wrapping_add(1);
            true
        } else {
            false
        }
    }

    /// Computes the union world-space bounding box of all currently selected items.
    pub fn bounds(&self, index: &SpatialIndex) -> Option<WorldRect> {
        let mut acc: Option<WorldRect> = None;
        for id in &self.selected {
            if let Some(item) = index.get(*id) {
                acc = Some(match acc {
                    Some(b) => b.union(item.bounds),
                    None => item.bounds,
                });
            }
        }
        acc
    }
}

/// Active interactive marquee selection gesture.
#[derive(Clone, Debug)]
pub struct MarqueeSession {
    pub start_screen: ScreenPoint,
    pub current_screen: ScreenPoint,
    pub start_world: WorldPoint,
    pub current_world: WorldPoint,
    pub selection_mode: SelectionMode,
    pub marquee_mode: MarqueeMode,
    pub baseline_selection: IndexSet<SpatialId>,
}

impl MarqueeSession {
    pub fn begin(
        start_screen: ScreenPoint,
        camera: &SpatialCamera,
        viewport: ScreenSize,
        selection_mode: SelectionMode,
        marquee_mode: MarqueeMode,
        selection: &SelectionModel,
    ) -> Self {
        let start_world = camera.screen_to_world(start_screen, viewport);
        Self {
            start_screen,
            current_screen: start_screen,
            start_world,
            current_world: start_world,
            selection_mode,
            marquee_mode,
            baseline_selection: selection.selected.clone(),
        }
    }

    #[inline]
    pub fn is_crossing(&self) -> bool {
        self.marquee_mode
            .is_crossing(self.start_screen.x, self.current_screen.x)
    }

    #[inline]
    pub fn screen_rect(&self) -> ScreenRect {
        ScreenRect::from_points(self.start_screen, self.current_screen)
    }

    #[inline]
    pub fn world_rect(&self) -> WorldRect {
        WorldRect::from_points(self.start_world, self.current_world)
    }

    /// Updates the marquee corner and refreshes `selection` via the R-Tree.
    /// Returns `true` if selection changed.
    pub fn update(
        &mut self,
        current_screen: ScreenPoint,
        camera: &SpatialCamera,
        viewport: ScreenSize,
        index: &SpatialIndex,
        selection: &mut SelectionModel,
    ) -> bool {
        self.current_screen = current_screen;
        self.current_world = camera.screen_to_world(current_screen, viewport);
        let rect = self.world_rect();
        let crossing = self.is_crossing();
        let mut hits = Vec::new();
        index.query_marquee(rect, crossing, true, &mut hits);
        selection.apply_relative(&self.baseline_selection, hits, self.selection_mode)
    }

    /// Restores the selection captured at gesture start (e.g. on `Escape`).
    pub fn cancel(self, selection: &mut SelectionModel) -> bool {
        selection.set_from_iter(self.baseline_selection)
    }
}

/// Alignment and distribution operations on multi-selected spatial items.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum SpatialAlignMode {
    Left,
    CenterHorizontal,
    Right,
    Top,
    CenterVertical,
    Bottom,
    DistributeHorizontal,
    DistributeVertical,
}

/// Computes target top-left world origins for aligning or distributing the selected movable items.
///
/// Returns `(id, new_origin)` pairs only for items that actually move, allowing hosts to
/// commit one atomic undo transaction.
pub fn compute_alignment_moves(
    index: &SpatialIndex,
    selection: &SelectionModel,
    mode: SpatialAlignMode,
) -> Vec<(SpatialId, WorldPoint)> {
    let mut items: Vec<(SpatialId, WorldRect)> = selection
        .iter()
        .filter_map(|id| {
            let item = index.get(id)?;
            item.is_movable().then_some((id, item.bounds))
        })
        .collect();

    let min_required = match mode {
        SpatialAlignMode::DistributeHorizontal | SpatialAlignMode::DistributeVertical => 3,
        _ => 2,
    };
    if items.len() < min_required {
        return Vec::new();
    }

    let mut union = items[0].1;
    for &(_, b) in &items[1..] {
        union = union.union(b);
    }

    let mut moves = Vec::new();
    match mode {
        SpatialAlignMode::Left => {
            let target = union.min_x();
            for (id, b) in items {
                if (b.x - target).abs() > 1e-6 {
                    moves.push((id, WorldPoint::new(target, b.y)));
                }
            }
        }
        SpatialAlignMode::Right => {
            let target = union.max_x();
            for (id, b) in items {
                let nx = target - b.width;
                if (b.x - nx).abs() > 1e-6 {
                    moves.push((id, WorldPoint::new(nx, b.y)));
                }
            }
        }
        SpatialAlignMode::CenterHorizontal => {
            let cx = union.center().x;
            for (id, b) in items {
                let nx = cx - b.width * 0.5;
                if (b.x - nx).abs() > 1e-6 {
                    moves.push((id, WorldPoint::new(nx, b.y)));
                }
            }
        }
        SpatialAlignMode::Top => {
            let target = union.min_y();
            for (id, b) in items {
                if (b.y - target).abs() > 1e-6 {
                    moves.push((id, WorldPoint::new(b.x, target)));
                }
            }
        }
        SpatialAlignMode::Bottom => {
            let target = union.max_y();
            for (id, b) in items {
                let ny = target - b.height;
                if (b.y - ny).abs() > 1e-6 {
                    moves.push((id, WorldPoint::new(b.x, ny)));
                }
            }
        }
        SpatialAlignMode::CenterVertical => {
            let cy = union.center().y;
            for (id, b) in items {
                let ny = cy - b.height * 0.5;
                if (b.y - ny).abs() > 1e-6 {
                    moves.push((id, WorldPoint::new(b.x, ny)));
                }
            }
        }
        SpatialAlignMode::DistributeHorizontal => {
            items.sort_unstable_by(|a, b| a.1.min_x().total_cmp(&b.1.min_x()));
            let count = items.len();
            let first = items[0].1;
            let last = items[count - 1].1;
            let total_w: f64 = items.iter().map(|(_, b)| b.width).sum();
            let gap = ((last.max_x() - first.min_x()) - total_w) / (count - 1) as f64;
            let mut cursor = first.min_x();
            for (idx, (id, b)) in items.into_iter().enumerate() {
                if idx != 0 && idx != count - 1 && (b.x - cursor).abs() > 1e-6 {
                    moves.push((id, WorldPoint::new(cursor, b.y)));
                }
                cursor += b.width + gap;
            }
        }
        SpatialAlignMode::DistributeVertical => {
            items.sort_unstable_by(|a, b| a.1.min_y().total_cmp(&b.1.min_y()));
            let count = items.len();
            let first = items[0].1;
            let last = items[count - 1].1;
            let total_h: f64 = items.iter().map(|(_, b)| b.height).sum();
            let gap = ((last.max_y() - first.min_y()) - total_h) / (count - 1) as f64;
            let mut cursor = first.min_y();
            for (idx, (id, b)) in items.into_iter().enumerate() {
                if idx != 0 && idx != count - 1 && (b.y - cursor).abs() > 1e-6 {
                    moves.push((id, WorldPoint::new(b.x, cursor)));
                }
                cursor += b.height + gap;
            }
        }
    }
    moves
}
