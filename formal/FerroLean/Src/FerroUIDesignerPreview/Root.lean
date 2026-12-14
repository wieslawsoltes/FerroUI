/-!
  # FerroLean.Src.FerroUIDesignerPreview.Root
-/

namespace FerroLean.Src.FerroUIDesignerPreview.Root

/-- Models `hosted_frame.rs:38`: `(u16::from(c) * 255 + alpha / 2).checked_div(alpha).unwrap_or(0).min(255)`. -/
def previewUnpremulChannel (c a : Nat) : Nat :=
  if a == 0 then 0
  else min 255 ((c * 255 + a / 2) / a)

/-- Law 15: Hosted frame premul→straight unpremultiplication never overflows `u16` (`≤ 65152 ≤ 65535`),
    maps `a = 0 → 0`, `a = 255 → c`, and always produces a valid byte `≤ 255`. -/
theorem preview_hosted_unpremul_u16_safe_and_exact (c a : Nat) (hc : c ≤ 255) (ha : a ≤ 255) :
    c * 255 + a / 2 ≤ 65535 ∧
    previewUnpremulChannel c 0 = 0 ∧
    previewUnpremulChannel c 255 = c ∧
    previewUnpremulChannel c a ≤ 255 := by
  refine ⟨by omega, by rfl, ?_, ?_⟩
  · unfold previewUnpremulChannel
    simp only [beq_iff_eq, Nat.reduceEqDiff, ↓reduceIte]
    have hdiv : (c * 255 + 255 / 2) / 255 = c := by omega
    rw [hdiv]
    omega
  · unfold previewUnpremulChannel
    split
    · exact Nat.zero_le 255
    · exact Nat.min_le_left 255 _

/-- Law 16: Preview frame dimensions capped at `w * h ≤ 4_194_304` guarantee RGBA buffer byte size
    `≤ 16_777_216` with zero `i32`/`usize` overflow. -/
theorem preview_hosted_frame_bytes_bounded (w h : Nat) (hPix : w * h ≤ 4194304) :
    4 * (w * h) ≤ 16777216 := by
  omega

/-- Models `hosted_relay.rs` revision monotonicity + `(revision, sequence)` input ack fence. -/
def previewRelayAcceptsRevision (oldRev : Option Nat) (newRev : Nat) : Bool :=
  (newRev ≥ 1) && match oldRev with
    | none => true
    | some old => old < newRev

def previewRelayInputAllowed (reqRev sentRev sentSeq ackRev ackSeq : Nat) (disconnected ackOk : Bool) : Bool :=
  (!disconnected) && ackOk && (sentRev == reqRev) && (ackRev == sentRev) && (ackSeq == sentSeq)

/-- Law 17: Hosted relay enforces strictly monotonic positive revisions and exact `(rev, seq)` ack fencing. -/
theorem preview_hosted_relay_revision_and_ack_fence (oldRev newRev : Nat) :
    (previewRelayAcceptsRevision (some oldRev) newRev = true ↔ 1 ≤ newRev ∧ oldRev < newRev) ∧
    (∀ req sentR sentS ackR ackS disc ok,
      previewRelayInputAllowed req sentR sentS ackR ackS disc ok = true →
      disc = false ∧ ok = true ∧ sentR = req ∧ ackR = sentR ∧ ackS = sentS) := by
  constructor
  · unfold previewRelayAcceptsRevision
    simp [Bool.and_eq_true]
  · intro req sentR sentS ackR ackS disc ok h
    unfold previewRelayInputAllowed at h
    cases disc <;> cases ok <;> simp at h
    rcases h with ⟨⟨h1, h2⟩, h3⟩
    exact ⟨rfl, rfl, h1, h2, h3⟩

/-- Models `scenario_images.rs` per-channel pixel diff predicate and dimmed gray computation. -/
def previewPixelDiffs (a b tol : Nat) : Bool :=
  (if a ≥ b then a - b else b - a) > tol

def previewDimmedGray (r g b : Nat) : Nat :=
  (r + g + b) / 6 + 112

/-- Law 18: Scenario diff is reflexive (`false` on equal pixels), symmetric, antitone in tolerance,
    and dimmed gray stays strictly inside `[112, 239] ⊆ [0, 255]`. -/
theorem preview_scenario_diff_symmetric_and_gray_bounded (a b tol1 tol2 r g bCh : Nat)
    (hTol : tol1 ≤ tol2) (hr : r ≤ 255) (hg : g ≤ 255) (hb : bCh ≤ 255) :
    previewPixelDiffs a a tol1 = false ∧
    previewPixelDiffs a b tol1 = previewPixelDiffs b a tol1 ∧
    (previewPixelDiffs a b tol2 = true → previewPixelDiffs a b tol1 = true) ∧
    (112 ≤ previewDimmedGray r g bCh ∧ previewDimmedGray r g bCh ≤ 239) := by
  unfold previewPixelDiffs previewDimmedGray
  refine ⟨by simp, ?_, ?_, by omega, by omega⟩
  · by_cases h1 : a ≥ b <;> by_cases h2 : b ≥ a <;> simp [h1, h2]
    · have heq : a = b := by omega
      subst heq; simp
    · omega
  · intro h
    by_cases h1 : a ≥ b <;> simp [h1] at h ⊢ <;> omega

/-- Reverse-splice comparator `(Reverse start, Reverse end)` used by `TextPatch::apply_all`. -/
def reversePatchBefore (s1 e1 s2 e2 : Nat) : Bool :=
  (s1 > s2) || (s1 == s2 && e1 > e2)

/-- Law 19: Sorting patches with `(Reverse start, Reverse end)` places non-empty `(a, b)` (`a < b`)
    strictly before zero-length `(a, a)`, preventing premature buffer shift in `edit_selection.rs`. -/
theorem preview_patch_reverse_tiebreak_order (a b : Nat) (hlt : a < b) :
    reversePatchBefore a b a a = true ∧ reversePatchBefore a a a b = false := by
  unfold reversePatchBefore
  have h1 : decide (a > a) = false := by rw [decide_eq_false_iff_not]; omega
  have h2 : decide (b > a) = true := by rw [decide_eq_true_eq]; omega
  have h3 : decide (a > b) = false := by rw [decide_eq_false_iff_not]; omega
  simp [h1, h2, h3]

end FerroLean.Src.FerroUIDesignerPreview.Root
