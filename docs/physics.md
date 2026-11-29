# Hardware-Accelerated Physics Engine (`ferroui-physics`)

`ferroui-physics` (`src/FerroUI.Physics`) is a standalone, hardware-accelerated physics engine
crate designed for games, interactive user interfaces, spring/inertia animations, particle and
fluid simulations, robotics, and general 2D simulation.

## Architecture

| Module | Responsibility |
|---|---|
| `math` | `#[repr(C)]` SIMD/GPU-compatible `Vec2`, `Vec3`, `Rot2`, `Transform2D`, `Mat2`, `Aabb2`, `Ray2`. |
| `simd` | Hardware CPU SIMD kernels (ARM64 NEON, x86_64 AVX2/SSE2, portable scalar fallback) over Structure-of-Arrays (SoA) buffers. |
| `shapes`, `material` | `Circle`, `Box` (OBB), `Capsule`, `ConvexPolygon` (with monotone-chain hull), `Segment`, exact mass/inertia tensors, material combine modes, and 32-bit layer/group collision filtering. |
| `broadphase` | SAH Dynamic AABB Tree (BVH) with fat velocity-predicted AABBs and AVL rotations, plus a Uniform Spatial Hash Grid with linear construction and density-dependent neighbor traversal. |
| `narrowphase` | Exact analytic contact manifolds, SAT + Sutherland-Hodgman 2-point face clipping with persistent `FeatureId`s, GJK/EPA general convex fallback, and swept Continuous Collision Detection (CCD). |
| `joints` | `Distance`, `Spring`, `Revolute` (limits + motor), `Prismatic` (limits + motor), `Weld`, `Wheel` (suspension + drive motor), `Rope`, and `Target` (pointer drag), all supporting breakable force/torque thresholds and reaction diagnostics. |
| `solver`, `world` | Substepped Sequential Impulse / Soft-Step solver with warm-starting, Coulomb friction, positional stabilization, contact/joint island sleeping and wake propagation, deterministic `FixedTimestep`, spatial queries, force fields, and per-step profiling telemetry (`StepStats`). |
| `particles`, `gpu` | Shared particle interchange layout for CPU SIMD and `wgpu` GPU compute shaders (Metal / Vulkan / DX12 / WebGPU): 3-pass atomic spatial-hash particle solver (`clear_grid` → `integrate_and_hash` → `resolve_collisions`) plus persistent-buffer `GpuRigidBatchIntegrator`. Neighbor work depends on local density; heavily clustered inputs can approach quadratic work. |
| `softbody` | Extended Position-Based Dynamics (XPBD): tearable `ClothMesh` with structural/shear/bending constraints, stress heatmaps, and wind gusts, plus pressure-inflated area-preserving `SoftBody2D` jelly meshes. |
| `controller` | `CharacterController2D` with swept `shape_cast` move-and-slide, slope limits, coyote time, jump buffering, and dynamic box pushing. |
| `fracture`, `snapshot` | Radial convex shard fracturing (`fracture_body`) preserving mass and the rigid velocity field, and deterministic ring-buffer `WorldHistory` / `WorldSnapshot` for rollback and studio timeline scrubbing. |
| `ui` | Unconditionally stable closed-form analytical harmonic springs (`Spring1D`, `Spring2D`, `Spring3D`), `SpringChain`, `LayoutSpringGroup`, native-feel `InertiaScroller` (exponential decay, rubber-banding, bounce-back, magnetic detents), `MagneticSnap`, `GestureTracker`, and `DraggableCard`. |
| `ferroui` *(feature `ferroui`)* | Zero-layout-thrash FerroUI Visual & Logical tree physics bridge (`VisualPhysicsHost`, `VisualSpringDriver`, `DraggableVisual`, `start_ui_physics_timer`) updating persistent `MatrixTransform` render transforms (`O(active)`, zero layout passes, automatic weak cleanup). |
| `compositor` *(feature `ferroui`)* | Native integration into `ferroui-base`'s public `ICompositionSimulation` contract (`CompositorPhysicsSimulation`, `CompositorPhysicsController`) driving `CompositionVisual` transforms directly on `Compositor` (`MediaContext` clock, auto-idle) plus physics-driven WGSL/SkSL GPU shader effects (`PhysicsKineticGlassEffect`, `PhysicsImpactRippleEffect`). |

