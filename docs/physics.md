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

Use `SimulationVisualLease` for reversible, independently owned composition
properties. Each lease claims only the fields it writes; unrelated layout,
styled properties and composition facades continue to synchronize. Different
leases may animate different fields of the same visual. When they write the
same field, its last writer owns it, including writes of equal values. Releasing
an older lease cannot release a newer lease's ownership. The final owner restores
the original handoff value or the current UI source, while preserving a different
direct application write. Leases retain targets weakly and release an old backing
before claiming its replacement.

The unleased UI patch API remains a shared compatibility owner. Its
`SimulationTarget::reset_to_identity` releases that owner's fields, leaving
independent leases untouched; pure composition targets retain the legacy
identity-reset behavior. New simulations should keep a lease per target and use
`CompositionSimulationContext::apply_leased`. See
[UI-tree and compositor integration](#ui-tree-and-compositor-integration) for
lifecycle, coordinate-space and reflow contracts.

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

### Flux Relay: a complete control-based game

[`samples/FluxRelay`](../samples/FluxRelay/README.md) is a standalone magnetic
physics puzzle game. Capsules, machinery, switches, receiver docks and the game
shell are real FerroUI controls using the built-in WinUI theme. The game model
uses the same rigid bodies, CCD, sensors, force fields and joints as application
integrations, with a deterministic fixed-step loop and a UI-independent campaign.

```sh
# Standalone game.
cargo run --profile fast-release -p flux-relay

# The same game inside Motion Studio.
FERROUI_START_PAGE=game cargo run --profile fast-release -p physics-sandbox

# Game rules and actual physics solutions, without a window or UI dependencies.
cargo test -p flux-relay --no-default-features --lib
```

The control tree retains each moving object's identity and uses render transforms
for physics presentation. The sample documents how to keep hit testing, keyboard
input, pause/resume and component lifecycle coherent with a live simulation.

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

### Shared query selection and streamed results

`QueryFilter` applies the same layer/group rules to rays, points, AABBs, exact shape
overlaps, shape casts, and closest-point queries. Its flags independently select
static, kinematic and dynamic bodies, sensors and solids. `excluding(handle)` and
`excluding_bodies(&handles)` compare complete generational handles; a replacement
body reusing a removed body's slot is not accidentally excluded. The borrowed
exclusion slice needs no query allocation. `QueryFilter::ALL` includes sensors;
`QueryFilter::SOLIDS` is convenient for blocking movement or visibility tests.

```rust
use ferroui_physics::prelude::*;

let mut world = PhysicsWorld::new(Vec2::ZERO);
let actor = world.add_body(BodyBuilder::dynamic(Shape2D::circle(0.4)));
let filter = QueryFilter::SOLIDS.excluding(actor);
let ray = Ray2::new(Vec2::ZERO, Vec2::X);
let mut hits = Vec::with_capacity(32);
world.raycast_all_into(ray, 100.0, filter, &mut hits);

let mut triggers = Vec::with_capacity(16);
world.overlap_query_into(
    &Shape2D::circle(2.0), Transform2D::IDENTITY,
    QueryFilter::ALL.sensors_only(), &mut triggers,
);
```

`raycast()`, point and AABB query methods accept either `CollisionFilter` or
`QueryFilter`. Existing calls retain their behavior. `shape_cast_filtered()` and
`closest_point_filtered()` add shared selection without changing the original
solid-only convenience methods. `overlap_query()` / `_into()` / `_visit()` check
shape geometry after BVH selection, excluding AABB false positives. Corner-only
and collinear-segment touches may have no response manifold; a convex-distance
fallback includes those contacts using the distance routine's `1e-7` numeric
tolerance. Disjoint tight AABBs are excluded before either geometric test.

`raycast_all()` / `_into()` sort hits by parameter and then handle; `_into()` keeps
caller capacity. `raycast_visit()` streams spatial traversal order and stops when
the callback returns `false`. Nearest queries resolve equal hits by handle,
including exact endpoints. `Ray2::new()` normalizes directions, so `toi` is a world
distance. Explicit non-unit directions keep their parametric meaning:
`hit.point == ray.point_at(hit.toi)`. Scene ray traversal uses prepared `f64`
reciprocals so very small nonzero directions are not mistaken for parallel rays.
Solid rays starting inside or on the surface do not report an entry hit.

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

Joint Jacobians, effective masses, limits and compliance terms are prepared once
per substep and retained in reusable solver scratch. Accumulated joint impulses
persist across solves, scale with the actual solve duration, and are invalidated
when definitions, endpoints, inverse mass/inertia or local centers change.
Snapshots include that cache identity. `last_solve_dt()` identifies the duration
of the stored reaction; sleeping or broken joints retain their diagnostics until
they are solved again. A pure origin rebase shifts cached Target definitions while
preserving their warm-start impulses.

Two-point contact manifolds solve their normal loads as a coupled 2×2 unilateral
system. The active-set solve considers both contacts, either single contact, and
complete release; dependent or ill-conditioned rows fall back to scalar solving.
Friction follows the normal solve and is bounded by the current normal load, so a
new contact receives friction even with one velocity iteration. Positional
stabilization remains separate from velocity response.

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

### Origin shifting with rollback history

`world.shift_origin(offset)` subtracts `offset` from world positions, previous
positions used for interpolation, joint targets, force fields, contact points and
event points. It updates BVH bounds and tight shape bounds without waking bodies
or changing handles, velocities, local anchors, local geometry or stored impulses.
This is an O(bodies + joints + contacts + BVH nodes) operation; it is intended for
occasional coordinate rebasing, not every simulation step.

Use `history.shift_origin(&mut world, offset)` when a timeline exists. It validates
the live world and every retained frame first, then rebases both as one operation,
preserving the cursor, tick numbers and redo branch. Individual snapshots have
`shift_origin()` as well. A nonfinite offset or overflowing resulting coordinate
returns `OriginShiftError` before changing any state.

Keep the accumulated global origin in host-owned high-precision coordinates.
Rebase before large `f32` positions lose useful resolution: shifting cannot recover
rounding that already occurred. Particle systems, cloth/soft bodies, render
cameras and other host-owned coordinates need the corresponding host-side rebase.
The headless workbench demonstrates rebasing a target-joint scene and its history,
then verifies replay after a timestep change.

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
buffers or the nonblocking snapshot API below; blocking constructors/readback are
unavailable there. The `gpu` feature
enables WebGPU for `wasm32-unknown-unknown`. Upstream wgpu does not provide its
WebGPU backend for Emscripten. Browser profiling uses `web-time` instead of the
unsupported `std::time::Instant` implementation. Particle resident `step_us`
measures CPU submission time, not GPU execution duration.

`request_readback_particles()` / `poll_readback_particles()` and
`request_readback_bodies()` / `poll_readback_bodies()` support native event loops
and browser WebGPU. A request queues a snapshot; polling reports
`GpuReadbackStatus::{Idle, Pending, Ready { count }, Failed(error)}`. Pending polls
leave output vectors unchanged. Return to the browser event loop between polls
so mapping callbacks can run. Ready polls copy and consume the request.

Each request retains its original count and staging buffers. Later simulation,
uploads and capacity growth cannot replace the requested snapshot. Only one
request per solver may be active; `cancel_readback()` invalidates old callbacks
before unmapping. The two rigid mappings commit body and AABB output together.
`GpuReadbackError` reports mapping or device-poll failures. Uploading rigid bodies
invalidates their AABBs until a successful integration; `aabbs_valid()` exposes
that condition and readback rejects mismatched body/bounds generations.

```rust
use ferroui_physics::prelude::*;

fn collect_snapshot(gpu: &mut GpuParticleSolver, output: &mut Vec<GpuParticle>) {
    match gpu.poll_readback_particles(output) {
        GpuReadbackStatus::Idle => { gpu.request_readback_particles(); }
        GpuReadbackStatus::Pending => {} // Continue the event loop; do not spin.
        GpuReadbackStatus::Ready { count } => assert_eq!(output.len(), count),
        GpuReadbackStatus::Failed(error) => eprintln!("Snapshot failed: {error}"),
    }
}
```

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

The CPU particle path checks public SoA buffer lengths before integrating. An
inconsistent layout leaves simulation state unchanged; `has_consistent_layout()`
and `try_write_gpu_particles()` expose validation to hosts that edit buffers
directly. Radius validation follows the shared CPU/WGSL squared-distance
arithmetic: both squared radius and squared diameter must be finite and normal
`f32` values, approximately `sqrt(MIN_POSITIVE)..=sqrt(MAX)/2`. Expanded particle
plus obstacle radii are checked too. Unsupported sizes are rejected before CPU
integration or GPU writes, rather than allowing an overflow to create NaNs.

### Soft bodies, fracture, and UI dynamics

Cloth tear brushes intersect the whole constraint segment. Degenerate links and
shape-center penetrations resolve deterministically. Cloth and soft-body nodes
use configurable collision disks (`collision_radius`) and layer/group selection
(`collision_filter`). Sweeps find the earliest obstacle across circles, boxes,
capsules, convex polygons and zero-thickness segments. Up to four collision
advances per node/substep bound repeated-bounce work; remaining travel is discarded
at a conservative limit. Depenetration corrects positions without turning overlap
depth into launch velocity. Response uses obstacle material and surface velocity;
the supplied rigid bodies remain one-way obstacles at their supplied transforms.
Soft-body pressure is a target-area multiplier, handles either polygon winding,
and uses translated `f64` area accumulation. Its projection no longer allocates a
new gradient vector per step. Damping denotes velocity retention per 1/60 second
and is scaled for the actual step duration. `SoftBody2D::apply_impulse()` applies a
single total linear impulse; `apply_impulse_at_node()` addresses one node.

The character controller stops conservatively at an unproven sweep limit instead
of classifying or pushing a body from that result. Optional `step_height` and
`ground_snap_distance` default to zero. Stepping requires existing ground support,
clear lift and forward paths, and a walkable landing; snapping preserves support
without canceling upward jumps or attaching unsupported falls to a remote floor.
`CharacterMoveResult` reports `stepped_up`, `snapped_to_ground` and `motion_limited`.
The Motion Studio character scene demonstrates stairs and descending support.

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
(240 steps), 256 distance joints (240 steps), and 512 shape casts through 256 static boxes.

The separate throughput harness has no counting allocator. Its workloads cover
an awake stack, 4,096 static terrain tiles with one moving body, CPU particles,
batches of 256 shape casts through 1,024 boxes, and a 65,536-lane rigid velocity
kernel. The follow-up adds 256 distance joints arranged in 16 loaded chains and batches
of 256 rays through 1,024 circles. Run the two revisions on the same idle CPU with matching compiler,
profile, codegen-unit count, and runtime SIMD backend. Preserve the printed
checksums and compare medians. Whole-scene contact/restitution/viscosity fixes can
change trajectories and contact population; those timings are not identical-output
kernel comparisons.

#### First review measurements (29 November 2026)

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

#### Follow-up measurements (29 November 2026)

Baseline: the previous published PR revision
`b7d3956cbac41abb2da9fa18858a6b17abb34997`. Both revisions use the extended
throughput/allocation harness sources from this follow-up. Compiler stamps match
Rust 1.99.0 / LLVM 23.1.1; both use AVX2, `opt-level=3`, one code-generation unit,
unwinding and disabled LTO. These are controlled `fast-release` development-profile
measurements; the shipping `dist` profile was not measured. Runs were pinned to
CPU 0 with no concurrent builds: three pairs in alternating order, five rounds
per process, giving 15 samples per workload/revision. Values below are medians on
this shared host; a positive time change is slower.

| Workload | Previous PR (µs) | Follow-up (µs) | Time change |
|---|---:|---:|---:|
| 256 awake boxes, one step | 1,469.950 | 824.393 | -43.9% |
| 4,096 static tiles + one mover, one step | 73.205 | 86.152 | +17.7% |
| 2,048 CPU particles, one step | 1,190.514 | 1,180.953 | -0.8% |
| 256 shape casts, one batch | 147.906 | 161.555 | +9.2% |
| 65,536 rigid velocity lanes, one call | 22.283 | 21.717 | -2.5% |
| 256 distance joints in 16 chains, one step | 236.986 | 259.045 | +9.3% |
| 256 raycasts, one batch | 64.522 | 63.601 | -1.4% |

The stack is 1.78× faster (43.9% less step time). A separate stage profile shows
its steady contact population changing from about 379 manifolds / 690 points to
256 manifolds / 512 points after the coupled normal solve. Stack and joint-chain
checksums therefore change; these measure the complete corrected simulations,
not equivalent-output kernels. The one-iteration chain and symmetric-contact
regressions separately check convergence and response accuracy.

Terrain, particle, shape-cast and rigid-SIMD checksums match the baseline.
The ray checksum changes from `88473.593750000` to `88473.601562500` after the
more stable analytic intersection calculation. All sampled checksums are finite
and repeat within each revision. Timings vary between rounds; the remaining
small gains and the terrain/cast/joint regressions are reported as observed,
without claiming a universal throughput improvement. The extra joint state and
query validation retain their documented correctness/selection contracts.

All five allocation rounds agree:

| Workload | Allocation requests: previous → follow-up | Requested bytes: previous → follow-up |
|---|---:|---:|
| 256 awake boxes, 240 steps | 2 → 0 | 34,848 → 0 |
| 2,048 CPU particles, 120 steps | 0 → 0 | 0 → 0 |
| 256 distance joints, 240 steps | 0 → 0 | 0 → 0 |
| 32-node soft body, 240 steps | 0 → 0 | 0 → 0 |
| 512 shape casts | 0 → 0 | 0 → 0 |

The stack now stays within retained capacity after warmup. Prepared joint rows
share one retained arena. These are measured warmed workloads; scene growth,
GPU drivers and snapshot capture can allocate. Full samples and checksums are in
[follow-up throughput CSV](benchmarks/physics-followup-throughput-2026-11-29.csv)
and [follow-up allocation CSV](benchmarks/physics-followup-allocations-2026-11-29.csv).

#### Validation of this revision

- Scalar physics library: **194 passed**.
- Optimized SIMD physics library: **194 passed**.
- Physics library with all features: **221 passed**, including actual GPU
  asynchronous snapshots, cancellation/failure recovery and compute/readback on Mesa llvmpipe (LLVM 19.1.7), GL backend.
- Headless engine workbench: passed its impact/replay, mass-center, query, sweep,
  island/load, filtered-selection and origin-rebased timeline assertions.
- `wasm32-unknown-unknown` with GPU and `aarch64-linux-android` with SIMD/GPU:
  compilation checks passed.
- Default desktop Motion Studio, including the updated stair/snap character course:
  compilation check passed.
- 40 new shared CPU tests and 4 new GPU-only tests since the previous PR revision.
- Crate metadata, README, private-reference, Android thread-local, Rust formatting
  and diff-whitespace checks: passed.

The GPU adapter used for execution is software. Browser and Android device runtime,
ARM SIMD runtime, native Windows/macOS runtime, and physical Metal/DX12/Vulkan
hardware were not exercised by this validation.


## UI-tree and compositor integration

Enable the `ferroui` feature to animate the application's actual controls. The
render-transform bridge and compositor integration serve different lifetimes and
coordinate contracts; both preserve the control tree, editing, focus and routed
input. Their implementations are
[`ferroui_bridge.rs`](../src/FerroUI.Physics/src/ferroui_bridge.rs) and
[`compositor_integration.rs`](../src/FerroUI.Physics/src/compositor_integration.rs).

### Rooted coordinates and live tree selection

Use `VisualPhysicsHost::with_root(&root, pixels_per_meter)` when selected controls
have different parents. Body positions, pointer coordinates and container bounds
then share the root's DIPs. The bridge maps each parent's invertible affine
transform into that space, including translation, zoom, rotation, mirroring and
shear. It includes the control's existing transform and origin in the collider
and presentation basis, without reading its own simulated transform back into
the layout home. Transformed boxes use their actual convex geometry; the circular
option uses a centered circle contained in the transformed rectangle.

`VisualPhysicsHost::new(pixels_per_meter)` keeps the shared-parent coordinate
contract. Use a rooted host for reparenting within one workspace; an unrooted
binding is released when its established parent changes. Rooted selection
requires descendants with arranged bounds or explicit fallback bounds.
`try_attach_visual` returns `None` for invalid layout, disconnected nodes,
noninvertible or perspective transforms, and overlapping ancestor/descendant
selections. `attach_visual` is the asserting variant for validated inputs.

For live collections, reconcile the complete intended selection after its
membership changes:

| API | Authoritative selection |
|---|---|
| `sync_visuals(visuals, options)` | An explicit application-selected sequence of visuals. |
| `sync_visual_children(container, options)` | Direct children of a visual container. |
| `sync_logical_children(container, options)` | Direct logical children that are visuals. |
| `sync_logical_subtree(root, predicate, options)` | The first matching visual along each logical path below the root. Matched visual subtrees are not traversed again. |

Logical selection is useful for named application rows and content while visual
selection follows the rendered hierarchy, which can include template structure.
A matching nonvisual logical element does not hide its visual descendants.
Selecting a control together with one of its visual ancestors is rejected to
avoid applying independent rigid transforms along the same path.

```rust
use ferroui_base::{Ref, StyledElement, Visual};
use ferroui_physics::prelude::*;

fn create_dispatch_host(
    coordinate_root: &Ref<Visual>,
    logical_root: &StyledElement,
) -> VisualPhysicsHost {
    let mut host = VisualPhysicsHost::with_root(coordinate_root, 64.0);
    host.sync_logical_subtree(
        logical_root,
        &|element| element.name().is_some_and(|name| name.starts_with("DispatchRow")),
        VisualBodyOptions {
            fixed_rotation: true,
            ..VisualBodyOptions::elastic_card(6.0, 0.95)
        },
    );
    host
}
```

Every `sync_*` call replaces that host's selection, retaining surviving body
handles, velocities and configuration. Options apply to new bindings. Removed
controls release their bodies, joints and transforms even when an undo history
or recycling pool still holds the control alive. Use separate hosts for separate
authoritative selections. `VisualTreeSyncStats` reports added, retained, removed
and skipped items; retry skipped unarranged items after layout. Reconciliation
walks and selection buffers belong on collection/layout changes rather than an
unconditional per-frame tree walk. The `attach_*` helpers remain additive.

### Transform ownership, input and cleanup

`VisualPhysicsHost`, `VisualSpringDriver` and `DraggableVisual` install persistent
render transforms through `set_current_value`, preserving property bindings and
style sources. They compose motion with the previous transform and its origin.
Mutable source transforms remain observed. Cleanup restores only the transform
and origin still owned by the binding, so a newer application override survives.
Tree detachment, lost ownership and invalid geometry are detected before further
writes. Bindings hold visuals weakly; explicit `detach_visual`, `detach`, or
controller disposal supports immediate component teardown.

Source restoration uses `FerroObject::restore_current_value`: local inputs are
restored without disposing their bindings, while styles, animation, inheritance
and defaults are reevaluated from their live sources. Removing a style or ending
an animation after physics detaches therefore exposes the current underlying
value, including a local value changed while an animation was active. Intentional
current-value overrides that preceded physics are restored as overrides.

The render-transform bridge owns one render-transform property per visual. Put
independent rigid motion and presentation springs on nested wrappers, as the
dispatch sample does. Composition leases can instead own different composition
fields on the same visual.

Prefer body-routed dragging when FerroUI has already hit-tested a drag header:

```rust
fn begin_card_drag(
    host: &mut VisualPhysicsHost,
    card: &Visual,
    pointer_in_root_dips: Vec2,
) -> bool {
    host.body_for_visual(card).is_some_and(|body| {
        host.begin_body_drag_px(body, pointer_in_root_dips)
    })
}
```

This avoids a second spatial pick against a rigid wrapper when its child is
temporarily offset by an entrance or reflow spring. Convert pointer positions to
the host root before calling `update_pointer_drag_px`, and release the target
joint with `end_pointer_drag`. The convenience `begin_pointer_drag_px` picks only
eligible bound controls and respects visual stacking; hidden controls are not
picked. The input handler owns pointer capture and must release it on normal
completion, cancellation and component teardown.

For a dockable control, `DraggableVisual` uses parent-space offsets and
input-event elapsed time in `drag_to(pointer, dt)`. `end_drag` applies gesture
velocity and magnetic snapping; `cancel_drag` returns to the gesture's initial
offset without throwing. `VisualSpringDriver::set_offset_target` supports
presentation offsets, while `trigger_entrance` can bridge a changed layout slot.
Spring IDs are stable and are not recycled after removal.

### Layout reflow is an explicit policy

| Integration | Behavior when the layout home changes |
|---|---|
| `VisualPhysicsHost` | Preserves displacement and velocity relative to the new home: the body moves by the home's delta. Collider geometry and home targets follow layout and ancestor-transform changes. |
| `CompositorPhysicsController::update_visual_layout` | Preserves absolute presentation position and velocity: the relative spring offset changes by the inverse home delta. The spring then moves toward the new home. A current drag target shifts consistently. |
| `VisualSpringDriver` | Layout remains application-owned. Supply an entrance offset from the previous slot, or change the presentation target, to animate the desired reflow. |

The host synchronizes layout before `step_and_sync`, including a paused
`step_and_sync(0.0)`. `refresh_rest_layout()` performs that synchronization
explicitly. Unchanged geometry does not rebuild colliders or wake sleeping bodies.
To retain visual continuity while a host preserves relative displacement, animate
an inner wrapper by the previous-to-current slot delta. Each wrapper then retains
independent ownership.

Changing visibility alone does **not** suspend a `VisualPhysicsHost` body. Remove
it from the authoritative selection or call `detach_visual` when it should stop
participating in physics; invalid layout and tree detachment still trigger
cleanup. This differs from compositor UI-target suspension below.

### Independent composition leases

`SimulationVisualLease` in `ferroui-base` is independent of the physics engine.
Keep one lease per target in a custom `ICompositionSimulation`, then submit sparse
patches with `ctx.apply_leased(&mut lease, &target, &patch)` so the compositor can
account for updates. Direct `lease.apply` is also available:

```rust
use ferroui_base::rendering::composition::{
    SimulationTarget, SimulationVisualLease, SimulationVisualPatch,
};

let target = SimulationTarget::visual(card.clone());
let mut motion = SimulationVisualLease::new();
let mut fade = SimulationVisualLease::new();
motion.apply(&target, &SimulationVisualPatch::new().with_translation_2d(24.0, 0.0));
fade.apply(&target, &SimulationVisualPatch::new().with_opacity(0.6));
motion.release(); // Restores translation; fade still owns opacity.
fade.release();   // Restores the current UI opacity source.
```

An effect `Keep` leaves ownership unchanged. Through a lease, `Clear` releases
only that lease's effect and restores the original composition effect or current
styled UI effect; transform ownership remains intact. Direct unleased
`SimulationVisualPatch::apply_to_composition_visual` retains literal effect-clear
semantics. Competing leases use per-property ownership tokens; there is no stack
of older animations to resume when the latest owner releases a field.

Leases keep weak references to both UI and composition targets, detect replaced
backings and restore only values still owned and unchanged by a later direct
write. Ordinary UI repaints do not overwrite claimed properties. Prefer leases
over the shared unleased compatibility owner for independent simulation lifetimes.

### Compositor binding lifecycle and idle work

`CompositorPhysicsController::attach_to_compositor` returns a registration handle
and a cloneable controller. Retain the handle for the component's lifetime;
dropping it unregisters the simulation and releases its leases, even if controller
clones remain. Use the handle's pause/resume/wake operations for scheduling.
`handle.mode()` and `Compositor::active_simulation_modes()` reflect behavior
changes without requiring a frame first.

`bind_visual` returns a stable ID and holds the target weakly. Binding the same
target updates its layout/accent and returns its existing ID. `unbind_visual`
removes one body and its subscriptions without invalidating other IDs;
`clear_visuals` removes the selection without recycling IDs. `rebind_visual`
transfers a retained ID and motion state to a replacement target, releasing the
old target first. The application/tree must own the actual control or composition
visual for as long as it should participate.

```rust
// controller and id are retained from attach_to_compositor / bind_visual.
controller.update_visual_layout(
    id,
    Vec2::new(320.0, 180.0), // New center in the original arena's DIP space.
    Vec2::new(192.0, 96.0),  // New collider dimensions.
);
controller.cancel_drag(id); // Escape/capture loss: release without a fling.
controller.unbind_visual(id);
```

UI bounds notifications wake an idle registration and refresh collider size and
pivot. Supply new arena-space centers through `update_visual_layout` when the
container reflows; the compositor API does not infer a common root for arbitrary
nested parents. Detached, effectively hidden or foreign-compositor UI targets
suspend integration and collisions while retaining motion for reattachment.
Dead or disposed targets are pruned when the simulation next steps. A changed
backing invalidates cached patches before it is claimed.

Settled transforms submit no redundant patches. Reactive and kinetic shaders
cache their resting effect, and stationary pointer capture can settle until the
next input event. `EnergyFieldOnly` intentionally continues animating its phase;
disabling shaders, or setting both intensity and distortion to zero, removes
that shader-driven reason to keep the clock active. Active shader updates still
create immutable effect snapshots; these lifecycle optimizations are not a claim
that all rendering or shader work is allocation-free. `attached_visuals` and
`applied_updates` distinguish live targets and submitted patches in telemetry.

The controller's legacy `reset_visuals_to_identity` name now releases its leases
and restores owned handoff values. Pause the registration before using it to hand
off visuals while retaining the controller, since another step may claim them
again.

### Real application samples and headless scenarios

The **Interactive workspace** page uses stock WinUI-themed controls and contains
workflows that exercise stateful UI behavior through motion:

| Sample | Integration exercised |
|---|---|
| [Dispatch queue](../samples/PhysicsSandbox/live_ui_tree/fulfillment.rs) | Keyed order rows, editable packing notes and retained focus, prioritization/filtering, shipping and undo, authoritative logical selection, rooted rigid wrappers with inner reflow springs, and routed-header dragging. |
| [Notifications](../samples/PhysicsSandbox/live_ui_tree/notifications.rs) | Native `InfoBar` actions, retry/result state, dismiss/undo, stable notice identity, stacking reflow, and stopping the clock after settling. |
| [Document inspector](../samples/PhysicsSandbox/live_ui_tree/floating_panel.rs) | Preserved document settings across close/reopen, pointer and arrow-key docking, Escape/capture cancellation, transformed geometry and workspace resize bounds. |
| [Compositor project board](../samples/PhysicsSandbox/compositor_showcase.rs) | Editable controls under spring, rigid-body and harmonic motion; responsive layout updates retain the physics controller and its current motion. |

The existing task inbox, details drawer and workspace actions remain available
beside these examples. Run the interactive page directly with:

```sh
FERROUI_START_PAGE=ui FERROUI_UI_SAMPLE=dispatch cargo run -p physics-sandbox
```

`FERROUI_UI_SAMPLE` also accepts `notifications`, `inspector`, `inbox`, `details`
and `workspace`. The headless preview runs actual sample controls with the WinUI
theme and Skia, performs scenario assertions, and writes a PNG. These commands
require the repository's normal native/Skia build prerequisites:

```sh
cargo run -p physics-sandbox --no-default-features --features preview \
  --bin physics-studio-preview -- ui dark dispatch.png 1280 900 tree-dispatch
cargo run -p physics-sandbox --no-default-features --features preview \
  --bin physics-studio-preview -- ui light notifications.png 1280 900 tree-notifications
cargo run -p physics-sandbox --no-default-features --features preview \
  --bin physics-studio-preview -- ui dark inspector.png 1280 900 tree-inspector
cargo run -p physics-sandbox --no-default-features --features preview \
  --bin physics-studio-preview -- ui light lifecycle.png 1280 900 tree-lifecycle
```

[`preview_tree.rs`](../samples/PhysicsSandbox/preview_tree.rs) checks collection
identity and keyboard editing through reorder, transform release while removed
controls remain externally referenced, notification actions and dismissal,
inspector reopening and pointer capture cancellation, resize containment, and
clock cleanup across repeated navigation. Rendering and scenario commands are
reproducible entry points; execution results and platform coverage are reported
separately from these API contracts.

### Measured visual integration costs (29 November 2026)

The [`physics-visual-integration` benchmark](../src/FerroUI.Physics/benches/visual_integration.rs)
measures live `Visual` bindings without a renderer, control templates, input
routing, or GPU work. The baseline is published PR revision
`58a250e3c3c511f3fae72255247725e1f4da69c3`; its 42 Physics source files were
checked against that commit before measurement. Both Physics snapshots and the
same benchmark source link against the same Base library from this pass. The
revised engine is commit
[`9a3cdcfb`](https://github.com/wieslawsoltes/FerroUI/commit/9a3cdcfb4d022352d66d7f804a73e39a84e77cd6).

These are isolated integration measurements: Physics and the harness use Rust
1.99.0 / LLVM 23.1.1, `opt-level=3`, one code-generation unit, no LTO, and the
`simd,ferroui` features; Base uses the unoptimized development build. They do not
measure the fully optimized shipping application. The host is x86-64 Linux on
an AMD EPYC 9V74. Processes were pinned to CPU 0 with no concurrent builds.
Three baseline/revised pairs alternate order; each process runs five rounds of
2,000 iterations, following 240 warmup iterations. Timing and allocation passes
are separate. The table reports the median of 15 timing samples per revision.

| Workload | Previous PR (µs) | This pass (µs) | Time change |
|---|---:|---:|---:|
| 256 settled tethered visuals, step and synchronize | 99.057 | 71.705 | -27.6% |
| 256 unchanged layouts, refresh rest geometry | 139.955 | 29.538 | -78.9% |
| 256 settled springs, step | 0.694 | 1.238 | +78.4% |
| 256 springs, unchanged pointer update and step | 97.139 | 5.650 | -94.2% |
| 16 settled springs after 10,000 retired IDs, step | 12.214 | 0.063 | -99.5% |

The tethered host uses 256 bodies instead of 512 because world-space target
joints replace auxiliary static home-anchor bodies. Unchanged layout inputs and
pointer geometry use cached results; the spring driver scans only live entries.
The settled-only spring step costs an additional 0.544 µs for 256 bindings while
checking their lifetimes and ownership. The event-woken sample clocks stop
entirely once settled, so they do not repeatedly call that idle path.

Every measured allocation pass reports zero allocation requests and requested
bytes for all five workloads in both revisions. This describes warmed update
loops, not attachment, reconciliation, control construction, effect snapshots,
renderer allocations, or peak memory. The full 150 timing/count records are in
the [visual integration CSV](benchmarks/physics-visual-integration-2026-11-29.csv).
The normal benchmark entry point is:

```sh
cargo bench -p ferroui-physics --features ferroui \
  --bench physics-visual-integration -- 2000 5
```

That standard Cargo command also optimizes Base under the benchmark profile;
absolute numbers are not directly comparable with the isolated measurements
above. Use identical dependency profiles for both revisions when comparing them.

### Integration validation

This pass was validated on x86-64 Linux with Rust 1.99.0:

| Check | Result |
|---|---|
| Physics library with all features | 260 tests passed, including 21 bridge and 18 compositor lifecycle regressions |
| Base public composition/source contracts | 30 tests passed in a small external harness linked to the built Base library |
| Node graph with UI and physics enabled | 95 tests passed |
| Motion Studio sample library | 31 tests passed |
| Preview sample, all targets | Built with `--no-default-features --features preview` |
| Normal desktop sample | `cargo check -p physics-sandbox --bin physics-sandbox --locked` passed |
| WebAssembly UI integration | `cargo check -p ferroui-physics --target wasm32-unknown-unknown --features ferroui --locked` passed |
| Android UI integration | `cargo check -p ferroui-physics --target aarch64-linux-android --features ferroui --locked` passed |

The four final Skia headless scenarios passed: `tree-dispatch` at 1280×800 light,
`tree-notifications` at 1280×800 dark, `tree-inspector` at 960×720 light, and
`tree-lifecycle` at 1280×800 dark. Dispatch and inspector also resize to 760 DIPs
during their scenarios. Checks cover real text input and focused control identity,
tree removal and stateful undo, retained detached controls, stationary-held drag
wakeup, pointer capture and cancellation, notification actions, and clock cleanup
while navigating during motion. Button actions use `Button::on_click`; text and
drag scenarios additionally exercise routed keyboard/pointer input.

The full Base unit-test build was terminated by SIGKILL in this runner. The 30 selected
public contracts were therefore executed separately against the compiled library,
using the same behavioral assertions from the lease, legacy ownership, scheduler,
and current-value restoration tests. Private metadata assertions remain in the
repository's normal Base unit tests and were not included in that external harness.
The full Base suite is not claimed as locally passed.

GPU execution used Mesa llvmpipe (LLVM 19.1.7, OpenGL), a software adapter. The
cross-target checks verify compilation; Windows/macOS native rendering, Android
devices, and physical GPU performance were not exercised. Repository metadata,
README crate tables, private-reference and Android thread-local conventions, scoped
formatting, and whitespace checks passed.

The real controls were also captured at 1280×900 with diagnostics collapsed:
[dispatch queue in light theme](images/physics/dispatch-light.png),
[notifications in dark theme](images/physics/notifications-dark.png), and
[document inspector in light theme](images/physics/inspector-light.png).
