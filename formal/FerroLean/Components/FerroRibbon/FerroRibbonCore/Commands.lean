/-!
  # FerroLean.Components.FerroRibbon.FerroRibbonCore.Commands
-/

namespace FerroLean.Components.FerroRibbon.FerroRibbonCore.Commands

structure ModMask where
  ctrl : Bool
  shift : Bool
  alt : Bool
  metaKey : Bool
  deriving DecidableEq

def normMeta (treat storedMeta : Bool) (m : ModMask) : ModMask :=
  if treat && m.metaKey && !storedMeta then ⟨true, m.shift, m.alt, false⟩ else m

theorem ribbon_modifier_meta_as_control_idempotent_and_preserves (t sm : Bool) (m : ModMask) :
    normMeta t sm (normMeta t sm m) = normMeta t sm m ∧
    (normMeta t sm m).shift = m.shift ∧ (normMeta t sm m).alt = m.alt := by
  rcases m with ⟨c, s, a, me⟩
  cases t <;> cases sm <;> cases c <;> cases s <;> cases a <;> cases me <;> decide

end FerroLean.Components.FerroRibbon.FerroRibbonCore.Commands
