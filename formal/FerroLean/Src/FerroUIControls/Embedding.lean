/-!
  # FerroLean.Src.FerroUIControls.Embedding
-/

namespace FerroLean.Src.FerroUIControls.Embedding

def embedMeasure (enforce : Bool) (client parentRes : Nat × Nat) : Nat × Nat :=
  if enforce then client else parentRes

theorem embeddable_root_measure_override_client_size_latch (c p : Nat × Nat) :
    embedMeasure true c p = c ∧ embedMeasure false c p = p := by
  simp [embedMeasure]

end FerroLean.Src.FerroUIControls.Embedding
