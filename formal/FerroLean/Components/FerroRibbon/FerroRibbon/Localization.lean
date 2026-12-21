/-!
  # FerroLean.Components.FerroRibbon.FerroRibbon.Localization
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbon.Localization

def cultureUnavailable (isInv needsNum hasNum isDate hasDate : Bool) : Bool :=
  !isInv && ((needsNum && !hasNum) || (isDate && !hasDate))

theorem ribbon_culture_invariant_never_fails_missing_data (nn hn id_ hd : Bool) :
    cultureUnavailable true nn hn id_ hd = false ∧
    cultureUnavailable false true false false true = true := by
  cases nn <;> cases hn <;> cases id_ <;> cases hd <;> decide

end FerroLean.Components.FerroRibbon.FerroRibbon.Localization
