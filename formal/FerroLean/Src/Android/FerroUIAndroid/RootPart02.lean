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

end FerroLean.Src.Android.FerroUIAndroid.RootPart02
