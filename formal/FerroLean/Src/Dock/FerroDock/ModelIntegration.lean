/-!
  # FerroLean.Src.Dock.FerroDock.ModelIntegration
-/

namespace FerroLean.Src.Dock.FerroDock.ModelIntegration

-- 18. src/Dock/FerroDock.Model.Ferro (`enum_text.rs:L10-49`)
def parseEnumArityOk (argCount : Nat) : Bool := argCount == 1

theorem dock_model_ferro_enum_parse_arity_exact (n : Nat) :
    parseEnumArityOk n = true ↔ n = 1 := by
  unfold parseEnumArityOk; simp

end FerroLean.Src.Dock.FerroDock.ModelIntegration
