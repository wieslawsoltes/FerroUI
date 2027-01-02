//! Thread-safe [`ISpatialHitTestTarget`] backed by ProGPU's native persistent spatial index
//! (`progpu_native_spatial_index`: 30-bit Morton Karras LBVH + dynamic CSR tiled spatial grid
//! + 2-level TLAS group instances).

use crate::device::ProGpuEngine;
use ferroui_rendering_contracts::platform::{
    ISpatialHitTestTarget, SpatialEntityKind, SpatialEntityRecord, SpatialGroupInstanceRecord,
    SpatialHitMatch, SpatialIndexStats, SpatialMarqueeMode, SpatialMarqueeShape,
    SpatialSegmentKind, SpatialSegmentRecord, SPATIAL_CATEGORY_MASK,
};
use progpu_native_sys::progpu::{
    progpu_native_affine_2d, progpu_native_engine, progpu_native_status,
    PROGPU_NATIVE_STATUS_SUCCESS,
};
use progpu_native_sys::spatial_index::{
    self, progpu_native_spatial_entity, progpu_native_spatial_entity_span,
    progpu_native_spatial_group_tlas_desc, progpu_native_spatial_hit_result,
    progpu_native_spatial_index, progpu_native_spatial_index_create_desc,
    progpu_native_spatial_index_stats, progpu_native_spatial_marquee_query_desc,
    progpu_native_spatial_point_query_desc, progpu_native_spatial_radius_query_desc,
    progpu_native_spatial_segment, PROGPU_NATIVE_SPATIAL_BACKEND_GPU_COMPUTE,
    PROGPU_NATIVE_SPATIAL_BUILD_DISABLE_TILED_GRID, PROGPU_NATIVE_SPATIAL_BUILD_ENABLE_TILED_GRID,
    PROGPU_NATIVE_SPATIAL_BUILD_FULL, PROGPU_NATIVE_SPATIAL_BUILD_REFIT_ONLY,
    PROGPU_NATIVE_SPATIAL_ENTITY_AABB, PROGPU_NATIVE_SPATIAL_ENTITY_ARC,
    PROGPU_NATIVE_SPATIAL_ENTITY_CATEGORY_SHIFT, PROGPU_NATIVE_SPATIAL_ENTITY_CUBIC_BEZIER,
    PROGPU_NATIVE_SPATIAL_ENTITY_ELLIPSE, PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_GROUP_LOCAL,
    PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_HAS_SEGMENTS, PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_HIDDEN,
    PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_NON_PICKABLE, PROGPU_NATIVE_SPATIAL_ENTITY_LINE,
    PROGPU_NATIVE_SPATIAL_ENTITY_POINT, PROGPU_NATIVE_SPATIAL_ENTITY_POLYLINE,
    PROGPU_NATIVE_SPATIAL_ENTITY_RECT, PROGPU_NATIVE_SPATIAL_GROUP_FLAG_ACTIVE,
    PROGPU_NATIVE_SPATIAL_GROUP_FLAG_HIDDEN, PROGPU_NATIVE_SPATIAL_GROUP_FLAG_NON_PICKABLE,
    PROGPU_NATIVE_SPATIAL_INVALID_INDEX, PROGPU_NATIVE_SPATIAL_MARQUEE_CROSSING,
    PROGPU_NATIVE_SPATIAL_MARQUEE_SHAPE_ELLIPSE, PROGPU_NATIVE_SPATIAL_MARQUEE_SHAPE_RECT,
    PROGPU_NATIVE_SPATIAL_MARQUEE_WINDOW, PROGPU_NATIVE_SPATIAL_SEGMENT_ARC,
    PROGPU_NATIVE_SPATIAL_SEGMENT_CUBIC_BEZIER, PROGPU_NATIVE_SPATIAL_SEGMENT_LINE,
    PROGPU_NATIVE_SPATIAL_SEGMENT_QUADRATIC_BEZIER,
};
use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::CStr;
use std::mem::size_of;
use std::ptr;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock, RwLock};
use std::thread::ThreadId;

static NEXT_ENGINE_PIN_ID: AtomicU64 = AtomicU64::new(1);

ferroui_rendering_contracts::ferro_thread_local! {
    /// Render-thread table retaining `Rc<ProGpuEngine>` owners for every live GPU-backed
    /// `ProGpuSpatialIndex`, keeping the engine alive across threads without making `Rc` `Send`.
    static SPATIAL_ENGINE_PINS: RefCell<HashMap<u64, Rc<ProGpuEngine>>> = RefCell::new(HashMap::new());
}

fn retired_engine_pins() -> &'static Mutex<Vec<(ThreadId, u64)>> {
    static RETIRED: OnceLock<Mutex<Vec<(ThreadId, u64)>>> = OnceLock::new();
    RETIRED.get_or_init(|| Mutex::new(Vec::new()))
}

/// Drops any `Rc<ProGpuEngine>` pins retired from worker threads back on their creating thread.
pub(crate) fn release_retired_engine_pins() {
    let here = std::thread::current().id();
    let mut ids = Vec::new();
    {
        let mut queue = retired_engine_pins().lock().unwrap_or_else(|e| e.into_inner());
        let mut i = 0;
        while i < queue.len() {
            if queue[i].0 == here {
                ids.push(queue.swap_remove(i).1);
            } else {
                i += 1;
            }
        }
    }
    if !ids.is_empty() {
        let _ = SPATIAL_ENGINE_PINS.try_with(|pins| {
            let mut map = pins.borrow_mut();
            for id in ids {
                map.remove(&id);
            }
        });
    }
}

/// Thread-safe token pinning an `Rc<ProGpuEngine>` on its creating thread until after the native
/// `progpu_native_spatial_index` handle has been destroyed.
struct EnginePin {
    id: u64,
    owner_thread: ThreadId,
}

impl EnginePin {
    fn pin(engine: Rc<ProGpuEngine>) -> Self {
        release_retired_engine_pins();
        let id = NEXT_ENGINE_PIN_ID.fetch_add(1, Ordering::Relaxed);
        let owner_thread = std::thread::current().id();
        SPATIAL_ENGINE_PINS.with(|pins| {
            pins.borrow_mut().insert(id, engine);
        });
        Self { id, owner_thread }
    }
}

