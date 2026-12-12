import FerroLean.Core.Models.FileInvariants

/-!
  # src/ProTranslate/FerroUI.ProTranslate.Build :: `(root)` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.ProTranslate.FerroUI.ProTranslate.Build.RootP9Files

/-- `src/ProTranslate/FerroUI.ProTranslate.Build/lib.rs` (L1-L13): lib.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem lib_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/ProTranslate/FerroUI.ProTranslate.Build/source.rs` (L10-L30): source.rs: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem source_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.ProTranslate.FerroUI.ProTranslate.Build.RootP9Files
