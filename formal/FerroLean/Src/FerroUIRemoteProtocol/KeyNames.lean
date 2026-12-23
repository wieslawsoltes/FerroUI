/-!
  # FerroLean.Src.FerroUIRemoteProtocol.KeyNames

  Some keys have several names (`src/FerroUI.Remote.Protocol/input/key.rs`). The name such a key prints is the one the reference prints: it halves its
  table, which is sorted by the values, and takes the name where it meets the value.

  * The name is one of that key, so what is printed is read back as the same key, whichever of its names it is.
  * It is not always the first name of the table.
-/

namespace FerroLean.Src.FerroUIRemoteProtocol.KeyNames

/-- The place at which halving `values`, from `low` to before `high`, meets `value`. -/
def meet (values : List Int) (value : Int) : Nat → Nat → Nat → Option Nat
  | 0, _, _ => none
  | steps + 1, low, high =>
    if high ≤ low then none
    else
      let middle := low + (high - 1 - low) / 2
      match values[middle]? with
      | none => none
      | some met =>
        if met = value then some middle
        else if met < value then meet values value steps (middle + 1) high
        else meet values value steps low middle

/-- `Key::name`. -/
def printed (table : List (String × Int)) (value : Int) : Option String :=
  ((meet (table.map Prod.snd) value table.length 0 table.length).bind (table[·]?)).map Prod.fst

/-- `Key::parse`. -/
def read (table : List (String × Int)) (name : String) : Option Int := (table.find? (·.1 == name)).map Prod.snd

/-- Where halving ends, the value is. -/
theorem the_place_has_the_value (values : List Int) (value : Int) (place : Nat) :
    ∀ steps low high, meet values value steps low high = some place → values[place]? = some value := by
  intro steps
  induction steps with
  | zero => intro low high met; simp [meet] at met
  | succ steps ih =>
    intro low high met
    unfold meet at met
    split at met
    · simp at met
    · dsimp only at met
      split at met
      · simp at met
      · rename_i found
        split at met
        · rename_i same
          simp only [Option.some.injEq] at met
          subst met same
          exact found
        · split at met
          · exact ih _ _ met
          · exact ih _ _ met

/-- What a key prints is read back as that key, where no name stands for two keys. -/
theorem a_printed_name_is_read_back (table : List (String × Int)) (one : ∀ a ∈ table, ∀ b ∈ table, a.1 = b.1 → a.2 = b.2)
    (value : Int) (name : String) (is : printed table value = some name) : read table name = some value := by
  simp only [printed, Option.map_eq_some_iff, Option.bind_eq_some_iff] at is
  obtain ⟨entry, ⟨place, met, there⟩, named⟩ := is
  have its := the_place_has_the_value _ _ _ _ _ _ met
  simp only [List.getElem?_map, there, Option.map_some, Option.some.injEq] at its
  have inside := List.mem_of_getElem? there
  unfold read
  cases search : table.find? (·.1 == name) with
  | none =>
    have never := List.find?_eq_none.mp search entry inside
    simp [named] at never
  | some first =>
    have same := List.find?_some search
    simp only [beq_iff_eq] at same
    simp only [Option.map_some, Option.some.injEq]
    rw [one first (List.mem_of_find?_eq_some search) entry inside (same.trans named.symm), its]

/-- Of three names of one key the second is printed. -/
theorem not_always_the_first : printed [("A", 1), ("B", 1), ("C", 1)] 1 = some "B" := by decide

end FerroLean.Src.FerroUIRemoteProtocol.KeyNames
