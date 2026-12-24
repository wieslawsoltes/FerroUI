/-!
  # FerroLean.Src.FerroUIDynamicData.Experimental
-/

namespace FerroLean.Src.FerroUIDynamicData.Experimental

def subCount (rc : Nat) : Nat := rc + 1
def dispCount (rc : Nat) : Nat := rc - 1

theorem subject_with_ref_count_subscribe_dispose_conservation (rc k d : Nat) (h : d ≤ k) :
    dispCount (subCount rc) = rc ∧
    (0 + k) - d + d = k := by
  unfold subCount dispCount
  omega

end FerroLean.Src.FerroUIDynamicData.Experimental
