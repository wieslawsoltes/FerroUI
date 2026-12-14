/-!
  # FerroLean.Src.FerroUIDiagnostics.RootPart01
-/

namespace FerroLean.Src.FerroUIDiagnostics.RootPart01

-- 8. src/FerroUI.Diagnostics (`diagnostics/controls/thickness_editor.rs:L80-110`)
def thicknessGuardStep (updating : Bool) : Bool × Bool :=
  if updating then (false, true) else (true, false) -- (applied, finalFlagAfterExit)

theorem diagnostics_thickness_reentrancy_no_cycle :
    (thicknessGuardStep true).1 = false ∧
    (thicknessGuardStep false).1 = true ∧
    (thicknessGuardStep false).2 = false := by
  decide

end FerroLean.Src.FerroUIDiagnostics.RootPart01
