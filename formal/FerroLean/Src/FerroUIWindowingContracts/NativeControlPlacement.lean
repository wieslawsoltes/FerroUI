/-!
  # FerroLean.Src.FerroUIWindowingContracts.NativeControlPlacement

  The place of a native control in its window
  (`src/FerroUI.Windowing.Contracts/platform/i_native_control_host_impl.rs`, #2672).

  `the_last_word_places_the_control`: `set_below_surface`. An attachment that knows both places is
  where it was told last, and one of a platform that does not stays above the surface.
-/

namespace FerroLean.Src.FerroUIWindowingContracts.NativeControlPlacement

/-- An attachment: whether the platform can place the control below, and where it is. -/
structure Attachment where
  knowsBelow : Bool
  isBelow : Bool := false
  deriving DecidableEq, Repr

/-- `set_below_surface`, whose default does nothing. -/
def setBelowSurface (attachment : Attachment) (value : Bool) : Attachment :=
  if attachment.knowsBelow then { attachment with isBelow := value } else attachment

def setAll (attachment : Attachment) (values : List Bool) : Attachment :=
  values.foldl setBelowSurface attachment

theorem the_last_word_places_the_control (attachment : Attachment) (values : List Bool)
    (last : Bool) :
    (attachment.knowsBelow = true → (setAll attachment (values ++ [last])).isBelow = last) ∧
    (attachment.knowsBelow = false → setAll attachment values = attachment) := by
  have keeps : ∀ (values : List Bool) (a : Attachment), (setAll a values).knowsBelow = a.knowsBelow := by
    intro values
    induction values with
    | nil => intro a; rfl
    | cons value rest ih =>
      intro a
      have step : setAll a (value :: rest) = setAll (setBelowSurface a value) rest := rfl
      rw [step, ih]
      unfold setBelowSurface
      split <;> rfl
  constructor
  · intro knows
    have known := (keeps values attachment).trans knows
    simp only [setAll, List.foldl_append, List.foldl_cons, List.foldl_nil] at known ⊢
    simp [setBelowSurface, known]
  · intro unknown
    induction values with
    | nil => rfl
    | cons value rest ih =>
      have step : setAll attachment (value :: rest) = setAll (setBelowSurface attachment value) rest := rfl
      have same : setBelowSurface attachment value = attachment := by simp [setBelowSurface, unknown]
      rw [step, same, ih]

end FerroLean.Src.FerroUIWindowingContracts.NativeControlPlacement
