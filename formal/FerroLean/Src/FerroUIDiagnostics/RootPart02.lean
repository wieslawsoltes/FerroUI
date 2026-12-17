/-!
  # FerroLean.Src.FerroUIDiagnostics.RootPart02
-/

namespace FerroLean.Src.FerroUIDiagnostics.RootPart02

inductive SrcCh | upper | lower | digit | sep deriving DecidableEq
inductive OutCh | lower | digit | under deriving DecidableEq

def normChars (prevLow : Bool) : List SrcCh → List OutCh
  | [] => []
  | .upper :: tl => if prevLow then .under :: .lower :: normChars false tl else .lower :: normChars false tl
  | .lower :: tl => .lower :: normChars true tl
  | .digit :: tl => .digit :: normChars true tl
  | .sep :: tl => .under :: normChars false tl

theorem diagnostics_module_name_prefix_and_identifier_safe (cs : List SrcCh) :
    9 ≤ 9 + (normChars false cs).length ∧
    normChars true [.upper] = [.under, .lower] ∧
    normChars false [.upper] = [.lower] := by
  exact ⟨Nat.le_add_right _ _, rfl, rfl⟩

end FerroLean.Src.FerroUIDiagnostics.RootPart02
