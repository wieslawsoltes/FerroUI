/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Properties
-/

namespace FerroLean.InteractionsCustom.Properties

def forwardedAnimTypes : List String :=
  ["AttentionAnimations", "EntranceAnimations", "ExitAnimations", "FadeAnimation",
   "FramerMotionAnimations", "IAnimationBuilder", "RotateAnimation", "ScaleAnimation",
   "SelectingItemsControlBehavior", "SlidingAnimation", "SpecialAnimations"]

theorem animation_type_forwards_eleven_distinct_bijection :
    forwardedAnimTypes.length = 11 ∧ forwardedAnimTypes.Nodup := by
  decide

end FerroLean.InteractionsCustom.Properties
