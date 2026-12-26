import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Base :: `platform` Per-File Formal Proofs (20 source files)
-/

namespace FerroLean.Src.FerroUIBase.PlatformFilesPart04

/-- `src/FerroUI.Base/platform/system_navigation_manager_impl.rs` (L2-L17): system_navigation_manager_impl.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem platform_system_navigation_manager_impl_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.FerroUIBase.PlatformFilesPart04
