/-!
  # FerroLean.Src.Dock.FerroDockFerro.Root
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Root

def admitModelItems (isNotifying hasTyped : Bool) : Bool :=
  !(isNotifying && !hasTyped)

def optToIndex : Option Nat → Int
  | none => -1
  | some i => (i : Int)

theorem dock_model_items_index_and_typed_notifying_gate (n t : Bool) (i : Nat) :
    (admitModelItems n t = false ↔ n = true ∧ t = false) ∧
    optToIndex none = -1 ∧ 0 ≤ optToIndex (some i) := by
  refine ⟨by cases n <;> cases t <;> decide, rfl, ?_⟩
  unfold optToIndex
  exact Int.natCast_nonneg i

end FerroLean.Src.Dock.FerroDockFerro.Root
