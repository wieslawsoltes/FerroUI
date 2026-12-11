/-!
  # FerroLean.Core.Models.MarkupAndStyling
-/

namespace FerroLean.Xaml

inductive SelectorMatchResult where
  | neverThisType      -- 0 (⊥)
  | neverThisInstance  -- 1
  | sometimes          -- 2
  | alwaysThisInstance -- 3
  | alwaysThisType     -- 4 (⊤)
  deriving Repr, DecidableEq, Inhabited

end FerroLean.Xaml

namespace FerroLean.Xaml.SelectorMatchResult

def rank : SelectorMatchResult → Nat
  | .neverThisType      => 0
  | .neverThisInstance  => 1
  | .sometimes          => 2
  | .alwaysThisInstance => 3
  | .alwaysThisType     => 4

end FerroLean.Xaml.SelectorMatchResult
