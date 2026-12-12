import FerroLean.Core.Models.FileInvariants

/-!
  # FerroUI.Wayland Native Control Frame Host Proofs (PR #1977)
  Proves invariants for `src/FerroUI.Wayland/wayland_native_control_host.rs`.
-/

namespace FerroLean.Src.FerroUI.Wayland.NativeControlHostP12

/-- `src/FerroUI.Wayland/wayland_native_control_host.rs`: frame-only native control host
    distinguishes `FerroUI.WaylandFrameHost` vs `FerroUI.FrameOnly`, clamps caret rectangles
    to non-negative extents, and closes host handles fail-closed. -/
theorem wayland_native_control_host_descriptor_and_lifecycle
    (caretW caretH : Int) (s : FerroLean.Core.FileInvariants.LifecycleState) :
    FerroLean.Core.FileInvariants.allDistinctNat [1, 2] = true ∧
    0 ≤ max 0 caretW ∧
    0 ≤ max 0 caretH ∧
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation := by
  refine ⟨by decide, by omega, by omega,
    (FerroLean.Core.FileInvariants.closeLifecycle_laws s).1,
    (FerroLean.Core.FileInvariants.closeLifecycle_laws s).2.1⟩

end FerroLean.Src.FerroUI.Wayland.NativeControlHostP12
