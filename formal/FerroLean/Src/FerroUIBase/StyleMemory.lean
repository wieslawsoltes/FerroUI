/-!
  # FerroLean.Src.FerroUIBase.StyleMemory

  What keeps a shared set of rules, and the states in it: the elements that are in one of its states, the styles it was
  made from as long as they do not change, and other sets that know it (the set without a kind of rules, the set joined
  with another). The last can make a ring, which counting alone never frees; so they are cut when the styles change.
-/

namespace FerroLean.Src.FerroUIBase.StyleMemory

structure Memory where
  /-- The elements in a state of each set. -/
  elements : Nat → Nat
  /-- The sets that are found by what elements have in common, until a style they were made from changes. -/
  found : List Nat
  /-- Which set knows which other one. -/
  links : List (Nat × Nat)

/-- The count of a set. It is freed when it is zero. -/
def count (m : Memory) (set : Nat) : Nat := m.elements set + m.found.count set + (m.links.filter (·.2 = set)).length

/-- A style changes, or goes: the sets made from it are not found again, and what they and those around them know is cut. -/
def changed (cuts : Bool) (m : Memory) (made : List Nat) : Memory :=
  { m with found := m.found.filter (fun x => !made.contains x)
           links := if cuts then m.links.filter (fun l => !made.contains l.1 && !made.contains l.2) else m.links }

theorem a_ring_of_links_is_never_freed :
    let m : Memory := changed false ⟨fun _ => 0, [0, 1], [(0, 1), (1, 0)]⟩ [0, 1]
    (count m 0, count m 1) = (1, 1) := by decide

/-- Once a style changed, a set made from it is kept by the elements that still have it and by nothing else: it goes with
    the last of them. -/
theorem an_old_set_goes_with_its_last_element (m : Memory) (made : List Nat) (set : Nat) (old : set ∈ made) :
    count (changed true m made) set = m.elements set := by
  have found : (m.found.filter (fun x => !made.contains x)).count set = 0 := by
    rw [List.count_eq_zero]; intro h; simp [old] at h
  have links : ((m.links.filter (fun l => !made.contains l.1 && !made.contains l.2)).filter (·.2 = set)).length = 0 := by
    rw [List.length_eq_zero_iff, List.filter_eq_nil_iff]
    intro l hl c
    simp only [decide_eq_true_eq] at c
    simp [c, old] at hl
  simp only [count, changed, ite_true, found, links, Nat.add_zero]

/-- A set whose styles did not change is kept, also with no element: the next one like it finds it. -/
theorem a_set_waits_for_the_next_element (m : Memory) (made : List Nat) (set : Nat) (here : set ∈ m.found) (other : set ∉ made) :
    0 < count (changed true m made) set := by
  have : 0 < (m.found.filter (fun x => !made.contains x)).count set := List.count_pos_iff.mpr (by simp [here, other])
  simp only [count, changed]; omega

end FerroLean.Src.FerroUIBase.StyleMemory
