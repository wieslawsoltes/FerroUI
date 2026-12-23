import FerroLean.Core.Models.LayoutShapingAndBackends

/-!
  # FerroLean.Src.ProTranslate.FerroUIProTranslateBuild.Root
-/

namespace FerroLean.Src.ProTranslate.FerroUIProTranslateBuild.Root
open FerroLean.Core.Models.LayoutShapingAndBackends

-- 20. src/ProTranslate/FerroUI.ProTranslate.Build (`compiler.rs:L333-359`)
def formatArity (sortedPlaceholders : List Nat) : Nat :=
  match sortedPlaceholders.getLast? with
  | none => 0
  | some last => last + 1

theorem protranslate_build_arity_exceeds_last (xs : List Nat) (last : Nat)
    (h : xs.getLast? = some last) :
    last < formatArity xs := by
  unfold formatArity; rw [h]; dsimp only; omega

end FerroLean.Src.ProTranslate.FerroUIProTranslateBuild.Root
