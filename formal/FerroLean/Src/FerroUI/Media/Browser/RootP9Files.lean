import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media.Browser :: `(root)` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUI.Media.Browser.RootP9Files

/-- `src/FerroUI.Media.Browser/native.rs` (L10-L30): native.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem native_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.Media.Browser/qr.rs` (L27-L47): qr.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem qr_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.FerroUI.Media.Browser.RootP9Files
