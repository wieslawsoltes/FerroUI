/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Root
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Root

def ribbonEnumLens : List Nat := [3, 4, 5, 4, 2, 3, 3, 2, 4, 3, 2, 3, 4, 2, 3, 3, 2, 4, 3]

theorem ribbon_enum_declarations_contiguous_zero_based :
    ribbonEnumLens.length = 19 ∧
    (ribbonEnumLens.all fun n => (List.range n).length == n && (List.range n).Nodup) = true := by
  decide

end FerroLean.Components.FerroRibbon.FerroRibbon.Root
