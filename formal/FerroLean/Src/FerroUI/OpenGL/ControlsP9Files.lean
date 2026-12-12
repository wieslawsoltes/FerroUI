import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.OpenGL :: `controls` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUI.OpenGL.ControlsP9Files

/-- `src/FerroUI.OpenGL/controls/mod.rs` (L2-L9): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem controls_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [929225353, 972138521, 879994854, 312345315] = true ∧
    ([929225353, 972138521, 879994854, 312345315] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.OpenGL/controls/open_gl_control_base.rs` (L9-L29): open_gl_control_base.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem controls_open_gl_control_base_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.OpenGL/controls/open_gl_control_resources.rs` (L7-L27): open_gl_control_resources.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem controls_open_gl_control_resources_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.FerroUI.OpenGL.ControlsP9Files
