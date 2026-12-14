/-!
  # FerroLean.Src.Dock.FerroDockFerro.Converters
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Converters

def evalLt (v : Option Int) (t : Int) : Bool :=
  match v with | some x => decide (x < t) | none => false

theorem int_less_than_converter_irreflexive_monotone_antitone (x1 x2 t1 t2 : Int) :
    evalLt (some t1) t1 = false ∧
    evalLt none t1 = false ∧
    (t1 ≤ t2 → evalLt (some x1) t1 = true → evalLt (some x1) t2 = true) ∧
    (x1 ≤ x2 → evalLt (some x2) t1 = true → evalLt (some x1) t1 = true) := by
  refine ⟨?_, rfl, ?_, ?_⟩
  · unfold evalLt; simp
  · unfold evalLt; simp only [decide_eq_true_eq]; omega
  · unfold evalLt; simp only [decide_eq_true_eq]; omega

end FerroLean.Src.Dock.FerroDockFerro.Converters
