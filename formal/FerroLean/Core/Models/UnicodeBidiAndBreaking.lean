/-!
  # FerroLean.Core.Models.UnicodeBidiAndBreaking
-/

namespace FerroLean.Core.Models.UnicodeBidiAndBreaking

structure TextRange where
  lo : Nat
  hi : Nat
  deriving Repr, DecidableEq

def TextRange.len (r : TextRange) : Nat := r.hi - r.lo

def TextRange.splitAt (r : TextRange) (p : Nat) : TextRange × TextRange :=
  let mid := max r.lo (min p r.hi)
  (⟨r.lo, mid⟩, ⟨mid, r.hi⟩)

end FerroLean.Core.Models.UnicodeBidiAndBreaking