## Composition Engine & Multi-Mode Simulation Contract

`ferroui-base::rendering::composition` defines a domain-agnostic public simulation contract so any simulation mode — physics, springs, harmonic waves, audio-reactive, particles, or custom modes — plugs directly into FerroUI's `Compositor` and per-visual `Effect` / GPU shader pipeline without coupling `ferroui-base` to `ferroui-physics`:

- `ICompositionSimulation` + `SimulationMode` (`Physics`, `SpringDynamics`, `Harmonic`, `AudioReactive`, `Particles`, `Custom`)
- `Compositor::register_simulation(...) -> CompositionSimulationHandle` (pause/resume/wake/RAII detach, synced to `MediaContext` animation frames with automatic sleep on `SimulationStepResult::Idle`)
- `SimulationVisualPatch` & `SimulationTarget` (`Composition(Rc<CompositionVisual>)` or `Visual(Ref<Visual>)`) applying composition transforms (`translation`, `rotation_angle`, `scale`, `center_point`, `opacity`) and immutable GPU shader effects (`ImmutableCustomEffect`) with zero layout passes
- Built-in non-physics reference mode `HarmonicWaveSimulation` in `ferroui-base`, alongside `CompositorPhysicsSimulation`, `PhysicsKineticGlassEffect`, and `PhysicsImpactRippleEffect` in `ferroui-physics` (WGSL compiled to Metal MSL via `ferroui-quartz` / Vello, SkSL for Skia, and CPU reference).

A simulation claims only the UI visual properties it writes, so ordinary control
repaints preserve those values while unrelated properties continue to synchronize.
Releasing a UI target restores its saved handoff values and then its current
layout, styled properties, and composition facades. Ownership is per visual:
use one owning simulation for each UI visual, or use nested visual hosts when
independent simulations need separate lifetimes. `reset_to_identity` releases
all simulation property overrides on that UI visual, including claims made
through another `SimulationTarget` wrapping the same visual. Pure composition
targets keep identity-reset semantics.

## Features

- `simd` (default): enables architecture-native NEON / AVX2 / SSE2 kernels.
- `gpu`: enables `wgpu` compute shaders (`GpuPhysicsContext`, `GpuParticleSolver`, `GpuRigidBatchIntegrator`). Constructors return `None` when no compatible adapter is available; applications can then select the CPU solver. Native hosts can use synchronous construction/readback. Browser WebGPU hosts use asynchronous construction and resident buffers.
- `ferroui`: enables zero-layout-thrash bindings to apply rigid bodies, elastic home-springs, shockwaves, magnetic hover, tactile pops, error-shake, and drag-and-throw directly to any FerroUI `Visual` or `StyledElement` subtree.

## Quick Examples

### Rigid-Body World (Games & Interactive Canvases)

```rust
use ferroui_physics::prelude::*;

let mut world = PhysicsWorld::new(Vec2::new(0.0, 9.81));
world.add_body(BodyBuilder::static_body(Shape2D::rect(20.0, 1.0)).position((0.0, 10.0)));
let ball = world.add_body(
    BodyBuilder::dynamic(Shape2D::circle(0.5))
        .position((0.0, 0.0))
        .material(PhysicsMaterial::rubber()),
);
let stats = world.step(1.0 / 60.0);
let pos = world.body(ball).unwrap().position;
```

### UI Springs & Rubber-Band Inertia Scrolling

