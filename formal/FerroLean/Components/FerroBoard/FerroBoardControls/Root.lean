/-!
  # FerroLean.Components.FerroBoard.FerroBoardControls.Root
-/

namespace FerroLean.Components.FerroBoard.FerroBoardControls.Root

-- ============================================================================
-- 2. `FerroBoard.Core.Ferro` & `FerroBoard.Controls`: Tokens & Candidate Index
-- ============================================================================
structure TokenRegistry where
  nextId : Nat
  active : List Nat
  deriving Repr, DecidableEq

def TokenRegistry.wellFormed (r : TokenRegistry) : Prop :=
  ∀ t ∈ r.active, t < r.nextId

def allocCallbackToken (r : TokenRegistry) : Nat × TokenRegistry :=
  (r.nextId, { nextId := r.nextId + 1, active := r.nextId :: r.active })

theorem callback_token_alloc_fresh_and_wf (r : TokenRegistry) (hwf : r.wellFormed) :
    let (tok, r') := allocCallbackToken r
    tok ∉ r.active ∧ r'.wellFormed := by
  refine ⟨?_, ?_⟩
  · intro hmem
    have hlt := hwf r.nextId hmem
    omega
  · intro t ht
    simp only [allocCallbackToken, List.mem_cons] at ht
    dsimp only [allocCallbackToken]
    rcases ht with rfl | hmem
    · omega
    · have hlt := hwf t hmem
      omega

end FerroLean.Components.FerroBoard.FerroBoardControls.Root
