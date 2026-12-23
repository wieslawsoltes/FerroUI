/-!
  # FerroLean.Components.FerroBoard.FerroBoardCore.Editor
-/

namespace FerroLean.Components.FerroBoard.FerroBoardCore.Editor

structure EdState where
  cur : Nat
  undo : List Nat
  redo : List Nat
  deriving DecidableEq

def edUndo (s : EdState) : EdState :=
  match s.undo with | [] => s | prev :: tl => ⟨prev, tl, s.cur :: s.redo⟩

def edRedo (s : EdState) : EdState :=
  match s.redo with | [] => s | nxt :: tl => ⟨nxt, s.cur :: s.undo, tl⟩

def edRecord (maxSteps : Nat) (s : EdState) (nextVal : Nat) : EdState :=
  ⟨nextVal, (s.cur :: s.undo).take maxSteps, []⟩

theorem editor_undo_redo_roundtrip_and_max_steps_bound (c p : Nat) (u r : List Nat) (m v : Nat) :
    edRedo (edUndo ⟨c, p :: u, r⟩) = ⟨c, p :: u, r⟩ ∧
    edUndo (edRedo ⟨c, u, p :: r⟩) = ⟨c, u, p :: r⟩ ∧
    (edRecord m ⟨c, u, r⟩ v).undo.length ≤ m ∧
    (edRecord m ⟨c, u, r⟩ v).redo = [] := by
  refine ⟨rfl, rfl, List.length_take_le _ _, rfl⟩

end FerroLean.Components.FerroBoard.FerroBoardCore.Editor
