/-!
  # FerroLean.Core.Models.DirectDesignerMarkupAndText
-/

namespace FerroLean.DirectToolingText

-- 15. src/Pretext/FerroUI.Pretext.Layout (`obstacle_layout_helper.rs:L9-55`)
structure LineSlot where
  lo : Nat
  hi : Nat
  deriving Repr, DecidableEq

def LineSlot.width (s : LineSlot) : Nat := s.hi - s.lo

end FerroLean.DirectToolingText
