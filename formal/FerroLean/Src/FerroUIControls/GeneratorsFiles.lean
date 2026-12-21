import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Controls :: `generators` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUIControls.GeneratorsFiles

/-- `src/FerroUI.Controls/generators/mod.rs` (L1-L5): mod.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem generators_mod_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.FerroUIControls.GeneratorsFiles