```rust
use ferroui_physics::ui::{InertiaScroller, Spring2D, SpringConfig};
use ferroui_physics::Vec2;

let mut card_pos = Spring2D::new(Vec2::ZERO, SpringConfig::bouncy());
card_pos.set_target(Vec2::new(240.0, 120.0));
let next = card_pos.step(1.0 / 60.0);

let mut scroller = InertiaScroller::new(0.0, 1200.0, 400.0);
scroller.begin_drag();
scroller.drag_by(-60.0); // rubber-band overscroll resistance
scroller.end_drag(0.0);  // springs smoothly back to 0.0
scroller.animate_to(400.0); // explicit, bounded paging/drawer target
scroller.jump_to(0.0);     // reset immediately and cancel drag/inertia
```

### Hardware-Accelerated GPU Particles

This synchronous example requires the `gpu` feature and a native host. The
browser-compatible resident API appears below.

```rust
use ferroui_physics::prelude::*;

let config = ParticleConfig::default();
let mut ps = ParticleSystem::new(config);
ps.spawn_grid(Aabb2::new(Vec2::new(1.0, 1.0), Vec2::new(8.0, 6.0)), 4096);

if let Some(mut gpu) = GpuParticleSolver::try_new(4096) {
    gpu.upload_particles(&ps.to_gpu_particles());
    let mut out = Vec::new();
    let stats = gpu.step_and_readback(&config, &[], 1.0 / 60.0, &mut out);
}
```

### Headless engine workbench

```sh
cargo run -p ferroui-physics --example physics-engine-workbench
```

This runnable example exercises moving-body CCD and replay, an offset-COM rotor,
reusable queries, full-turn rotational sweeps, and joint-island sleeping/waking
with reaction diagnostics. It needs neither GUI initialization nor a GPU.

## Interactive Sample App

Run the Fluent motion and simulation showcase (`samples/PhysicsSandbox`):

```sh
cargo run --profile fast-release -p physics-sandbox
```

## World lifecycle and spatial queries

`BodyHandle` and `JointHandle` are generational: removing a body invalidates its
handle and reclaims its attached joints. `PhysicsWorld::clear()` also advances
slot generations, so a stale handle cannot target an unrelated body created
after a reset. Keep handles rather than caching slot indices.

Mutable queries automatically synchronize the BVH after direct edits through
`body_mut()` or `bodies_mut()`, including static-body teleports. Immutable
`raycast()` remains correct between an edit and the next simulation tick: it
falls back to a body scan while the acceleration structure is dirty. For a batch
of edits followed by many rays, call `world.synchronize_queries()` once to restore
BVH acceleration. The final integrated positions are synchronized before `step()`
returns.

Collision and trigger events observe every substep. A short trigger crossing can
therefore emit both `Entered` and `Exited` in one frame, and `Started` reports the
closing speed before collision impulses are applied. Sleeping overlaps remain
contacts, and static/kinematic sensors still emit lifecycle events. Event buffers
are replaced by each valid `step()`; consume them before advancing again.

### Relative-motion CCD and shape distances

Bullet CCD advances both participants to the globally earliest impact, resolves
normal and friction impulses using both masses/inertias, and continues through
the remaining substep. Swept broadphase bounds include moving obstacles and
rotation. A fast moving target is not frozen at its final pose. Angular motion
uses unwrapped displacement, so a full turn is visible even when the endpoint
orientations match. Offset shapes rotate around their mass centers.

`shape_distance()` returns closest surface witnesses and separation for convex
shapes. `swept_contact_motion()` accepts a `ShapeSweep` for each body, including
linear displacement of its mass center, unwrapped angular displacement, and local
mass center. It returns a `SweepHit` containing fraction, normal, and contact
witness. `SweepHit::status` distinguishes a proven impact from a conservative
numeric limit; the latter is a safe stopping fraction and must not be treated as
permission to advance the remainder. Departing rotational touches continue
searching for later re-entry; bounded departure probes keep geometric movement
within the contact tolerance. `swept_contact_relative()` / `swept_toi_relative()` remain convenient
endpoint-transform APIs: their rotation follows the shortest arc because
endpoint rotations alone cannot encode a full revolution.

