/-!
  # src/iOS/FerroUI.iOS :: iOS Share Sheet (`ios_share.rs`, #1847)
-/

namespace FerroLean.Src.IOS.FerroUIIOS.Share

/-- Total item count produced by `ios_share::share_items` (text, links, image, storage items). -/
def iosShareItemCount (hasText hasWeb hasApp hasImage : Bool) (storageCount : Nat) : Nat :=
  (if hasText then 1 else 0) + (if hasWeb then 1 else 0) +
  (if hasApp then 1 else 0) + (if hasImage then 1 else 0) + storageCount

/-- `ios_share.rs`: `share_items` is non-empty iff at least one supported item is present. -/
theorem ios_share_items_nonempty_iff_any_source (hasText hasWeb hasApp hasImage : Bool) (storageCount : Nat) :
    iosShareItemCount hasText hasWeb hasApp hasImage storageCount > 0 ↔
      hasText = true ∨ hasWeb = true ∨ hasApp = true ∨ hasImage = true ∨ storageCount > 0 := by
  unfold iosShareItemCount
  cases hasText <;> cases hasWeb <;> cases hasApp <;> cases hasImage <;> simp <;> omega

end FerroLean.Src.IOS.FerroUIIOS.Share
