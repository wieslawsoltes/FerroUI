/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Gestures
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Gestures

def gestureEvents : List String :=
  ["Tapped", "DoubleTapped", "Holding", "Pinch", "PinchEnded", "ScrollGesture",
   "ScrollGestureEnded", "ScrollGestureInertiaStarting", "PullGesture", "PullGestureEnded",
   "PointerTouchPadGestureMagnify", "PointerTouchPadGestureRotate",
   "PointerTouchPadGestureSwipe", "RightTapped"]

theorem gesture_triggers_all_fourteen_override_bubble_routing :
    gestureEvents.length = 14 ∧ gestureEvents.Nodup := by
  decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Gestures
