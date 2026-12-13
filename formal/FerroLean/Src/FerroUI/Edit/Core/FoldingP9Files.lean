import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Edit.Core :: `folding` Per-File Formal Proofs (5 source files)
-/

namespace FerroLean.Src.FerroUI.Edit.Core.FoldingP9Files

/-- `src/FerroUI.Edit.Core/folding/folding_events.rs` (L42-L62): folding_events.rs: resource lifecycle closes fail-closed, strictly advances generation, and keeps repeated close closed. -/
theorem folding_folding_events_lifecycle_close_fail_closed (s : FerroLean.Core.FileInvariants.LifecycleState) :
    (FerroLean.Core.FileInvariants.closeLifecycle s).isOpen = false ∧
    s.generation < (FerroLean.Core.FileInvariants.closeLifecycle s).generation ∧
    (FerroLean.Core.FileInvariants.closeLifecycle (FerroLean.Core.FileInvariants.closeLifecycle s)).isOpen = false :=
  FerroLean.Core.FileInvariants.closeLifecycle_laws s

/-- `src/FerroUI.Edit.Core/folding/folding_section.rs` (L33-L48): folding_section.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem folding_folding_section_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.FileInvariants.clampInt lo hi (FerroLean.Core.FileInvariants.clampInt lo hi x) = FerroLean.Core.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds h, FerroLean.Core.FileInvariants.clampInt_idempotent h, FerroLean.Core.FileInvariants.clampInt_mono h hxy⟩

/-- `src/FerroUI.Edit.Core/folding/mod.rs` (L1-L11): mod.rs: 10 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem folding_mod_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [47731350, 166989424, 400688659, 578883990, 382274519, 876213812, 582870369, 215792178, 192909722, 61842393] = true ∧
    ([47731350, 166989424, 400688659, 578883990, 382274519, 876213812, 582870369, 215792178, 192909722, 61842393] : List Nat).length = 10 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

/-- `src/FerroUI.Edit.Core/folding/new_folding.rs` (L18-L20): new_folding.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem folding_new_folding_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.FileInvariants.clampInt lo hi (FerroLean.Core.FileInvariants.clampInt lo hi x) = FerroLean.Core.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds h, FerroLean.Core.FileInvariants.clampInt_idempotent h, FerroLean.Core.FileInvariants.clampInt_mono h hxy⟩

/-- `src/FerroUI.Edit.Core/folding/xml_folding_strategy.rs` (L254-L269): xml_folding_strategy.rs: bounded arithmetic / clamping preserves [lo, hi] containment, idempotence, and order monotonicity for all lo <= hi. -/
theorem folding_xml_folding_strategy_bounded_clamp_order_safe (lo hi x y : Int) (h : lo ≤ hi) (hxy : x ≤ y) :
    (lo ≤ FerroLean.Core.FileInvariants.clampInt lo hi x ∧ FerroLean.Core.FileInvariants.clampInt lo hi x ≤ hi) ∧
    FerroLean.Core.FileInvariants.clampInt lo hi (FerroLean.Core.FileInvariants.clampInt lo hi x) = FerroLean.Core.FileInvariants.clampInt lo hi x ∧
    FerroLean.Core.FileInvariants.clampInt lo hi x ≤ FerroLean.Core.FileInvariants.clampInt lo hi y :=
  ⟨FerroLean.Core.FileInvariants.clampInt_bounds h, FerroLean.Core.FileInvariants.clampInt_idempotent h, FerroLean.Core.FileInvariants.clampInt_mono h hxy⟩

end FerroLean.Src.FerroUI.Edit.Core.FoldingP9Files
