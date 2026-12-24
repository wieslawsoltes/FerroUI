/-!
  # FerroLean.Src.FerroUIReactiveUI.Registration
-/

namespace FerroLean.Src.FerroUIReactiveUI.Registration

def runStaticCtor (ran ok : Bool) : Bool × Bool :=
  if ran then (false, true) else (true, ok)

theorem static_constructor_latch_monotone_after_success (ok : Bool) :
    (runStaticCtor true ok) = (false, true) ∧
    (runStaticCtor false true) = (true, true) ∧
    (runStaticCtor (runStaticCtor false true).2 ok).1 = false := by
  cases ok <;> decide

end FerroLean.Src.FerroUIReactiveUI.Registration