impl Drop for EnginePin {
    fn drop(&mut self) {
        if std::thread::current().id() == self.owner_thread {
            let _ = SPATIAL_ENGINE_PINS.try_with(|pins| {
                pins.borrow_mut().remove(&self.id);
            });
            release_retired_engine_pins();
        } else {
            retired_engine_pins()
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .push((self.owner_thread, self.id));
        }
    }
}

struct NativeSpatialHandle {
    raw: *mut progpu_native_spatial_index,
    entity_count: usize,
    /// Mirror of uploaded entities/spans/segments so group membership changes can re-stamp
    /// `PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_GROUP_LOCAL` and `group_index` cleanly before build.
    entities: Vec<progpu_native_spatial_entity>,
    spans: Vec<progpu_native_spatial_entity_span>,
    segments: Vec<progpu_native_spatial_segment>,
    /// Active TLAS groups in insertion order: `(group_id, first_entity, entity_count)`.
    groups: Vec<(u32, u32, u32)>,
    group_flags_dirty: bool,
}

// SAFETY: `progpu_native_spatial_index` synchronizes concurrent read queries via an internal
// `std::shared_mutex`, and `ProGpuSpatialIndex` additionally guards all FFI access behind an
// `RwLock` (shared read lock for queries, exclusive write lock for mutations and destruction).
unsafe impl Send for NativeSpatialHandle {}
// SAFETY: Concurrent read access is synchronized by both `RwLock::read` and the native shared mutex.
unsafe impl Sync for NativeSpatialHandle {}

impl NativeSpatialHandle {
    fn new(raw: *mut progpu_native_spatial_index) -> Self {
        Self {
            raw,
            entity_count: 0,
            entities: Vec::new(),
            spans: Vec::new(),
            segments: Vec::new(),
            groups: Vec::new(),
            group_flags_dirty: false,
        }
    }

    /// Applies current TLAS group membership (`PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_GROUP_LOCAL` and
    /// `span.group_index`) across `self.entities` and `self.spans`.
    fn apply_group_membership(&mut self) {
        for entity in &mut self.entities {
            entity.kind_flags &= !PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_GROUP_LOCAL;
        }
        for span in &mut self.spans {
            span.group_index = PROGPU_NATIVE_SPATIAL_INVALID_INDEX;
        }
        let len = self.entities.len();
        for (gidx, &(_, first_entity, count)) in self.groups.iter().enumerate() {
            let start = first_entity as usize;
            let end = start.saturating_add(count as usize).min(len);
            for eidx in start..end {
                self.entities[eidx].kind_flags |= PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_GROUP_LOCAL;
                if let Some(span) = self.spans.get_mut(eidx) {
                    span.group_index = gidx as u32;
                }
            }
        }
    }

    fn upload_cached_to_native(&self) -> Result<(), String> {
        // SAFETY: Caller holds exclusive write lock guarding `self.raw`.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_upload_entities(
                self.raw,
                if self.entities.is_empty() {
                    ptr::null()
                } else {
                    self.entities.as_ptr()
                },
                self.entities.len() as u32,
                if self.spans.is_empty() {
                    ptr::null()
                } else {
                    self.spans.as_ptr()
                },
                self.spans.len() as u32,
                if self.segments.is_empty() {
                    ptr::null()
                } else {
                    self.segments.as_ptr()
                },
                self.segments.len() as u32,
            )
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format_native_error("progpu_native_spatial_index_upload_entities", status))
        }
    }
}

impl Drop for NativeSpatialHandle {
    fn drop(&mut self) {
        if !self.raw.is_null() {
            // SAFETY: `self.raw` was created by `progpu_native_spatial_index_create` and is owned
            // exclusively by this handle. Because `inner` is declared before `_engine_pin` on
            // `ProGpuSpatialIndex`, this destroy call always completes while the engine is alive.
            unsafe { spatial_index::progpu_native_spatial_index_destroy(self.raw) };
            self.raw = ptr::null_mut();
        }
    }
}

/// Persistent GPU/native spatial index implementing [`ISpatialHitTestTarget`] over
/// `progpu_native_spatial_index`.
pub struct ProGpuSpatialIndex {
    // Field drop order is critical: `inner` must drop BEFORE `_engine_pin` so
    // `progpu_native_spatial_index_destroy` runs while the pinned `ProGpuEngine` is still alive.
    inner: RwLock<NativeSpatialHandle>,
    _engine_pin: Option<EnginePin>,
}

impl ProGpuSpatialIndex {
    /// Creates a deterministic CPU/headless persistent spatial index with default grid limits
    /// (`max_grid_dimension = 256`, `max_cells_per_entity = 64`).
    pub fn new() -> Result<Self, String> {
        Self::with_grid_limits(0, 0)
    }

    /// Creates a deterministic CPU/headless persistent spatial index with explicit CSR grid limits.
    pub fn with_grid_limits(
        max_grid_dimension: u32,
        max_cells_per_entity: u32,
    ) -> Result<Self, String> {
        // SAFETY: Passing a null engine selects ProGPU's deterministic CPU reference backend.
        unsafe { Self::new_with_engine(ptr::null_mut(), max_grid_dimension, max_cells_per_entity) }
    }

    /// Safely creates a GPU-accelerated persistent spatial index retaining `engine` until after
    /// the native spatial index is destroyed (eliminating raw engine pointer lifetime hazards).
    pub fn from_engine(
        engine: Rc<ProGpuEngine>,
        max_grid_dimension: u32,
        max_cells_per_entity: u32,
    ) -> Result<Self, String> {
        let raw_engine = engine.raw();
        let pin = EnginePin::pin(engine);
        let mut index =
            // SAFETY: `pin` retains `Rc<ProGpuEngine>` on its creating thread until after
            // `NativeSpatialHandle::drop` destroys the native spatial index.
            unsafe { Self::new_with_engine(raw_engine, max_grid_dimension, max_cells_per_entity)? };
        index._engine_pin = Some(pin);
        Ok(index)
    }

