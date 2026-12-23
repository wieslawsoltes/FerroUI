/-!
  # FerroLean.Src.FerroUIMediaCamera.Root
-/

namespace FerroLean.Src.FerroUIMediaCamera.Root

-- 4. src/FerroUI.Media.Camera (`lib.rs:L522-593`)
inductive RecState | active | finishing | complete | cancelled
  deriving Repr, DecidableEq

def recCancel : RecState → RecState
  | .active => .cancelled
  | .finishing => .cancelled
  | .complete => .complete
  | .cancelled => .cancelled

def recCanFinish (s : RecState) : Bool := s == .active

theorem media_camera_recording_cancel_idempotent_and_terminal (s : RecState) :
    recCancel (recCancel s) = recCancel s ∧
    recCancel .complete = .complete ∧
    (recCanFinish s = true ↔ s = .active) := by
  cases s <;> decide

end FerroLean.Src.FerroUIMediaCamera.Root
