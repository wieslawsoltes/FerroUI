//! Transactional WGSL shader hot-reload target.
//!
//! Validates incoming WGSL modules with `naga` (syntax, type/semantic validation,
//! entry points, uniform struct field names/types/sizes, and bind-group layouts)
//! during `prepare()`, then publishes the override into [`ShaderHotReloadRegistry`]
//! on `commit()` and restores the exact prior state on `rollback()`.
//!
//! GPU backends (`FerroUI.Vello`, `FerroUI.Rendering3D`, `FerroUI.ProGPU`,
//! `FerroUI.ProGPU.Rust`, `FerroUI.Physics`, `FerroUI.Quartz`, `FerroUI.Direct2D`)
//! observe the target revision counter and swap only their compiled pipeline
//! objects while preserving resident GPU buffers, meshes, textures, and bind groups.

use crate::{PreparedReload, ReloadError, ReloadTarget};
use ferroui_markup_xaml::source_overlay::Sources;
use ferroui_rendering_contracts::media::effects::shader_hot_reload::{
    validate_custom_effect_wgsl, validate_physics_wgsl, validate_scene3d_wgsl,
    validate_wgsl_module, ShaderHotReloadRegistry, ShaderOverride, ShaderTargetId,
    PHYSICS_PARTICLE_BINDINGS, PHYSICS_PARTICLE_ENTRIES, PHYSICS_RIGID_BINDINGS,
    PHYSICS_RIGID_ENTRIES,
};
use ferroui_rendering_contracts::media::effects::{CustomEffect, ImmutableCustomEffect};
use std::rc::Rc;

enum ValidatorKind {
    CustomEffect(ImmutableCustomEffect),
    Scene3D,
    PhysicsParticles,
    PhysicsRigidBodies,
    ModuleOnly,
}

/// Reload adapter for a live WGSL shader document (`.wgsl`).
pub struct ShaderReloadTarget {
    uri: String,
    target: ShaderTargetId,
    validator: ValidatorKind,
    on_applied: Option<Rc<dyn Fn()>>,
}

impl ShaderReloadTarget {
    /// Creates a shader hot-reload target bound to a typed [`CustomEffect`] whose
    /// `Default` instance describes its uniform layout and child image count.
    pub fn for_custom_effect<T: CustomEffect + Default + 'static>(uri: String) -> Self {
        Self::for_custom_effect_instance(ImmutableCustomEffect::new(T::default()), uri)
    }

    /// Creates a shader hot-reload target bound to an [`ImmutableCustomEffect`] prototype.
    pub fn for_custom_effect_instance(effect: ImmutableCustomEffect, uri: String) -> Self {
        let target = ShaderTargetId::CustomEffect(effect.value_type_id());
        Self {
            uri: crate::document_key(&uri),
            target,
            validator: ValidatorKind::CustomEffect(effect),
            on_applied: None,
        }
    }

    /// Creates a shader hot-reload target for the 3D scene WGSL shader (`Viewport3D`).
    pub fn scene3d(uri: String) -> Self {
        Self {
            uri: crate::document_key(&uri),
            target: ShaderTargetId::Scene3D,
            validator: ValidatorKind::Scene3D,
            on_applied: None,
        }
    }

    /// Creates a shader hot-reload target for the GPU spatial-hash particle compute shader.
    pub fn physics_particles(uri: String) -> Self {
        Self {
            uri: crate::document_key(&uri),
            target: ShaderTargetId::PhysicsParticles,
            validator: ValidatorKind::PhysicsParticles,
            on_applied: None,
        }
    }

    /// Creates a shader hot-reload target for the GPU rigid-body compute integrator shader.
    pub fn physics_rigid_bodies(uri: String) -> Self {
        Self {
            uri: crate::document_key(&uri),
            target: ShaderTargetId::PhysicsRigidBodies,
            validator: ValidatorKind::PhysicsRigidBodies,
            on_applied: None,
        }
    }

    /// Creates a shader hot-reload target for a named application WGSL shader.
    pub fn named(name: impl Into<String>, uri: String) -> Self {
        Self {
            uri: crate::document_key(&uri),
            target: ShaderTargetId::Named(name.into()),
            validator: ValidatorKind::ModuleOnly,
            on_applied: None,
        }
    }

    /// Attaches a UI-thread callback invoked after the shader override is committed
    /// or rolled back (for example, to invalidate a host visual or artboard).
    pub fn on_applied(mut self, callback: impl Fn() + 'static) -> Self {
        self.on_applied = Some(Rc::new(callback));
        self
    }

    /// The target identifier updated in [`ShaderHotReloadRegistry`].
    pub fn target_id(&self) -> &ShaderTargetId {
        &self.target
    }

    fn validate_source(&self, wgsl: &str) -> Result<(), ReloadError> {
        let result = match &self.validator {
            ValidatorKind::CustomEffect(effect) => {
                let base = effect.shader().ok_or_else(|| {
                    ReloadError::Failed(format!(
                        "{}: CustomEffect `{}` does not provide a WGSL shader",
                        self.uri,
                        effect.name()
                    ))
                })?;
                validate_custom_effect_wgsl(&base, effect, wgsl)
            }
            ValidatorKind::Scene3D => validate_scene3d_wgsl(wgsl),
            ValidatorKind::PhysicsParticles => validate_physics_wgsl(
                wgsl,
                PHYSICS_PARTICLE_ENTRIES,
                PHYSICS_PARTICLE_BINDINGS,
            ),
            ValidatorKind::PhysicsRigidBodies => validate_physics_wgsl(
                wgsl,
                PHYSICS_RIGID_ENTRIES,
                PHYSICS_RIGID_BINDINGS,
            ),
            ValidatorKind::ModuleOnly => validate_wgsl_module(wgsl).map(|_| ()),
        };
        result.map_err(|err| ReloadError::Failed(format!("{}: {err}", self.uri)))
    }
}

