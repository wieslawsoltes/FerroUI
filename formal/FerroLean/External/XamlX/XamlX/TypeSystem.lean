/-!
  # FerroLean.External.XamlX.XamlX.TypeSystem
-/

namespace FerroLean.External.XamlX.XamlX.TypeSystem

def disposeOnce (held : Option Nat) (poolLen : Nat) : Option Nat × Nat :=
  match held with
  | some _ => (none, poolLen + 1)
  | none => (none, poolLen)

theorem pooled_local_dispose_idempotent_and_conserves_count (held : Option Nat) (poolLen : Nat) :
    let (h1, p1) := disposeOnce held poolLen
    disposeOnce h1 p1 = (h1, p1) ∧
    (poolLen > 0 → (disposeOnce (some 1) (poolLen - 1)).2 = poolLen) := by
  cases held <;> simp [disposeOnce] <;> omega

end FerroLean.External.XamlX.XamlX.TypeSystem