    /// Creates a persistent spatial index optionally bound to a live `progpu_native_engine` for
    /// GPU compute dispatch, or null for deterministic CPU/headless execution.
    ///
    /// Prefer [`ProGpuSpatialIndex::from_engine`] or [`crate::ProGpuContext::create_spatial_index`]
    /// to retain the engine automatically.
    ///
    /// # Safety
    /// If `engine` is non-null, it must remain valid for the entire lifetime of the returned
    /// [`ProGpuSpatialIndex`].
    pub unsafe fn new_with_engine(
        engine: *mut progpu_native_engine,
        max_grid_dimension: u32,
        max_cells_per_entity: u32,
    ) -> Result<Self, String> {
        let desc = progpu_native_spatial_index_create_desc {
            struct_size: size_of::<progpu_native_spatial_index_create_desc>() as u32,
            flags: 0,
            engine,
            max_grid_dimension,
            max_cells_per_entity,
        };
        let mut raw = ptr::null_mut();
        // SAFETY: `desc` and `raw` are valid pointers for the duration of this FFI call.
        let status = unsafe { spatial_index::progpu_native_spatial_index_create(&desc, &mut raw) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS && !raw.is_null() {
            Ok(Self {
                inner: RwLock::new(NativeSpatialHandle::new(raw)),
                _engine_pin: None,
            })
        } else {
            Err(format_native_error("progpu_native_spatial_index_create", status))
        }
    }

    /// Removes a single TLAS group instance by `group_id` so deleted groups are purged cleanly.
    pub fn remove_group_tlas(&self, group_id: u32) -> Result<(), String> {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Exclusive write lock guarantees sole mutation access to `guard.raw`.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_remove_group_tlas(guard.raw, group_id)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            let before = guard.groups.len();
            guard.groups.retain(|&(id, _, _)| id != group_id);
            if guard.groups.len() != before {
                guard.group_flags_dirty = true;
            }
            Ok(())
        } else {
            Err(format_native_error("progpu_native_spatial_index_remove_group_tlas", status))
        }
    }

    /// Clears all uploaded TLAS group instances from the native spatial index.
    pub fn clear_groups(&self) -> Result<(), String> {
        <Self as ISpatialHitTestTarget>::clear_groups(self)
    }

    /// Returns the WGSL compute shader entry point names published by the linked native library.
    pub fn wgsl_entry_points() -> Vec<&'static str> {
        // SAFETY: Pure static table query with no side effects or object borrows.
        let count = unsafe { spatial_index::progpu_native_spatial_index_get_wgsl_entry_point_count() };
        let mut out = Vec::with_capacity(count as usize);
        for i in 0..count {
            // SAFETY: Returned pointer is either null or a static NUL-terminated C string.
            let ptr = unsafe { spatial_index::progpu_native_spatial_index_get_wgsl_entry_point(i) };
            if !ptr.is_null() {
                if let Ok(name) = unsafe { CStr::from_ptr(ptr) }.to_str() {
                    out.push(name);
                }
            }
        }
        out
    }
}

impl ISpatialHitTestTarget for ProGpuSpatialIndex {
    fn upload_entities(
        &self,
        entities: &[SpatialEntityRecord],
        segments: &[SpatialSegmentRecord],
    ) -> Result<(), String> {
        let (native_entities, native_spans, native_segments) =
            pack_entities_and_segments(entities, segments);
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        guard.entity_count = native_entities.len();
        guard.entities = native_entities;
        guard.spans = native_spans;
        guard.segments = native_segments;
        if !guard.groups.is_empty() {
            guard.apply_group_membership();
        }
        guard.group_flags_dirty = false;
        guard.upload_cached_to_native()
    }

