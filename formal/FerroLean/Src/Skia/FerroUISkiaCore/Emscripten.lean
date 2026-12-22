/-!
  # FerroLean.Src.Skia.FerroUISkiaCore.Emscripten
-/

namespace FerroLean.Src.Skia.FerroUISkiaCore.Emscripten

def normLongjmp (v : Int) : Int := if v = 0 then 1 else v

theorem emscripten_longjmp_value_nonzero_and_idempotent (v : Int) :
    normLongjmp v ≠ 0 ∧
    (v ≠ 0 → normLongjmp v = v) ∧
    normLongjmp (normLongjmp v) = normLongjmp v := by
  unfold normLongjmp
  by_cases h : v = 0 <;> simp [h]

end FerroLean.Src.Skia.FerroUISkiaCore.Emscripten
