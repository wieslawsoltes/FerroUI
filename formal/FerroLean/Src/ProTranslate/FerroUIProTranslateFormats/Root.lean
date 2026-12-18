/-!
  # FerroLean.Src.ProTranslate.FerroUIProTranslateFormats.Root
-/

namespace FerroLean.Src.ProTranslate.FerroUIProTranslateFormats.Root

-- 21. src/ProTranslate/FerroUI.ProTranslate.Formats (`text.rs:L38-117`)
def decodeUtf16Surrogate (hi lo : Nat) : Nat :=
  0x10000 + (hi - 0xD800) * 1024 + (lo - 0xDC00)

theorem protranslate_formats_surrogate_decode_valid_scalar (hi lo : Nat)
    (hhi : 0xD800 ≤ hi ∧ hi ≤ 0xDBFF) (hlo : 0xDC00 ≤ lo ∧ lo ≤ 0xDFFF) :
    0x10000 ≤ decodeUtf16Surrogate hi lo ∧ decodeUtf16Surrogate hi lo ≤ 0x10FFFF := by
  unfold decodeUtf16Surrogate
  omega

end FerroLean.Src.ProTranslate.FerroUIProTranslateFormats.Root
