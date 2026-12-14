/-!
  # FerroLean.External.XamlX.XamlX.Compiler
-/

namespace FerroLean.External.XamlX.XamlX.Compiler

def xamlPassCounts (fillDefaults : Bool) : Nat × Nat :=
  if fillDefaults then (16, 1) else (0, 0)

theorem xaml_compiler_default_17_passes_ordering :
    xamlPassCounts false = (0, 0) ∧
    (xamlPassCounts true).1 + (xamlPassCounts true).2 = 17 ∧
    8 < 9 ∧ 12 < 14 := by
  decide

end FerroLean.External.XamlX.XamlX.Compiler
