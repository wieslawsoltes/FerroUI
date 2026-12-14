/-!
  # FerroLean.Src.FerroUIMediaCameraLinux.Native
-/

namespace FerroLean.Src.FerroUIMediaCameraLinux.Native

structure PortalState where
  result : Int
  fd : Int
  deriving DecidableEq

def portalPoll (s : PortalState) : Option Int × PortalState :=
  if s.result = 1 ∧ 0 ≤ s.fd then (some s.fd, { s with fd := -1 }) else (none, s)

theorem linux_portal_poll_linear_fd_handoff_once (s : PortalState) (hr : s.result = 1) (hfd : 0 ≤ s.fd) :
    let (out1, s1) := portalPoll s
    let (out2, s2) := portalPoll s1
    out1 = some s.fd ∧ s1.fd = -1 ∧ out2 = none ∧ s2 = s1 := by
  simp only [portalPoll, hr, hfd, and_self, ↓reduceIte]
  have hneg : ¬ (0 ≤ (-1 : Int)) := by omega
  simp [hneg]

end FerroLean.Src.FerroUIMediaCameraLinux.Native
