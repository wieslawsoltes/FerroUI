/-!
  # FerroLean.Src.FerroUIMediaOpenGL.Root
-/

namespace FerroLean.Src.FerroUIMediaOpenGL.Root

-- 13. src/FerroUI.Media.OpenGL (`renderer.rs:L50-71`)
inductive GlDropAction | rollbackComplete | quarantineIndeterminate | waitForFence
  deriving Repr, DecidableEq

def glSubmissionDrop (recording scheduled : Bool) : GlDropAction :=
  if !recording then .rollbackComplete
  else if !scheduled then .quarantineIndeterminate
  else .waitForFence

theorem media_opengl_submission_drop_never_frees_unscheduled_recording :
    glSubmissionDrop false false = .rollbackComplete ∧
    glSubmissionDrop true false = .quarantineIndeterminate ∧
    glSubmissionDrop true true = .waitForFence := by
  decide

end FerroLean.Src.FerroUIMediaOpenGL.Root
