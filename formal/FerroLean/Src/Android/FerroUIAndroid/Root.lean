/-!
  # FerroLean.Src.Android.FerroUIAndroid.Root
-/

namespace FerroLean.Android.Root

def postIfNeeded (pending hasTick : Bool) : Bool × Bool :=
  if !pending && hasTick then (true, true) else (pending, false)

def doFrame (hasTick : Bool) : Bool := (postIfNeeded false hasTick).1

theorem android_choreographer_coalescing_postcondition (pending hasTick : Bool) (t : Int) :
    doFrame hasTick = hasTick ∧
    (postIfNeeded true hasTick).2 = false ∧
    0 ≤ max t 0 := by
  cases pending <;> cases hasTick <;> simp [doFrame, postIfNeeded] <;> omega

end FerroLean.Android.Root
