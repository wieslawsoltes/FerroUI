/-!
  # FerroLean.Src.FerroUIDesignerSupport.RootPart01
-/

namespace FerroLean.Src.FerroUIDesignerSupport.RootPart01

-- 6. src/FerroUI.DesignerSupport (`remote/hosted_animation.rs:L350-356`)
def hostedAnimClaimOk (curRev rev lastReq req : Nat) : Bool :=
  (rev == curRev) && decide (lastReq < req)

theorem designer_support_hosted_anim_strictly_monotonic (cr r lr req : Nat)
    (h : hostedAnimClaimOk cr r lr req = true) :
    r = cr ∧ lr < req := by
  unfold hostedAnimClaimOk at h
  simp only [Bool.and_eq_true, beq_iff_eq, decide_eq_true_eq] at h
  exact h

end FerroLean.Src.FerroUIDesignerSupport.RootPart01
