/-!
  # FerroUI.Presentation: undo and redo

  The model of the history of `Editor` in `edit/mod.rs`: `run` without merging, `push_undo`, `undo`
  and `redo`. A state is everything that undo brings back. The last step is the first of a list.
-/

namespace FerroLean.Src.OpenXml.FerroUIPresentation.History

structure History (State : Type) where
  state : State
  undone : List State
  redone : List State

/-- `HISTORY`: how many steps are kept. -/
def most : Nat := 500

variable {State : Type}

def History.run (history : History State) (state : State) : History State :=
  ⟨state, (history.state :: history.undone).take most, []⟩

def History.undo : History State → History State
  | ⟨state, before :: rest, redone⟩ => ⟨before, rest, state :: redone⟩
  | history => history

def History.redo : History State → History State
  | ⟨state, undone, after :: rest⟩ => ⟨after, state :: undone, rest⟩
  | history => history

/-- `edit/mod.rs`: undo brings back what was there before a command. -/
theorem editor_undo_takes_a_command_back (history : History State) (state : State) :
    (history.run state).undo.state = history.state := by
  simp [History.run, History.undo, most]

/-- `edit/mod.rs`: redo after undo changes nothing, and neither does undo after redo. -/
theorem editor_redo_takes_undo_back (history : History State) :
    (history.undone ≠ [] → history.undo.redo = history) ∧
    (history.redone ≠ [] → history.redo.undo = history) := by
  obtain ⟨state, undone, redone⟩ := history
  constructor
  · intro h
    cases undone with
    | nil => exact absurd rfl h
    | cons before rest => rfl
  · intro h
    cases redone with
    | nil => exact absurd rfl h
    | cons after rest => rfl

/-- `edit/mod.rs`: the history has an end, whatever was done. -/
theorem editor_history_is_bounded (history : History State) (state : State)
    (h : history.undone.length + history.redone.length ≤ most) :
    (history.run state).undone.length ≤ most ∧
    history.undo.undone.length + history.undo.redone.length ≤ most ∧
    history.redo.undone.length + history.redo.redone.length ≤ most := by
  obtain ⟨now, undone, redone⟩ := history
  refine ⟨by simp only [History.run, List.length_take]; omega, ?_, ?_⟩
  · cases undone with
    | nil => simpa [History.undo] using h
    | cons before rest => simp [History.undo] at h ⊢; omega
  · cases redone with
    | nil => simpa [History.redo] using h
    | cons after rest => simp [History.redo] at h ⊢; omega

/-- `edit/mod.rs`: a command after undo leaves nothing to redo. -/
theorem editor_command_clears_redo (history : History State) (state : State) :
    (history.run state).redo = history.run state := rfl

end FerroLean.Src.OpenXml.FerroUIPresentation.History
