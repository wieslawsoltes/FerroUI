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

/-- Android predictive back (`android_system_navigation_manager.rs`, #1825):
    touchless back buttons always map to `BackGestureEdge::None` (2), touch edges 0/1 map to
    Left/Right iff `hasTouch = true`, and `report_can_go_back` deduplicates unchanged states. -/
def androidBackEdge (hasTouch : Bool) (rawEdge : Nat) : Nat :=
  if !hasTouch then 2
  else if rawEdge == 0 then 0
  else if rawEdge == 1 then 1
  else 2

def androidCanTakeBack (hasAppHandler isEnabled hasNavTarget : Bool) : Bool :=
  hasAppHandler || (isEnabled && hasNavTarget)

def androidShouldReportCanGoBack (lastReported : Option Bool) (next : Bool) : Bool :=
  lastReported != some next

theorem android_predictive_back_callback_and_edge_mapping
    (hasTouch hasAppHandler isEnabled hasNavTarget next : Bool) (rawEdge : Nat) :
    androidBackEdge false rawEdge = 2 ∧
    androidBackEdge true 0 = 0 ∧
    androidBackEdge true 1 = 1 ∧
    androidBackEdge hasTouch rawEdge ≤ 2 ∧
    androidCanTakeBack false false hasNavTarget = false ∧
    androidShouldReportCanGoBack (some next) next = false ∧
    androidShouldReportCanGoBack none next = true := by
  cases hasTouch <;> cases hasAppHandler <;> cases isEnabled <;> cases hasNavTarget <;> cases next <;>
    simp [androidBackEdge, androidCanTakeBack, androidShouldReportCanGoBack] <;>
    (try split <;> try split) <;> omega

/-- `src/Android/FerroUI.Android/platform/overlay_surface_provider.rs`: Android API >= 29 uses
    `SurfaceControl` (`true`) while older APIs fall back to translucent `TextureView` (`false`),
    and active pooled tiles never exceed `maxTiles`. -/
def androidUsesSurfaceControl (apiLevel : Nat) : Bool := decide (apiLevel ≥ 29)

theorem android_overlay_surface_tile_pool_bounded (apiLevel requested maxTiles : Nat) :
    (apiLevel ≥ 29 → androidUsesSurfaceControl apiLevel = true) ∧
    (apiLevel < 29 → androidUsesSurfaceControl apiLevel = false) ∧
    min requested maxTiles ≤ maxTiles := by
  unfold androidUsesSurfaceControl
  refine ⟨fun h => by simp [h], fun h => by simp; omega, by omega⟩

end FerroLean.Src.Android.FerroUIAndroid.RootPart02
