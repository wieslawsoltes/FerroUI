/-!
  # FerroLean.Src.Dock.FerroDockFerro.Contract
-/

namespace FerroLean.Src.Dock.FerroDockFerro.Contract

def surfEq (a b : Option Nat × Nat) : Bool :=
  match a.1, b.1 with
  | some p1, some p2 => decide (p1 = p2)
  | none, none => decide (a.2 = b.2)
  | _, _ => false

theorem external_dock_surface_ptr_eq_equivalence_relation (a b c : Option Nat × Nat) :
    surfEq a a = true ∧
    surfEq a b = surfEq b a ∧
    (surfEq a b = true → surfEq b c = true → surfEq a c = true) := by
  rcases a with ⟨a1, a2⟩; rcases b with ⟨b1, b2⟩; rcases c with ⟨c1, c2⟩
  cases a1 <;> cases b1 <;> cases c1 <;> simp [surfEq, eq_comm] <;> try (intro h1 h2; exact h1.trans h2)

end FerroLean.Src.Dock.FerroDockFerro.Contract
