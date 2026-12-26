/-!
  # FerroLean.Src.FerroUIBase.OwnLayout

  A root within a window may have a layout manager of its own (`src/FerroUI.Base/layout/own_layout.rs`). An element asks what shows it for the
  manager, which is that of the nearest root above it that has one, and else that of the window.

  * The manager of a root hears what is below it, up to the next root that has one.
  * Nothing changes for an element that is not below the root, and everything is as before when the root gives its manager back.
-/

namespace FerroLean.Src.FerroUIBase.OwnLayout

/-- The manager that hears an element: `way` is the element and what is above it, up to the window, and `own` the managers of roots. -/
def hears (window : Nat) (own : Nat → Option Nat) (way : List Nat) : Nat := (way.findSome? own).getD window

/-- `lay_out_with`: `root` has a manager from now on, or none. -/
def lay_out_with (own : Nat → Option Nat) (root : Nat) (manager : Option Nat) : Nat → Option Nat :=
  fun element => if element = root then manager else own element

/-- What is below the root, with no other root that has one between, is heard by its manager. -/
theorem below_the_root_it_hears (window : Nat) (own : Nat → Option Nat) (root manager : Nat) (below above : List Nat)
    (none_between : ∀ element ∈ below, own element = none) :
    hears window (lay_out_with own root (some manager)) (below ++ root :: above) = manager := by
  induction below with
  | nil => simp [hears, lay_out_with]
  | cons element rest ih =>
    have here := none_between element List.mem_cons_self
    have later := ih fun one there => none_between one (List.mem_cons_of_mem _ there)
    by_cases is : element = root
    · simp [hears, lay_out_with, is]
    · simpa [hears, lay_out_with, is, here] using later

/-- An element that is not below the root is heard by who heard it before. -/
theorem elsewhere_nothing_changes (window : Nat) (own : Nat → Option Nat) (root : Nat) (manager : Option Nat) (way : List Nat)
    (elsewhere : root ∉ way) : hears window (lay_out_with own root manager) way = hears window own way := by
  induction way with
  | nil => rfl
  | cons element rest ih =>
    have other : element ≠ root := fun is => elsewhere (is ▸ List.mem_cons_self)
    have later := ih fun there => elsewhere (List.mem_cons_of_mem _ there)
    simp only [hears, List.findSome?_cons, lay_out_with, other, ite_false] at later ⊢
    cases own element with
    | none => exact later
    | some manager => rfl

/-- A root that gives its manager back leaves all as it was. -/
theorem given_back_it_is_as_before (own : Nat → Option Nat) (root manager : Nat) (had_none : own root = none) :
    lay_out_with (lay_out_with own root (some manager)) root none = own := by
  funext element
  by_cases is : element = root
  · simp [lay_out_with, is, had_none]
  · simp [lay_out_with, is]

end FerroLean.Src.FerroUIBase.OwnLayout
