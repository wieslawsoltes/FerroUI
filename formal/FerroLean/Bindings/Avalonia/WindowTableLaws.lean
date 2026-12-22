import FerroLean.Bindings.Avalonia.WindowTable

/-!
  # FerroLean.Bindings.Avalonia.WindowTableLaws

  What .NET may rely on when it reads the table of a window (`WindowTable`): the walk, the parents, the time of the writes and the names of rows.
-/

namespace FerroLean.Bindings.Avalonia.WindowTableLaws
open FerroLean.Bindings.Avalonia.WindowTable

theorem every_table_is_the_same (steps : List Step) : Same (run steps) := by
  suffices ∀ s, Same s → Same (steps.foldl step s) from
    this {} ⟨fun _ _ => rfl, fun _ _ has => absurd has List.not_mem_nil, fun _ => List.nodup_nil⟩
  induction steps with
  | nil => exact fun _ h => h
  | cons a rest ih =>
    intro s h
    refine ih _ ?_
    cases a with
    | insert p i c =>
      simp only [step]
      split
      · rename_i fine
        have free := fine.2
        simp only [isFree, Bool.and_eq_true, bne_iff_ne, beq_iff_eq, ne_eq] at free
        exact linked s h p c _ _ (List.take_append_drop i _).symm fine.1 free.1 free.2
      · exact h
    | remove p i =>
      simp only [step]
      split
      · exact h
      · rename_i c rest there
        exact unlinked s h p c _ _ (by rw [← there]; exact (List.take_append_drop i _).symm)

/-- After every sequence of changes .NET walks over the children FerroUI has, in their order. -/
theorem a_walk_is_the_list_of_ferroui (steps : List Step) (p most : Nat) (hp : p ≠ 0) (all : ((run steps).kids p).length ≤ most) :
    walk (run steps).table.next most ((run steps).table.first p) = (run steps).kids p :=
  have h := every_table_is_the_same steps
  a_walk_gives_the_chain _ _ (fun c hc => (h.parents p c hc).1) _ _ (h.chains p hp) all

/-- And each of them names its parent, so a walk up needs no list. -/
theorem a_child_names_its_parent (steps : List Step) (p c : Nat) (has : c ∈ (run steps).kids p) : (run steps).table.parent c = p :=
  ((every_table_is_the_same steps).parents p c has).2.2

/-- Counterexample: a handler that is called after the first of the two links of a change is written. It finds the new child and none of the others. -/
theorem half_a_change_loses_the_others :
    let s := run [.insert 1 0 2, .insert 1 1 3]
    let half := put s.table.first 1 4
    walk s.table.next 9 (half 1) = [4] ∧ (step s (.insert 1 0 4)).kids 1 = [4, 2, 3] ∧
      walk (step s (.insert 1 0 4)).table.next 9 ((step s (.insert 1 0 4)).table.first 1) = [4, 2, 3] := by decide

/-- How often a row was given back, which is part of its name. -/
def generations (freed : List Nat) (r : Nat) : Nat := freed.count r

/-- The name of a row finds its element as long as the row was not given back, and nobody after that, whoever has the row then. -/
theorem an_old_name_finds_nobody (before after : List Nat) (r : Nat) :
    generations (before ++ after) r = generations before r ↔ r ∉ after := by
  simp only [generations, List.count_append]
  constructor
  · intro same has
    have := List.count_pos_iff.2 has
    omega
  · intro none
    rw [List.count_eq_zero_of_not_mem none]
    rfl

end FerroLean.Bindings.Avalonia.WindowTableLaws
