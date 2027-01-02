//! Versioned live WGSL shader registry and pre-flight `naga` ABI validator.
//!
//! Enables sub-millisecond WGSL hot reload across custom effects, 3D scenes,
//! and GPU physics compute shaders while preserving existing GPU buffers
//! (uniform buffers, vertex/index buffers, particle/rigid storage buffers,
//! textures, and pre-built bind groups).
//!
//! Steady-state overhead when no shader override has been installed is a single
//! `Ordering::Relaxed` atomic load (`SHADER_RELOAD_GENERATION`).

#[cfg(feature = "shader-effects")]
use super::ImmutableCustomEffect;
use super::ShaderEffectDescription;
use std::any::TypeId;
use std::borrow::Cow;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, RwLock};

#[cfg(feature = "shader-effects")]
use super::ShaderUniformType;

/// Monotonic process-wide shader reload generation. Zero until the first live
/// WGSL override is installed so steady-state rendering performs zero lock
/// acquisitions or map lookups.
static SHADER_RELOAD_GENERATION: AtomicU64 = AtomicU64::new(0);
static NEXT_LISTENER_ID: AtomicU64 = AtomicU64::new(1);

static SHADER_OVERRIDES: RwLock<Vec<(ShaderTargetId, ShaderOverride)>> = RwLock::new(Vec::new());

type ListenerEntry = (u64, Arc<dyn Fn(&ShaderTargetId, u64) + Send + Sync>);
static LISTENERS: Mutex<Vec<ListenerEntry>> = Mutex::new(Vec::new());

/// Identifies a live WGSL shader target across FerroUI's rendering and compute backends.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum ShaderTargetId {
    /// A `CustomEffect` runtime shader (`fn effect(coord: vec2<f32>) -> vec4<f32>` + `struct Uniforms`).
    CustomEffect(TypeId),
    /// The `Viewport3D` WGSL shader module (`ferroui-render3d`).
    Scene3D,
    /// The GPU spatial-hash particle solver compute shader (`ferroui-physics`).
    PhysicsParticles,
    /// The GPU rigid-body batch integrator compute shader (`ferroui-physics`).
    PhysicsRigidBodies,
    /// An application- or artboard-defined named WGSL shader target.
    Named(String),
}

impl ShaderTargetId {
    /// Target identifier for a typed `CustomEffect` runtime shader.
    #[inline]
    pub fn custom_effect<T: 'static>() -> Self {
        Self::CustomEffect(TypeId::of::<T>())
    }
}

/// An installed live WGSL source override with monotonic revision and FNV-1a content hash.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderOverride {
    /// Monotonic revision assigned when installed or restored.
    pub revision: u64,
    /// Deterministic 64-bit FNV-1a hash of `source` bytes for content-addressed pipeline caching.
    pub source_hash: u64,
    /// The validated WGSL source string.
    pub source: Arc<str>,
}

/// Receipt returned by [`ShaderHotReloadRegistry::install`] so callers can perform
/// exact transactional rollback via [`ShaderHotReloadRegistry::restore`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderReloadReceipt {
    pub target: ShaderTargetId,
    pub previous: Option<ShaderOverride>,
    pub current: ShaderOverride,
    pub revision: u64,
}

/// RAII guard for a live shader invalidation listener. Unsubscribes automatically on drop.
pub struct ShaderReloadSubscription {
    id: u64,
}

impl Drop for ShaderReloadSubscription {
    fn drop(&mut self) {
        let mut listeners = LISTENERS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        listeners.retain(|(id, _)| *id != self.id);
    }
}

/// Error returned when pre-flight WGSL parsing, validation, or ABI checking rejects an edit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ShaderValidationError {
    pub message: String,
}

impl std::fmt::Display for ShaderValidationError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ShaderValidationError {}

/// Process-wide versioned WGSL shader override registry.
pub struct ShaderHotReloadRegistry;

impl ShaderHotReloadRegistry {
    /// Deterministic 64-bit FNV-1a hash of WGSL source text.
    #[inline]
    pub fn source_hash(wgsl: &str) -> u64 {
        let mut hash: u64 = 0xcbf29ce484222325;
        for byte in wgsl.as_bytes() {
            hash ^= u64::from(*byte);
            hash = hash.wrapping_mul(0x100000001b3);
        }
        hash
    }

    /// Current global shader reload generation (`0` before any shader hot reload).
    #[inline]
    pub fn generation() -> u64 {
        SHADER_RELOAD_GENERATION.load(Ordering::Relaxed)
    }

