//! Efficient, zero-layout-thrash FerroUI Visual & Logical Tree Physics Bindings.
//!
//! Applies rigid-body dynamics, elastic home-springs, explosions, interactive dragging,
//! magnetic hover, velocity-coupled tilt, and analytical spring micro-interactions directly to
//! **any** FerroUI [`Visual`] or [`StyledElement`] subtree by updating persistent
//! [`MatrixTransform`] render transforms (zero layout invalidation, cached collider geometry,
//! automatic cleanup when visuals detach, and optional shared-root coordinates).

use crate::body::{BodyBuilder, BodyHandle, BodyType};
use crate::joints::{Joint, JointHandle, JointKind};
use crate::material::PhysicsMaterial;
use crate::math::Vec2;
use crate::shapes::Shape2D;
use crate::solver::SolverConfig;
use crate::ui::{DraggableCard, GestureTracker, MagneticSnap, Spring1D, Spring2D, SpringConfig};
use crate::world::{PhysicsWorld, StepStats};
use ferroui_base::diagnostics::FerroObjectDiagnosticExtensions;
use ferroui_base::media::{ITransform, MatrixTransform};
use ferroui_base::reactive::Subscription;
use ferroui_base::threading::DispatcherTimer;
use ferroui_base::{Matrix, Rect, Ref, RelativePoint, StyledElement, Visual, WeakRef};
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;
use std::time::{Duration, Instant};

mod geometry;
use geometry::{baseline_matrix, finite_matrix, usable_rect, LayoutGeometry};

#[cfg(test)]
mod tests;

fn visual_key(visual: &Visual) -> usize {
    visual as *const Visual as usize
}

fn visual_above(candidate: &Ref<Visual>, current: &Ref<Visual>) -> bool {
    let mut a: Vec<_> =
        std::iter::successors(Some(candidate.clone()), |v| v.visual_parent()).collect();
    let mut b: Vec<_> =
        std::iter::successors(Some(current.clone()), |v| v.visual_parent()).collect();
    a.reverse();
    b.reverse();
    let common = a.iter().zip(&b).take_while(|(a, b)| a.ptr_eq(b)).count();
    if common == 0 {
        return candidate.z_index() >= current.z_index();
    }
    let (Some(candidate), Some(current)) = (a.get(common), b.get(common)) else {
        return a.len() > b.len();
    };
    if candidate.z_index() != current.z_index() {
        return candidate.z_index() > current.z_index();
    }
    let Some(siblings) = a[common - 1].visual_children_snapshot() else {
        return false;
    };
    siblings.iter().position(|v| v.ptr_eq(candidate))
        > siblings.iter().position(|v| v.ptr_eq(current))
}

fn coordinate_matrix(root: Option<&WeakRef<Visual>>, visual: &Visual) -> Option<Matrix> {
    let Some(root) = root else {
        return Some(Matrix::IDENTITY);
    };
    let root = root.upgrade()?;
    let parent = visual.visual_parent()?;
    if parent.ptr_eq(&root) {
        return Some(Matrix::IDENTITY);
    }
    root.is_visual_ancestor_of(&parent)
        .then(|| parent.transform_to_visual(&root))
        .flatten()
}

/// Configuration when binding a FerroUI [`Visual`] to a rigid body in [`VisualPhysicsHost`].
#[derive(Clone, Copy, Debug)]
pub struct VisualBodyOptions {
    pub body_type: BodyType,
    pub material: PhysicsMaterial,
    pub fixed_rotation: bool,
    /// When `true`, uses an inscribed circle collider instead of a box matching `visual.bounds()`.
    pub circular: bool,
    /// Optional spring tether pulling the visual back to its original layout center `(freq_hz, damping_ratio)`.
    pub home_spring: Option<(f32, f32)>,
    pub linear_damping: f32,
    pub angular_damping: f32,
    pub user_data: u64,
}

impl Default for VisualBodyOptions {
    fn default() -> Self {
        Self {
            body_type: BodyType::Dynamic,
            material: PhysicsMaterial::ui_card(),
            fixed_rotation: false,
            circular: false,
            home_spring: None,
            linear_damping: 0.45,
            angular_damping: 0.65,
            user_data: 0,
        }
    }
}

impl VisualBodyOptions {
    pub fn dynamic_card() -> Self {
        Self::default()
    }

    pub fn elastic_card(frequency_hz: f32, damping_ratio: f32) -> Self {
        Self {
            home_spring: Some((frequency_hz, damping_ratio)),
            ..Self::default()
        }
    }

    pub fn static_collider() -> Self {
        Self {
            body_type: BodyType::Static,
            ..Self::default()
        }
    }
}

/// Owns a visual transform override and restores the previous value on detach.
/// A later user-owned transform is never overwritten during cleanup.
struct RenderTransformBinding {
    visual: WeakRef<Visual>,
    transform: Ref<MatrixTransform>,
    installed: Rc<dyn ITransform>,
    previous: Option<Rc<dyn ITransform>>,
    previous_origin: RelativePoint,
    previous_overrides: u8,
    state: Rc<BindingState>,
    _subscriptions: [Subscription; 3],
}

const OWNS_TRANSFORM: u8 = 1;
const OWNS_ORIGIN: u8 = 2;

/// Identity changes are property notifications; reading the property store for
/// every settled visual every frame is unnecessary. Mutable transform *values*
/// remain separately observed by the layout and spring baseline caches.
struct BindingState {
    ownership: Cell<u8>,
    was_parented: Cell<bool>,
    was_rooted: Cell<bool>,
}

impl RenderTransformBinding {
    fn new(visual: &Ref<Visual>) -> Self {
        let previous = visual.render_transform();
        let previous_origin = visual.render_transform_origin();
        let previous_overrides = if visual
            .get_diagnostic(Visual::render_transform_property().as_property())
            .is_overridden_current_value()
        {
            OWNS_TRANSFORM
        } else {
            0
        } | if visual
            .get_diagnostic(Visual::render_transform_origin_property().as_property())
            .is_overridden_current_value()
        {
            OWNS_ORIGIN
        } else {
            0
        };
        let baseline = baseline_matrix(visual.bounds(), previous.as_ref(), previous_origin);
        let transform = MatrixTransform::with_matrix(baseline);
        let installed: Rc<dyn ITransform> = (&transform).into();
        visual.set_current_value(
            Visual::render_transform_origin_property(),
            RelativePoint::CENTER,
        );
        visual.set_current_value(Visual::render_transform_property(), Some(installed.clone()));
        let state = Rc::new(BindingState {
            ownership: Cell::new(
                if visual
                    .render_transform()
                    .is_some_and(|current| current.reference_id() == installed.reference_id())
                {
                    OWNS_TRANSFORM
                } else {
                    0
                } | if visual.render_transform_origin() == RelativePoint::CENTER {
                    OWNS_ORIGIN
                } else {
                    0
                },
            ),
            was_parented: Cell::new(visual.visual_parent().is_some()),
            was_rooted: Cell::new(visual.is_attached_to_visual_tree()),
        });
        let observed = state.clone();
        let owned_transform = installed.clone();
        let observed_visual = visual.downgrade();
        let property_subscription = visual.property_changed(move |change| {
            let property = change.property();
            if property == Visual::render_transform_property().as_property() {
                // Read effective ownership at notification time: an earlier
                // handler can reenter, and hidden base-value notifications do
                // not necessarily describe the installed effective value.
                let owned = observed_visual
                    .upgrade()
                    .and_then(|visual| visual.render_transform())
                    .is_some_and(|current| {
                        current.reference_id() == owned_transform.reference_id()
                    });
                observed.ownership.set(
                    (observed.ownership.get() & !OWNS_TRANSFORM)
                        | if owned { OWNS_TRANSFORM } else { 0 },
                );
            } else if property == Visual::render_transform_origin_property().as_property() {
                let owned = observed_visual.upgrade().is_some_and(|visual| {
                    visual.render_transform_origin() == RelativePoint::CENTER
                });
                observed.ownership.set(
                    (observed.ownership.get() & !OWNS_ORIGIN) | if owned { OWNS_ORIGIN } else { 0 },
                );
            } else if property == Visual::visual_parent_property().as_property()
                && change
                    .new_value()
                    .downcast_ref::<Option<Ref<Visual>>>()
                    .is_some_and(Option::is_some)
            {
                observed.was_parented.set(true);
            }
        });
        let observed = state.clone();
        let attached_subscription =
            visual.attached_to_visual_tree(move |_| observed.was_rooted.set(true));
        let observed = state.clone();
        let detached_subscription =
            visual.detached_from_visual_tree(move |_| observed.was_rooted.set(true));
        Self {
            visual: visual.downgrade(),
            transform,
            installed,
            previous,
            previous_origin,
            previous_overrides,
            state,
            _subscriptions: [
                property_subscription,
                attached_subscription,
                detached_subscription,
            ],
        }
    }