struct ShaderChange {
    target: ShaderTargetId,
    wgsl: String,
    previous: Option<ShaderOverride>,
    committed: bool,
    on_applied: Option<Rc<dyn Fn()>>,
}

impl PreparedReload for ShaderChange {
    fn commit(&mut self) -> Result<(), ReloadError> {
        let receipt = ShaderHotReloadRegistry::install(self.target.clone(), self.wgsl.as_str());
        self.previous = receipt.previous;
        self.committed = true;
        crate::note_in_place_patch();
        if let Some(callback) = &self.on_applied {
            callback();
        }
        Ok(())
    }

    fn rollback(&mut self) {
        if self.committed {
            let previous = self.previous.take();
            ShaderHotReloadRegistry::restore(self.target.clone(), previous);
            self.committed = false;
            if let Some(callback) = &self.on_applied {
                callback();
            }
        }
    }
}

impl ReloadTarget for ShaderReloadTarget {
    fn documents(&self) -> Vec<String> {
        vec![self.uri.clone()]
    }

    fn prepare(&self, sources: Rc<Sources>) -> Result<Box<dyn PreparedReload>, ReloadError> {
        let wgsl = sources
            .get(&self.uri)
            .ok_or_else(|| ReloadError::Failed(format!("Missing WGSL source: {}", self.uri)))?;
        self.validate_source(wgsl)?;
        Ok(Box::new(ShaderChange {
            target: self.target.clone(),
            wgsl: wgsl.clone(),
            previous: None,
            committed: false,
            on_applied: self.on_applied.clone(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{HotReloadSession, ReloadStatus};
    use ferroui_rendering_contracts::media::effects::library::PixelateEffect;
    use std::cell::Cell;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;

    struct ClearGuard(ShaderTargetId);
    impl Drop for ClearGuard {
        fn drop(&mut self) {
            ShaderHotReloadRegistry::clear(&self.0);
        }
    }

    const VALID_PIXELATE_V1: &str = r#"
struct Uniforms {
    layer_size: vec2<f32>,
    layer_scale: f32,
    cell_size: f32,
}

fn effect(coord: vec2<f32>) -> vec4<f32> {
    let _u = uniforms.cell_size;
    return sample_content(coord);
}
"#;

    const VALID_PIXELATE_V2: &str = r#"
struct Uniforms {
    layer_size: vec2<f32>,
    layer_scale: f32,
    cell_size: f32,
}

fn effect(coord: vec2<f32>) -> vec4<f32> {
    let _u = uniforms.cell_size;
    let c = sample_content(coord);
    return vec4<f32>(c.g, c.r, c.b, c.a);
}
"#;

    #[test]
    fn custom_effect_wgsl_hot_reload_validates_abi_applies_in_place_and_rolls_back() {
        let _guard = ClearGuard(ShaderTargetId::custom_effect::<PixelateEffect>());
        let uri = "ferres://shaders/Pixelate.wgsl";
        let applied_hits = Rc::new(Cell::new(0usize));
        let hits_clone = applied_hits.clone();
        let listener_hits = Arc::new(AtomicUsize::new(0));
        let listener_clone = listener_hits.clone();
        let _sub = ShaderHotReloadRegistry::subscribe(move |target, _rev| {
            if *target == ShaderTargetId::custom_effect::<PixelateEffect>() {
                listener_clone.fetch_add(1, Ordering::Relaxed);
            }
        });

        let target: Rc<dyn ReloadTarget> = Rc::new(
            ShaderReloadTarget::for_custom_effect::<PixelateEffect>(uri.into())
                .on_applied(move || hits_clone.set(hits_clone.get() + 1)),
        );
        let mut session = HotReloadSession::new().with_in_place_patching(true);
        session
            .register_document(uri.into(), VALID_PIXELATE_V1.into())
            .unwrap();
        session.register_target(&target);

        // Apply valid v2 edit: passes naga & ABI checks, installs live override in place.
        session.submit(uri.into(), VALID_PIXELATE_V2.into());
        let outcome = session.apply_pending().unwrap();
        assert_eq!(outcome.status, ReloadStatus::Applied, "{outcome:?}");
        assert!(outcome.patched_in_place);
        assert_eq!(applied_hits.get(), 1);
        assert_eq!(listener_hits.load(Ordering::Relaxed), 1);

        let effect = ImmutableCustomEffect::new(PixelateEffect::default());
        let active_wgsl = effect.shader().unwrap().wgsl_module();
        assert!(active_wgsl.contains("vec4<f32>(c.g, c.r, c.b, c.a)"));

        // Uniform ABI mismatch (wrong field name) must fail in prepare() and leave v2 untouched!
        let bad_abi = VALID_PIXELATE_V2.replace("cell_size", "wrong_uniform");
        session.submit(uri.into(), bad_abi);
        let bad_outcome = session.apply_pending().unwrap();
        assert_eq!(bad_outcome.status, ReloadStatus::Failed);
        assert!(
            bad_outcome
                .diagnostic
                .as_deref()
                .unwrap_or("")
                .contains("cell_size"),
            "{bad_outcome:?}"
        );
        assert_eq!(applied_hits.get(), 1);
        assert!(effect
            .shader()
            .unwrap()
            .wgsl_module()
            .contains("vec4<f32>(c.g, c.r, c.b, c.a)"));

        // Late transaction failure rolls back the WGSL override to v2!
        session.submit(uri.into(), VALID_PIXELATE_V1.into());
        let rolled = session
            .apply_pending_with(|| Err(ReloadError::Failed("companion target failed".into())))
            .unwrap();
        assert_eq!(rolled.status, ReloadStatus::Failed);
        assert!(effect
            .shader()
            .unwrap()
            .wgsl_module()
            .contains("vec4<f32>(c.g, c.r, c.b, c.a)"));
    }

    #[test]
    fn physics_and_named_wgsl_targets_validate_entry_points_and_bindings() {
        let _guard_p = ClearGuard(ShaderTargetId::PhysicsParticles);
        let _guard_r = ClearGuard(ShaderTargetId::PhysicsRigidBodies);
        let _guard_n = ClearGuard(ShaderTargetId::Named("custom-post".into()));

        let valid_rigid = r#"
struct RigidUniforms { gravity: vec2<f32>, dt: f32, body_count: u32, };
struct Body { pos: vec2<f32>, };
struct Aabb { min_xy: vec2<f32>, max_xy: vec2<f32>, };
@group(0) @binding(0) var<uniform> params: RigidUniforms;
@group(0) @binding(1) var<storage, read_write> bodies: array<Body>;
@group(0) @binding(2) var<storage, read> radii: array<f32>;
@group(0) @binding(3) var<storage, read_write> aabbs: array<Aabb>;
@compute @workgroup_size(64)
fn integrate_bodies(@builtin(global_invocation_id) gid: vec3<u32>) {
    let i = gid.x;
    if (i < params.body_count) {
        let r = radii[i];
        let p = bodies[i].pos;
        aabbs[i] = Aabb(p - vec2<f32>(r, r), p + vec2<f32>(r, r));
    }
}
"#;
        let uri = "ferres://shaders/Rigid.wgsl";
        let target: Rc<dyn ReloadTarget> =
            Rc::new(ShaderReloadTarget::physics_rigid_bodies(uri.into()));
        let mut session = HotReloadSession::new().with_in_place_patching(true);
        session
            .register_document(uri.into(), valid_rigid.into())
            .unwrap();
        session.register_target(&target);

        let edited = format!("{valid_rigid}\n// tweak\n");
        session.submit(uri.into(), edited);
        let ok = session.apply_pending().unwrap();
        assert_eq!(ok.status, ReloadStatus::Applied, "{ok:?}");
        assert!(ok.patched_in_place);

        // Missing required binding (0, 3) must be rejected before touching GPU state.
        let missing_binding = valid_rigid
            .replace("@group(0) @binding(3) var<storage, read_write> aabbs: array<Aabb>;", "")
            .replace("aabbs[i] = Aabb(p - vec2<f32>(r, r), p + vec2<f32>(r, r));", "let _p = p;");
        session.submit(uri.into(), missing_binding);
        let rejected = session.apply_pending().unwrap();
        assert_eq!(rejected.status, ReloadStatus::Failed, "{rejected:?}");

        // Missing entry point must be rejected.
        let missing_entry = valid_rigid.replace("fn integrate_bodies", "fn wrong_entry");
        session.submit(uri.into(), missing_entry);
        let rejected_entry = session.apply_pending().unwrap();
        assert_eq!(rejected_entry.status, ReloadStatus::Failed, "{rejected_entry:?}");
    }
}
