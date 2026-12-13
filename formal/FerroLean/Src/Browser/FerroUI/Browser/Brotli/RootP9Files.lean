import FerroLean.Core.Models.FileInvariants

/-!
  # src/Browser/FerroUI.Browser.Brotli :: `(root)` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.Browser.FerroUI.Browser.Brotli.RootP9Files

/-- `src/Browser/FerroUI.Browser.Brotli/ferroui-brotli.js` (L74-L94): ferroui-brotli.js: capped geometric buffer growth satisfies req <= cap <= maxCap and nested subslices stay within buffer bounds. -/
theorem ferroui_brotli_buffer_capacity_and_subslice_safe (cur req maxCap off len total subOff subLen : Nat)
    (hreq : req ≤ maxCap) (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    (req ≤ FerroLean.Core.FileInvariants.growCap cur req maxCap ∧ FerroLean.Core.FileInvariants.growCap cur req maxCap ≤ maxCap) ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨FerroLean.Core.FileInvariants.growCap_bounds hreq, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.Browser.FerroUI.Browser.Brotli.RootP9Files
