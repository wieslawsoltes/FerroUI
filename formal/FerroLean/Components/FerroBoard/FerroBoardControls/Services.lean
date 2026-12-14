/-!
  # FerroLean.Components.FerroBoard.FerroBoardControls.Services
-/

namespace FerroLean.Components.FerroBoard.FerroBoardControls.Services

structure ClipMon where
  primed : Bool
  lastText : Option String
  deriving DecidableEq

def ClipMon.accept (s : ClipMon) (t : Option String) : Bool × ClipMon :=
  let emit := s.primed && decide (s.lastText ≠ t) &&
    match t with | some str => decide (str ≠ "") | none => false
  (emit, ⟨true, t⟩)

theorem clipboard_monitor_baseline_priming_and_dedup (s : ClipMon) (t : Option String) :
    (ClipMon.accept ⟨false, s.lastText⟩ t).1 = false ∧
    (ClipMon.accept s none).1 = false ∧
    (ClipMon.accept s (some "")).1 = false ∧
    (ClipMon.accept (ClipMon.accept s t).2 t).1 = false := by
  simp [ClipMon.accept]

end FerroLean.Components.FerroBoard.FerroBoardControls.Services
