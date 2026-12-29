/-!
  # FerroLean.Bindings.DotNet.FetchedAhead

  The objects a collection let go are taken back in groups from the end of a list. While a group goes, the memory of the
  one after it is fetched (`managed_released::take_back`). Nothing depends on that being right but the time: this file says
  that it is the group that goes next, unless others came to the end of the list meanwhile.
-/

namespace FerroLean.Bindings.DotNet.FetchedAhead

variable {α : Type}

/-- How many go together, from a list of `length`, where `left` may go in all. -/
def count (size length left : Nat) : Nat := min (min length left) size

/-- The group that goes. -/
def group (size : Nat) (rest : List α) (left : Nat) : List α := rest.drop (rest.length - count size rest.length left)

/-- What stays for the next turn. -/
def stays (size : Nat) (rest : List α) (left : Nat) : List α := rest.take (rest.length - count size rest.length left)

/-- What is fetched while the group goes: as many from the end of what stays as go together. -/
def fetched (size : Nat) (rest : List α) (left : Nat) : List α :=
  let from' := rest.length - count size rest.length left
  (stays size rest left).drop (from' - min from' size)

theorem count_le (size length left : Nat) : count size length left ≤ length := by unfold count; omega

/-- What is fetched is what goes next, at once or when objects are taken back the next time: that is never less than a
    group. -/
theorem what_is_fetched_goes_next (size : Nat) (rest : List α) (left next : Nat) (whole : size ≤ next) :
    fetched size rest left = group size (stays size rest left) next := by
  have length : (stays size rest left).length = rest.length - count size rest.length left := by
    simp [stays, List.length_take]
  have same : count size (rest.length - count size rest.length left) next =
      min (rest.length - count size rest.length left) size := by
    generalize rest.length - count size rest.length left = from'
    unfold count
    omega
  simp only [fetched, group, length, same]

/-- Every one goes once: the group and what stays are the list. -/
theorem a_group_and_the_rest_are_all (size : Nat) (rest : List α) (left : Nat) :
    stays size rest left ++ group size rest left = rest := List.take_append_drop _ rest

end FerroLean.Bindings.DotNet.FetchedAhead
