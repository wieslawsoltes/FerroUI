/-!
# Physics GPU Compute VROOOM Adapter Ranking & Limit Clamping Proofs (`src/FerroUI.Physics`)

Formalizes `src/FerroUI.Physics/src/gpu/mod.rs`:
1. Hardware GPUs strictly outrank CPU software Vulkan compute adapters.
2. Among CPU software adapters, Google VROOOM (64 KiB LDS ComputeUnits) is ranked ahead of
   Mesa Lavapipe by default.
3. Compute dispatch limits clamped to adapter bounds never exceed `adapterMax`.
-/

namespace FerroLean.Src.FerroUIPhysics.VrooomComputeAdapter

inductive PhysicsAdapterKind where
  | discreteGpu
  | integratedGpu
  | virtualGpu
  | otherGpu
  | cpuVrooom
  | cpuLavapipe
  | cpuOther
  deriving DecidableEq, Repr

def physicsAdapterRank : PhysicsAdapterKind → Nat
  | .discreteGpu => 0
  | .integratedGpu => 1
  | .virtualGpu => 2
  | .otherGpu => 3
  | .cpuVrooom => 10
  | .cpuLavapipe => 11
  | .cpuOther => 12

def clampComputeLimit (requested adapterMax : Nat) : Nat :=
  Nat.min requested adapterMax

theorem physics_compute_adapter_ranking_and_limit_clamp (req maxLim : Nat) :
    physicsAdapterRank .discreteGpu < physicsAdapterRank .cpuVrooom ∧
    physicsAdapterRank .integratedGpu < physicsAdapterRank .cpuVrooom ∧
    physicsAdapterRank .cpuVrooom < physicsAdapterRank .cpuLavapipe ∧
    clampComputeLimit req maxLim ≤ maxLim := by
  refine ⟨by decide, by decide, by decide, ?_⟩
  exact Nat.min_le_right req maxLim

end FerroLean.Src.FerroUIPhysics.VrooomComputeAdapter
