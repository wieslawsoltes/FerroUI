/-!
  # FerroLean.Src.Dock.FerroDock.DiagnosticsInfrastructure
-/

namespace FerroLean.Src.Dock.FerroDock.DiagnosticsInfrastructure

def tsPattern : String := "HH:mm:ss.fff"

theorem local_event_log_clock_timestamp_pattern_length_12 :
    tsPattern.length = 12 ∧ 2 + 1 + 2 + 1 + 2 + 1 + 3 = 12 := by
  decide

end FerroLean.Src.Dock.FerroDock.DiagnosticsInfrastructure
