/-!
  # src/FerroUI.Controls :: `text_scaling.rs`, `primitives/scroll_bar.rs` (#1829, #1832)

  The text size and bold text settings of the system applied to the text of the controls: the
  heavier weight of bold text (`bolder`), the text settings a top level reads into its thread
  (`refresh`: an invalid factor is the normal size, the process flag is raised once and never
  lowered), the size and weight an element is drawn with (`apply` and `apply_active`), the relayout
  of a top level on a change of the factor or bold text only (`subscribe`), and the scroll bars
  that stay expanded while the platform asks for scroll bars that are always shown.

  Sizes and factors are integers in hundredths (a factor of 1 is 100); a factor the platform
  cannot report (not finite) is `none`, and a size the platform cannot scale is `none` from the
  curve.
-/

namespace FerroLean.Src.FerroUI.Controls.TextScalingP17

/-- The weights of `bolder`, in order. -/
def steps : List Int := [100, 200, 300, 400, 600, 700, 800, 900, 950]

/-- `bolder`: the first step heavier than the weight, else the weight itself. -/
def bolder (w : Int) : Int := (steps.find? (fun s => decide (s > w))).getD w

/-- `text_scaling.rs` (L207-L210): bold text never makes text lighter; every weight below 950
    becomes heavier (normal 400 becomes semibold 600, a weight between two steps takes the next),
    and 950 and above stay. -/
theorem bolder_next_weight (w : Int) :
    w ≤ bolder w ∧ (w < 950 → w < bolder w) ∧ (950 ≤ w → bolder w = w) ∧
    bolder 400 = 600 ∧ bolder 500 = 600 ∧ bolder 700 = 800 ∧ bolder 0 = 100 ∧ bolder 950 = 950 := by
  have up : w ≤ bolder w := by
    unfold bolder
    cases h : steps.find? (fun s => decide (s > w)) with
    | none => exact Int.le_refl w
    | some s =>
      have := List.find?_some h
      simp at this
      simp
      omega
  refine ⟨up, fun hw => ?_, fun hw => ?_, by decide, by decide, by decide, by decide, by decide⟩
  · unfold bolder
    cases h : steps.find? (fun s => decide (s > w)) with
    | none =>
      have := (List.find?_eq_none.mp h) 950 (by decide)
      simp at this
      omega
    | some s =>
      have := List.find?_some h
      simp at this
      simp
      omega
  · unfold bolder
    have : steps.find? (fun s => decide (s > w)) = none := by
      apply List.find?_eq_none.mpr
      intro x hx
      simp [steps] at hx
      rcases hx with h | h | h | h | h | h | h | h | h <;> subst h <;> simp <;> omega
    simp [this]

/-- The text settings of the UI thread (`TEXT_SETTINGS`) and the process flag (`EVER_ACTIVE`). -/
structure Thread where
  everActive : Bool
  active : Bool
  factor : Int
  bold : Bool
  /-- Whether the settings that scale text are kept (the factor is not 1). -/
  scales : Bool
  deriving DecidableEq, Repr

def initial : Thread := ⟨false, false, 100, false, false⟩

/-- A factor the platform reports: `none` when not finite; one of 0 or less is the normal size. -/
def normalise (f : Option Int) : Int :=
  match f with
  | some x => if 0 < x then x else 100
  | none => 100

/-- The factor and bold text of the accessibility settings (`none`: no settings). -/
def readSettings (s : Option (Option Int × Bool)) : Int × Bool :=
  match s with
  | none => (100, false)
  | some (f, b) => (normalise f, b)

/-- `refresh`: the factor and bold text of the settings, and the thread afterwards; nothing is
    stored while text was never scaled and is not now. -/
def refresh (st : Thread) (s : Option (Option Int × Bool)) : Thread × (Int × Bool) :=
  let fb := readSettings s
  let active := decide (fb.1 ≠ 100) || fb.2
  if !active && !st.everActive then (st, fb)
  else (⟨true, active, fb.1, fb.2, decide (fb.1 ≠ 100)⟩, fb)

theorem refresh_reads (st : Thread) (s : Option (Option Int × Bool)) :
    (refresh st s).2 = readSettings s := by
  unfold refresh; dsimp only; split <;> rfl

/-- `text_scaling.rs` (L214-L233): the factor read is always positive (an invalid one is 1), the
    process flag is never lowered, a platform without accessibility settings reads the normal size
    without bold text and stores nothing in a thread that never scaled, and settings that scale
    are kept exactly while the factor is not 1. -/