The world bounds CCD work to 128 events per substep. Exhausting that budget or
encountering a conservative numeric limit leaves positions at the last safe time. `StepStats::ccd_clamped_substeps` and
`ccd_unadvanced_seconds` expose this condition so an application can reduce its
fixed timestep or split an unusually dense impact sequence. This is a conservative
fallback, not an unchecked final integration. Initially penetrating pairs are
handled by the discrete contact solver. Bullet CCD applies to dynamic, non-sensor
bodies marked with `bullet(true)`; shape sweeps operate on convex shapes.

`point_query_into()` and `aabb_query_into()` reuse caller-owned vectors;
`point_query_visit()` and `aabb_query_visit()` stream hits without an intermediate
result allocation. `ShapeCastHit::status` exposes the same impact/conservative-limit
distinction as the low-level sweep. Shape casts traverse the BVH near-to-far and clip remaining
traversal to the closest exact hit. Oversized velocity/sweep bounds shrink with
hysteresis after a body slows down. The original vector-returning methods remain available.
`closest_point()` projects onto the solid shape: a point already inside has zero
distance. A zero-radius query and an exact boundary-distance hit are accepted.

### Centers of mass, wake propagation, and constraints

`RigidBody::position` is the world position of the local shape/joint-anchor origin.
`local_center_of_mass` records the shape-space centroid and
`world_center_of_mass()` gives its world-space location. `linear_velocity`
describes that mass center; `inertia` is measured about it. Integration, point
forces/impulses, joint Jacobians, CCD, render interpolation, and fracture all use
this convention. Editing a shape then calling `recompute_mass_properties()`
preserves its instantaneous rigid velocity field. `compute_mass_properties()`
still returns inertia about the shape origin; use
`compute_centered_mass_properties()` when you need centroidal inertia directly.

Convex hull construction preserves every hull vertex up to
`MAX_CONVEX_POLYGON_VERTICES` (256). Larger hulls are rejected explicitly instead
of silently losing silhouette detail. Translated `f64` polygon integration
preserves small valid masses and inertias even when the local origin is distant.

Non-sensor contacts and unbroken joints form dynamic-body islands. Waking one
member wakes its constrained neighbors before solving; every member must meet
the sleep thresholds before an island sleeps. Static/kinematic anchors do not
merge unrelated islands. Moving or edited anchors, active motors, and members
with sleeping disabled keep their islands awake. Body/joint edits, joint removal,
new overlapping static geometry, and force-field changes wake affected bodies.
A zero force or impulse applied directly to a body preserves its sleep progress;
requesting mutable world access deliberately wakes it because the edit is opaque.

Distance and spring configurations share `JointKind::Distance`. All joints expose
`with_break_force()` and `with_break_torque()`; thresholds are checked after the
substep's complete velocity iteration loop, so temporary coupling impulses do not
cause false failures. `reaction_force(inverse_substep_dt)` reports the world-space
load on body B (on body A for a Target). `reaction_torque(inverse_substep_dt)`
reports the pure angular constraint load, excluding the anchor-force moment
`r × F`; Distance, Rope, and Target therefore report zero pure torque. Pass the
inverse duration of the solve that produced the stored impulses, including the
breaking substep for a broken joint. Changing the world's later timestep does not
change the retained impulse diagnostics.

Force and motor limits apply to the accumulated impulse within a substep.
Predictive unilateral limits prevent fast translation/rotation from crossing a
limit before it becomes active; equal bounds lock the coordinate. Rope constraints
release accumulated tension when slack. A target with zero maximum force exerts
no force.

Joint failure releases its collision exclusion before that substep's CCD pass.
Contact restitution captures the incoming velocities for all manifolds before
warm-start impulses modify shared bodies. Cached contact impulses scale with
changes in substep duration and remain bounded by the current friction coefficient.

