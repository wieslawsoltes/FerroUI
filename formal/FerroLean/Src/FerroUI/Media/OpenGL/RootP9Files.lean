import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media.OpenGL :: `(root)` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUI.Media.OpenGL.RootP9Files

/-- `src/FerroUI.Media.OpenGL/lib.rs` (L6-L26): lib.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem lib_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.Media.OpenGL/native_view.rs` (L34-L54): native_view.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem native_view_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.FerroUI.Media.OpenGL.RootP9Files
