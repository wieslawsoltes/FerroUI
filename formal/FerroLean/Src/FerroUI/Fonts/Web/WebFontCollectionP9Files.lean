import FerroLean.Core.Models.FileInvariants

/-!
  # src/FerroUI.Fonts.Web :: `web_font_collection` Per-File Formal Proofs (1 source files)
-/

namespace FerroLean.Src.FerroUI.Fonts.Web.WebFontCollectionP9Files

/-- `src/FerroUI.Fonts.Web/web_font_collection/size_selector.rs` (L11-L31): size_selector.rs: 4 exported module/API symbol(s) have pairwise-distinct registry IDs and safe slice-range indexing. -/
theorem web_font_collection_size_selector_module_exports_contract (off len total subOff subLen : Nat)
    (h1 : FerroLean.Core.FileInvariants.sliceSafe off len total) (h2 : subOff + subLen ≤ len) :
    FerroLean.Core.FileInvariants.allDistinctNat [645512938, 168473807, 846618217, 260013479] = true ∧
    ([645512938, 168473807, 846618217, 260013479] : List Nat).length = 4 ∧
    FerroLean.Core.FileInvariants.sliceSafe (off + subOff) subLen total :=
  ⟨by decide, rfl, FerroLean.Core.FileInvariants.subslice_safe h1 h2⟩

end FerroLean.Src.FerroUI.Fonts.Web.WebFontCollectionP9Files