    /// Revision of `target`, or `0` if no override is active.
    #[inline]
    pub fn revision(target: &ShaderTargetId) -> u64 {
        if Self::generation() == 0 {
            return 0;
        }
        let overrides = SHADER_OVERRIDES
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        overrides
            .iter()
            .find(|(id, _)| id == target)
            .map_or(0, |(_, entry)| entry.revision)
    }

    /// Active WGSL override for `target`, or `None` if no override is installed.
    #[inline]
    pub fn current(target: &ShaderTargetId) -> Option<ShaderOverride> {
        if Self::generation() == 0 {
            return None;
        }
        let overrides = SHADER_OVERRIDES
            .read()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        overrides
            .iter()
            .find(|(id, _)| id == target)
            .map(|(_, entry)| entry.clone())
    }

    /// Active revision for a custom effect type (`0` when no override is installed).
    #[inline]
    pub fn custom_effect_revision(type_id: TypeId) -> u64 {
        if Self::generation() == 0 {
            return 0;
        }
        Self::revision(&ShaderTargetId::CustomEffect(type_id))
    }

    /// Active WGSL override for a custom effect type.
    #[inline]
    pub fn custom_effect_source(type_id: TypeId) -> Option<ShaderOverride> {
        if Self::generation() == 0 {
            return None;
        }
        Self::current(&ShaderTargetId::CustomEffect(type_id))
    }

    /// Resolves `base` with any active live WGSL override for `type_id`.
    /// When no override exists, returns `base` unchanged with a single relaxed atomic check.
    #[inline]
    pub fn apply_custom_effect_override(
        type_id: TypeId,
        base: Option<Arc<ShaderEffectDescription>>,
    ) -> Option<Arc<ShaderEffectDescription>> {
        if Self::generation() == 0 {
            return base;
        }
        let base = base?;
        let Some(override_entry) = Self::custom_effect_source(type_id) else {
            return Some(base);
        };
        let mut updated = (*base).clone();
        updated.wgsl = Cow::Owned(override_entry.source.to_string());
        // Clear build-time translated GLSL so stale precompiled stages are not served.
        updated.glsl = None;
        Some(Arc::new(updated))
    }

    /// Installs a new live WGSL source for `target`, bumps the monotonic revision,
    /// and notifies all active renderer/artboard listeners.
    pub fn install(target: ShaderTargetId, wgsl: impl Into<Arc<str>>) -> ShaderReloadReceipt {
        let source: Arc<str> = wgsl.into();
        let source_hash = Self::source_hash(&source);
        let revision = SHADER_RELOAD_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        let current = ShaderOverride {
            revision,
            source_hash,
            source,
        };
        let previous = {
            let mut overrides = SHADER_OVERRIDES
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            if let Some((_, slot)) = overrides.iter_mut().find(|(id, _)| *id == target) {
                Some(std::mem::replace(slot, current.clone()))
            } else {
                overrides.push((target.clone(), current.clone()));
                None
            }
        };
        notify_listeners(&target, revision);
        ShaderReloadReceipt {
            target,
            previous,
            current,
            revision,
        }
    }

    /// Restores `target` to `previous` (or removes the override if `None`), bumping
    /// the revision so GPU backends cleanly roll back to the prior shader source.
    pub fn restore(target: ShaderTargetId, previous: Option<ShaderOverride>) -> u64 {
        let revision = SHADER_RELOAD_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
        {
            let mut overrides = SHADER_OVERRIDES
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            match previous {
                Some(mut restored) => {
                    restored.revision = revision;
                    if let Some((_, slot)) = overrides.iter_mut().find(|(id, _)| *id == target) {
                        *slot = restored;
                    } else {
                        overrides.push((target.clone(), restored));
                    }
                }
                None => {
                    overrides.retain(|(id, _)| *id != target);
                }
            }
        }
        notify_listeners(&target, revision);
        revision
    }

    /// Removes any active override for `target` and notifies listeners.
    pub fn clear(target: &ShaderTargetId) -> Option<ShaderOverride> {
        if Self::generation() == 0 {
            return None;
        }
        let removed = {
            let mut overrides = SHADER_OVERRIDES
                .write()
                .unwrap_or_else(|poisoned| poisoned.into_inner());
            overrides
                .iter()
                .position(|(id, _)| id == target)
                .map(|index| overrides.remove(index).1)
        };
        if removed.is_some() {
            let revision = SHADER_RELOAD_GENERATION.fetch_add(1, Ordering::AcqRel) + 1;
            notify_listeners(target, revision);
        }
        removed
    }