    /// Weak ownership allows removal/recycling even while an application still
    /// keeps the control alive. Construction before the first mount is allowed.
    fn live_visual(&self) -> Option<Ref<Visual>> {
        if self.state.ownership.get() != (OWNS_TRANSFORM | OWNS_ORIGIN) {
            return None;
        }
        let visual = self.visual.upgrade()?;
        if (self.state.was_parented.get() && visual.visual_parent().is_none())
            || (self.state.was_rooted.get() && !visual.is_attached_to_visual_tree())
        {
            return None;
        }
        Some(visual)
    }

    fn write_spring_matrix(&self, visual: &Visual, offset: Vec2, scale: f32, angle: f32) -> bool {
        let baseline = baseline_matrix(
            visual.bounds(),
            self.previous.as_ref(),
            self.previous_origin,
        );
        let mut matrix = baseline;
        matrix.m31 = 0.0;
        matrix.m32 = 0.0;
        matrix *= Matrix::create_scale(scale as f64, scale as f64)
            * Matrix::create_rotation(angle as f64);
        matrix.m31 = baseline.m31 + offset.x as f64;
        matrix.m32 = baseline.m32 + offset.y as f64;
        self.write_matrix(matrix)
    }

    fn write_matrix(&self, matrix: Matrix) -> bool {
        if !finite_matrix(matrix) || self.transform.matrix() == matrix {
            return false;
        }
        self.transform.set_matrix(matrix);
        true
    }
}

impl Drop for RenderTransformBinding {
    fn drop(&mut self) {
        if let Some(visual) = self.visual.upgrade() {
            if visual
                .render_transform()
                .is_some_and(|current| current.reference_id() == self.installed.reference_id())
            {
                if self.previous_overrides & OWNS_TRANSFORM != 0 {
                    visual.set_current_value(
                        Visual::render_transform_property(),
                        self.previous.clone(),
                    );
                } else {
                    visual.restore_current_value(
                        Visual::render_transform_property(),
                        self.previous.clone(),
                    );
                }
            }
            // The two overrides have independent ownership. A new application
            // transform must not inherit a leftover physics-owned center origin.
            if visual.render_transform_origin() == RelativePoint::CENTER {
                if self.previous_overrides & OWNS_ORIGIN != 0 {
                    visual.set_current_value(
                        Visual::render_transform_origin_property(),
                        self.previous_origin,
                    );
                } else {
                    visual.restore_current_value(
                        Visual::render_transform_origin_property(),
                        self.previous_origin,
                    );
                }
            }
        }
    }
}

struct BoundVisual {
    binding: RenderTransformBinding,
    visual_key: usize,
    body: BodyHandle,
    home_joint: Option<JointHandle>,
    geometry: LayoutGeometry,
    circular: bool,
    has_layout: bool,
    initial_parent: Option<WeakRef<Visual>>,
    /// Last matrix values applied (to skip redundant writes for sleeping visuals).
    last_tx: f32,
    last_ty: f32,
    last_angle: f32,
}

fn bound_ancestor(
    parent: Option<Ref<Visual>>,
    visual_bodies: &HashMap<usize, BodyHandle>,
    body_indices: &HashMap<BodyHandle, usize>,
    bound: &[BoundVisual],
    world: &PhysicsWorld,
) -> bool {
    std::iter::successors(parent, |visual| visual.visual_parent()).any(|visual| {
        visual_bodies.get(&visual_key(&visual)).is_some_and(|body| {
            world.body(*body).is_some()
                && body_indices
                    .get(body)
                    .is_some_and(|index| bound[*index].binding.live_visual().is_some())
        })
    })
}

/// Telemetry from syncing a [`VisualPhysicsHost`] with the FerroUI visual tree.
#[derive(Clone, Copy, Debug, Default)]
pub struct VisualSyncStats {
    pub step: StepStats,
    pub bound_visuals: usize,
    pub transforms_written: usize,
    pub sync_us: u64,
    /// Bindings released before simulation because their visual/body/ownership expired.
    pub pruned_visuals: usize,
    /// Changed layout or ancestor transforms synchronized this frame.
    pub layout_updates: usize,
}

/// Result of reconciling a host with an authoritative selection from a UI tree.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VisualTreeSyncStats {
    pub added: usize,
    pub retained: usize,
    pub removed: usize,
    /// Unarranged, disconnected, overlapping, or non-invertible visual selections.
    pub skipped: usize,
}

/// Hosts a [`PhysicsWorld`] directly coupled to live FerroUI [`Visual`] and [`StyledElement`] trees.
///
/// All motion is applied through persistent [`MatrixTransform`] instances on `Visual::render_transform`,
/// avoiding expensive layout passes while keeping hit-testing, focus, and pointer events alive on
/// the real controls.
pub struct VisualPhysicsHost {
    pub world: PhysicsWorld,
    /// Conversion factor from FerroUI DIPs/pixels to physics meters (default `64.0`).
    pub pixels_per_meter: f32,
    bound: Vec<BoundVisual>,
    visual_bodies: HashMap<usize, BodyHandle>,
    body_indices: HashMap<BodyHandle, usize>,
    coordinate_root: Option<WeakRef<Visual>>,
    parent_transforms: HashMap<usize, Option<Matrix>>,
    wall_handles: Vec<BodyHandle>,
    drag_joint: Option<JointHandle>,
    last_sync: VisualSyncStats,
    container_bounds: Option<Rect>,
}

impl Default for VisualPhysicsHost {
    fn default() -> Self {
        Self::new(64.0)
    }
}

impl VisualPhysicsHost {
    pub fn new(pixels_per_meter: f32) -> Self {
        let mut world = PhysicsWorld::new(Vec2::ZERO);
        world.config = SolverConfig::ui_realtime();
        Self {
            world,
            pixels_per_meter: if pixels_per_meter.is_finite() {
                pixels_per_meter.max(8.0)
            } else {
                64.0
            },
            bound: Vec::new(),
            visual_bodies: HashMap::new(),
            body_indices: HashMap::new(),
            coordinate_root: None,
            parent_transforms: HashMap::new(),
            wall_handles: Vec::new(),
            drag_joint: None,
            last_sync: VisualSyncStats::default(),
            container_bounds: None,
        }
    }