    fn upsert_group_tlas(&self, group: SpatialGroupInstanceRecord) -> Result<(), String> {
        let mut flags = PROGPU_NATIVE_SPATIAL_GROUP_FLAG_ACTIVE;
        if !group.visible {
            flags |= PROGPU_NATIVE_SPATIAL_GROUP_FLAG_HIDDEN;
        }
        if !group.pickable {
            flags |= PROGPU_NATIVE_SPATIAL_GROUP_FLAG_NON_PICKABLE;
        }
        let desc = progpu_native_spatial_group_tlas_desc {
            struct_size: size_of::<progpu_native_spatial_group_tlas_desc>() as u32,
            group_id: group.group_id,
            owner_id: group.owner_id,
            z_order: group.z_order,
            flags,
            first_entity: group.first_entity,
            entity_count: group.entity_count,
            has_explicit_inv_transform: 0,
            world_transform: affine_from_array(group.world_transform),
            inv_transform: identity_affine(),
        };
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Exclusive write lock guarantees sole mutation access to `guard.raw`.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_upsert_group_tlas(guard.raw, &desc)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            if let Some(existing) = guard.groups.iter_mut().find(|g| g.0 == group.group_id) {
                if existing.1 != group.first_entity || existing.2 != group.entity_count {
                    existing.1 = group.first_entity;
                    existing.2 = group.entity_count;
                    guard.group_flags_dirty = true;
                }
            } else {
                guard.groups.push((group.group_id, group.first_entity, group.entity_count));
                guard.group_flags_dirty = true;
            }
            Ok(())
        } else {
            Err(format_native_error("progpu_native_spatial_index_upsert_group_tlas", status))
        }
    }

    fn clear_groups(&self) -> Result<(), String> {
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Exclusive write lock guarantees sole mutation access to `guard.raw`.
        let status = unsafe { spatial_index::progpu_native_spatial_index_clear_groups(guard.raw) };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            if !guard.groups.is_empty() {
                guard.groups.clear();
                guard.group_flags_dirty = true;
            }
            Ok(())
        } else {
            Err(format_native_error("progpu_native_spatial_index_clear_groups", status))
        }
    }

    fn build_or_refit(&self, refit_only: bool, enable_tiled_grid: bool) -> Result<(), String> {
        let mut flags = PROGPU_NATIVE_SPATIAL_BUILD_FULL;
        if refit_only {
            flags |= PROGPU_NATIVE_SPATIAL_BUILD_REFIT_ONLY;
        }
        if enable_tiled_grid {
            flags |= PROGPU_NATIVE_SPATIAL_BUILD_ENABLE_TILED_GRID;
        } else {
            flags |= PROGPU_NATIVE_SPATIAL_BUILD_DISABLE_TILED_GRID;
        }
        let mut guard = self.inner.write().unwrap_or_else(|e| e.into_inner());
        if guard.group_flags_dirty && !guard.entities.is_empty() {
            guard.apply_group_membership();
            guard.upload_cached_to_native()?;
            guard.group_flags_dirty = false;
        }
        // SAFETY: Exclusive write lock guarantees sole mutation access to `guard.raw`.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_build_or_refit(guard.raw, flags)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS {
            Ok(())
        } else {
            Err(format_native_error("progpu_native_spatial_index_build_or_refit", status))
        }
    }

    fn query_point(
        &self,
        x: f32,
        y: f32,
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> Vec<SpatialHitMatch> {
        if max_results == 0 {
            return Vec::new();
        }
        let query = make_point_query_desc(x, y, tolerance, filter_mask, inv_camera);
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let cap_limit = max_results.min(u32::MAX as usize);
        let initial_cap = cap_limit.min(guard.entity_count);
        if initial_cap == 0 {
            return Vec::new();
        }
        let mut raw_hits = vec![progpu_native_spatial_hit_result::default(); initial_cap];
        let mut written = 0u32;
        let mut total = 0u32;
        let total_ptr = if cap_limit == 1 { ptr::null_mut() } else { &mut total };

        // SAFETY: Shared read lock guards `guard.raw`; output slice has `initial_cap` elements.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_query_point(
                guard.raw,
                &query,
                raw_hits.as_mut_ptr(),
                initial_cap as u32,
                &mut written,
                total_ptr,
            )
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            return Vec::new();
        }
        // If overlapping TLAS groups produced more matches than `entity_count` and caller asked
        // for more, retry once with the exact `total` clamped to `cap_limit`.
        let needed = (total as usize).min(cap_limit);
        if needed > initial_cap {
            raw_hits.resize(needed, progpu_native_spatial_hit_result::default());
            written = 0;
            let status2 = unsafe {
                spatial_index::progpu_native_spatial_index_query_point(
                    guard.raw,
                    &query,
                    raw_hits.as_mut_ptr(),
                    needed as u32,
                    &mut written,
                    &mut total,
                )
            };
            if status2 != PROGPU_NATIVE_STATUS_SUCCESS {
                return Vec::new();
            }
        }
        raw_hits
            .into_iter()
            .take(written as usize)
            .filter(|h| h.hit != 0)
            .map(hit_from_native)
            .collect()
    }

    fn query_hover_batch(
        &self,
        points: &[(f32, f32)],
        tolerance: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Vec<Option<SpatialHitMatch>> {
        if points.is_empty() {
            return Vec::new();
        }
        let queries: Vec<progpu_native_spatial_point_query_desc> = points
            .iter()
            .map(|&(x, y)| make_point_query_desc(x, y, tolerance, filter_mask, inv_camera))
            .collect();
        let mut raw_hits = vec![progpu_native_spatial_hit_result::default(); queries.len()];

        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Shared read lock guards `guard.raw`; both arrays have `queries.len()` elements.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_query_hover_batch(
                guard.raw,
                queries.as_ptr(),
                queries.len() as u32,
                raw_hits.as_mut_ptr(),
            )
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            return vec![None; points.len()];
        }
        raw_hits
            .into_iter()
            .map(|h| (h.hit != 0).then(|| hit_from_native(h)))
            .collect()
    }

    fn query_marquee(
        &self,
        min_x: f32,
        min_y: f32,
        max_x: f32,
        max_y: f32,
        mode: SpatialMarqueeMode,
        shape: SpatialMarqueeShape,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
        max_results: usize,
    ) -> (Vec<SpatialHitMatch>, u32) {
        let query = progpu_native_spatial_marquee_query_desc {
            struct_size: size_of::<progpu_native_spatial_marquee_query_desc>() as u32,
            min_x,
            min_y,
            max_x,
            max_y,
            mode: match mode {
                SpatialMarqueeMode::Window => PROGPU_NATIVE_SPATIAL_MARQUEE_WINDOW,
                SpatialMarqueeMode::Crossing => PROGPU_NATIVE_SPATIAL_MARQUEE_CROSSING,
            },
            shape: match shape {
                SpatialMarqueeShape::Rect => PROGPU_NATIVE_SPATIAL_MARQUEE_SHAPE_RECT,
                SpatialMarqueeShape::Ellipse => PROGPU_NATIVE_SPATIAL_MARQUEE_SHAPE_ELLIPSE,
            },
            filter_mask: encode_filter_mask(filter_mask),
            use_inv_camera: u32::from(inv_camera.is_some()),
            inv_camera: inv_camera.map_or_else(identity_affine, affine_from_array),
        };
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        let cap_limit = max_results.min(u32::MAX as usize);
        let initial_cap = cap_limit.min(guard.entity_count);
        let mut raw_hits = vec![progpu_native_spatial_hit_result::default(); initial_cap];
        let mut written = 0u32;
        let mut total = 0u32;

        // SAFETY: Shared read lock guards `guard.raw`; `raw_hits` has `initial_cap` elements.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_query_marquee(
                guard.raw,
                &query,
                if initial_cap == 0 {
                    ptr::null_mut()
                } else {
                    raw_hits.as_mut_ptr()
                },
                initial_cap as u32,
                &mut written,
                &mut total,
            )
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            return (Vec::new(), 0);
        }
        let needed = (total as usize).min(cap_limit);
        if needed > initial_cap {
            raw_hits.resize(needed, progpu_native_spatial_hit_result::default());
            written = 0;
            let status2 = unsafe {
                spatial_index::progpu_native_spatial_index_query_marquee(
                    guard.raw,
                    &query,
                    raw_hits.as_mut_ptr(),
                    needed as u32,
                    &mut written,
                    &mut total,
                )
            };
            if status2 != PROGPU_NATIVE_STATUS_SUCCESS {
                return (Vec::new(), 0);
            }
        }
        let matches = raw_hits
            .into_iter()
            .take(written as usize)
            .filter(|h| h.hit != 0)
            .map(hit_from_native)
            .collect();
        (matches, total)
    }

    fn query_radius(
        &self,
        x: f32,
        y: f32,
        radius: f32,
        filter_mask: u32,
        inv_camera: Option<[f32; 6]>,
    ) -> Option<SpatialHitMatch> {
        let query = progpu_native_spatial_radius_query_desc {
            struct_size: size_of::<progpu_native_spatial_radius_query_desc>() as u32,
            x,
            y,
            radius,
            filter_mask: encode_filter_mask(filter_mask),
            use_inv_camera: u32::from(inv_camera.is_some()),
            inv_camera: inv_camera.map_or_else(identity_affine, affine_from_array),
        };
        let mut hit = progpu_native_spatial_hit_result::default();

        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Shared read lock guards `guard.raw`; `hit` is valid writable output storage.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_query_radius(guard.raw, &query, &mut hit)
        };
        if status == PROGPU_NATIVE_STATUS_SUCCESS && hit.hit != 0 {
            Some(hit_from_native(hit))
        } else {
            None
        }
    }

    fn stats(&self) -> SpatialIndexStats {
        let mut raw = progpu_native_spatial_index_stats {
            struct_size: size_of::<progpu_native_spatial_index_stats>() as u32,
            ..Default::default()
        };
        let guard = self.inner.read().unwrap_or_else(|e| e.into_inner());
        // SAFETY: Shared read lock guards `guard.raw`; `raw` is valid writable output storage.
        let status = unsafe {
            spatial_index::progpu_native_spatial_index_get_stats(guard.raw, &mut raw)
        };
        if status != PROGPU_NATIVE_STATUS_SUCCESS {
            return SpatialIndexStats::default();
        }
        SpatialIndexStats {
            entity_count: raw.entity_count,
            segment_count: raw.segment_count,
            bvh_node_count: raw.bvh_node_count,
            group_count: raw.group_count,
            grid_width: raw.grid_width,
            grid_height: raw.grid_height,
            blas_generation: raw.blas_generation,
            tlas_generation: raw.tlas_generation,
            gpu_accelerated: raw.backend_kind == PROGPU_NATIVE_SPATIAL_BACKEND_GPU_COMPUTE,
        }
    }
}

