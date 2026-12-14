/-!
  # FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.Composition
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.Composition

def shiftFrames (off : Int) (fs : List Int) : List Int := fs.map (fun v => off + v)

theorem start_offset_animation_matches_zero_duration_endpoint (off : Int) (fs : List Int) :
    (shiftFrames off fs).length = fs.length ∧
    (shiftFrames off fs).getLast? = fs.getLast?.map (fun v => off + v) := by
  unfold shiftFrames
  refine ⟨List.length_map _ _, ?_⟩
  induction fs with
  | nil => rfl
  | cons x tl ih =>
    cases tl with
    | nil => rfl
    | cons y rest => simpa using ih

end FerroLean.Src.Behaviors.FerroUIXamlBehaviorsAnimations.Composition
