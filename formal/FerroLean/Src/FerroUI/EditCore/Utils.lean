import FerroLean.Core.Models.EditCoreDocumentAndRope

/-!
  # FerroLean.Src.FerroUI.EditCore.Utils
-/

namespace FerroLean.Text

/-- Validity invariant of a `RopeMetrics` value derived from a UTF-16 slice:
    an empty slice has all boundary flags false and `breaks = 0`; any slice with `endsCr = true`
    or `startsLf = true` has `breaks ≥ 1` (so subtracting a fused CRLF seam never underflows!). -/
def RopeMetrics.Valid (m : RopeMetrics) : Prop :=
  (m.length = 0 → m = RopeMetrics.empty) ∧
  (m.endsCr = true → 1 ≤ m.breaks) ∧
  (m.startsLf = true → 1 ≤ m.breaks)

theorem rope_metrics_empty_left (m : RopeMetrics) :
    RopeMetrics.combine RopeMetrics.empty m = m := rfl

theorem rope_metrics_empty_right (m : RopeMetrics) (hv : m.Valid) :
    RopeMetrics.combine m RopeMetrics.empty = m := by
  unfold RopeMetrics.combine RopeMetrics.empty
  by_cases h0 : (m.length == 0) = true
  · simp only [h0, ↓reduceIte]
    have hl : m.length = 0 := by simpa using h0
    exact (hv.1 hl).symm
  · simp only [h0, Bool.false_eq_true, ↓reduceIte]
    rfl

/-- **Utf16Rope Monoid Associativity Theorem (`utils/rope.rs`)**:
    For ALL valid `RopeMetrics` `a, b, c`, `(a ⊕ b) ⊕ c = a ⊕ (b ⊕ c)` — proving AVL tree
    rotations (`rotate_left`/`rotate_right`) NEVER change `length`, `breaks`, `surrogate_pairs`,
    or boundary flags! -/
theorem rope_metrics_combine_assoc (a b c : RopeMetrics)
    (ha : a.Valid) (hb : b.Valid) (hc : c.Valid) :
    RopeMetrics.combine (RopeMetrics.combine a b) c =
    RopeMetrics.combine a (RopeMetrics.combine b c) := by
  by_cases ha0 : a.length = 0
  · rw [ha.1 ha0]; rfl
  · by_cases hb0 : b.length = 0
    · rw [hb.1 hb0, rope_metrics_empty_right a ha, rope_metrics_empty_left c]
    · by_cases hc0 : c.length = 0
      · rw [hc.1 hc0]
        have habValid : (RopeMetrics.combine a b).Valid := by
          unfold RopeMetrics.combine
          have ha0' : (a.length == 0) = false := by simp [ha0]
          have hb0' : (b.length == 0) = false := by simp [hb0]
          simp only [ha0', hb0', Bool.false_eq_true, ↓reduceIte]
          refine ⟨fun h => by dsimp only at h; omega, ?_, ?_⟩
          · intro hcr
            have hbc := hb.2.1 hcr
            by_cases hseam : (a.endsCr && b.startsLf) = true
            · simp only [Bool.and_eq_true] at hseam
              have hac := ha.2.1 hseam.1
              simp only [hseam.1, hseam.2, Bool.and_self, ↓reduceIte]
              omega
            · simp only [hseam, Bool.false_eq_true, ↓reduceIte]; omega
          · intro hlf
            have hal := ha.2.2 hlf
            by_cases hseam : (a.endsCr && b.startsLf) = true
            · simp only [Bool.and_eq_true] at hseam
              have hbl := hb.2.2 hseam.2
              simp only [hseam.1, hseam.2, Bool.and_self, ↓reduceIte]
              omega
            · simp only [hseam, Bool.false_eq_true, ↓reduceIte]; omega
        rw [rope_metrics_empty_right _ habValid, rope_metrics_empty_right b hb]
      · unfold RopeMetrics.combine
        have ha' : (a.length == 0) = false := by simp [ha0]
        have hb' : (b.length == 0) = false := by simp [hb0]
        have hc' : (c.length == 0) = false := by simp [hc0]
        have hab' : (a.length + b.length == 0) = false := by
          simp only [beq_eq_false_iff_ne]; omega
        have hbc' : (b.length + c.length == 0) = false := by
          simp only [beq_eq_false_iff_ne]; omega
        simp only [ha', hb', hc', hab', hbc', Bool.false_eq_true, ↓reduceIte]
        have h1 : a.endsCr = true → 1 ≤ a.breaks := ha.2.1
        have h2 : b.startsLf = true → 1 ≤ b.breaks := hb.2.2
        have h3 : b.endsCr = true → 1 ≤ b.breaks := hb.2.1
        have h4 : c.startsLf = true → 1 ≤ c.breaks := hc.2.2
        congr 1
        · omega
        · cases hae : a.endsCr <;> cases hbs : b.startsLf <;> cases hbe : b.endsCr <;> cases hcs : c.startsLf <;>
            simp_all <;> omega
        · cases hah : a.endsHigh <;> cases bsl : b.startsLow <;> cases beh : b.endsHigh <;> cases csl : c.startsLow <;>
            simp_all <;> omega

end FerroLean.Text
