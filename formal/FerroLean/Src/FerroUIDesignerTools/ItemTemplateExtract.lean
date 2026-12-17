/-!
  # FerroLean.Src.FerroUIDesignerTools.ItemTemplateExtract
-/

namespace FerroLean.Src.FerroUIDesignerTools.ItemTemplateExtract

structure ResLoc where
  uri : Option String
  node : Nat
  deriving DecidableEq

def remapLoc (f : Nat → Nat) (loc : ResLoc) : ResLoc :=
  if loc.uri.isNone then ⟨none, f loc.node⟩ else loc

theorem item_template_remap_preserves_external_uri_locations (f : Nat → Nat) (loc : ResLoc) :
    (remapLoc f loc).uri = loc.uri ∧
    (loc.uri.isSome = true → remapLoc f loc = loc) := by
  cases loc with | mk u n =>
  cases u <;> simp [remapLoc]

end FerroLean.Src.FerroUIDesignerTools.ItemTemplateExtract