#[inline]
const fn identity_affine() -> progpu_native_affine_2d {
    progpu_native_affine_2d {
        m11: 1.0,
        m12: 0.0,
        m21: 0.0,
        m22: 1.0,
        m31: 0.0,
        m32: 0.0,
    }
}

#[inline]
const fn affine_from_array(a: [f32; 6]) -> progpu_native_affine_2d {
    progpu_native_affine_2d {
        m11: a[0],
        m12: a[1],
        m21: a[2],
        m22: a[3],
        m31: a[4],
        m32: a[5],
    }
}

#[inline]
const fn encode_filter_mask(filter_mask: u32) -> u32 {
    (filter_mask & SPATIAL_CATEGORY_MASK) << PROGPU_NATIVE_SPATIAL_ENTITY_CATEGORY_SHIFT
}

#[inline]
const fn encode_entity_kind(kind: SpatialEntityKind) -> u32 {
    match kind {
        SpatialEntityKind::Aabb => PROGPU_NATIVE_SPATIAL_ENTITY_AABB,
        SpatialEntityKind::Rect => PROGPU_NATIVE_SPATIAL_ENTITY_RECT,
        SpatialEntityKind::Ellipse => PROGPU_NATIVE_SPATIAL_ENTITY_ELLIPSE,
        SpatialEntityKind::Line => PROGPU_NATIVE_SPATIAL_ENTITY_LINE,
        SpatialEntityKind::Polyline => PROGPU_NATIVE_SPATIAL_ENTITY_POLYLINE,
        SpatialEntityKind::CubicBezier => PROGPU_NATIVE_SPATIAL_ENTITY_CUBIC_BEZIER,
        SpatialEntityKind::Arc => PROGPU_NATIVE_SPATIAL_ENTITY_ARC,
        SpatialEntityKind::Point => PROGPU_NATIVE_SPATIAL_ENTITY_POINT,
    }
}

#[inline]
const fn encode_segment_kind(kind: SpatialSegmentKind) -> u32 {
    match kind {
        SpatialSegmentKind::Line => PROGPU_NATIVE_SPATIAL_SEGMENT_LINE,
        SpatialSegmentKind::QuadraticBezier => PROGPU_NATIVE_SPATIAL_SEGMENT_QUADRATIC_BEZIER,
        SpatialSegmentKind::CubicBezier => PROGPU_NATIVE_SPATIAL_SEGMENT_CUBIC_BEZIER,
        SpatialSegmentKind::Arc => PROGPU_NATIVE_SPATIAL_SEGMENT_ARC,
    }
}

#[inline]
fn make_point_query_desc(
    x: f32,
    y: f32,
    tolerance: f32,
    filter_mask: u32,
    inv_camera: Option<[f32; 6]>,
) -> progpu_native_spatial_point_query_desc {
    progpu_native_spatial_point_query_desc {
        struct_size: size_of::<progpu_native_spatial_point_query_desc>() as u32,
        x,
        y,
        pick_tolerance: tolerance.max(0.0),
        filter_mask: encode_filter_mask(filter_mask),
        use_inv_camera: u32::from(inv_camera.is_some()),
        inv_camera: inv_camera.map_or_else(identity_affine, affine_from_array),
    }
}

#[inline]
fn hit_from_native(hit: progpu_native_spatial_hit_result) -> SpatialHitMatch {
    SpatialHitMatch {
        entity_id: hit.entity_id,
        owner_id: hit.owner_id,
        entity_index: hit.entity_index,
        z_order: hit.z_order,
        distance: hit.distance,
        hit_x: hit.hit_x,
        hit_y: hit.hit_y,
    }
}

fn format_native_error(op: &str, status: progpu_native_status) -> String {
    format!("{op} failed with progpu_native_status {status}")
}

