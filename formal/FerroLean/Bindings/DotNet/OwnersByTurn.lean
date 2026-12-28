/-!
  # FerroLean.Bindings.DotNet.OwnersByTurn

  The handle an object of .NET owns beside those of elements is in a place (`managed_owned.rs`), which has one object after the other. Two can let go of an
  object: the program, which releases it, and the look after a collection that finds it gone. A look asks for the object first and takes the place later, and
  in between the place may have another object. So a place has a number that goes up whenever it is taken or given back, and the look names the one it saw.
-/

namespace FerroLean.Bindings.DotNet.OwnersByTurn

structure Place where
  /-- How often the place was taken and given back: odd while an object has it. -/
  turn : Nat := 0
  /-- The turns whose handles were released. -/
  released : List Nat := []
  deriving DecidableEq, Repr

inductive Step where
  /-- An object of .NET takes the place, if it is free. -/
  | take
  /-- The object that has the place lets go of its handle. -/
  | release
  /-- The look that saw the place in a turn has found the object gone. -/
  | gone (seen : Nat)

/-- `asks`: the look takes the place only where the turn is still the one it saw. -/
def step (asks : Bool) (p : Place) : Step → Place
  | .take => if p.turn % 2 = 0 then { p with turn := p.turn + 1 } else p
  | .release => if p.turn % 2 = 1 then ⟨p.turn + 1, p.turn :: p.released⟩ else p
  | .gone seen => if p.turn % 2 = 1 ∧ (asks = true → p.turn = seen) then ⟨p.turn + 1, p.turn :: p.released⟩ else p

def run (asks : Bool) (steps : List Step) : Place := steps.foldl (step asks) {}

/-- Without the number the look releases the handle of the next object: the second one of the place, which nobody let go of. -/
theorem without_the_turn_the_next_object_loses_its_handle :
    (run false [.take, .release, .take, .gone 1]).released = [3, 1] ∧ (run true [.take, .release, .take, .gone 1]).released = [1] := by decide

/-- A look that saw another turn changes nothing. -/
theorem a_look_takes_only_what_it_saw (p : Place) (seen : Nat) (other : p.turn ≠ seen) : step true p (.gone seen) = p := by
  simp [step, other]

abbrev Right (p : Place) : Prop := p.released.Nodup ∧ ∀ t ∈ p.released, t < p.turn

theorem right_with_one_more (p : Place) (h : Right p) : Right ⟨p.turn + 1, p.turn :: p.released⟩ := by
  refine ⟨List.nodup_cons.mpr ⟨fun there => Nat.lt_irrefl _ (h.2 _ there), h.1⟩, fun t there => ?_⟩
  rcases List.mem_cons.mp there with same | there
  · exact same ▸ Nat.lt_succ_self _
  · exact Nat.lt_succ_of_lt (h.2 t there)

theorem right_after_a_step (asks : Bool) (p : Place) (s : Step) (h : Right p) : Right (step asks p s) := by
  cases s with
  | take =>
    simp only [step]
    split
    · exact ⟨h.1, fun t there => Nat.lt_succ_of_lt (h.2 t there)⟩
    · exact h
  | release =>
    simp only [step]
    split
    · exact right_with_one_more p h
    · exact h
  | gone seen =>
    simp only [step]
    split
    · exact right_with_one_more p h
    · exact h

/-- In whatever order objects come and go and looks find them gone, the handle of a turn is released once. -/
theorem each_turn_is_released_once (asks : Bool) (steps : List Step) : (run asks steps).released.Nodup := by
  suffices ∀ p : Place, Right p → Right (steps.foldl (step asks) p) from (this {} ⟨by simp, by simp⟩).1
  induction steps with
  | nil => exact fun _ h => h
  | cons s rest ih => exact fun p h => ih _ (right_after_a_step asks p s h)

end FerroLean.Bindings.DotNet.OwnersByTurn
