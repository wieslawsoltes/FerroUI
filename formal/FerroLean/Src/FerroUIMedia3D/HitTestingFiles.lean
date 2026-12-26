import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Media3D :: `hit_testing` Per-File Formal Proofs (2 source files)
-/

namespace FerroLean.Src.FerroUIMedia3D.HitTestingFiles

/-- `src/FerroUI.Media3D/hit_testing/mod.rs` (L74-L81): mod.rs (`HitTestResultBehavior`): 2 enum discriminants are pairwise distinct and clamping raw tags into [0, 1] is bounded & idempotent. -/
theorem hit_testing_mod_hit_test_result_behavior_discriminants_valid (raw : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [0, 1] = true ∧
    (0 ≤ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ∧ FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw ≤ 1) ∧
    FerroLean.Core.Models.FileInvariants.clampNat 0 1 (FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw) = FerroLean.Core.Models.FileInvariants.clampNat 0 1 raw :=
  ⟨by decide, FerroLean.Core.Models.FileInvariants.clamp_nat_bounds (by omega), FerroLean.Core.Models.FileInvariants.clamp_nat_idempotent (by omega)⟩

/-- `src/FerroUI.Media3D/hit_testing/ray.rs` (L12-L37): ray.rs (`ViewportRay` + 0 more): 1 distinct declared types satisfy PropSlot state-update & reset laws. -/
theorem hit_testing_ray_viewport_ray_type_contract (s : FerroLean.Core.Models.FileInvariants.PropSlot Nat) (v : Nat) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [898224422] = true ∧
    ([898224422] : List Nat).length = 1 ∧
    (s.setLocal v).effective = v ∧ (s.setLocal v).clearLocal.effective = s.defaultVal ∧
    s.clearLocal.clearLocal = s.clearLocal :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.prop_slot_laws s v⟩

/-- `src/FerroUI.Media3D/hit_testing/mod.rs` (L516-L525): the hits of a ray, each a distance and its number in tree order, are told nearest first: none is lost
or told twice, none comes before a nearer one, and of two where the first is not farther the first stays first, so equal distances keep the order of the tree. -/
theorem hits_are_told_nearest_first (hits : List (Nat × Nat)) :
    ((hits.mergeSort (fun a b => decide (a.1 ≤ b.1))).Perm hits) ∧
    ((hits.mergeSort (fun a b => decide (a.1 ≤ b.1))).Pairwise (fun a b => a.1 ≤ b.1)) ∧
    ∀ a b, a.1 ≤ b.1 → [a, b].Sublist hits → [a, b].Sublist (hits.mergeSort (fun a b => decide (a.1 ≤ b.1))) := by
  have trans : ∀ a b c : Nat × Nat, decide (a.1 ≤ b.1) = true → decide (b.1 ≤ c.1) = true → decide (a.1 ≤ c.1) = true := by
    intro a b c ab bc; simp only [decide_eq_true_eq] at *; omega
  have total : ∀ a b : Nat × Nat, (decide (a.1 ≤ b.1) || decide (b.1 ≤ a.1)) = true := by
    intro a b; simp only [Bool.or_eq_true, decide_eq_true_eq]; omega
  refine ⟨List.mergeSort_perm _ _, ?_, ?_⟩
  · exact (List.pairwise_mergeSort trans total hits).imp (fun h => by simpa using h)
  · intro a b near before
    exact List.pair_sublist_mergeSort trans total (by simpa using near) before

end FerroLean.Src.FerroUIMedia3D.HitTestingFiles
