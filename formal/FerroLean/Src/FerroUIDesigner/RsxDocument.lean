/-!
  # FerroLean.Src.FerroUIDesigner.RsxDocument
-/

namespace FerroLean.Src.FerroUIDesigner.RsxDocument

inductive ProjOutcome | rejected | fastProj | reparsed deriving DecidableEq

def applyEdit (expected markup : Nat) : ProjOutcome :=
  if expected = markup then .fastProj else .rejected

def applyHistory (basis markup : Nat) : ProjOutcome :=
  if markup = basis then .fastProj else .reparsed

theorem projected_identity_rejects_stale_edit_and_atomic_restore (b m : Nat) :
    (b ≠ m → applyEdit b m = .rejected) ∧
    (applyHistory b m = .fastProj ↔ m = b) := by
  unfold applyEdit applyHistory
  refine ⟨fun h => by simp [h], ?_⟩
  by_cases hm : m = b <;> simp [hm]

end FerroLean.Src.FerroUIDesigner.RsxDocument