    /// Creates a host whose world, pointer positions, and container bounds use
    /// `root`'s DIPs. Selected descendants may have different parents, including
    /// translated, rotated, mirrored, sheared, or scaled ancestors. The host
    /// keeps only a weak reference to the root.
    pub fn with_root(root: &Ref<Visual>, pixels_per_meter: f32) -> Self {
        let mut host = Self::new(pixels_per_meter);
        host.coordinate_root = Some(root.downgrade());
        host
    }

    #[inline]
    pub fn px_to_world(&self, px: Vec2) -> Vec2 {
        px / self.pixels_per_meter
    }

    #[inline]
    pub fn world_to_px(&self, m: Vec2) -> Vec2 {
        m * self.pixels_per_meter
    }

    pub fn bound_count(&self) -> usize {
        self.bound.len()
    }

    pub fn last_stats(&self) -> VisualSyncStats {
        self.last_sync
    }

    pub fn body_for_visual(&self, visual: &Visual) -> Option<BodyHandle> {
        let body = *self.visual_bodies.get(&visual_key(visual))?;
        let index = *self.body_indices.get(&body)?;
        self.current_binding_visual(index)?;
        self.world.body(body).map(|_| body)
    }

    pub fn visual_for_body(&self, body: BodyHandle) -> Option<Ref<Visual>> {
        self.world.body(body)?;
        self.current_binding_visual(*self.body_indices.get(&body)?)
    }

    fn current_binding_visual(&self, index: usize) -> Option<Ref<Visual>> {
        let item = &self.bound[index];
        let visual = item.binding.live_visual()?;
        if let Some(root) = &self.coordinate_root {
            if !root.upgrade()?.is_visual_ancestor_of(&visual) {
                return None;
            }
        } else if item.initial_parent.as_ref().is_some_and(|old| {
            visual
                .visual_parent()
                .as_ref()
                .is_none_or(|parent| !old.points_to(parent))
        }) {
            return None;
        }
        if bound_ancestor(
            visual.visual_parent(),
            &self.visual_bodies,
            &self.body_indices,
            &self.bound,
            &self.world,
        ) {
            return None;
        }
        Some(visual)
    }

    fn parent_to_root(&self, visual: &Visual) -> Option<Matrix> {
        coordinate_matrix(self.coordinate_root.as_ref(), visual)
    }

    fn add_home_joint(
        &mut self,
        body: BodyHandle,
        center: Vec2,
        frequency: f32,
        damping: f32,
    ) -> JointHandle {
        self.world.add_joint(Joint::new(
            body,
            BodyHandle::INVALID,
            JointKind::Target {
                local_anchor_a: Vec2::ZERO,
                target: center,
                frequency_hz: if frequency.is_finite() {
                    frequency.max(0.0)
                } else {
                    4.0
                },
                damping_ratio: if damping.is_finite() {
                    damping.max(0.0)
                } else {
                    0.85
                },
                max_force: f32::MAX,
            },
        ))
    }

    /// Detaches one bound visual, restores its prior transform, and removes its
    /// rigid body and home tether. Other bindings keep their handles.
    pub fn detach_visual(&mut self, body: BodyHandle) -> bool {
        let Some(index) = self.body_indices.remove(&body) else {
            return false;
        };
        let removed = self.bound.swap_remove(index);
        self.visual_bodies.remove(&removed.visual_key);
        if let Some(replacement) = self.bound.get(index) {
            self.body_indices.insert(replacement.body, index);
        }
        if let Some(joint) = removed.home_joint {
            self.world.remove_joint(joint);
        }
        self.world.remove_body(removed.body);
        if self
            .drag_joint
            .is_some_and(|joint| self.world.joint(joint).is_none())
        {
            self.drag_joint = None;
        }
        true
    }

    /// Creates/replaces 4 invisible static boundary walls matching `container_bounds` (in pixels)
    /// so physics-driven UI controls bounce cleanly inside their panel or window.
    pub fn set_container_bounds(&mut self, bounds: Rect) {
        if self.container_bounds == Some(bounds)
            && self
                .wall_handles
                .iter()
                .all(|handle| self.world.body(*handle).is_some())
        {
            return;
        }
        self.container_bounds = Some(bounds);
        for h in self.wall_handles.drain(..) {
            self.world.remove_body(h);
        }
        if !usable_rect(bounds)
            || !self.pixels_per_meter.is_finite()
            || self.pixels_per_meter <= 0.0
        {
            return;
        }
        let w = bounds.width as f32 / self.pixels_per_meter;
        let h = bounds.height as f32 / self.pixels_per_meter;
        let ox = bounds.x as f32 / self.pixels_per_meter;
        let oy = bounds.y as f32 / self.pixels_per_meter;
        if ![w, h, ox, oy].into_iter().all(f32::is_finite) {
            return;
        }
        let t = 0.5;
        let mat = PhysicsMaterial::new(0.0, 0.35, 0.5);

        let walls = [
            // Floor
            (
                Vec2::new(ox + w * 0.5, oy + h + t * 0.5),
                Vec2::new(w + 2.0 * t, t),
            ),
            // Ceiling
            (
                Vec2::new(ox + w * 0.5, oy - t * 0.5),
                Vec2::new(w + 2.0 * t, t),
            ),
            // Left wall
            (
                Vec2::new(ox - t * 0.5, oy + h * 0.5),
                Vec2::new(t, h + 2.0 * t),
            ),
            // Right wall
            (
                Vec2::new(ox + w + t * 0.5, oy + h * 0.5),
                Vec2::new(t, h + 2.0 * t),
            ),
        ];
        for (pos, size) in walls {
            let bh = self.world.add_body(
                BodyBuilder::static_body(Shape2D::rect(size.x, size.y))
                    .position(pos)
                    .material(mat),
            );
            self.wall_handles.push(bh);
        }
    }

    /// Binds a single visual, preserving its existing render transform and origin.
    /// A rooted host requires a descendant with arranged bounds or explicit fallback
    /// bounds. Use [`Self::try_attach_visual`] while populating a live collection.
    ///
    /// # Panics
    /// Panics if the visual is disconnected, its transform is singular/non-affine,
    /// or another binding in this host is its ancestor or descendant.
    pub fn attach_visual(
        &mut self,
        visual: &Ref<Visual>,
        fallback_bounds: Option<Rect>,
        options: VisualBodyOptions,
    ) -> BodyHandle {
        self.try_attach_visual(visual, fallback_bounds, options)
            .expect("physics visual requires valid layout, invertible affine coordinates, and a non-overlapping tree selection")
    }

