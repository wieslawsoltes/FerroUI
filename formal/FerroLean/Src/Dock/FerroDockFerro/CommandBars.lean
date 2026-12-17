/-!
  # FerroLean.Src.Dock.FerroDockFerro.CommandBars
-/

namespace FerroLean.Src.Dock.FerroDockFerro.CommandBars

def emitBar (hasContent : Bool) (itemCount : Nat) : Bool :=
  hasContent || decide (0 < itemCount)

theorem dock_command_bar_build_filter_len_le (defs : List (Bool × Nat)) :
    (defs.filter fun d => emitBar d.1 d.2).length ≤ defs.length ∧
    emitBar false 0 = false ∧ emitBar true 0 = true := by
  refine ⟨List.length_filter_le _ _, by decide, by decide⟩

end FerroLean.Src.Dock.FerroDockFerro.CommandBars
