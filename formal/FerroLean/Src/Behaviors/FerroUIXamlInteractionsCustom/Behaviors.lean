/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Behaviors
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Behaviors

def onScroll (extDelta : Int) (autoSc : Bool) (offY extH vpH : Int) : Bool × Bool :=
  if extDelta = 0 then (decide (offY ≥ extH - vpH - 1), false)
  else (autoSc, autoSc)

def onCollAdd (isAdd autoSc : Bool) : Bool := isAdd && autoSc

theorem auto_scroll_bottom_suppresses_when_scrolled_away (ed offY extH vpH : Int) (isAdd : Bool) :
    (onScroll 0 true offY extH vpH).2 = false ∧
    (onScroll ed false offY extH vpH).2 = false ∧
    onCollAdd isAdd false = false ∧
    onCollAdd false true = false := by
  unfold onScroll onCollAdd
  refine ⟨by simp, ?_, by cases isAdd <;> decide, by decide⟩
  split <;> rfl

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Behaviors
