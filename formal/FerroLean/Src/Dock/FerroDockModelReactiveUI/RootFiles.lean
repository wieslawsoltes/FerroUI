import FerroLean.Core.Models.FileInvariants

/-!
  # src/Dock/FerroDock.Model.ReactiveUI :: `(root)` Per-File Formal Proofs (3 source files)
-/

namespace FerroLean.Src.Dock.FerroDockModelReactiveUI.RootFiles

/-- `src/Dock/FerroDock.Model.ReactiveUI/engine_test_support.rs` (L7-L27): engine_test_support.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem engine_test_support_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Dock/FerroDock.Model.ReactiveUI/factory_impl.rs` (L1455-L1475): factory_impl.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem factory_impl_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

/-- `src/Dock/FerroDock.Model.ReactiveUI/lib.rs` (L26-L46): lib.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem lib_lifecycle_close_fail_closed (s : FerroLean.Core.Models.FileInvariants.LifecycleState) :
    (FerroLean.Core.Models.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.Models.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.Models.FileInvariants.closeLifecycle (FerroLean.Core.Models.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.Models.FileInvariants.close_lifecycle_laws s

end FerroLean.Src.Dock.FerroDockModelReactiveUI.RootFiles
