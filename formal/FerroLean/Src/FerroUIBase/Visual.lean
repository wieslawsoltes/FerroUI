/-!
  # FerroLean.Src.FerroUIBase.Visual
-/

namespace FerroLean.Src.FerroUIBase.Visual

def resolveShadowCaster (delegates : Bool) (popupShadow selfShadow : Option Nat) : Option Nat :=
  if delegates then none
  else match popupShadow with
       | some p => some p
       | none => selfShadow

theorem theme_shadow_caster_three_tier_precedence (p s : Nat) (ps ss : Option Nat) :
    resolveShadowCaster true ps ss = none ∧
    resolveShadowCaster false (some p) (some s) = some p ∧
    resolveShadowCaster false none (some s) = some s := by
  simp [resolveShadowCaster]

end FerroLean.Src.FerroUIBase.Visual
