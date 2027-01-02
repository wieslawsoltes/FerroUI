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

    /// Selects every selectable visible unlocked item in `index`.
    pub fn select_all(&mut self, index: &SpatialIndex) -> bool {
        let mut items: Vec<_> = index
            .iter()
            .filter(|it| index.is_item_selectable(it))
            .collect();
        items.sort_unstable_by_key(|it| it.painter_sort_key());
        self.set_from_iter(items.into_iter().map(|it| it.id))
    }

    /// Inverts selection over all selectable visible unlocked items in `index`.
    pub fn invert(&mut self, index: &SpatialIndex) -> bool {
        let mut next = IndexSet::new();
        for item in index.iter() {
            if index.is_item_selectable(item) && !self.selected.contains(&item.id) {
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

    /// Computes the world-space axis-aligned bounding box enclosing all 4 screen corners of the
    /// marquee (exact for rotated cameras as well as axis-aligned cameras).
    pub fn world_aabb(&self, camera: &SpatialCamera, viewport: ScreenSize) -> WorldRect {
        if camera.is_axis_aligned() {
            return self.world_rect();
        }
        let sr = self.screen_rect();
        let c0 = camera.screen_to_world(ScreenPoint::new(sr.x, sr.y), viewport);
        let c1 = camera.screen_to_world(ScreenPoint::new(sr.max_x(), sr.y), viewport);
        let c2 = camera.screen_to_world(ScreenPoint::new(sr.max_x(), sr.max_y()), viewport);
        let c3 = camera.screen_to_world(ScreenPoint::new(sr.x, sr.max_y()), viewport);
        let min_x = c0.x.min(c1.x).min(c2.x).min(c3.x);
        let max_x = c0.x.max(c1.x).max(c2.x).max(c3.x);
        let min_y = c0.y.min(c1.y).min(c2.y).min(c3.y);
        let max_y = c0.y.max(c1.y).max(c2.y).max(c3.y);
        WorldRect::new(min_x, min_y, max_x - min_x, max_y - min_y)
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
        let crossing = self.is_crossing();
        let mut hits = Vec::new();
        if camera.is_axis_aligned() {
            let rect = self.world_rect();
            index.query_marquee(rect, crossing, true, &mut hits);
        } else {
            // Rotated camera: unproject all 4 screen marquee corners for broad-phase R-Tree query,
            // then test exact screen-space quad containment or 2D SAT intersection per candidate.
            let sr = self.screen_rect();
            let broad_world = self.world_aabb(camera, viewport);
            let mut candidates = Vec::new();
            index.query_rect(broad_world, &mut candidates);
            for id in candidates {
                let Some(item) = index.get(id) else {
                    continue;
                };
                if !index.is_item_selectable(item) {
                    continue;
                }
                let quad = project_world_rect_quad(item.bounds, camera, viewport);
                let matched = if crossing {
                    screen_rect_intersects_quad(sr, &quad)
                } else {
                    quad.iter().all(|&p| sr.contains_point(p))
                };
                if matched {
                    hits.push(id);
                }
            }
        }
        selection.apply_relative(&self.baseline_selection, hits, self.selection_mode)
    }

    /// Restores the selection captured at gesture start (e.g. on `Escape`).
    pub fn cancel(self, selection: &mut SelectionModel) -> bool {
        selection.set_from_iter(self.baseline_selection)
    }
}

/// Projects the 4 world-space corners of `rect` into screen space in clockwise order
/// `[top_left, top_right, bottom_right, bottom_left]`.
#[inline]
pub fn project_world_rect_quad(
    rect: WorldRect,
    camera: &SpatialCamera,
    viewport: ScreenSize,
) -> [ScreenPoint; 4] {
    [
        camera.world_to_screen(WorldPoint::new(rect.min_x(), rect.min_y()), viewport),
        camera.world_to_screen(WorldPoint::new(rect.max_x(), rect.min_y()), viewport),
        camera.world_to_screen(WorldPoint::new(rect.max_x(), rect.max_y()), viewport),
        camera.world_to_screen(WorldPoint::new(rect.min_x(), rect.max_y()), viewport),
    ]
}

fn intervals_overlap(min_a: f64, max_a: f64, min_b: f64, max_b: f64) -> bool {
    max_a >= min_b - 1e-9 && max_b >= min_a - 1e-9
}

fn project_axis_range(pts: &[ScreenPoint; 4], ax: f64, ay: f64) -> (f64, f64) {
    let p0 = pts[0].x * ax + pts[0].y * ay;
    let mut min_p = p0;
    let mut max_p = p0;
    for p in &pts[1..] {
        let proj = p.x * ax + p.y * ay;
        if proj < min_p {
            min_p = proj;
        }
        if proj > max_p {
            max_p = proj;
        }
    }
    (min_p, max_p)
}

/// Exact 2D Separating Axis Theorem intersection test between a screen-space AABB and a
/// projected convex rectangle quad.
fn screen_rect_intersects_quad(sr: ScreenRect, quad: &[ScreenPoint; 4]) -> bool {
    let rect_pts = [
        ScreenPoint::new(sr.x, sr.y),
        ScreenPoint::new(sr.max_x(), sr.y),
        ScreenPoint::new(sr.max_x(), sr.max_y()),
        ScreenPoint::new(sr.x, sr.max_y()),
    ];

    // Fast AABB axes (X and Y).
    let (qx_min, qx_max) = project_axis_range(quad, 1.0, 0.0);
    if !intervals_overlap(sr.x, sr.max_x(), qx_min, qx_max) {
        return false;
    }
    let (qy_min, qy_max) = project_axis_range(quad, 0.0, 1.0);
    if !intervals_overlap(sr.y, sr.max_y(), qy_min, qy_max) {
        return false;
    }

    // Normals to the two orthogonal edge directions of the rotated rectangle quad.
    let e0x = quad[1].x - quad[0].x;
    let e0y = quad[1].y - quad[0].y;
    if e0x * e0x + e0y * e0y > 1e-12 {
        let (ax, ay) = (-e0y, e0x);
        let (r_min, r_max) = project_axis_range(&rect_pts, ax, ay);
        let (q_min, q_max) = project_axis_range(quad, ax, ay);
        if !intervals_overlap(r_min, r_max, q_min, q_max) {
            return false;
        }
    }
    let e1x = quad[3].x - quad[0].x;
    let e1y = quad[3].y - quad[0].y;
    if e1x * e1x + e1y * e1y > 1e-12 {
        let (ax, ay) = (-e1y, e1x);
        let (r_min, r_max) = project_axis_range(&rect_pts, ax, ay);
        let (q_min, q_max) = project_axis_range(quad, ax, ay);
        if !intervals_overlap(r_min, r_max, q_min, q_max) {
            return false;
        }
    }
    true
}

/// One of the 8 interactive transform resize handles around a selection bounding box.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ResizeHandle {
    TopLeft,
    Top,
    TopRight,
    Right,
    BottomRight,
    Bottom,
    BottomLeft,
    Left,
}

impl ResizeHandle {
    /// All 8 handles in clockwise order starting from `TopLeft`.
    pub const ALL: [Self; 8] = [
        Self::TopLeft,
        Self::Top,
        Self::TopRight,
        Self::Right,
        Self::BottomRight,
        Self::Bottom,
        Self::BottomLeft,
        Self::Left,
    ];

    #[inline]
    pub const fn affects_left(self) -> bool {
        matches!(self, Self::TopLeft | Self::Left | Self::BottomLeft)
    }

    #[inline]
    pub const fn affects_right(self) -> bool {
        matches!(self, Self::TopRight | Self::Right | Self::BottomRight)
    }

    #[inline]
    pub const fn affects_top(self) -> bool {
        matches!(self, Self::TopLeft | Self::Top | Self::TopRight)
    }

    #[inline]
    pub const fn affects_bottom(self) -> bool {
        matches!(self, Self::BottomLeft | Self::Bottom | Self::BottomRight)
    }

    #[inline]
    pub const fn is_corner(self) -> bool {
        matches!(
            self,
            Self::TopLeft | Self::TopRight | Self::BottomRight | Self::BottomLeft
        )
    }

    /// World-space position of this handle on `bounds`.
    #[inline]
    pub fn world_position(self, bounds: WorldRect) -> WorldPoint {
        let mid_x = bounds.x + bounds.width * 0.5;
        let mid_y = bounds.y + bounds.height * 0.5;
        match self {
            Self::TopLeft => WorldPoint::new(bounds.min_x(), bounds.min_y()),
            Self::Top => WorldPoint::new(mid_x, bounds.min_y()),
            Self::TopRight => WorldPoint::new(bounds.max_x(), bounds.min_y()),
            Self::Right => WorldPoint::new(bounds.max_x(), mid_y),
            Self::BottomRight => WorldPoint::new(bounds.max_x(), bounds.max_y()),
            Self::Bottom => WorldPoint::new(mid_x, bounds.max_y()),
            Self::BottomLeft => WorldPoint::new(bounds.min_x(), bounds.max_y()),
            Self::Left => WorldPoint::new(bounds.min_x(), mid_y),
        }
    }

    /// Screen-space positions of all 8 handles for `bounds` under `camera` (supports rotation).
    pub fn screen_positions(
        bounds: WorldRect,
        camera: &SpatialCamera,
        viewport: ScreenSize,
    ) -> [(Self, ScreenPoint); 8] {
        Self::ALL.map(|h| (h, camera.world_to_screen(h.world_position(bounds), viewport)))
    }

    /// Hit-tests the 8 resize handles of `bounds` in screen space within `hit_radius_px`.
    pub fn hit_test(
        screen: ScreenPoint,
        bounds: WorldRect,
        camera: &SpatialCamera,
        viewport: ScreenSize,
        hit_radius_px: f64,
    ) -> Option<Self> {
        let max_dist_sq = hit_radius_px.max(1.0).powi(2);
        let mut best: Option<(Self, f64)> = None;
        for (handle, pos) in Self::screen_positions(bounds, camera, viewport) {
            let d2 = screen.distance_squared(pos);
            if d2 <= max_dist_sq
                && best.is_none_or(|(bh, bd)| d2 < bd || ((d2 - bd).abs() < 1e-6 && handle.is_corner() && !bh.is_corner()))
            {
                best = Some((handle, d2));
            }
        }
        best.map(|(h, _)| h)
    }

    /// Computes the resized world bounding box when dragging `handle` by `delta_world`.
    ///
    /// - `keep_aspect`: locks aspect ratio to `original.width / original.height` (e.g. `Shift`).
    /// - `from_center`: resizes symmetrically around `original.center()` (e.g. `Alt`).
    /// - `min_size`: clamps both width and height to at least `min_size` without flipping.
    pub fn compute_resized_rect(
        original: WorldRect,
        handle: Self,
        delta_world: crate::geometry::WorldVec,
        keep_aspect: bool,
        from_center: bool,
        min_size: f64,
    ) -> WorldRect {
        let min_s = min_size.max(1e-3);
        let mut left = original.min_x();
        let mut right = original.max_x();
        let mut top = original.min_y();
        let mut bottom = original.max_y();

        if handle.affects_left() {
            left += delta_world.x;
            if from_center {
                right -= delta_world.x;
            }
        } else if handle.affects_right() {
            right += delta_world.x;
            if from_center {
                left -= delta_world.x;
            }
        }

        if handle.affects_top() {
            top += delta_world.y;
            if from_center {
                bottom -= delta_world.y;
            }
        } else if handle.affects_bottom() {
            bottom += delta_world.y;
            if from_center {
                top -= delta_world.y;
            }
        }

        if right - left < min_s {
            if from_center {
                let cx = original.center().x;
                left = cx - min_s * 0.5;
                right = cx + min_s * 0.5;
            } else if handle.affects_left() {
                left = right - min_s;
            } else if handle.affects_right() {
                right = left + min_s;
            }
        }

        if bottom - top < min_s {
            if from_center {
                let cy = original.center().y;
                top = cy - min_s * 0.5;
                bottom = cy + min_s * 0.5;
            } else if handle.affects_top() {
                top = bottom - min_s;
            } else if handle.affects_bottom() {
                bottom = top + min_s;
            }
        }

        if keep_aspect && original.width > 1e-6 && original.height > 1e-6 {
            let aspect = original.width / original.height;
            let w = (right - left).max(min_s);
            let h = (bottom - top).max(min_s);
            let min_scale = (min_s / original.width).max(min_s / original.height);
            let (target_w, target_h) = if handle.is_corner() {
                let sx = w / original.width;
                let sy = h / original.height;
                let s = if (sx - 1.0).abs() >= (sy - 1.0).abs() {
                    sx
                } else {
                    sy
                }
                .max(min_scale);
                (original.width * s, original.height * s)
            } else if handle.affects_left() || handle.affects_right() {
                let tw = w.max(min_s).max(min_s * aspect);
                (tw, tw / aspect)
            } else {
                let th = h.max(min_s).max(min_s / aspect);
                (th * aspect, th)
            };

            if from_center || (!handle.affects_left() && !handle.affects_right()) {
                let cx = original.center().x;
                left = cx - target_w * 0.5;
                right = cx + target_w * 0.5;
            } else if handle.affects_left() {
                right = original.max_x();
                left = right - target_w;
            } else {
                left = original.min_x();
                right = left + target_w;
            }

            if from_center || (!handle.affects_top() && !handle.affects_bottom()) {
                let cy = original.center().y;
                top = cy - target_h * 0.5;
                bottom = cy + target_h * 0.5;
            } else if handle.affects_top() {
                bottom = original.max_y();
                top = bottom - target_h;
            } else {
                top = original.min_y();
                bottom = top + target_h;
            }
        }

        WorldRect::new(left, top, (right - left).max(min_s), (bottom - top).max(min_s))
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
            index.is_item_movable(item).then_some((id, item.bounds))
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
