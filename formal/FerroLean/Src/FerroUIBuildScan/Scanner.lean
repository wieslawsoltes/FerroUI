/-!
  # FerroLean.Src.FerroUIBuildScan.Scanner
-/

namespace FerroLean.Src.FerroUIBuildScan.Scanner

def inIntRange (lo hi v : Int) : Prop := lo ≤ v ∧ v ≤ hi

theorem integer_range_widening_nested_and_nonempty (v : Int) :
    (inIntRange (-128) 127 v → inIntRange (-32768) 32767 v) ∧
    (inIntRange 0 255 v → inIntRange 0 65535 v) := by
  unfold inIntRange
  omega

end FerroLean.Src.FerroUIBuildScan.Scanner