    /// Subscribes a thread-safe invalidation callback invoked whenever any shader target
    /// is installed, restored, or cleared.
    pub fn subscribe(
        listener: impl Fn(&ShaderTargetId, u64) + Send + Sync + 'static,
    ) -> ShaderReloadSubscription {
        let id = NEXT_LISTENER_ID.fetch_add(1, Ordering::Relaxed);
        let mut listeners = LISTENERS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        listeners.push((id, Arc::new(listener)));
        ShaderReloadSubscription { id }
    }
}

type ShaderListener = Arc<dyn Fn(&ShaderTargetId, u64) + Send + Sync>;

fn notify_listeners(target: &ShaderTargetId, revision: u64) {
    let snapshot: Vec<ShaderListener> = {
        let listeners = LISTENERS
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        listeners.iter().map(|(_, cb)| cb.clone()).collect()
    };
    for callback in snapshot {
        callback(target, revision);
    }
}

/// Validates arbitrary WGSL syntax and semantics via `naga` without touching any GPU device.
#[cfg(feature = "shader-effects")]
pub fn validate_wgsl_module(wgsl: &str) -> Result<naga::Module, ShaderValidationError> {
    let module = naga::front::wgsl::parse_str(wgsl).map_err(|error| ShaderValidationError {
        message: error.emit_to_string(wgsl),
    })?;
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::empty(),
    )
    .validate(&module)
    .map_err(|error| ShaderValidationError {
        message: error.emit_to_string(wgsl),
    })?;
    Ok(module)
}

/// Validates a `CustomEffect` WGSL body (`fn effect(coord: vec2<f32>) -> vec4<f32>` +
/// `struct Uniforms`) against `effect`'s exact uniform layout and binding ABI so live
/// GPU uniform buffers and bind groups stay 100% compatible across swaps.
#[cfg(feature = "shader-effects")]
pub fn validate_custom_effect_wgsl(
    base: &ShaderEffectDescription,
    effect: &ImmutableCustomEffect,
    wgsl_body: &str,
) -> Result<(), ShaderValidationError> {
    effect
        .check_shader_children()
        .map_err(|reason| ShaderValidationError {
            message: reason.to_owned(),
        })?;
    let mut candidate = base.clone();
    candidate.wgsl = Cow::Owned(wgsl_body.to_owned());
    let wrapped = candidate.wgsl_module();
    let module = validate_wgsl_module(&wrapped)?;

    for entry in [
        super::SHADER_WGSL_VERTEX_ENTRY,
        super::SHADER_WGSL_FRAGMENT_ENTRY,
    ] {
        if !module.entry_points.iter().any(|ep| ep.name == entry) {
            return Err(ShaderValidationError {
                message: format!("Missing required custom-effect entry point `{entry}`"),
            });
        }
    }

    let (_, variable) = module
        .global_variables
        .iter()
        .find(|(_, v)| {
            v.name.as_deref() == Some("uniforms") && v.space == naga::AddressSpace::Uniform
        })
        .ok_or_else(|| ShaderValidationError {
            message: "Missing `@group(0) @binding(0) var<uniform> uniforms: Uniforms`".into(),
        })?;

    let naga::TypeInner::Struct { members, span } = &module.types[variable.ty].inner else {
        return Err(ShaderValidationError {
            message: "`Uniforms` must be a WGSL struct".into(),
        });
    };

    let layout = effect.shader_uniform_layout();
    if members.len() != layout.len() {
        return Err(ShaderValidationError {
            message: format!(
                "Shader `Uniforms` field count ({}) does not match effect parameters ({})",
                members.len(),
                layout.len()
            ),
        });
    }

    for (member, (expected_name, expected_type)) in members.iter().zip(&layout) {
        use naga::{Scalar as S, TypeInner as T, VectorSize as V};
        let type_ok = match (&module.types[member.ty].inner, expected_type) {
            (T::Scalar(s), ShaderUniformType::Float) => *s == S::F32,
            (T::Scalar(s), ShaderUniformType::Int) => *s == S::I32,
            (T::Vector { size: V::Bi, scalar }, ShaderUniformType::Float2) => *scalar == S::F32,
            (T::Vector { size: V::Quad, scalar }, ShaderUniformType::Float4) => *scalar == S::F32,
            _ => false,
        };
        if member.name.as_deref() != Some(expected_name.as_str()) || !type_ok {
            return Err(ShaderValidationError {
                message: format!(
                    "Shader `Uniforms` field `{}` does not match expected ABI `{expected_name}` ({expected_type:?})",
                    member.name.as_deref().unwrap_or("<unnamed>")
                ),
            });
        }
    }

    // Verify padded uniform buffer size matches the original layout so GPU buffers need not reallocate.
    let expected_size = expected_uniform_block_size(&layout);
    let actual_size = (*span as usize).max(16).div_ceil(16) * 16;
    if actual_size != expected_size {
        return Err(ShaderValidationError {
            message: format!(
                "Shader `Uniforms` byte size ({actual_size}) differs from existing GPU buffer size ({expected_size})"
            ),
        });
    }

    Ok(())
}

