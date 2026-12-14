/-!
  # FerroLean.Core.Models.MarkupAndStyling
-/

namespace FerroLean.Core.Models.MarkupAndStyling

inductive SelectorMatchResult where
  | neverThisType      -- 0 (⊥)
  | neverThisInstance  -- 1
  | sometimes          -- 2
  | alwaysThisInstance -- 3
  | alwaysThisType     -- 4 (⊤)
  deriving Repr, DecidableEq, Inhabited


namespace SelectorMatchResult

def rank : SelectorMatchResult → Nat
  | .neverThisType      => 0
  | .neverThisInstance  => 1
  | .sometimes          => 2
  | .alwaysThisInstance => 3
  | .alwaysThisType     => 4

end SelectorMatchResult

end FerroLean.Core.Models.MarkupAndStyling
