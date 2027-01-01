/-!
  # FerroLean.Native.FerroUINative.OSXNativeViewsBelow

  Native views below the view of a top-level on macOS (#2672).

  `one_leave_for_each_stay`: `pointerIsOverNative:` (`native/FerroUI.Native/src/OSX/FrnView.mm`). The top-level
  hears that the pointer left once for each stay over the native views, and nothing of the moves there.

  `the_holder_follows_its_word`: `Place` (`native/FerroUI.Native/src/OSX/controlhost.mm`).
-/

namespace FerroLean.Native.FerroUINative.OSXNativeViewsBelow

set_option linter.unusedSimpArgs false

/-- What the top-level hears of a move of the pointer. -/
inductive Heard
  | move
  | left
  deriving DecidableEq, Repr

/-- A move over (`true`) or beside (`false`) the native views, after one that was `before`. -/
def hears (before over : Bool) : List Heard :=
  if over then (if before then [] else [Heard.left]) else [Heard.move]

def hearsAll : Bool → List Bool → List Heard
  | _, [] => []
  | before, over :: rest => hears before over ++ hearsAll over rest

/-- The moves beside the native views are heard, each of them once. -/
theorem every_move_beside_is_heard (before : Bool) (moves : List Bool) :
    (hearsAll before moves).count Heard.move = moves.count false := by
  induction moves generalizing before with
  | nil => rfl
  | cons over rest ih =>
    cases over <;> cases before <;> simp [hearsAll, hears, ih, List.count_cons, List.count_append]

/-- Between two times the pointer left, it was back. -/
theorem one_leave_for_each_stay (before : Bool) (moves : List Bool) :
    (hearsAll before moves).count Heard.left ≤ moves.count false + (if before then 0 else 1) := by
  induction moves generalizing before with
  | nil => simp [hearsAll]
  | cons over rest ih =>
    have next := ih over
    cases over <;> cases before <;>
      simp [hearsAll, hears, List.count_cons, List.count_append] at next ⊢ <;> omega

/-- Where the holder of a native view is. -/
inductive Parent
  | inside
  | beside
  deriving DecidableEq, Repr

/-- `Place`: beside the view of the top-level and below it, where that has a view around it. -/
def place (below hasOuter : Bool) : Parent := if below && hasOuter then .beside else .inside

theorem the_holder_follows_its_word (below hasOuter : Bool) :
    (place below hasOuter = .beside ↔ below = true ∧ hasOuter = true) ∧
    (below = false → place below hasOuter = .inside) := by
  cases below <;> cases hasOuter <;> decide

end FerroLean.Native.FerroUINative.OSXNativeViewsBelow
