/-!
  # FerroLean.Src.FerroUISplat.ApplicationPerformanceMonitoring
-/

namespace FerroLean.Src.FerroUISplat.ApplicationPerformanceMonitoring

structure ApmSession where
  featureRef : Nat
  parentRef : Nat
  deriving DecidableEq

def newRoot (id : Nat) : ApmSession := ⟨id, 0⟩
def subFeature (p : ApmSession) (childId : Nat) : ApmSession := ⟨childId, p.featureRef⟩

theorem splat_apm_session_parent_linkage_invariant (r c : Nat) :
    (newRoot r).parentRef = 0 ∧
    (subFeature (newRoot r) c).parentRef = (newRoot r).featureRef := by
  simp [newRoot, subFeature]

end FerroLean.Src.FerroUISplat.ApplicationPerformanceMonitoring
