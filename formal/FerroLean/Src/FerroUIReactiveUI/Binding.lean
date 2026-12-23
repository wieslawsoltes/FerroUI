/-!
  # FerroLean.Src.FerroUIReactiveUI.Binding
-/

namespace FerroLean.Src.FerroUIReactiveUI.Binding

/-- Fixed `ObservableAsPropertyHelper::Core::deliver` (fixes BUG-4!):
    checking `disposed` before mutating `lastValue` guarantees strict disposal quiescence! -/
def oaphDeliver {α : Type} (disposed : Bool) (lastValue incoming : α) : α × Bool :=
  if disposed then (lastValue, false) else (incoming, true)

theorem rxui_oaph_disposal_quiescence {α : Type} (lastVal incoming : α) :
    oaphDeliver true lastVal incoming = (lastVal, false) := rfl

end FerroLean.Src.FerroUIReactiveUI.Binding
