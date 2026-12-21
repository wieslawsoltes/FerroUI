/-!
  # FerroLean.Src.FerroUIDesignerCollaborationHost.Root
-/

namespace FerroLean.Src.FerroUIDesignerCollaborationHost.Root

-- 2. src/FerroUI.Designer.Collaboration.Host (`rooms.rs:L270-299`)
inductive CollabRole | owner | editor | viewer
  deriving Repr, DecidableEq

def inviteAllowed (actor target : CollabRole) (expSec uses activeInvites rooms : Nat) : Bool :=
  (actor == .owner) && (target != .owner) &&
  (1 ≤ expSec && expSec ≤ 7 * 86400) &&
  (1 ≤ uses && uses ≤ 128) &&
  (activeInvites < 256) && (rooms < 1024)

theorem designer_collab_host_invite_forbids_owner_escalation
    (actor target : CollabRole) (e u a r : Nat)
    (h : inviteAllowed actor target e u a r = true) :
    actor = .owner ∧ target ≠ .owner ∧ 1 ≤ u ∧ u ≤ 128 := by
  unfold inviteAllowed at h
  simp only [Bool.and_eq_true, beq_iff_eq, bne_iff_ne, decide_eq_true_eq] at h
  exact ⟨h.1.1.1.1.1, h.1.1.1.1.2, h.1.1.2.1, h.1.1.2.2⟩

end FerroLean.Src.FerroUIDesignerCollaborationHost.Root