    /// Checked attachment for live/template-driven trees. A surviving binding keeps
    /// its handle, velocity, and configuration. Invalid selections are not mutated.
    pub fn try_attach_visual(
        &mut self,
        visual: &Ref<Visual>,
        fallback_bounds: Option<Rect>,
        options: VisualBodyOptions,
    ) -> Option<BodyHandle> {
        if !self.pixels_per_meter.is_finite() || self.pixels_per_meter <= 0.0 {
            return None;
        }
        let key = visual_key(visual);
        if let Some(existing) = self.visual_bodies.get(&key).copied() {
            if self.body_for_visual(visual).is_some() {
                return Some(existing);
            }
            self.detach_visual(existing);
        }
        if self.bound.iter().any(|item| {
            item.binding.live_visual().is_some_and(|bound| {
                bound.is_visual_ancestor_of(visual) || visual.is_visual_ancestor_of(&bound)
            })
        }) {
            // Independent rigid bodies cannot both own motion in one visual path:
            // the child's rest transform would otherwise include the parent's physics.
            return None;
        }
        let measured = visual.bounds();
        let rect = if usable_rect(measured) {
            measured
        } else if let Some(fallback) = fallback_bounds.filter(|rect| usable_rect(*rect)) {
            fallback
        } else if self.coordinate_root.is_none() {
            Rect::new(0.0, 0.0, 120.0, 48.0)
        } else {
            return None;
        };
        let geometry = LayoutGeometry::new(
            visual,
            rect,
            visual.render_transform().as_ref(),
            visual.render_transform_origin(),
            self.parent_to_root(visual)?,
        )?;
        let shape = geometry.shape(options.circular, self.pixels_per_meter)?;
        let center_m = self.px_to_world(geometry.center_px);
        let body = self.world.add_body(
            BodyBuilder::new(options.body_type, shape)
                .position(center_m)
                .material(options.material)
                .fixed_rotation(options.fixed_rotation)
                .linear_damping(options.linear_damping)
                .angular_damping(options.angular_damping)
                .user_data(options.user_data),
        );
        let home_joint = options
            .home_spring
            .map(|(frequency, damping)| self.add_home_joint(body, center_m, frequency, damping));
        let binding = RenderTransformBinding::new(visual);
        binding.write_matrix(geometry.baseline);
        self.visual_bodies.insert(key, body);
        self.body_indices.insert(body, self.bound.len());
        self.bound.push(BoundVisual {
            binding,
            visual_key: key,
            body,
            home_joint,
            geometry,
            circular: options.circular,
            has_layout: usable_rect(measured),
            initial_parent: visual.visual_parent().map(|parent| parent.downgrade()),
            last_tx: 0.0,
            last_ty: 0.0,
            last_angle: 0.0,
        });
        Some(body)
    }

    /// Binds every direct visual child of `container` into the physics simulation in one call.
    pub fn attach_visual_children(
        &mut self,
        container: &Visual,
        options: VisualBodyOptions,
    ) -> Vec<BodyHandle> {
        let Some(children) = container.visual_children_snapshot() else {
            return Vec::new();
        };
        children
            .iter()
            .filter_map(|child| self.try_attach_visual(child, None, options))
            .collect()
    }

    /// Binds every direct logical child of `container` that is a [`Visual`] into the physics simulation.
    pub fn attach_logical_children(
        &mut self,
        container: &StyledElement,
        options: VisualBodyOptions,
    ) -> Vec<BodyHandle> {
        let Some(children) = container.logical_children_snapshot() else {
            return Vec::new();
        };
        let mut handles = Vec::new();
        for child in children.iter() {
            if let Some(vis) = child.cast::<Visual>() {
                if let Some(handle) = self.try_attach_visual(&vis, None, options) {
                    handles.push(handle);
                }
            }
        }
        handles
    }

    /// Recursively walks the logical tree rooted at `root` and binds every visual matching `predicate`.
    pub fn attach_logical_subtree(
        &mut self,
        root: &StyledElement,
        predicate: &impl Fn(&Ref<StyledElement>) -> bool,
        options: VisualBodyOptions,
    ) -> Vec<BodyHandle> {
        let mut handles = Vec::new();
        let mut stack: Vec<Ref<StyledElement>> = Vec::new();
        if let Some(children) = root.logical_children_snapshot() {
            stack.extend(children.iter().cloned());
        }
        while let Some(elem) = stack.pop() {
            if predicate(&elem) {
                if let Some(vis) = elem.cast::<Visual>() {
                    if let Some(handle) = self.try_attach_visual(&vis, None, options) {
                        handles.push(handle);
                    }
                    continue;
                }
            }
            if let Some(children) = elem.logical_children_snapshot() {
                stack.extend(children.iter().cloned());
            }
        }
        handles
    }

    /// Reconciles this host's complete bound selection with `visuals`, retaining
    /// the bodies of surviving controls. Use a separate host for independent
    /// selections. Options apply only to newly added controls.
    pub fn sync_visuals(
        &mut self,
        visuals: impl IntoIterator<Item = Ref<Visual>>,
        options: VisualBodyOptions,
    ) -> VisualTreeSyncStats {
        let selected: Vec<_> = visuals.into_iter().collect();
        let selected_keys: HashSet<_> = selected.iter().map(|visual| visual_key(visual)).collect();
        let (pruned, _) = self.synchronize_bindings();
        let mut stats = VisualTreeSyncStats {
            removed: pruned,
            ..VisualTreeSyncStats::default()
        };
        let mut index = 0;
        while index < self.bound.len() {
            if !selected_keys.contains(&self.bound[index].visual_key)
                || self.bound[index].binding.live_visual().is_none()
                || self.world.body(self.bound[index].body).is_none()
            {
                self.detach_visual(self.bound[index].body);
                stats.removed += 1;
            } else {
                index += 1;
            }
        }
        let mut seen = HashSet::with_capacity(selected_keys.len());
        for visual in selected {
            if !seen.insert(visual_key(&visual)) {
                continue;
            }
            let existed = self.body_for_visual(&visual).is_some();
            if self.try_attach_visual(&visual, None, options).is_some() {
                if existed {
                    stats.retained += 1;
                } else {
                    stats.added += 1;
                }
            } else {
                stats.skipped += 1;
            }
        }
        self.write_transforms();
        stats
    }

    /// Reconciles all direct visual children, releasing removed controls even
    /// when view models, an undo stack, or a recycling pool still retain them.
    pub fn sync_visual_children(
        &mut self,
        container: &Visual,
        options: VisualBodyOptions,
    ) -> VisualTreeSyncStats {
        let children = container.visual_children_snapshot();
        self.sync_visuals(children.as_deref().into_iter().flatten().cloned(), options)
    }

    /// Reconciles direct logical children which are visuals.
    pub fn sync_logical_children(
        &mut self,
        container: &StyledElement,
        options: VisualBodyOptions,
    ) -> VisualTreeSyncStats {
        let children = container.logical_children_snapshot();
        self.sync_visuals(
            children
                .as_deref()
                .into_iter()
                .flatten()
                .filter_map(|child| child.cast::<Visual>()),
            options,
        )
    }

    /// Reconciles the first matching visual along each logical path below `root`.
    /// Matched visual subtrees are not descended into, preventing multiple rigid
    /// transforms in one visual path. A matching nonvisual logical element does
    /// not hide its visual descendants.
    pub fn sync_logical_subtree(
        &mut self,
        root: &StyledElement,
        predicate: &impl Fn(&Ref<StyledElement>) -> bool,
        options: VisualBodyOptions,
    ) -> VisualTreeSyncStats {
        let mut selected = Vec::new();
        let mut stack = Vec::new();
        if let Some(children) = root.logical_children_snapshot() {
            stack.extend(children.iter().rev().cloned());
        }
        while let Some(element) = stack.pop() {
            if predicate(&element) {
                if let Some(visual) = element.cast::<Visual>() {
                    selected.push(visual);
                    continue;
                }
            }
            if let Some(children) = element.logical_children_snapshot() {
                stack.extend(children.iter().rev().cloned());
            }
        }
        self.sync_visuals(selected, options)
    }