theorem refresh_normalises (st : Thread) (s : Option (Option Int × Bool)) :
    0 < (refresh st s).2.1 ∧
    (st.everActive = true → (refresh st s).1.everActive = true) ∧
    refresh initial none = (initial, (100, false)) ∧
    (st.everActive = false → (refresh st s).1.everActive = true →
      (refresh st s).1.scales = decide ((refresh st s).2.1 ≠ 100)) := by
  have pos : ∀ f, 0 < normalise f := by
    intro f; cases f with
    | none => decide
    | some x => unfold normalise; split <;> omega
  refine ⟨?_, ?_, rfl, ?_⟩
  · rw [refresh_reads]; cases s with
    | none => decide
    | some p => exact pos p.1
  · intro h; unfold refresh; dsimp only; split
    · exact h
    · rfl
  · intro h1 h2; rw [refresh_reads]; revert h2; unfold refresh; dsimp only; split
    · intro h; simp [h1] at h
    · intro _; rfl

/-- `apply` with `apply_active`: the size and weight of an element (`enabled` is
    `IsTextScaleFactorEnabled`), with the curve of the platform (`scale`, `none` for a size it
    cannot scale). -/
def apply (st : Thread) (enabled : Bool) (scale : Int → Option Int) (size w : Int) : Int × Int :=
  if !st.everActive || !st.active then (size, w)
  else if st.factor = 100 && !st.bold then (size, w)
  else if !enabled then (size, w)
  else
    let size' := if st.scales then
        (match scale size with
         | some x => if 0 < x then x else size
         | none => size)
      else size
    (size', if st.bold then bolder w else w)

/-- `text_scaling.rs` (L157-L201): text is drawn at its own size and weight until text was ever
    scaled, while it is not now, at a factor of 1 without bold text, and where the element turned
    `IsTextScaleFactorEnabled` off; otherwise the weight is one step heavier exactly with bold
    text, and a size the platform cannot scale keeps its size. -/
theorem apply_identity_cases (st : Thread) (enabled : Bool) (scale : Int → Option Int) (size w : Int) :
    (st.everActive = false → apply st enabled scale size w = (size, w)) ∧
    (st.active = false → apply st enabled scale size w = (size, w)) ∧
    (enabled = false → apply st enabled scale size w = (size, w)) ∧
    (st.factor = 100 → st.bold = false → apply st enabled scale size w = (size, w)) ∧
    (st.everActive = true → st.active = true → enabled = true → st.bold = true →
      (apply st enabled scale size w).2 = bolder w) ∧
    (scale size = none → (apply st enabled scale size w).1 = size) := by
  refine ⟨fun h => by simp [apply, h], fun h => by simp [apply, h], fun h => ?_,
    fun h1 h2 => by simp [apply, h1, h2], fun h1 h2 h3 h4 => by simp [apply, h1, h2, h3, h4], fun h => ?_⟩
  · unfold apply; split <;> simp_all
  · unfold apply; split
    · rfl
    · split
      · rfl
      · split
        · rfl
        · simp only; split <;> simp [h]

/-- `subscribe`: the top level lays its text out again exactly when the factor or bold text it
    applied changed. -/
def relayout (applied now : Int × Bool) : Bool := applied != now

/-- `text_scaling.rs` (L243-L256): a change of another accessibility setting (motion, contrast,
    scroll bars) leaves factor and bold text equal and lays nothing out; a change of the factor or
    of bold text lays the text out again; a platform whose settings went reads the normal size. -/
theorem relayout_only_on_text_change (st : Thread) (f : Int) (b : Bool) :
    relayout (f, b) (f, b) = false ∧
    relayout (100, false) (125, false) = true ∧ relayout (100, false) (100, true) = true ∧
    relayout (125, true) (refresh st none).2 = true := by
  refine ⟨by simp [relayout], by decide, by decide, ?_⟩
  rw [refresh_reads]; decide

/-- `auto_hides` of the scroll bar: `AllowAutoHide`, unless the platform shows scroll bars. -/
def autoHides (allow shows : Bool) : Bool := allow && !shows

/-- `platform_shows_scroll_bars`: the kept value, or the value read from the platform once. -/
def platformShows (kept : Option Bool) (read : Bool) : Bool × Option Bool :=
  match kept with
  | some s => (s, some s)
  | none => (read, some read)

/-- `platform_scroll_bars_changed`: the new value is kept; the trees are updated only when it
    differs from the kept one. -/
def scrollBarsChanged (kept : Option Bool) (shows : Bool) : Option Bool × Bool :=
  (some shows, kept != some shows)

/-- `scroll_bar.rs` (L651-L654, L872-L933): a scroll bar of a platform that shows scroll bars never
    hides, one of another platform hides as `AllowAutoHide` says; the setting is read from the
    platform once per thread and the kept value answers after; a change to the kept value updates
    no tree, a different value updates them and is kept. -/
theorem scroll_bars_follow_platform (allow kept_ : Bool) (r1 r2 : Bool) :
    autoHides allow true = false ∧ autoHides allow false = allow ∧
    (platformShows (platformShows none r1).2 r2).1 = r1 ∧
    scrollBarsChanged (some kept_) kept_ = (some kept_, false) ∧
    scrollBarsChanged (some kept_) (!kept_) = (some (!kept_), true) := by
  cases allow <;> cases kept_ <;> cases r1 <;> cases r2 <;> decide

end FerroLean.Src.FerroUI.Controls.TextScalingP17
