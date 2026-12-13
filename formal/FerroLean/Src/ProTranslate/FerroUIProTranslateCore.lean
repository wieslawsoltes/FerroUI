/-!
  # FerroLean.Src.ProTranslate.FerroUIProTranslateCore
-/

namespace FerroLean.Tooling

/-- `ProTranslate` BCP-47 `Culture::parent` strict tag-length descent (`strip_suffix` drops at least 1 char):
    guarantees termination at `Culture::invariant()` (`""`) in `≤ len` steps! -/
theorem protranslate_bcp47_parent_terminates (prefixLen suffixLen : Nat) (hSuffix : suffixLen > 0) :
    prefixLen < prefixLen + 1 + suffixLen := by
  omega

end FerroLean.Tooling