    /// Enables home tethers without adding invisible collider bodies or sensor
    /// contacts. Existing tethers are reconfigured without changing their handles.
    pub fn enable_home_springs(&mut self, frequency_hz: f32, damping_ratio: f32) {
        for index in 0..self.bound.len() {
            let item = &self.bound[index];
            if let Some(joint) = item
                .home_joint
                .and_then(|handle| self.world.joint_mut(handle))
            {
                if let JointKind::Target {
                    frequency_hz: frequency,
                    damping_ratio: damping,
                    ..
                } = &mut joint.kind
                {
                    *frequency = if frequency_hz.is_finite() {
                        frequency_hz.max(0.0)
                    } else {
                        4.0
                    };
                    *damping = if damping_ratio.is_finite() {
                        damping_ratio.max(0.0)
                    } else {
                        0.85
                    };
                }
            } else {
                let joint = self.add_home_joint(
                    item.body,
                    item.geometry.center_px / self.pixels_per_meter,
                    frequency_hz,
                    damping_ratio,
                );
                self.bound[index].home_joint = Some(joint);
            }
            if let Some(body) = self.world.body_mut(self.bound[index].body) {
                body.wake_up();
            }
        }
    }

    /// Removes home tethers so controls move freely under gravity and collisions.
    pub fn disable_home_springs(&mut self) {
        for item in &mut self.bound {
            if let Some(joint) = item.home_joint.take() {
                self.world.remove_joint(joint);
            }
            if let Some(body) = self.world.body_mut(item.body) {
                body.wake_up();
            }
        }
    }

    /// Applies an explosion shockwave at `center_px` with `radius_px` and `strength` (m/s impulse).
    pub fn apply_explosion_px(&mut self, center_px: Vec2, radius_px: f32, strength: f32) {
        let c = self.px_to_world(center_px);
        let r = radius_px / self.pixels_per_meter;
        self.world.apply_explosion(c, r, strength);
    }

    /// Picks a bound visual at `pointer_px` and starts dragging it with a damped [`Joint::target`].
    pub fn begin_pointer_drag_px(&mut self, pointer_px: Vec2) -> Option<BodyHandle> {
        self.end_pointer_drag();
        self.synchronize_bindings();
        if !pointer_px.x.is_finite() || !pointer_px.y.is_finite() {
            return None;
        }
        let pt = self.px_to_world(pointer_px);
        // Pick only controls owned by this host. World query traversal order is
        // unrelated to the UI's stacking order and may include user bodies.
        let mut selected: Option<(BodyHandle, Ref<Visual>)> = None;
        for item in &self.bound {
            let Some(visual) = item.binding.live_visual() else {
                continue;
            };
            let Some(body) = self.world.body(item.body) else {
                continue;
            };
            if body.is_dynamic()
                && !body.is_sensor
                && visual.is_effectively_visible()
                && body.shape.contains_point(body.transform(), pt)
                && selected
                    .as_ref()
                    .is_none_or(|(_, current)| visual_above(&visual, current))
            {
                selected = Some((item.body, visual));
            }
        }
        let handle = selected?.0;
        self.start_body_drag(handle, pointer_px).then_some(handle)
    }

    /// Starts a drag for the control already selected by FerroUI routed input.
    /// This avoids a second spatial pick when a child presentation spring moves
    /// its hit-tested drag handle outside the rigid wrapper's collider. Pointer
    /// coordinates use this host's root (or the shared parent for an unrooted host).
    /// Returns false for stale, detached, hidden, unbound, or nondynamic bodies.
    pub fn begin_body_drag_px(&mut self, body: BodyHandle, pointer_px: Vec2) -> bool {
        self.end_pointer_drag();
        self.synchronize_bindings();
        self.start_body_drag(body, pointer_px)
    }

    fn start_body_drag(&mut self, handle: BodyHandle, pointer_px: Vec2) -> bool {
        let point = self.px_to_world(pointer_px);
        if !point.x.is_finite() || !point.y.is_finite() {
            return false;
        }
        let Some(visual) = self.visual_for_body(handle) else {
            return false;
        };
        let Some(body) = self.world.body(handle) else {
            return false;
        };
        if !body.is_dynamic() || body.is_sensor || !visual.is_effectively_visible() {
            return false;
        }
        let local = body.transform().inv_transform_point(point);
        self.drag_joint = Some(self.world.add_joint(Joint::target(
            handle,
            local,
            point,
            (420.0 * body.mass).min(f32::MAX),
        )));
        true
    }

    pub fn update_pointer_drag_px(&mut self, pointer_px: Vec2) {
        if !pointer_px.x.is_finite() || !pointer_px.y.is_finite() {
            return;
        }
        if let Some(jh) = self.drag_joint {
            self.world
                .set_target_joint_position(jh, self.px_to_world(pointer_px));
        }
    }

    pub fn end_pointer_drag(&mut self) {
        if let Some(jh) = self.drag_joint.take() {
            self.world.remove_joint(jh);
        }
    }

    /// Resets every bound visual to its current layout home and previous application transform.
    pub fn reset_all_to_rest(&mut self) {
        self.end_pointer_drag();
        self.refresh_rest_layout();
        for item in &mut self.bound {
            let rest_m = item.geometry.center_px / self.pixels_per_meter;
            if let Some(body) = self.world.body_mut(item.body) {
                body.set_position(rest_m);
                body.set_angle(0.0);
                body.linear_velocity = Vec2::ZERO;
                body.angular_velocity = 0.0;
                body.force = Vec2::ZERO;
                body.torque = 0.0;
            }
            item.binding.write_matrix(item.geometry.baseline);
            item.last_tx = 0.0;
            item.last_ty = 0.0;
            item.last_angle = 0.0;
        }
    }

    /// Synchronizes changed layout and ancestor transforms, preserving each
    /// body's displacement and velocity relative to its new home slot. Unchanged
    /// geometry does not recompute mass or wake sleeping bodies. This also runs
    /// before every [`Self::step_and_sync`], including a zero-time paused frame.
    pub fn refresh_rest_layout(&mut self) {
        self.synchronize_bindings();
        self.write_transforms();
    }

