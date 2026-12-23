/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Serialization
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Serialization

def jsonLookup (entries : List (Nat × Nat)) (k : Nat) : Option Nat :=
  (entries.reverse.find? (fun p => decide (p.1 = k))).map Prod.snd

theorem strict_json_last_member_wins_and_frame_preserved
    (entries : List (Nat × Nat)) (k k' v : Nat) (hne : k ≠ k') :
    jsonLookup (entries ++ [(k, v)]) k = some v ∧
    jsonLookup (entries ++ [(k, v)]) k' = jsonLookup entries k' := by
  unfold jsonLookup
  simp [List.reverse_append, hne]

end FerroLean.Components.FerroBoard.FerroBoardCore.Serialization
