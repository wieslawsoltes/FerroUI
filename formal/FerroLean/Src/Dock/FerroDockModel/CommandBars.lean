/-!
  # FerroLean.Src.Dock.FerroDockModel.CommandBars
-/

namespace FerroLean.Src.Dock.FerroDockModel.CommandBars

inductive MergeMode | replace | append | mergeByGroup deriving DecidableEq

def mergeToInt : MergeMode → Int | .replace => 0 | .append => 1 | .mergeByGroup => 2
def mergeFromInt (i : Int) : Option MergeMode :=
  if i = 0 then some .replace else if i = 1 then some .append else if i = 2 then some .mergeByGroup else none

theorem dock_command_bar_merge_mode_try_from_exact_inverse (m : MergeMode) (i : Int) :
    mergeFromInt (mergeToInt m) = some m ∧
    (i < 0 ∨ 2 < i → mergeFromInt i = none) := by
  refine ⟨by cases m <;> decide, ?_⟩
  intro h; unfold mergeFromInt
  have h0 : i ≠ 0 := by omega
  have h1 : i ≠ 1 := by omega
  have h2 : i ≠ 2 := by omega
  simp [h0, h1, h2]

end FerroLean.Src.Dock.FerroDockModel.CommandBars
