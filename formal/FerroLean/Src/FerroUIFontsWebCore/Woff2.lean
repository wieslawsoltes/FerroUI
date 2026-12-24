/-!
  # FerroLean.Src.FerroUIFontsWebCore.Woff2
-/

namespace FerroLean.Src.FerroUIFontsWebCore.Woff2

def woff2Decode255 (code extra : Nat) : Nat :=
  if code < 253 then code
  else if code == 255 then extra + 253
  else if code == 254 then extra + 506
  else extra

theorem woff2_u255_and_base128_overflow_free (code extra : Nat) (he : extra < 256) :
    woff2Decode255 code extra < 65536 ∧
    (code < 253 → woff2Decode255 code extra < 253) ∧
    (code = 255 → 253 ≤ woff2Decode255 code extra ∧ woff2Decode255 code extra ≤ 508) ∧
    (code = 254 → 506 ≤ woff2Decode255 code extra ∧ woff2Decode255 code extra ≤ 761) := by
  unfold woff2Decode255
  refine ⟨?_, ?_, ?_, ?_⟩
  · split
    · omega
    · split
      · omega
      · split <;> omega
  · intro h; simp [h]
  · intro h; subst h; simp; omega
  · intro h; subst h; simp; omega

end FerroLean.Src.FerroUIFontsWebCore.Woff2
