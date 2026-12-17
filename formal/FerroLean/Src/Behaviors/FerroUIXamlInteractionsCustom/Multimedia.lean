/-!
  # FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Multimedia
-/

namespace FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Multimedia

def runBeep (en writeOk flushOk : Bool) : Bool × List Nat :=
  if !en then (false, [])
  else if writeOk then (flushOk, [7])
  else (false, [])

theorem console_beep_gated_bel_byte_and_result (en w f : Bool) :
    (runBeep en w f).1 = (en && w && f) ∧
    (runBeep false w f).2 = [] ∧
    (runBeep true true f).2 = [7] := by
  cases en <;> cases w <;> cases f <;> decide

end FerroLean.Src.Behaviors.FerroUIXamlInteractionsCustom.Multimedia
