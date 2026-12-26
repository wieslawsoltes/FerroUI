/-!
  # FerroLean.Src.FerroUIBase.UsedMedia

  A change of a brush, a pen or a transform that nobody draws with and nobody listens to is told to nobody (`src/FerroUI.Base/media/used.rs`).
  Its use begins with a look at all of its values, and from then on each change is told.
-/

namespace FerroLean.Src.FerroUIBase.UsedMedia

inductive Step where
  | set (value : Nat)
  /-- Somebody draws with the object from now on, or listens to it. -/
  | use

structure Object where
  value : Nat := 0
  isUsed : Bool := false
  /-- What those who use it know of it. -/
  known : Option Nat := none
  /-- How many changes were told. -/
  told : Nat := 0

def step (o : Object) : Step → Object
  | .set value => if o.isUsed then { o with value := value, known := some value, told := o.told + 1 } else { o with value := value }
  | .use => { o with isUsed := true, known := some o.value }

/-- Whatever was written before the use began and after it, who uses the object knows its value. -/
theorem who_uses_it_knows_its_value (steps : List Step) : ∀ o : Object, (o.isUsed = true → o.known = some o.value) →
    (steps.foldl step o).isUsed = true → (steps.foldl step o).known = some (steps.foldl step o).value := by
  induction steps with
  | nil => exact fun _ known => known
  | cons s rest ih =>
    intro o known
    refine ih (step o s) ?_
    cases s with
    | set value => cases is : o.isUsed <;> simp [step, is]
    | use => simp [step]

/-- The values of an object nobody uses yet are told to nobody. -/
theorem nothing_is_told_before_the_use (values : List Nat) : ∀ o : Object, o.isUsed = false →
    ((values.map Step.set).foldl step o).told = o.told := by
  induction values with
  | nil => exact fun _ _ => rfl
  | cons value rest ih =>
    intro o unused
    have same : step o (.set value) = { o with value := value } := by simp [step, unused]
    rw [List.map_cons, List.foldl_cons, same]
    exact ih _ unused

end FerroLean.Src.FerroUIBase.UsedMedia