## Rewind and rollback

```rust
use ferroui_physics::prelude::*;

let mut world = PhysicsWorld::default();
let original = world.add_body(BodyBuilder::dynamic(Shape2D::rect(2.0, 2.0)));
let before = WorldSnapshot::capture(&world, 0);
let shards = fracture_body(&mut world, original, Vec2::ZERO, 3.0);
before.restore(&mut world);
assert!(world.body(original).is_some());
assert!(shards.iter().all(|handle| world.body(*handle).is_none()));
```

A snapshot owns complete rigid-body and joint slot state, generations and free
lists, pending forces, gravity/solver configuration, force fields, active contacts,
warm-start impulses, pending edit/wake state, and the previous substep duration. Restore removes objects created in the abandoned future
and reinstates objects removed or fractured since capture. The public `bodies` and
`joint_broken` arrays provide compact inspector summaries. Particle systems,
cloth/soft-body objects, and application-owned state live outside `PhysicsWorld`
and must be recorded separately if the application needs to rewind them.

BVH nodes and per-step scratch storage are rebuilt/reused instead of copied into
every snapshot. Stored memory is proportional to body slots, joint slots, and
contacts per frame, including shape/material data. `WorldHistory::new(capacity)`
retains at most the requested number of frames (minimum one), drops the oldest
frame when full, and truncates the redo branch when recording after a rewind.
Choose capacity according to the scene's population and desired history duration.

Broadphase pairs use a stable index order, and warm-start state is restored for
repeatable stepping on the same build and target. Bit-identical replay across
different architectures or CPU/GPU solvers is not guaranteed.

## Hot-path storage and numeric behavior

The world retains contact preparation buffers across substeps; box/box SAT uses
inline polygon storage. CPU particles visit neighbors directly from a retained spatial-hash entry arena. Cell
heads/tails preserve insertion order without a heap vector per cell; clearing
reuses capacity without retaining every coordinate ever visited.
Ray traversal normally uses an inline stack, spilling only for unusually deep
trees. These changes remove recurring allocations without changing public world
or particle stepping APIs.

GPU neighbor traversal checks exact cell coordinates in each hash bucket and
visits the complete chain. Hash collisions cannot count the same neighbor more
than once, and dense cells no longer silently discard all entries beyond a fixed
48-particle limit. CPU and GPU share data layouts and physical parameters, but the
CPU sequential contact pass and GPU parallel pass are different numerical
methods; compare invariants and tolerances rather than exact particle positions.

UI inertia uses the analytical integral of exponentially decaying velocity, so
free-motion distance agrees across frame rates. Invalid/non-finite elapsed times
are ignored by springs, inertia, world stepping, and particle stepping; an invalid
fixed-step duration resets the accumulator without entering a loop.

### GPU-resident simulation

The renderer can consume particle/rigid buffers directly, avoiding a synchronous
readback every frame:

```rust
use ferroui_physics::prelude::*;

async fn create_resident_particles() -> Option<GpuParticleSolver> {
    let mut gpu = GpuParticleSolver::try_new_async(4096).await?;
    let initial = [GpuParticle {
        pos: [2.0, 2.0],
        vel: [1.0, 0.0],
        ..Default::default()
    }];
    if !gpu.try_upload_particles(&initial) {
        return None;
    }
    Some(gpu)
}

fn simulate_frame(gpu: &mut GpuParticleSolver, config: &ParticleConfig, dt: f32) {
    gpu.step_gpu(config, &[], dt);
    // The renderer binds gpu.particle_buffer() on gpu.context().device,
    // then submits its rendering pass after the compute work on the same queue.
}
```

`GpuRigidBatchIntegrator` has the corresponding `upload_bodies()`, `step_gpu()`,
`body_buffer()`, `aabb_buffer()`, and `context()` APIs. Uploaded dynamic forces are
consumed once. This is a rigid-body integration and AABB kernel; the world's full
contact/joint solver remains on the CPU.

