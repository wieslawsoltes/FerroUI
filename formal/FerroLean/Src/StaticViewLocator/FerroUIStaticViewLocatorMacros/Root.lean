/-!
  # FerroLean.Src.StaticViewLocator.FerroUIStaticViewLocatorMacros.Root
-/

namespace FerroLean.Src.StaticViewLocator.FerroUIStaticViewLocatorMacros.Root

-- 24. src/StaticViewLocator/FerroUI.StaticViewLocator.Macros (`lib.rs:L145-155`)
def parseMappingArityOk (types : List String) : Bool := types.length == 2

theorem svl_macros_mapping_requires_exact_pair (types : List String)
    (h : parseMappingArityOk types = true) :
    ∃ a b, types = [a, b] := by
  unfold parseMappingArityOk at h
  simp only [beq_iff_eq] at h
  match types, h with
  | [a, b], _ => exact ⟨a, b, rfl⟩

end FerroLean.Src.StaticViewLocator.FerroUIStaticViewLocatorMacros.Root