    fn synchronize_bindings(&mut self) -> (usize, usize) {
        self.parent_transforms.clear();
        let mut pruned = 0;
        let mut updated = 0;
        let mut index = 0;
        while index < self.bound.len() {
            let item = &self.bound[index];
            let visual = item.binding.live_visual();
            let geometry = visual.as_ref().and_then(|visual| {
                self.world.body(item.body)?;
                let parent = visual.visual_parent();
                if self.coordinate_root.is_none()
                    && item.initial_parent.as_ref().is_some_and(|old| {
                        parent.as_ref().is_none_or(|parent| !old.points_to(parent))
                    })
                {
                    // Parent-local hosts have no common frame in which to move
                    // a reparented body. A root-based host supports reparenting.
                    return None;
                }
                let rect = visual.bounds();
                let rect = if usable_rect(rect) {
                    rect
                } else if !item.has_layout {
                    item.geometry.rect
                } else {
                    return None;
                };
                let parent_key = parent.as_ref().map_or(0, |parent| visual_key(parent));
                let parent_to_root = if let Some(cached) = self.parent_transforms.get(&parent_key) {
                    *cached
                } else {
                    let matrix = if bound_ancestor(
                        parent.clone(),
                        &self.visual_bodies,
                        &self.body_indices,
                        &self.bound,
                        &self.world,
                    ) {
                        None
                    } else {
                        coordinate_matrix(self.coordinate_root.as_ref(), visual)
                    };
                    self.parent_transforms.insert(parent_key, matrix);
                    matrix
                }?;
                item.geometry.refresh(
                    visual,
                    rect,
                    item.binding.previous.as_ref(),
                    item.binding.previous_origin,
                    parent_to_root,
                )
            });
            let Some(geometry) = geometry else {
                self.detach_visual(self.bound[index].body);
                pruned += 1;
                continue;
            };
            let item = &mut self.bound[index];
            let visual = visual.expect("geometry requires a live visual");
            item.has_layout |= usable_rect(visual.bounds());
            if item.initial_parent.is_none() {
                item.initial_parent = visual.visual_parent().map(|parent| parent.downgrade());
            }
            if geometry != item.geometry {
                let shape_changed = geometry.rect.width != item.geometry.rect.width
                    || geometry.rect.height != item.geometry.rect.height
                    || geometry.shape_linear != item.geometry.shape_linear;
                let shape = if shape_changed {
                    geometry.shape(item.circular, self.pixels_per_meter)
                } else {
                    None
                };
                if shape_changed && shape.is_none() {
                    self.detach_visual(self.bound[index].body);
                    pruned += 1;
                    continue;
                }
                let delta = (geometry.center_px - item.geometry.center_px) / self.pixels_per_meter;
                if shape.is_some() || delta != Vec2::ZERO {
                    if let Some(body) = self.world.body_mut(item.body) {
                        if let Some(shape) = shape {
                            body.shape = shape;
                            body.recompute_mass_properties();
                            body.aabb = body.shape.compute_aabb(body.transform());
                            body.wake_up();
                        }
                        if delta != Vec2::ZERO {
                            body.set_position(body.position + delta);
                        }
                    }
                }
                if delta != Vec2::ZERO {
                    // This owned target keeps its endpoint. The moved body was
                    // woken above; general joint_mut queues an endpoint-change
                    // wake on the next step, which would undo a subsequent
                    // explicit sleep/reset performed while the host is paused.
                    if let Some(joint) = item
                        .home_joint
                        .and_then(|handle| self.world.joint_mut_untracked(handle))
                    {
                        if let JointKind::Target { target, .. } = &mut joint.kind {
                            *target = geometry.center_px / self.pixels_per_meter;
                        }
                    }
                }
                item.geometry = geometry;
                // Parent axes/origin may have changed while the world offset
                // stayed the same, requiring a new local render matrix.
                item.last_tx = f32::NAN;
                updated += 1;
            }
            if item
                .home_joint
                .is_some_and(|joint| self.world.joint(joint).is_none())
            {
                item.home_joint = None;
            }
            index += 1;
        }
        if self
            .drag_joint
            .is_some_and(|joint| self.world.joint(joint).is_none())
        {
            self.drag_joint = None;
        }
        (pruned, updated)
    }

    fn write_transforms(&mut self) -> usize {
        let mut written = 0;
        for item in &mut self.bound {
            let Some(body) = self.world.body(item.body) else {
                continue;
            };
            let offset = body.position * self.pixels_per_meter - item.geometry.center_px;
            let angle = body.angle;
            if !item.last_tx.is_finite()
                || (offset.x - item.last_tx).abs() > 0.05
                || (offset.y - item.last_ty).abs() > 0.05
                || (angle - item.last_angle).abs() > 0.0005
                || (body.is_sleeping
                    && (offset.x != item.last_tx
                        || offset.y != item.last_ty
                        || angle != item.last_angle))
            {
                if item
                    .binding
                    .write_matrix(item.geometry.render_matrix(offset, angle))
                {
                    written += 1;
                }
                item.last_tx = offset.x;
                item.last_ty = offset.y;
                item.last_angle = angle;
            }
        }
        written
    }

    /// Advances physics and synchronizes real controls without invalidating
    /// layout. Detached/stale bindings are released before they can participate
    /// in contacts. A zero/invalid dt still synchronizes layout and lifecycle.
    pub fn step_and_sync(&mut self, dt: f32) -> VisualSyncStats {
        let t_sync = Instant::now();
        let (pruned_visuals, layout_updates) = self.synchronize_bindings();
        let before_step = t_sync.elapsed();
        let step = if dt.is_finite() && dt > 0.0 {
            // Apply angular home damping before integration, never mutate a
            // sleeping body's velocity without waking its island.
            for item in &self.bound {
                if item.home_joint.is_some()
                    && self.world.body(item.body).is_some_and(|body| {
                        !body.is_sleeping
                            && !body.fixed_rotation
                            && (body.angle.abs() > 1e-3 || body.angular_velocity.abs() > 1e-3)
                    })
                {
                    if let Some(body) = self.world.body_mut_untracked(item.body) {
                        body.angular_velocity +=
                            (-body.angle * 18.0 - body.angular_velocity * 4.0) * dt.min(1.0 / 30.0);
                    }
                }
            }
            self.world.step(dt)
        } else {
            StepStats::default()
        };
        let t_write = Instant::now();
        let transforms_written = self.write_transforms();
        self.last_sync = VisualSyncStats {
            step,
            bound_visuals: self.bound.len(),
            transforms_written,
            sync_us: (before_step + t_write.elapsed()).as_micros() as u64,
            pruned_visuals,
            layout_updates,
        };
        self.last_sync
    }
}

/// Handle to a visual driven by [`VisualSpringDriver`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct SpringVisualId(pub usize);

#[derive(Clone, Copy, PartialEq)]
struct HoverLayoutInputs {
    bounds: Rect,
    previous: Matrix,
    manipulation: Matrix,
}

struct MagneticHoverCache {
    inputs: HoverLayoutInputs,
    center_px: Vec2,
    pointer_px: Option<Vec2>,
}

struct DrivenSpringVisual {
    id: SpringVisualId,
    binding: RenderTransformBinding,
    offset: Spring2D,
    scale: Spring1D,
    rotation: Spring1D,
    magnetic_radius_px: f32,
    magnetic_pull_px: f32,
    magnetic_tilt_rad: f32,
    magnetic_cache: Option<MagneticHoverCache>,
    settled: bool,
    baseline_bounds: Rect,
    baseline_transform: Matrix,
}

/// Analytical spring & micro-interaction driver for **any** FerroUI [`Visual`] (magnetic hover,
/// button press pop, error shake, smooth reflow, entry springs) with zero layout invalidation.
pub struct VisualSpringDriver {
    entries: Vec<DrivenSpringVisual>,
    indices: HashMap<SpringVisualId, usize>,
    next_id: usize,
}

impl Default for VisualSpringDriver {
    fn default() -> Self {
        Self::new()
    }
}

