//! Virtualized FerroUI visual host and per-bucket control recycling pool.
//!
//! Only items inside the expanded viewport that reach [`LodLevel::Full`] (or are pinned)
//! materialize real FerroUI [`Control`] visuals. When an item pans offscreen or zooms down
//! to a ProGPU proxy LOD, its visual is detached from the camera-transformed [`Canvas`] host
//! and recycled into a bounded per-bucket pool so subsequent mounts allocate zero controls.

use crate::geometry::{SpatialId, WorldRect};
use crate::lod::LodLevel;
use crate::spatial_index::{VirtualizationPlan, VisibleSpatialEntry};
use ferroui_base::Ref;
use ferroui_controls::{Canvas, Control};
use rustc_hash::{FxHashMap, FxHashSet};

/// Factory and lifecycle adapter for mounting and recycling native FerroUI controls on a
/// [`crate::SpatialCanvas`].
pub trait ISpatialVisualFactory {
    /// Creates a new FerroUI [`Control`] for `id` at `lod`. Returning `None` skips visual
    /// mounting for this item (leaving it to GPU proxy or custom world rendering).
    fn create_visual(&self, id: SpatialId, lod: LodLevel) -> Option<Ref<Control>>;

    /// Binds (or re-binds after recycling from the pool) `control` to represent `id` at `lod`.
    fn bind_visual(&self, _id: SpatialId, _lod: LodLevel, _control: &Ref<Control>) {}

    /// Called right before `control` is detached and returned to the recycle pool.
    fn unbind_visual(&self, _id: SpatialId, _control: &Ref<Control>) {}
}

/// Closure-based adapter implementing [`ISpatialVisualFactory`] for simple use cases.
pub struct FnSpatialVisualFactory<F> {
    factory: F,
}

impl<F> FnSpatialVisualFactory<F>
where
    F: Fn(SpatialId, LodLevel) -> Option<Ref<Control>>,
{
    pub fn new(factory: F) -> Self {
        Self { factory }
    }
}

impl<F> ISpatialVisualFactory for FnSpatialVisualFactory<F>
where
    F: Fn(SpatialId, LodLevel) -> Option<Ref<Control>>,
{
    fn create_visual(&self, id: SpatialId, lod: LodLevel) -> Option<Ref<Control>> {
        (self.factory)(id, lod)
    }
}

struct MountedVisual {
    control: Ref<Control>,
    bucket: u64,
    lod: LodLevel,
    positioned_bounds: WorldRect,
}

/// Summary of visual pool activity for a single reconciliation pass.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VisualPoolReconcileStats {
    pub mounted_total: usize,
    pub recycled_pool_total: usize,
    pub created_this_frame: usize,
    pub reused_this_frame: usize,
    pub detached_this_frame: usize,
}

/// Virtualized visual pool managing real FerroUI [`Control`] instances inside a camera-transformed
/// [`Canvas`] host.
pub struct SpatialVisualPool {
    mounted: FxHashMap<SpatialId, MountedVisual>,
    mounted_ids: FxHashSet<SpatialId>,
    recycled: FxHashMap<u64, Vec<Ref<Control>>>,
    max_per_bucket: usize,
    recycle_enabled: bool,
}

impl Default for SpatialVisualPool {
    fn default() -> Self {
        Self::new(64)
    }
}

impl SpatialVisualPool {
    pub fn new(max_per_bucket: usize) -> Self {
        Self {
            mounted: FxHashMap::default(),
            mounted_ids: FxHashSet::default(),
            recycled: FxHashMap::default(),
            max_per_bucket,
            recycle_enabled: true,
        }
    }

    /// Enables or disables recycling detached controls into per-bucket pools.
    pub fn set_recycle_enabled(&mut self, enabled: bool) {
        self.recycle_enabled = enabled;
        if !enabled {
            self.recycled.clear();
        }
    }

    #[inline]
    pub fn mounted_ids(&self) -> &FxHashSet<SpatialId> {
        &self.mounted_ids
    }

    #[inline]
    pub fn mounted_count(&self) -> usize {
        self.mounted.len()
    }

    #[inline]
    pub fn recycled_count(&self) -> usize {
        self.recycled.values().map(Vec::len).sum()
    }

    #[inline]
    pub fn visual_of(&self, id: SpatialId) -> Option<Ref<Control>> {
        self.mounted.get(&id).map(|m| m.control.clone())
    }

    /// Detaches and drops all mounted and recycled visuals from `host`.
    pub fn clear(&mut self, host: &Canvas, factory: Option<&dyn ISpatialVisualFactory>) {
        for (id, mounted) in self.mounted.drain() {
            if let Some(f) = factory {
                f.unbind_visual(id, &mounted.control);
            }
            host.children().remove(&mounted.control);
        }
        self.mounted_ids.clear();
        self.recycled.clear();
    }

