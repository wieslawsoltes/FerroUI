/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractions.StorageProvider
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractions.StorageProvider

def parsePairs (parts : List Nat) : Option Nat :=
  if parts.isEmpty ∨ parts.length % 2 ≠ 0 then none else some (parts.length / 2)

theorem file_filter_parser_even_pair_length_and_nonempty_patterns (parts : List Nat) (k : Nat) :
    (parsePairs parts = some k → k * 2 = parts.length) ∧
    (parts.length % 2 = 1 → parsePairs parts = none) := by
  unfold parsePairs
  refine ⟨?_, ?_⟩
  · intro h
    by_cases he : parts.isEmpty = true
    · simp [he] at h
    · by_cases ho : parts.length % 2 ≠ 0
      · simp [ho] at h
      · have hev : parts.length % 2 = 0 := by omega
        have hnot : ¬ (parts.isEmpty = true ∨ parts.length % 2 ≠ 0) := by simp [he, ho]
        simp only [hnot, ↓reduceIte, Option.some.injEq] at h
        omega
  · intro hodd
    have hor : parts.isEmpty = true ∨ parts.length % 2 ≠ 0 := Or.inr (by omega)
    simp only [hor, ↓reduceIte]

end FerroLean.Src.Behaviors.FerroUIXamlInteractions.StorageProvider
