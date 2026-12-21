/-!
  # FerroLean.Src.Android.FerroUIAndroid.Interop
-/

namespace FerroLean.Src.Android.FerroUIAndroid.Interop

inductive JniTok | prim | voidTok | obj (nameLen : Nat) | arr (elem : JniTok) deriving DecidableEq

def validParam : JniTok → Bool
  | .prim => true
  | .voidTok => false
  | .obj n => decide (0 < n)
  | .arr e => validParam e

theorem jni_signature_rejects_void_param_and_empty_class (n : Nat) :
    validParam .voidTok = false ∧
    validParam (.arr .voidTok) = false ∧
    validParam (.obj 0) = false ∧
    (validParam (.obj n) = true ↔ 0 < n) := by
  simp [validParam]

end FerroLean.Src.Android.FerroUIAndroid.Interop
