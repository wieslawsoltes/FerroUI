/-!
  # src/FerroUI.Base :: Share Package and Share UI Contract (#1846)

  Formalizes `DataPackage` / `DataPackagePropertySet` (`input/data_package.rs`) and
  `ShareUITheme` / `ShareUIOptions` (`platform/i_share_impl.rs`).
-/

namespace FerroLean.Src.FerroUIWindowingContracts.SharePackage

/-- `ShareUITheme` variants (`Default = 0`, `Light = 1`, `Dark = 2`). -/
inductive ShareUIThemeTag
  | default
  | light
  | dark
  deriving DecidableEq, Repr

def shareUIThemeToInt : ShareUIThemeTag → Int
  | .default => 0
  | .light => 1
  | .dark => 2

def shareUIThemeFromInt : Int → Option ShareUIThemeTag
  | 0 => some .default
  | 1 => some .light
  | 2 => some .dark
  | _ => none

/-- `platform/i_share_impl.rs`: `ShareUITheme` has 3 distinct contiguous discriminants `0..=2`
    with exact `from ∘ to = some` roundtrip and fail-closed rejection outside `0..=2`. -/
theorem share_ui_theme_discriminants_roundtrip (t : ShareUIThemeTag) :
    shareUIThemeFromInt (shareUIThemeToInt t) = some t ∧
    0 ≤ shareUIThemeToInt t ∧ shareUIThemeToInt t ≤ 2 := by
  cases t <;> decide

/-- `input/data_package.rs`: a package is shareable iff at least one format slot (text, web link,
    application link, bitmap, or storage item) is populated; clearing all slots leaves it empty. -/
def packageHasPayload (hasText hasWebLink hasAppLink hasBitmap : Bool) (fileCount : Nat) : Bool :=
  hasText || hasWebLink || hasAppLink || hasBitmap || (fileCount > 0)

theorem data_package_empty_iff_no_payload
    (hasText hasWebLink hasAppLink hasBitmap : Bool) (fileCount : Nat) :
    packageHasPayload hasText hasWebLink hasAppLink hasBitmap fileCount = false ↔
      hasText = false ∧ hasWebLink = false ∧ hasAppLink = false ∧ hasBitmap = false ∧ fileCount = 0 := by
  unfold packageHasPayload
  cases hasText <;> cases hasWebLink <;> cases hasAppLink <;> cases hasBitmap <;> simp

end FerroLean.Src.FerroUIWindowingContracts.SharePackage