    /// Reconciles mounted FerroUI controls against `plan`:
    /// - Detaches visuals no longer in `plan.mounted_entries` into their recycle bucket.
    /// - Mounts newly visible `LodLevel::Full` items by popping from their bucket or invoking `factory`.
    /// - Updates `Canvas.Left` / `Canvas.Top` / `Width` / `Height` only when bounds actually changed
    ///   so unchanged visuals keep their retained ProGPU drawing fragments.
    pub fn reconcile(
        &mut self,
        host: &Canvas,
        plan: &VirtualizationPlan,
        factory: Option<&dyn ISpatialVisualFactory>,
    ) -> VisualPoolReconcileStats {
        let mut stats = VisualPoolReconcileStats::default();
        let Some(factory) = factory else {
            if !self.mounted.is_empty() {
                stats.detached_this_frame = self.mounted.len();
                self.clear(host, None);
            }
            return stats;
        };

        let mut desired: FxHashMap<SpatialId, VisibleSpatialEntry> =
            FxHashMap::with_capacity_and_hasher(plan.mounted_entries.len(), Default::default());
        for &entry in &plan.mounted_entries {
            desired.insert(entry.id, entry);
        }

        // 1. Detach items no longer in the desired mounted set (or whose bucket changed).
        let to_detach: Vec<SpatialId> = self
            .mounted
            .iter()
            .filter_map(|(&id, m)| match desired.get(&id) {
                Some(entry) if entry.visual_bucket == m.bucket => None,
                _ => Some(id),
            })
            .collect();

        for id in to_detach {
            if let Some(mounted) = self.mounted.remove(&id) {
                self.mounted_ids.remove(&id);
                factory.unbind_visual(id, &mounted.control);
                host.children().remove(&mounted.control);
                if self.recycle_enabled && self.max_per_bucket > 0 {
                    let bucket = self.recycled.entry(mounted.bucket).or_default();
                    if bucket.len() < self.max_per_bucket {
                        bucket.push(mounted.control);
                    }
                }
                stats.detached_this_frame += 1;
            }
        }

        // 2. Mount new entries and sync bounds of already-mounted entries.
        for &entry in &plan.mounted_entries {
            if let Some(existing) = self.mounted.get_mut(&entry.id) {
                if existing.lod != entry.lod {
                    existing.lod = entry.lod;
                    factory.bind_visual(entry.id, entry.lod, &existing.control);
                }
                if existing.positioned_bounds != entry.bounds {
                    Self::apply_bounds(&existing.control, entry.bounds);
                    existing.positioned_bounds = entry.bounds;
                }
                if existing.control.z_index() != entry.z_index {
                    existing.control.set_z_index(entry.z_index);
                }
                continue;
            }

            let reused = if self.recycle_enabled {
                self.recycled
                    .get_mut(&entry.visual_bucket)
                    .and_then(Vec::pop)
            } else {
                None
            };

            let control = if let Some(ctrl) = reused {
                factory.bind_visual(entry.id, entry.lod, &ctrl);
                stats.reused_this_frame += 1;
                ctrl
            } else if let Some(ctrl) = factory.create_visual(entry.id, entry.lod) {
                factory.bind_visual(entry.id, entry.lod, &ctrl);
                stats.created_this_frame += 1;
                ctrl
            } else {
                continue;
            };

            Self::apply_bounds(&control, entry.bounds);
            if control.z_index() != entry.z_index {
                control.set_z_index(entry.z_index);
            }
            host.children().add(control.clone());
            self.mounted_ids.insert(entry.id);
            self.mounted.insert(
                entry.id,
                MountedVisual {
                    control,
                    bucket: entry.visual_bucket,
                    lod: entry.lod,
                    positioned_bounds: entry.bounds,
                },
            );
        }

        stats.mounted_total = self.mounted.len();
        stats.recycled_pool_total = self.recycled_count();
        stats
    }

    #[inline]
    fn apply_bounds(control: &Ref<Control>, bounds: WorldRect) {
        Canvas::set_left(control, bounds.x);
        Canvas::set_top(control, bounds.y);
        if bounds.width > 0.0
            && (!control.width().is_finite() || (control.width() - bounds.width).abs() > 1e-6)
        {
            control.set_width(bounds.width);
        }
        if bounds.height > 0.0
            && (!control.height().is_finite() || (control.height() - bounds.height).abs() > 1e-6)
        {
            control.set_height(bounds.height);
        }
    }
}
