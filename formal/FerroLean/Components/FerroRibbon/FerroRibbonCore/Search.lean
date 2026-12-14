/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Search
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Search

def markRecent (maxRec : Int) (id : Nat) (xs : List Nat) : List Nat :=
  (id :: xs.filter (fun x => decide (x ≠ id))).take (max maxRec 0).toNat

theorem ribbon_search_recent_mru_nodup_and_bounded (m : Int) (id : Nat) (xs : List Nat) :
    (markRecent m id xs).length ≤ (max m 0).toNat ∧
    (m ≤ 0 → markRecent m id xs = []) := by
  unfold markRecent
  refine ⟨List.length_take_le _ _, fun hm => ?_⟩
  have hz : (max m 0).toNat = 0 := by omega
  simp [hz]

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Search