#[cfg(feature = "shader-effects")]
fn expected_uniform_block_size(layout: &[(String, ShaderUniformType)]) -> usize {
    let mut at = 0usize;
    for (_, ty) in layout {
        let (size, align) = match ty {
            ShaderUniformType::Float | ShaderUniformType::Int => (4, 4),
            ShaderUniformType::Float2 => (8, 8),
            ShaderUniformType::Float4 => (16, 16),
        };
        at = at.div_ceil(align) * align;
        at += size;
    }
    at.max(16).div_ceil(16) * 16
}

/// Validates a `Scene3D` (`Viewport3D`) WGSL module against all required vertex,
/// fragment, and resolve entry points and uniform/texture resource bindings so
/// mesh vertex/index buffers, viewport uniform buffers, and textures stay intact.
#[cfg(feature = "shader-effects")]
pub fn validate_scene3d_wgsl(wgsl: &str) -> Result<(), ShaderValidationError> {
    let module = validate_wgsl_module(wgsl)?;
    let required_entries = [
        ("vs_main", naga::ShaderStage::Vertex),
        ("fs_main", naga::ShaderStage::Fragment),
        ("fs_gradient", naga::ShaderStage::Fragment),
        ("fs_gradient_texture", naga::ShaderStage::Fragment),
        ("fs_image", naga::ShaderStage::Fragment),
        ("vs_resolve", naga::ShaderStage::Vertex),
        ("fs_resolve", naga::ShaderStage::Fragment),
    ];
    for (name, stage) in required_entries {
        if !module
            .entry_points
            .iter()
            .any(|ep| ep.name == name && ep.stage == stage)
        {
            return Err(ShaderValidationError {
                message: format!("Missing required Scene3D {stage:?} entry point `{name}`"),
            });
        }
    }
    for (group, binding) in [(0, 0), (1, 0), (1, 1)] {
        let found = module.global_variables.iter().any(|(_, var)| {
            var.binding
                .is_some_and(|b| b.group == group && b.binding == binding)
                && var.space == naga::AddressSpace::Uniform
        });
        if !found {
            return Err(ShaderValidationError {
                message: format!(
                    "Missing required Scene3D uniform binding `@group({group}) @binding({binding})`"
                ),
            });
        }
    }
    Ok(())
}

/// Validates a GPU physics compute WGSL module against required compute entry points
/// and `@group`/`@binding` storage/uniform slots so resident particle/rigid buffers
/// and pre-built bind groups survive shader hot reload untouched.
#[cfg(feature = "shader-effects")]
pub fn validate_physics_wgsl(
    wgsl: &str,
    required_entries: &[&str],
    required_bindings: &[(u32, u32)],
) -> Result<(), ShaderValidationError> {
    let module = validate_wgsl_module(wgsl)?;
    for name in required_entries {
        if !module
            .entry_points
            .iter()
            .any(|ep| ep.name == *name && ep.stage == naga::ShaderStage::Compute)
        {
            return Err(ShaderValidationError {
                message: format!("Missing required compute entry point `{name}`"),
            });
        }
    }
    for &(group, binding) in required_bindings {
        let found = module.global_variables.iter().any(|(_, var)| {
            var.binding
                .is_some_and(|b| b.group == group && b.binding == binding)
        });
        if !found {
            return Err(ShaderValidationError {
                message: format!(
                    "Missing required compute resource binding `@group({group}) @binding({binding})`"
                ),
            });
        }
    }
    Ok(())
}

/// Required compute entry points and bindings for [`ShaderTargetId::PhysicsParticles`].
pub const PHYSICS_PARTICLE_ENTRIES: &[&str] =
    &["clear_grid", "integrate_and_hash", "resolve_collisions"];
pub const PHYSICS_PARTICLE_BINDINGS: &[(u32, u32)] =
    &[(0, 0), (0, 1), (0, 2), (0, 3), (0, 4), (0, 5)];

/// Required compute entry points and bindings for [`ShaderTargetId::PhysicsRigidBodies`].
pub const PHYSICS_RIGID_ENTRIES: &[&str] = &["integrate_bodies"];
pub const PHYSICS_RIGID_BINDINGS: &[(u32, u32)] = &[(0, 0), (0, 1), (0, 2), (0, 3)];
