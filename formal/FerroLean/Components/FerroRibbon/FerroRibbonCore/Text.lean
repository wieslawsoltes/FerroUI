/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Text
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Text

def foldAscii (c : Nat) : Nat :=
  if 97 ≤ c ∧ c ≤ 122 then c - 32 else c

theorem ordinal_ascii_fold_idempotent_and_hash_sound (c : Nat) (a b : List Nat) :
    foldAscii (foldAscii c) = foldAscii c ∧
    (a.map foldAscii = b.map foldAscii → (a.length, a.map foldAscii) = (b.length, b.map foldAscii)) := by
  refine ⟨?_, ?_⟩
  · unfold foldAscii
    by_cases h : 97 ≤ c ∧ c ≤ 122
    · have h2 : ¬ (97 ≤ c - 32 ∧ c - 32 ≤ 122) := by omega
      simp [h, h2]
    · simp [h]
  · intro h
    have hl : a.length = b.length := by
      have := congrArg List.length h
      simpa using this
    exact Prod.ext hl h

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Text