impl VisualSpringDriver {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            indices: HashMap::new(),
            next_id: 0,
        }
    }

    /// Number of live slots; removed IDs do not leave per-frame tombstones.
    pub fn bound_count(&self) -> usize {
        self.entries.len()
    }

    pub fn active_count(&self) -> usize {
        self.entries.iter().filter(|entry| !entry.settled).count()
    }

    fn entry_mut(&mut self, id: SpringVisualId) -> Option<&mut DrivenSpringVisual> {
        self.entries.get_mut(*self.indices.get(&id)?)
    }

    fn prune(&mut self) {
        let mut index = 0;
        while index < self.entries.len() {
            if self.entries[index].binding.live_visual().is_none() {
                self.detach(self.entries[index].id);
            } else {
                index += 1;
            }
        }
    }

    /// Detaches a spring binding and restores the visual's previous transform.
    /// IDs are never recycled, so a stale ID cannot affect a newly attached visual.
    pub fn detach(&mut self, id: SpringVisualId) -> bool {
        let Some(index) = self.indices.remove(&id) else {
            return false;
        };
        self.entries.swap_remove(index);
        if let Some(replacement) = self.entries.get(index) {
            self.indices.insert(replacement.id, index);
        }
        true
    }

    /// Attaches analytical `(offset, scale, rotation)` springs to `visual`.
    pub fn attach(&mut self, visual: &Ref<Visual>, config: SpringConfig) -> SpringVisualId {
        self.prune();
        if let Some(existing) = self
            .entries
            .iter()
            .find(|entry| entry.binding.visual.points_to(visual))
        {
            return existing.id;
        }
        let binding = RenderTransformBinding::new(visual);
        let baseline_transform = binding
            .previous
            .as_ref()
            .map_or(Matrix::IDENTITY, |transform| transform.value());
        let id = SpringVisualId(self.next_id);
        self.next_id = self
            .next_id
            .checked_add(1)
            .expect("spring visual ID space exhausted");
        self.indices.insert(id, self.entries.len());
        self.entries.push(DrivenSpringVisual {
            id,
            binding,
            offset: Spring2D::new(Vec2::ZERO, config),
            scale: Spring1D::new(1.0, config),
            rotation: Spring1D::new(0.0, config),
            magnetic_radius_px: 0.0,
            magnetic_pull_px: 0.0,
            magnetic_tilt_rad: 0.0,
            magnetic_cache: None,
            settled: true,
            baseline_bounds: visual.bounds(),
            baseline_transform,
        });
        id
    }

    /// Changes a presentation offset without moving or invalidating the layout
    /// slot. Useful for notification stacking, docking previews, and reflow.
    pub fn set_offset_target(&mut self, id: SpringVisualId, offset_px: Vec2) {
        if !offset_px.x.is_finite() || !offset_px.y.is_finite() {
            return;
        }
        if let Some(entry) = self.entry_mut(id) {
            if entry.offset.target() != offset_px {
                entry.offset.set_target(offset_px);
                entry.settled = false;
                if let Some(cache) = &mut entry.magnetic_cache {
                    cache.pointer_px = None;
                }
            }
        }
    }

    /// Enables macOS/visionOS-style magnetic hover pull & subtle rotation when the pointer nears the visual.
    pub fn configure_magnetic_hover(
        &mut self,
        id: SpringVisualId,
        radius_px: f32,
        max_pull_px: f32,
        max_tilt_rad: f32,
    ) {
        if ![radius_px, max_pull_px, max_tilt_rad]
            .into_iter()
            .all(f32::is_finite)
        {
            return;
        }
        if let Some(e) = self.entry_mut(id) {
            if (
                e.magnetic_radius_px,
                e.magnetic_pull_px,
                e.magnetic_tilt_rad,
            ) == (radius_px.max(0.0), max_pull_px, max_tilt_rad)
            {
                return;
            }
            e.magnetic_radius_px = radius_px.max(0.0);
            e.magnetic_pull_px = max_pull_px;
            e.magnetic_tilt_rad = max_tilt_rad;
            if let Some(cache) = &mut e.magnetic_cache {
                cache.pointer_px = None;
            }
            if e.magnetic_radius_px == 0.0
                && (e.offset.target() != Vec2::ZERO
                    || e.scale.target != 1.0
                    || e.rotation.target != 0.0)
            {
                e.offset.set_target(Vec2::ZERO);
                e.scale.set_target(1.0);
                e.rotation.set_target(0.0);
                e.settled = false;
            }
        }
    }

    /// Updates all magnetic-hover visuals given a pointer position in their shared parent coordinate space.
    pub fn update_pointer_in_parent(&mut self, pointer_px: Vec2) {
        if !pointer_px.x.is_finite() || !pointer_px.y.is_finite() {
            return;
        }
        for e in self.entries.iter_mut() {
            if e.magnetic_radius_px <= 0.0 {
                continue;
            }
            let Some(vis) = e.binding.live_visual() else {
                continue;
            };
            let inputs = HoverLayoutInputs {
                bounds: vis.bounds(),
                previous: e
                    .binding
                    .previous
                    .as_ref()
                    .map_or(Matrix::IDENTITY, |transform| transform.value()),
                manipulation: vis.manipulation_transform().unwrap_or(Matrix::IDENTITY),
            };
            let center = if let Some(cache) = e
                .magnetic_cache
                .as_ref()
                .filter(|cache| cache.inputs == inputs)
            {
                if cache.pointer_px == Some(pointer_px) {
                    continue;
                }
                cache.center_px
            } else {
                let Some(center) = geometry::center_in_parent(
                    inputs.bounds,
                    inputs.previous,
                    e.binding.previous_origin,
                    inputs.manipulation,
                ) else {
                    e.magnetic_cache = None;
                    continue;
                };
                e.magnetic_cache = Some(MagneticHoverCache {
                    inputs,
                    center_px: center,
                    pointer_px: None,
                });
                center
            };
            if let Some(cache) = &mut e.magnetic_cache {
                cache.pointer_px = Some(pointer_px);
            }
            let delta = pointer_px - center;
            let dist = delta.length();
            let (pull, scale, rotation) = if dist < e.magnetic_radius_px {
                let factor = (1.0 - dist / e.magnetic_radius_px).powf(1.3);
                let pull = if dist > 1e-3 {
                    (delta / dist) * (e.magnetic_pull_px * factor)
                } else {
                    Vec2::ZERO
                };
                (
                    pull,
                    1.0 + 0.065 * factor,
                    (delta.x / e.magnetic_radius_px) * e.magnetic_tilt_rad * factor,
                )
            } else {
                (Vec2::ZERO, 1.0, 0.0)
            };
            if e.offset.target() != pull || e.scale.target != scale || e.rotation.target != rotation
            {
                e.offset.set_target(pull);
                e.scale.set_target(scale);
                e.rotation.set_target(rotation);
                e.settled = false;
            }
        }
    }

    /// Fires a tactile spring pop/click impulse (instant scale kick + quick bounce back).
    pub fn impulse_pop(&mut self, id: SpringVisualId, scale_velocity: f32) {
        if !scale_velocity.is_finite() {
            return;
        }
        if let Some(e) = self.entry_mut(id) {
            e.scale.impulse(scale_velocity);
            e.settled = false;
        }
    }

    /// Fires a classic macOS/iOS damped horizontal error-shake impulse on a visual (e.g., invalid form).
    pub fn impulse_shake(&mut self, id: SpringVisualId, horizontal_velocity_px: f32) {
        if !horizontal_velocity_px.is_finite() {
            return;
        }
        if let Some(e) = self.entry_mut(id) {
            e.offset.x.impulse(horizontal_velocity_px);
            e.rotation.impulse(horizontal_velocity_px * 0.0008);
            e.settled = false;
        }
    }

    /// Sets an initial entrance offset so the visual springs cleanly into its resting layout position.
    pub fn trigger_entrance(
        &mut self,
        id: SpringVisualId,
        start_offset_px: Vec2,
        start_scale: f32,
    ) {
        if ![start_offset_px.x, start_offset_px.y, start_scale]
            .into_iter()
            .all(f32::is_finite)
        {
            return;
        }
        if let Some(e) = self.entry_mut(id) {
            if let Some(cache) = &mut e.magnetic_cache {
                cache.pointer_px = None;
            }
            e.offset.x.value = start_offset_px.x;
            e.offset.y.value = start_offset_px.y;
            e.offset.set_velocity(Vec2::ZERO);
            e.offset.set_target(Vec2::ZERO);
            e.scale.value = start_scale.max(0.05);
            e.scale.velocity = 0.0;
            e.scale.set_target(1.0);
            e.settled = false;
            if let Some(visual) = e.binding.live_visual() {
                e.binding.write_spring_matrix(
                    &visual,
                    start_offset_px,
                    e.scale.value,
                    e.rotation.value,
                );
            }
        }
    }

    /// Updates spring config across all driven visuals.
    pub fn set_all_configs(&mut self, config: SpringConfig) {
        for e in self.entries.iter_mut() {
            e.offset.set_config(config);
            e.scale.config = config;
            e.rotation.config = config;
        }
    }

    /// Advances unsettled springs and restores expired bindings even on paused
    /// frames. Returns the number of active visuals processed this frame.
    pub fn step(&mut self, dt: f32) -> usize {
        let mut active = 0;
        let mut index = 0;
        while index < self.entries.len() {
            let Some(visual) = self.entries[index].binding.live_visual() else {
                self.detach(self.entries[index].id);
                continue;
            };
            let entry = &mut self.entries[index];
            let was_active = !entry.settled;
            if !entry.settled && dt.is_finite() && dt > 0.0 {
                entry.offset.step(dt);
                entry.scale.step(dt);
                entry.rotation.step(dt);
                active += 1;
                entry.settled = entry.offset.is_settled()
                    && entry.scale.is_settled()
                    && entry.rotation.is_settled();
            }
            // An absent original transform is identity for every layout size:
            // a settled entry needs only its lifetime/ownership check. Mutable
            // original transforms remain observed on every frame.
            let baseline_inputs = entry
                .binding
                .previous
                .as_ref()
                .map(|transform| (visual.bounds(), transform.value()));
            if was_active
                || baseline_inputs.is_some_and(|(bounds, previous)| {
                    entry.baseline_bounds != bounds || entry.baseline_transform != previous
                })
            {
                entry.binding.write_spring_matrix(
                    &visual,
                    entry.offset.value(),
                    entry.scale.value.max(0.05),
                    entry.rotation.value,
                );
                if let Some((bounds, previous)) = baseline_inputs {
                    entry.baseline_bounds = bounds;
                    entry.baseline_transform = previous;
                }
            }
            index += 1;
        }
        active
    }
}