/// Packs entities and groups arbitrary-order segments into CSR-contiguous per-entity spans
/// expected by `progpu_native_spatial_index_upload_entities`.
///
/// Always emits one span per entity (even when `segments` is empty) so TLAS group assignment can
/// populate `span.group_index` for every entity, and leaves `span.stroke_half_width = 0.0` so
/// per-segment `half_width` values do not bleed across sibling segments.
fn pack_entities_and_segments(
    entities: &[SpatialEntityRecord],
    segments: &[SpatialSegmentRecord],
) -> (
    Vec<progpu_native_spatial_entity>,
    Vec<progpu_native_spatial_entity_span>,
    Vec<progpu_native_spatial_segment>,
) {
    let entity_count = entities.len();
    let mut native_entities = Vec::with_capacity(entity_count);
    for rec in entities {
        let mut kind_flags = encode_entity_kind(rec.kind)
            | ((rec.category_flags & SPATIAL_CATEGORY_MASK)
                << PROGPU_NATIVE_SPATIAL_ENTITY_CATEGORY_SHIFT);
        if !rec.visible {
            kind_flags |= PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_HIDDEN;
        }
        if !rec.pickable {
            kind_flags |= PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_NON_PICKABLE;
        }
        native_entities.push(progpu_native_spatial_entity {
            min_x: rec.min_x.min(rec.max_x),
            min_y: rec.min_y.min(rec.max_y),
            max_x: rec.min_x.max(rec.max_x),
            max_y: rec.min_y.max(rec.max_y),
            entity_id: rec.entity_id,
            owner_id: rec.owner_id,
            z_order: rec.z_order,
            kind_flags,
        });
    }

    if entity_count == 0 {
        return (native_entities, Vec::new(), Vec::new());
    }

    let mut counts = vec![0u32; entity_count];
    let mut valid_seg_count = 0usize;
    for seg in segments {
        let eidx = seg.entity_index as usize;
        if eidx < entity_count {
            counts[eidx] = counts[eidx].saturating_add(1);
            valid_seg_count += 1;
        }
    }

    let mut spans = Vec::with_capacity(entity_count);
    let mut cursors = Vec::with_capacity(entity_count);
    let mut running = 0u32;
    for eidx in 0..entity_count {
        let count = counts[eidx];
        spans.push(progpu_native_spatial_entity_span {
            first_segment: running,
            segment_count: count,
            group_index: PROGPU_NATIVE_SPATIAL_INVALID_INDEX,
            // Per-segment `half_width` is populated on each packed segment; keep the entity-level
            // fallback zero so thicker segments never bleed across narrower siblings.
            stroke_half_width: 0.0,
        });
        cursors.push(running as usize);
        if count > 0 {
            native_entities[eidx].kind_flags |= PROGPU_NATIVE_SPATIAL_ENTITY_FLAG_HAS_SEGMENTS;
        }
        running = running.saturating_add(count);
    }

    let mut packed_segments = vec![progpu_native_spatial_segment::default(); valid_seg_count];
    for seg in segments {
        let eidx = seg.entity_index as usize;
        if eidx >= entity_count {
            continue;
        }
        let slot = cursors[eidx];
        cursors[eidx] += 1;
        packed_segments[slot] = progpu_native_spatial_segment {
            p0_x: seg.p0[0],
            p0_y: seg.p0[1],
            p1_x: seg.p1[0],
            p1_y: seg.p1[1],
            p2_x: seg.p2[0],
            p2_y: seg.p2[1],
            p3_x: seg.p3[0],
            p3_y: seg.p3[1],
            segment_kind: encode_segment_kind(seg.kind),
            entity_index: seg.entity_index,
            half_width: seg.half_width.max(0.0),
            flags: 0,
        };
    }

    (native_entities, spans, packed_segments)
}

#[cfg(test)]
mod tests {
    use super::*;

    const CAT_NODE: u32 = 1 << 0;
    const CAT_PORT: u32 = 1 << 1;
    const CAT_WIRE: u32 = 1 << 2;

    #[test]
    fn point_pick_respects_z_order_visibility_pickability_and_category_filter() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let mut hidden = SpatialEntityRecord::new(
            0.0, 0.0, 100.0, 100.0, 30, 1, 99, SpatialEntityKind::Rect, CAT_NODE,
        );
        hidden.visible = false;
        let mut non_pickable = SpatialEntityRecord::new(
            0.0, 0.0, 100.0, 100.0, 40, 1, 100, SpatialEntityKind::Rect, CAT_NODE,
        );
        non_pickable.pickable = false;

        let entities = [
            SpatialEntityRecord::new(
                0.0, 0.0, 100.0, 100.0, 10, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                20.0, 20.0, 80.0, 80.0, 20, 1, 5, SpatialEntityKind::Rect, CAT_PORT,
            ),
            hidden,
            non_pickable,
        ];
        index.upload_entities(&entities, &[]).unwrap();
        index.build_or_refit(false, true).unwrap();

        let top = index.query_point(50.0, 50.0, 0.0, 0, None, 1);
        assert_eq!(top.len(), 1);
        assert_eq!(top[0].entity_id, 20);

        let all = index.query_point(50.0, 50.0, 0.0, 0, None, 8);
        assert_eq!(
            all.iter().map(|h| h.entity_id).collect::<Vec<_>>(),
            vec![20, 10]
        );

        let node_only = index.query_point(50.0, 50.0, 0.0, CAT_NODE, None, 8);
        assert_eq!(
            node_only.iter().map(|h| h.entity_id).collect::<Vec<_>>(),
            vec![10]
        );

