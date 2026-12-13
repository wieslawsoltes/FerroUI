/-!
  # FerroLean.Core.Models.UnicodeBidiAndBreaking
-/

namespace FerroLean.Text

structure TextRange where
  lo : Nat
  hi : Nat
  deriving Repr, DecidableEq

def TextRange.len (r : TextRange) : Nat := r.hi - r.lo

end FerroLean.Text
