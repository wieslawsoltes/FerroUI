import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Language :: `rust_analyzer` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Language.RustAnalyzerP9Files

/-- `src/FerroUI.Designer.Language/rust_analyzer/session.rs` (L206-L215): session.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem rust_analyzer_session_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

end FerroLean.Src.FerroUI.Designer.Language.RustAnalyzerP9Files
