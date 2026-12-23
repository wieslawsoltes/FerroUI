/-!
  # FerroLean.Src.FerroUIControlsRepeater.RootPart01
-/

namespace FerroLean.Src.FerroUIControlsRepeater.RootPart01

-- 18. src/FerroUI.Controls.Repeater (`selection/index_path.rs:L45-52`)
def indexPathGet (xs : List Int) (idx : Int) : Option Int :=
  if 0 ≤ idx then xs[idx.toNat]? else none

theorem controls_repeater_index_path_rejects_negative (xs : List Int) (idx : Int)
    (hneg : idx < 0) :
    indexPathGet xs idx = none := by
  unfold indexPathGet
  have hnot : ¬(0 ≤ idx) := by omega
  simp [hnot]

end FerroLean.Src.FerroUIControlsRepeater.RootPart01