On native targets, `readback_particles()` / `readback_bodies()` explicitly copy
resident results back when required. `step_and_readback()` and
`integrate_batch_into()` combine compute and readback in one submission; the
latter reuses caller-owned AABB storage. Both rigid readback mappings must succeed
before body records change. Browser hosts use async construction and direct GPU
buffers; blocking constructors/readback are unavailable there. The `gpu` feature
enables WebGPU for `wasm32-unknown-unknown`. Upstream wgpu does not provide its
WebGPU backend for Emscripten. Browser profiling uses `web-time` instead of the
unsupported `std::time::Instant` implementation. Particle resident `step_us`
measures CPU submission time, not GPU execution duration.

Obstacle buffers grow and retain capacity; obstacles beyond the original 64-entry
limit are no longer discarded. Capacity growth respects the actual device
allocation, storage-binding, and workgroup limits. `max_particle_count()`,
`max_obstacle_count()`, and `max_body_count()` report those bounds;
`try_upload_particles()` and `upload_bodies()` reject oversized requests before
changing resident state. `try_with_context()` accepts a renderer-owned context
fallibly; the legacy `with_context()` retains its documented preconditions.
Android enables Vulkan/GLES backends alongside the native platform backends. Final particle projection enforces obstacles and
world bounds after neighbor correction. Particle configurations, spawn regions,
and obstacles reject non-finite/invalid values before changing simulation state.
`ParticleConfig::validate()` reports the invalid field to the host.

### Soft bodies, fracture, and UI dynamics

Cloth tear brushes intersect the whole constraint segment. Degenerate links and
shape-center penetrations resolve deterministically, including swept crossings
of zero-thickness segments. Soft-body pressure is a target-area multiplier, handles either polygon winding,
and uses translated `f64` area accumulation. Its projection no longer allocates a
new gradient vector per step. Damping denotes velocity retention per 1/60 second
and is scaled for the actual step duration. `SoftBody2D::apply_impulse()` applies a
single total linear impulse; `apply_impulse_at_node()` addresses one node.

Fracture supports dynamic Box and Polygon parents and projects an external impact
inside the convex parent. It prepares all shards
before replacing it, and preserves the full partition, mass override, material,
flags, and rigid velocity field. With zero blast, it does not add artificial spin.
Pending force/torque is distributed across the resulting pieces. Invalid input
or an unsupported parent shape leaves the parent intact and returns no shards.

UI springs use stable closed forms with `f64` intermediate calculations, including
near-critical and heavily overdamped cases. Small nonzero stiffness and drag
retain their effects. Scrollers preserve subpixel rubber-band motion and do not
compress an existing overscroll again when grabbed. Gesture tracking replaces
duplicate timestamps, discards stale/invalid samples, and resets across a backward
clock. Magnetic snapping ignores non-finite anchors.

### Reproducing performance measurements

```sh
cargo bench -p ferroui-physics --profile fast-release --bench physics-step-allocations
cargo bench -p ferroui-physics --profile fast-release --bench physics-step-throughput
```

Both dependency-free harnesses run five rounds. The allocation harness counts
only measured loops after warmup. `alloc` and `realloc` each count as one request;
byte totals sum requested sizes and **are not peak or retained RAM**. It covers
256 awake boxes (240 steps), 2,048 CPU particles (120 steps), a 32-node soft body
(240 steps), and 512 shape casts through 256 static boxes.

The separate throughput harness has no counting allocator. Its workloads cover
an awake stack, 4,096 static terrain tiles with one moving body, CPU particles,
batches of 256 shape casts through 1,024 boxes, and a 65,536-lane rigid velocity
kernel. Run the two revisions on the same idle CPU with matching compiler,
profile, codegen-unit count, and runtime SIMD backend. Preserve the printed
checksums and compare medians. Whole-scene contact/restitution/viscosity fixes can
change trajectories and contact population; those timings are not identical-output
kernel comparisons.

