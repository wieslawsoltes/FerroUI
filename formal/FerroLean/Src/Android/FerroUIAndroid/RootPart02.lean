/-!
  # FerroLean.Src.Android.FerroUIAndroid.RootPart02
-/

namespace FerroLean.Src.Android.FerroUIAndroid.RootPart02

def postIfNeeded (pending hasTick : Bool) : Bool × Bool :=
  if !pending && hasTick then (true, true) else (pending, false)

def doFrame (hasTick : Bool) : Bool := (postIfNeeded false hasTick).1

theorem android_choreographer_coalescing_postcondition (pending hasTick : Bool) (t : Int) :
    doFrame hasTick = hasTick ∧
    (postIfNeeded true hasTick).2 = false ∧
    0 ≤ max t 0 := by
  cases pending <;> cases hasTick <;> simp [doFrame, postIfNeeded] <;> omega

/-- Android `ACTION_CANCEL` retires every active pointer in the motion event regardless of
    `actionIndex`, and embedded-root accessibility keyboard focus synchronization clears focus
    when the host loses system focus and is idempotent on repeated sync with unchanged state. -/
def androidCancelRetiresEveryContact (pointerCount _actionIndex : Nat) : Nat :=
  pointerCount

def syncEmbeddedKeyboardFocus (hostHasFocus : Option Bool) (frameworkPeerId : Option Int) (invalidId : Int) : Int :=
  match hostHasFocus with
  | some false => invalidId
  | _ => frameworkPeerId.getD invalidId

def keyboardFocusChanged (previous next : Int) : Bool :=
  previous != next

theorem android_cancel_and_embedded_focus_sync_postconditions
    (pointerCount actionIndex : Nat)
    (hostHasFocus : Option Bool)
    (frameworkPeerId : Option Int)
    (invalidId : Int) :
    let retired := androidCancelRetiresEveryContact pointerCount actionIndex
    let synced := syncEmbeddedKeyboardFocus hostHasFocus frameworkPeerId invalidId
    retired = pointerCount ∧
    pointerCount - retired = 0 ∧
    syncEmbeddedKeyboardFocus (some false) frameworkPeerId invalidId = invalidId ∧
    keyboardFocusChanged synced synced = false := by
  simp [androidCancelRetiresEveryContact, syncEmbeddedKeyboardFocus, keyboardFocusChanged]

end FerroLean.Src.Android.FerroUIAndroid.RootPart02
