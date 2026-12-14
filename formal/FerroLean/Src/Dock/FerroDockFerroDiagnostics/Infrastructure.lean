/-!
  # FerroLean.Src.Dock.FerroDockFerroDiagnostics.Infrastructure
-/

namespace FerroLean.Src.Dock.FerroDockFerroDiagnostics.Infrastructure

def tsPattern : String := "HH:mm:ss.fff"

theorem local_event_log_clock_timestamp_pattern_length_12 :
    tsPattern.length = 12 ∧ 2 + 1 + 2 + 1 + 2 + 1 + 3 = 12 := by
  decide

end FerroLean.Src.Dock.FerroDockFerroDiagnostics.Infrastructure