        let miss = index.query_point(200.0, 200.0, 0.0, 0, None, 4);
        assert!(miss.is_empty());
    }

    #[test]
    fn hover_batch_matches_single_point_queries() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let entities = [
            SpatialEntityRecord::new(
                0.0, 0.0, 40.0, 40.0, 1, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                60.0, 0.0, 100.0, 40.0, 2, 1, 2, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                70.0, 10.0, 90.0, 30.0, 3, 1, 10, SpatialEntityKind::Rect, CAT_NODE,
            ),
        ];
        index.upload_entities(&entities, &[]).unwrap();
        index.build_or_refit(false, true).unwrap();

        let probes = [(20.0, 20.0), (50.0, 20.0), (80.0, 20.0), (65.0, 5.0)];
        let batch = index.query_hover_batch(&probes, 0.0, 0, None);
        assert_eq!(batch.len(), probes.len());
        assert_eq!(batch[0].map(|h| h.entity_id), Some(1));
        assert_eq!(batch[1], None);
        assert_eq!(batch[2].map(|h| h.entity_id), Some(3));
        assert_eq!(batch[3].map(|h| h.entity_id), Some(2));
    }

    #[test]
    fn marquee_window_vs_crossing_and_ellipse_selection() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let entities = [
            // Completely inside [10, 10]..[110, 110].
            SpatialEntityRecord::new(
                20.0, 20.0, 50.0, 50.0, 101, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
            ),
            // Partially crossing [10, 10]..[110, 110].
            SpatialEntityRecord::new(
                90.0, 20.0, 140.0, 50.0, 102, 1, 2, SpatialEntityKind::Rect, CAT_NODE,
            ),
            // Outside.
            SpatialEntityRecord::new(
                200.0, 200.0, 240.0, 240.0, 103, 1, 3, SpatialEntityKind::Rect, CAT_NODE,
            ),
        ];
        index.upload_entities(&entities, &[]).unwrap();
        index.build_or_refit(false, true).unwrap();

        let (window_hits, window_total) = index.query_marquee(
            10.0,
            10.0,
            110.0,
            110.0,
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            0,
            None,
            16,
        );
        assert_eq!(window_total, 1);
        assert_eq!(
            window_hits.iter().map(|h| h.entity_id).collect::<Vec<_>>(),
            vec![101]
        );

        let (crossing_hits, crossing_total) = index.query_marquee(
            10.0,
            10.0,
            110.0,
            110.0,
            SpatialMarqueeMode::Crossing,
            SpatialMarqueeShape::Rect,
            0,
            None,
            1,
        );
        assert_eq!(crossing_total, 2);
        assert_eq!(crossing_hits.len(), 1);
        assert_eq!(crossing_hits[0].entity_id, 102);

        let (ellipse_hits, ellipse_total) = index.query_marquee(
            0.0,
            0.0,
            100.0,
            100.0,
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Ellipse,
            0,
            None,
            16,
        );
        assert_eq!(ellipse_total, 1);
        assert_eq!(ellipse_hits[0].entity_id, 101);
    }

    #[test]
    fn cubic_bezier_wire_point_pick_and_marquee() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let entities = [SpatialEntityRecord::new(
            0.0,
            0.0,
            200.0,
            100.0,
            777,
            2,
            3,
            SpatialEntityKind::CubicBezier,
            CAT_WIRE,
        )];
        let segments = [SpatialSegmentRecord::cubic_bezier(
            [0.0, 0.0],
            [90.0, 0.0],
            [110.0, 100.0],
            [200.0, 100.0],
            4.0,
            0,
        )];
        index.upload_entities(&entities, &segments).unwrap();
        index.build_or_refit(false, true).unwrap();

        // Midpoint of symmetric S-curve is exactly (100, 50).
        let mid_hit = index.query_point(100.0, 50.0, 2.0, CAT_WIRE, None, 1);
        assert_eq!(mid_hit.len(), 1);
        assert_eq!(mid_hit[0].entity_id, 777);
        assert!(mid_hit[0].distance < 1.0);

        // Corner (0, 100) is inside the curve AABB but far from the cubic Bezier curve itself.
        let corner_miss = index.query_point(0.0, 100.0, 2.0, CAT_WIRE, None, 1);
        assert!(corner_miss.is_empty());

        // Crossing marquee over the midpoint hits the wire; Window marquee over only the midpoint misses.
        let (cross_hits, cross_total) = index.query_marquee(
            85.0,
            35.0,
            115.0,
            65.0,
            SpatialMarqueeMode::Crossing,
            SpatialMarqueeShape::Rect,
            CAT_WIRE,
            None,
            8,
        );
        assert_eq!(cross_total, 1);
        assert_eq!(cross_hits[0].entity_id, 777);

        let (win_hits, win_total) = index.query_marquee(
            85.0,
            35.0,
            115.0,
            65.0,
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            CAT_WIRE,
            None,
            8,
        );
        assert_eq!(win_total, 0);
        assert!(win_hits.is_empty());

        // Window marquee covering the entire curve selects the wire.
        let (full_win, full_total) = index.query_marquee(
            -10.0,
            -10.0,
            210.0,
            110.0,
            SpatialMarqueeMode::Window,
            SpatialMarqueeShape::Rect,
            CAT_WIRE,
            None,
            8,
        );
        assert_eq!(full_total, 1);
        assert_eq!(full_win[0].entity_id, 777);
    }

    #[test]
    fn radius_snap_camera_invariance_and_tlas_group_refit() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let entities = [
            // World-space ports.
            SpatialEntityRecord::new(
                98.0, 98.0, 102.0, 102.0, 501, 1, 1, SpatialEntityKind::Point, CAT_PORT,
            ),
            SpatialEntityRecord::new(
                125.0, 98.0, 129.0, 102.0, 502, 1, 1, SpatialEntityKind::Point, CAT_PORT,
            ),
            // Group-local entity (index 2).
            SpatialEntityRecord::new(
                0.0, 0.0, 40.0, 20.0, 900, 7, 10, SpatialEntityKind::Rect, CAT_NODE,
            ),
        ];
        index.upload_entities(&entities, &[]).unwrap();
        index
            .upsert_group_tlas(SpatialGroupInstanceRecord {
                group_id: 7,
                owner_id: 7,
                z_order: 10,
                first_entity: 2,
                entity_count: 1,
                world_transform: [1.0, 0.0, 0.0, 1.0, 300.0, 400.0],
                visible: true,
                pickable: true,
            })
            .unwrap();
        index.build_or_refit(false, true).unwrap();

        let stats_before = index.stats();
        assert_eq!(stats_before.entity_count, 3);
        assert_eq!(stats_before.group_count, 1);
        assert!(stats_before.bvh_node_count > 0);
        assert!(!ProGpuSpatialIndex::wgsl_entry_points().is_empty());

        // Radius snap finds nearest port within radius.
        let snap = index.query_radius(108.0, 100.0, 15.0, CAT_PORT, None);
        assert_eq!(snap.map(|h| h.entity_id), Some(501));
        assert!(index.query_radius(500.0, 500.0, 15.0, CAT_PORT, None).is_none());

        // Camera pan/zoom invariance: world = screen * 0.5 + (50, 50) -> screen (100, 100) maps to world (100, 100).
        let inv_cam = [0.5, 0.0, 0.0, 0.5, 50.0, 50.0];
        let snap_cam = index.query_radius(100.0, 100.0, 10.0, CAT_PORT, Some(inv_cam));
        assert_eq!(snap_cam.map(|h| h.entity_id), Some(501));
        assert_eq!(index.stats().blas_generation, stats_before.blas_generation);

        // Initial TLAS group hit at (320, 410).
        let ghit0 = index.query_point(320.0, 410.0, 0.0, CAT_NODE, None, 1);
        assert_eq!(ghit0.len(), 1);
        assert_eq!(ghit0[0].entity_id, 900);

        // Move group via O(1) TLAS refit without rebuilding BLAS.
        index
            .upsert_group_tlas(SpatialGroupInstanceRecord {
                group_id: 7,
                owner_id: 7,
                z_order: 10,
                first_entity: 2,
                entity_count: 1,
                world_transform: [1.0, 0.0, 0.0, 1.0, 600.0, 700.0],
                visible: true,
                pickable: true,
            })
            .unwrap();

        let stats_after = index.stats();
        assert_eq!(stats_after.blas_generation, stats_before.blas_generation);
        assert!(stats_after.tlas_generation > stats_before.tlas_generation);

        assert!(index.query_point(320.0, 410.0, 0.0, CAT_NODE, None, 1).is_empty());
        let ghit1 = index.query_point(620.0, 710.0, 0.0, CAT_NODE, None, 1);
        assert_eq!(ghit1.len(), 1);
        assert_eq!(ghit1[0].entity_id, 900);

        // Removing the TLAS group and rebuilding clears group-local status cleanly.
        index.remove_group_tlas(7).unwrap();
        index.build_or_refit(false, false).unwrap();
        let stats_removed = index.stats();
        assert_eq!(stats_removed.group_count, 0);
        assert_eq!(stats_removed.grid_width, 0, "disable_tiled_grid must clear CSR grid");
        assert!(index.query_point(620.0, 710.0, 0.0, CAT_NODE, None, 1).is_empty());
    }

    #[test]
    fn max_results_usize_max_never_ooms_in_point_or_marquee_queries() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        let entities = [
            SpatialEntityRecord::new(
                0.0, 0.0, 100.0, 100.0, 11, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
            ),
            SpatialEntityRecord::new(
                10.0, 10.0, 90.0, 90.0, 12, 1, 2, SpatialEntityKind::Rect, CAT_NODE,
            ),
        ];
        index.upload_entities(&entities, &[]).unwrap();
        index.build_or_refit(false, true).unwrap();

        let point_hits = index.query_point(50.0, 50.0, 0.0, 0, None, usize::MAX);
        assert_eq!(point_hits.len(), 2);
        assert_eq!(point_hits[0].entity_id, 12);
        assert_eq!(point_hits[1].entity_id, 11);

        let (marquee_hits, total) = index.query_marquee(
            -10.0,
            -10.0,
            110.0,
            110.0,
            SpatialMarqueeMode::Crossing,
            SpatialMarqueeShape::Rect,
            0,
            None,
            usize::MAX,
        );
        assert_eq!(total, 2);
        assert_eq!(marquee_hits.len(), 2);
    }

    #[test]
    fn per_segment_half_width_does_not_bleed_and_clear_groups_removes_all_tlas() {
        let index = ProGpuSpatialIndex::new().expect("create native spatial index");
        // Single polyline entity with a thick segment (half_width=20) and a thin segment (half_width=1).
        let entities = [SpatialEntityRecord::new(
            0.0,
            0.0,
            200.0,
            200.0,
            42,
            1,
            1,
            SpatialEntityKind::Polyline,
            CAT_WIRE,
        )];
        let segments = [
            SpatialSegmentRecord::line([0.0, 0.0], [20.0, 0.0], 20.0, 0),
            SpatialSegmentRecord::line([100.0, 100.0], [180.0, 100.0], 1.0, 0),
        ];
        index.upload_entities(&entities, &segments).unwrap();
        index.build_or_refit(false, true).unwrap();

        // Point 10 px away from the thin segment (half_width=1) must NOT hit via the thick
        // sibling's half_width=20.
        assert!(
            index.query_point(140.0, 110.0, 0.0, CAT_WIRE, None, 1).is_empty(),
            "span.stroke_half_width must stay 0 so thick segments cannot bleed to narrow siblings"
        );
        assert_eq!(
            index.query_point(140.0, 100.5, 0.0, CAT_WIRE, None, 1).len(),
            1
        );

        index
            .upsert_group_tlas(SpatialGroupInstanceRecord {
                group_id: 99,
                owner_id: 1,
                z_order: 1,
                first_entity: 0,
                entity_count: 1,
                world_transform: [1.0, 0.0, 0.0, 1.0, 50.0, 50.0],
                visible: true,
                pickable: true,
            })
            .unwrap();
        index.build_or_refit(false, true).unwrap();
        assert_eq!(index.stats().group_count, 1);

        <ProGpuSpatialIndex as ISpatialHitTestTarget>::clear_groups(&index).unwrap();
        index.build_or_refit(false, true).unwrap();
        assert_eq!(index.stats().group_count, 0);
    }

    #[test]
    fn context_and_platform_provide_safe_spatial_index_feature() {
        use ferroui_rendering_contracts::platform::IOptionalFeatureProvider;
        use std::any::TypeId;

        let ctx = crate::ProGpuContext::new(None);
        let idx = ctx.create_spatial_index().expect("ProGpuContext::create_spatial_index");
        let entities = [SpatialEntityRecord::new(
            0.0, 0.0, 32.0, 32.0, 7, 1, 1, SpatialEntityKind::Rect, CAT_NODE,
        )];
        idx.upload_entities(&entities, &[]).unwrap();
        idx.build_or_refit(false, true).unwrap();
        assert_eq!(idx.query_point(16.0, 16.0, 0.0, CAT_NODE, None, 1).len(), 1);

        let iface = crate::ProGpuPlatformRenderInterface::new();
        let feat = iface
            .try_get_feature(TypeId::of::<dyn ISpatialHitTestTarget>())
            .expect("ProGpuPlatformRenderInterface must provide ISpatialHitTestTarget");
        assert!(feat.downcast_ref::<std::sync::Arc<dyn ISpatialHitTestTarget>>().is_some());
        drop(ctx);
        // `idx` must remain safe to query and drop even after `ProGpuContext` is dropped.
        assert_eq!(idx.query_point(16.0, 16.0, 0.0, CAT_NODE, None, 1).len(), 1);
    }
}
