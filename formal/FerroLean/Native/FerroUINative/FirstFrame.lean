/-!
  # FerroLean.Native.FerroUINative.FirstFrame

  Who measures the start of an application hears once when its first frame came to the screen (`native/FerroUI.Native/src/OSX/metal.mm`). The handler is
  taken by the frame that asks for its time, and a frame without a drawable does not take it.

  * Whatever frames follow, it is told once at most, and by the first frame that has a drawable.
  * Without a handler no frame asks for its time.
-/

namespace FerroLean.Native.FerroUINative.FirstFrame

/-- `TellFirstFrame` of each frame, `true` for one with a drawable: the handlers that are told, with the place of the frame. -/
def told (handler : Option Nat) : Nat → List Bool → List (Nat × Nat)
  | _, [] => []
  | place, drawable :: frames =>
    match handler, drawable with
    | some who, true => (who, place) :: told none (place + 1) frames
    | handler, _ => told handler (place + 1) frames

theorem nobody_is_told_without_a_handler (frames : List Bool) : ∀ place, told none place frames = [] := by
  induction frames with
  | nil => intro place; rfl
  | cons drawable frames ih => intro place; cases drawable <;> exact ih _

theorem told_once (handler : Option Nat) (frames : List Bool) : ∀ place, (told handler place frames).length ≤ 1 := by
  induction frames with
  | nil => intro place; simp [told]
  | cons drawable frames ih =>
    intro place
    cases handler with
    | none => simp [nobody_is_told_without_a_handler]
    | some who =>
      cases drawable with
      | true => simp [told, nobody_is_told_without_a_handler]
      | false => simpa [told] using ih (place + 1)

/-- Frames without a drawable come first, and the next one tells it. -/
theorem by_the_first_with_a_drawable (who empty : Nat) (frames : List Bool) : ∀ place,
    told (some who) place (List.replicate empty false ++ true :: frames) = [(who, place + empty)] := by
  induction empty with
  | zero => intro place; simp [told, nobody_is_told_without_a_handler]
  | succ empty ih =>
    intro place
    simp only [List.replicate_succ, List.cons_append, told]
    rw [ih]
    simp only [List.cons.injEq, Prod.mk.injEq, true_and, and_true]
    omega

end FerroLean.Native.FerroUINative.FirstFrame
