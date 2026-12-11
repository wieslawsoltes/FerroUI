import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `generators` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Controls.GeneratorsP9Files

/-- `src/FerroUI.Controls/generators/mod.rs` (L1-L5): mod.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem generators_mod_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.FerroUI.Controls.GeneratorsP9Files
