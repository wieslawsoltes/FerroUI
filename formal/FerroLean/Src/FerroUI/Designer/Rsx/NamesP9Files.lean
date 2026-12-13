import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Designer.Rsx :: `names` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Designer.Rsx.NamesP9Files

/-- `src/FerroUI.Designer.Rsx/names/literals.rs` (L35-L50): literals.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem names_literals_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.FileInvariants.clampInt lo hi (FerroLean.Core.FileInvariants.clampInt lo hi x) = FerroLean.Core.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds h, FerroLean.Core.FileInvariants.clampInt_idempotent h, FerroLean.Core.FileInvariants.clampInt_mono h hxy⟩

end FerroLean.Src.FerroUI.Designer.Rsx.NamesP9Files