/// Interactive drag-and-throw controller for a live FerroUI [`Visual`] with velocity-coupled tilt
/// and magnetic slot snapping.
pub struct DraggableVisual {
    binding: Option<RenderTransformBinding>,
    pub card: DraggableCard,
    pub snap: MagneticSnap,
    tracker: GestureTracker,
    drag_start_pointer: Vec2,
    drag_start_offset: Vec2,
    time_secs: f64,
}

impl DraggableVisual {
    pub fn attach(visual: &Ref<Visual>, config: SpringConfig, snap_offsets_px: Vec<Vec2>) -> Self {
        let binding = RenderTransformBinding::new(visual);
        let mut card = DraggableCard::new(Vec2::ZERO, config);
        card.tilt_sensitivity = 0.00035;
        Self {
            binding: Some(binding),
            card,
            snap: MagneticSnap::new(snap_offsets_px),
            tracker: GestureTracker::default(),
            drag_start_pointer: Vec2::ZERO,
            drag_start_offset: Vec2::ZERO,
            time_secs: 0.0,
        }
    }

    pub fn begin_drag(&mut self, pointer_px: Vec2) {
        if !pointer_px.x.is_finite()
            || !pointer_px.y.is_finite()
            || self
                .binding
                .as_ref()
                .and_then(RenderTransformBinding::live_visual)
                .is_none()
        {
            return;
        }
        self.drag_start_pointer = pointer_px;
        self.drag_start_offset = self.card.position.value();
        self.tracker.clear();
        self.tracker.push(self.time_secs, pointer_px);
        self.card.begin_drag(self.drag_start_offset);
    }

    pub fn drag_to(&mut self, pointer_px: Vec2, dt: f32) {
        if !self.card.is_dragging
            || !dt.is_finite()
            || dt <= 0.0
            || !pointer_px.x.is_finite()
            || !pointer_px.y.is_finite()
        {
            return;
        }
        // Timestamp pointer samples by event elapsed time, independently of the
        // render timer; multiple input events can arrive within one frame.
        self.time_secs += dt as f64;
        self.tracker.push(self.time_secs, pointer_px);
        let target = self.drag_start_offset + (pointer_px - self.drag_start_pointer);
        self.card.drag_to(target, dt);
    }

    pub fn end_drag(&mut self) {
        if !self.card.is_dragging {
            return;
        }
        let vel = self.tracker.velocity();
        let pos = self.card.position.value();
        let target = self
            .snap
            .choose_anchor(pos, vel)
            .map_or(Vec2::ZERO, |(_, a)| a);
        self.card.end_drag(vel, target);
    }

    /// Cancels pointer capture without interpreting cancellation as a throw.
    /// The control springs back to the offset at which this gesture started.
    pub fn cancel_drag(&mut self) {
        if self.card.is_dragging {
            self.tracker.clear();
            self.card.end_drag(Vec2::ZERO, self.drag_start_offset);
        }
    }

    /// Releases the visual transform immediately. The card remains available
    /// for model inspection, but further steps cannot write to the control.
    pub fn detach(&mut self) -> bool {
        self.cancel_drag();
        self.binding.take().is_some()
    }

    pub fn is_attached(&self) -> bool {
        self.binding
            .as_ref()
            .and_then(RenderTransformBinding::live_visual)
            .is_some()
    }

    pub fn step(&mut self, dt: f32) {
        let Some(visual) = self
            .binding
            .as_ref()
            .and_then(RenderTransformBinding::live_visual)
        else {
            self.detach();
            return;
        };
        if !dt.is_finite() || dt <= 0.0 {
            return;
        }
        self.card.step(dt);
        if let Some(binding) = &self.binding {
            binding.write_spring_matrix(
                &visual,
                self.card.position.value(),
                self.card.scale.value.max(0.05),
                self.card.tilt_radians.value,
            );
        }
    }
}

/// Starts a 60Hz FerroUI [`DispatcherTimer`] driving both a [`VisualPhysicsHost`] and [`VisualSpringDriver`].
pub fn start_ui_physics_timer(
    host: Rc<RefCell<VisualPhysicsHost>>,
    springs: Rc<RefCell<VisualSpringDriver>>,
    on_tick: impl Fn(VisualSyncStats, usize) + 'static,
) -> Rc<DispatcherTimer> {
    let timer = DispatcherTimer::new();
    timer.set_interval(Duration::from_secs_f64(1.0 / 60.0));
    let last = std::cell::Cell::new(Instant::now());
    let _ = timer
        .tick(move |_| {
            let now = Instant::now();
            let dt = now
                .duration_since(last.replace(now))
                .as_secs_f32()
                .clamp(0.001, 0.033);
            let sync_stats = host.borrow_mut().step_and_sync(dt);
            let active_springs = springs.borrow_mut().step(dt);
            on_tick(sync_stats, active_springs);
        })
        .detach();
    timer.start();
    timer
}