#### Review measurements (29 November 2026)

Baseline: PR head `4a47defa6b93b5a3c6fc6a75bd99ddead1e5d9d3`, immediately
before this physics review. Both binaries use Rust 1.99.0 / LLVM 23.1.1,
x86-64 Linux with AVX2, `fast-release` (`opt-level=3`, LTO disabled), and one
code-generation unit. Both executable compiler stamps were checked. Runs were
pinned to CPU 0 with no concurrent builds: three baseline/revised pairs, alternating
the order between pairs, with five rounds per process (15 samples per workload
and revision). The table reports medians; timings are specific to this shared host.

| Workload | Baseline (µs) | Revised (µs) | Change |
|---|---:|---:|---:|
| 256 awake boxes, one step | 1,406.239 | 1,434.080 | 2.0% slower |
| 4,096 static tiles + one moving body, one step | 6,746.149 | 73.111 | 92.27× faster |
| 2,048 CPU particles, one step | 1,105.941 | 1,158.962 | 4.8% slower |
| 256 shape casts, one batch | 2,334.925 | 152.620 | 15.30× faster |
| 65,536 rigid velocity lanes, one call | 120.303 | 20.988 | 5.73× faster |

The terrain and SIMD checksums match. Shape-cast checksums differ by approximately
`9.54e-8` relative because the new distance/witness calculation resolves the exact
face contact. Stack and particle trajectories change with the restitution and
viscosity corrections; these are whole-workload timings, not equivalent-output
kernel comparisons. The revised dense fixtures measured 2.0% and 4.8% slower in
this run, respectively. The optimized paths therefore do not imply an across-the-board
throughput gain. Particle, soft-body, and shape-query allocation reductions are
independent measurements.

All five allocation rounds produced identical counts:

| Workload | Allocation requests: baseline → revised | Requested bytes: baseline → revised |
|---|---:|---:|
| 256 awake boxes, 240 steps | 3 → 2 | 67,616 → 34,848 |
| 2,048 CPU particles, 120 steps | 906 → 0 | 31,616 → 0 |
| 32-node soft body, 240 steps | 240 → 0 | 61,440 → 0 |
| 512 shape casts | 1,536 → 0 | 114,688 → 0 |

The remaining rigid-world requests grow retained contact-related storage after
warmup. Zero requests describe these warmed workloads, not arbitrary scene growth
or GPU driver allocations. Complete samples, checksums, and counts are preserved
in [throughput CSV](benchmarks/physics-throughput-2026-11-29.csv) and
[allocation CSV](benchmarks/physics-allocations-2026-11-29.csv).

#### Validation of this revision

- Scalar physics library: **154 passed**.
- Optimized SIMD physics library: **154 passed**.
- Physics library with all features: **177 passed**, including actual GPU
  compute/readback on Mesa llvmpipe (LLVM 19.1.7), GL backend.
- Headless engine workbench: passed its impact/replay, mass-center, query, sweep,
  and island/load assertions.
- `wasm32-unknown-unknown` with GPU and `aarch64-linux-android` with SIMD/GPU:
  compilation checks passed.
- Default desktop Motion Studio: compilation check passed.

The GPU adapter used for execution is software. Browser and Android device runtime,
ARM SIMD runtime, native Windows/macOS runtime, and physical Metal/DX12/Vulkan
hardware were not exercised by this validation.


Visual physics, spring-driver and draggable-visual bindings restore the previous
render transform when dropped or explicitly detached. If application code has
installed a newer transform in the meantime, cleanup preserves that override.
`VisualPhysicsHost::detach_visual(handle)` and `VisualSpringDriver::detach(id)`
support page/component teardown; repeat attachment of the same visual is
idempotent. After layout changes, call `refresh_rest_layout()` to refresh collider
sizes and home anchors. Pointer drag samples use input-event elapsed time rather
than render-frame timestamps.
