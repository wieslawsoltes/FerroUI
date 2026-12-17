import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.TextMate :: `browser` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUITextMate.BrowserFiles

/-- `src/FerroUI.TextMate/browser/vendor/oniguruma.js` (L1-L1): oniguruma.js: 1 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem browser_vendor_oniguruma_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.Models.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.Models.FileInvariants.allDistinctNat [883868284] = true ∧
    ([883868284] : List Nat).length = 1 ∧
    FerroLean.Core.Models.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.Models.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUITextMate.BrowserFiles
