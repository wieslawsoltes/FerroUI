/-!
  # FerroLean.Src.FerroUIBase.TypeNames

  A message names a type as the original does, and with the feature `original-names` the library has no text for it: the name is made from the
  number of the type when somebody asks (`src/FerroUI.Base/type_names.rs`).

  * What shows a name shows one, whether it was stored or not, and the same one each time.
  * A name is kept as long as the program runs, once: the memory is that of the different names somebody saw, however often.
-/

namespace FerroLean.Src.FerroUIBase.TypeNames

/-- `name_of`: `stored` is empty with the feature. -/
def nameOf (byNumber : Nat → String) (original : Bool) (id : Nat) (stored : String) : String :=
  if original = true ∧ stored = "" then byNumber id else stored

theorem a_stored_name_is_shown (byNumber : Nat → String) (id : Nat) (stored : String) : nameOf byNumber false id stored = stored := by
  simp [nameOf]

theorem with_nothing_stored_the_number_names_it (byNumber : Nat → String) (id : Nat) : nameOf byNumber true id "" = byNumber id := by
  simp [nameOf]

/-- `name_by_number`: the list of the names, with this one in it. -/
def keep (names : List String) (name : String) : List String := if name ∈ names then names else names ++ [name]

theorem kept_names_differ (names : List String) (name : String) (once : names.Nodup) : (keep names name).Nodup := by
  unfold keep
  split
  · exact once
  · rename_i new
    refine List.nodup_append.2 ⟨once, by simp, ?_⟩
    intro one has other is same
    rw [same, List.mem_singleton.1 is] at has
    exact new has

/-- Every name is there once, whatever is asked for and how often. -/
theorem each_name_is_kept_once (asked : List String) : (asked.foldl keep []).Nodup := by
  have all : ∀ (asked names : List String), names.Nodup → (asked.foldl keep names).Nodup := by
    intro asked
    induction asked with
    | nil => intro names once; exact once
    | cons name rest ih => intro names once; exact ih _ (kept_names_differ names name once)
  exact all asked [] (by simp)

theorem asked_again_it_costs_nothing (names : List String) (name : String) : keep (keep names name) name = keep names name := by
  have there : name ∈ keep names name := by
    unfold keep
    split
    · assumption
    · simp
  show (if name ∈ keep names name then keep names name else keep names name ++ [name]) = keep names name
  exact ite_eq_left there

end FerroLean.Src.FerroUIBase.TypeNames
