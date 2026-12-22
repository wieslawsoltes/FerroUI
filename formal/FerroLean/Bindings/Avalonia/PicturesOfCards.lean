/-!
  # FerroLean.Bindings.Avalonia.PicturesOfCards

  An application draws with its own graphics and has a surface of the composition show the picture (`native/src/members_interop.rs`). What
  crosses is the handle the platform has for the memory of the graphics card, and what the picture is like.

  * A dma-buf has up to four planes, and a number of each in up to three lists. A list with fewer than there are planes is refused, so whoever
    reads the number of a plane finds one.
  * The task of .NET ends once: at once where the renderer is ready, when it is otherwise, with the failure of its job or with nothing.
-/

namespace FerroLean.Bindings.Avalonia.PicturesOfCards

/-- `planes`: nothing where the application has no such list; without a number of planes there is the one of the handle itself. -/
def planes (numbers : Option (List Nat)) (count : Nat) : Except Unit (Option (List Nat)) := match numbers with
  | none => .ok none
  | some items => if items.length < max count 1 then .error () else .ok (some items)

/-- Each plane has its number, and the first always has. -/
theorem every_plane_has_its_number (numbers : Option (List Nat)) (count : Nat) (items : List Nat) (is : planes numbers count = .ok (some items)) :
    (∀ plane, plane < count → plane < items.length) ∧ 0 < items.length := by
  unfold planes at is
  split at is
  · cases is
  · split at is
    · cases is
    · rename_i enough
      cases is
      exact ⟨fun plane low => by omega, by omega⟩

/-- Counterexample: a list that is not looked at has no number for the second plane. -/
theorem a_short_list_is_refused : planes (some [8]) 2 = .error () := by rfl

/-- What happens to a job of the renderer that a task of .NET waits for. -/
inductive Act where
  | done (failed : Bool)
  | goesOn

/-- `follow`: `done` is what the job is now, `told` how the task ended. -/
structure Task where
  done : Option Bool
  told : List Bool

/-- `on_completed`: called at once for a job that is done, else when it is. -/
def followed (done : Option Bool) : Task := ⟨done, done.toList⟩

def step (t : Task) : Act → Task
  | .goesOn => t
  | .done failed => if t.done.isSome then t else ⟨some failed, t.told ++ [failed]⟩

/-- The task ends as the job does, once, whatever happens and whenever it was asked for. -/
theorem told_once_as_it_ended (before : Option Bool) (acts : List Act) :
    let t := acts.foldl step (followed before)
    t.told = t.done.toList := by
  have all : ∀ (acts : List Act) (t : Task), t.told = t.done.toList → (acts.foldl step t).told = (acts.foldl step t).done.toList := by
    intro acts
    induction acts with
    | nil => intro t right; exact right
    | cons act rest ih =>
      intro t right
      refine ih _ ?_
      cases act with
      | goesOn => exact right
      | done failed =>
        obtain ⟨done, told⟩ := t
        cases done with
        | none => simpa [step] using right
        | some was => simpa [step] using right
  exact all acts (followed before) rfl

end FerroLean.Bindings.Avalonia.PicturesOfCards
