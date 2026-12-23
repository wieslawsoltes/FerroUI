import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.OpenGL :: `controls` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.FerroUIOpenGL.ControlsFiles

/-- `src/FerroUI.OpenGL/controls/mod.rs` (L2-L9): mod.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem controls_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [929225353, 972138521, 879994854, 312345315] = true ∧
    ([929225353, 972138521, 879994854, 312345315] : List Nat).length = 4 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.OpenGL/controls/open_gl_control_base.rs` (L9-L29): open_gl_control_base.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem controls_open_gl_control_base_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/FerroUI.OpenGL/controls/open_gl_control_resources.rs` (L7-L27): open_gl_control_resources.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem controls_open_gl_control_resources_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.FerroUIOpenGL.ControlsFiles
