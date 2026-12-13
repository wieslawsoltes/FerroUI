/-!
  # src/Android/FerroUI.Android :: `platform/android_platform_feedback.rs` (#1836)

  The haptic feedback of Android: each `FeedbackAction` maps to the `HapticFeedbackConstants`
  constant that fits it on the API level of the device, a newer constant falling back to an older
  one on older levels; no constant is used below the level that added it, and only the text handle
  (below API 27) and an action without a haptic have none. A click sounds with `Auto` or `Sound`
  and is then not vibrated; `Sound` and `None` never vibrate; the answer of a vibration is the
  answer of the view.
-/

namespace FerroLean.Src.Android.FerroUI.Android.HapticsP17

/-- The actions of `FeedbackAction` (`other`: a key without a haptic). -/
inductive Action
  | click | hold | selectionChanged | toggleOn | toggleOff | confirm | reject | thresholdReached
  | alignment | levelChanged | textHandleMove | other
  deriving DecidableEq, Repr

def allActions : List Action :=
  [.click, .hold, .selectionChanged, .toggleOn, .toggleOff, .confirm, .reject, .thresholdReached,
    .alignment, .levelChanged, .textHandleMove, .other]

/-- `haptic_constant` on whether the level is at least 23, 27, 30 and 34. -/
def constantAt (a : Action) (b23 b27 b30 b34 : Bool) : Option Nat :=
  let click := if b23 then 6 else 1
  let segment := if b34 then 26 else if b23 then 6 else 4
  match a with
  | .click => some click
  | .hold => some 0
  | .selectionChanged => some (if b34 then 27 else 4)
  | .toggleOn => some (if b34 then 21 else click)
  | .toggleOff => some (if b34 then 22 else 4)
  | .confirm => some (if b30 then 16 else 1)
  | .reject => some (if b30 then 17 else 0)
  | .thresholdReached => some (if b34 then 23 else 0)
  | .alignment | .levelChanged => some segment
  | .textHandleMove => if b27 then some 9 else none
  | .other => none

/-- `haptic_constant(feedback, api_level)`. -/
def hapticConstant (a : Action) (l : Int) : Option Nat :=
  constantAt a (decide (23 ≤ l)) (decide (27 ≤ l)) (decide (30 ≤ l)) (decide (34 ≤ l))

/-- The API level that added a constant: LONG_PRESS 0 and VIRTUAL_KEY 1 (5), CLOCK_TICK 4 (21),
    CONTEXT_CLICK 6 (23), TEXT_HANDLE_MOVE 9 (27), CONFIRM 16 and REJECT 17 (30), TOGGLE_ON 21,
    TOGGLE_OFF 22, GESTURE_THRESHOLD_ACTIVATE 23, SEGMENT_TICK 26, SEGMENT_FREQUENT_TICK 27 (34). -/
def addedIn (c : Nat) : Nat :=
  match c with
  | 0 | 1 => 5
  | 4 => 21
  | 6 => 23
  | 9 => 27
  | 16 | 17 => 30
  | 21 | 22 | 23 | 26 | 27 => 34
  | _ => 1000

/-- Whether a constant exists on a level, by the thresholds the level passes (from API 21). -/
def known (c : Nat) (b23 b27 b30 b34 : Bool) : Bool :=
  match addedIn c with
  | 5 | 21 => true
  | 23 => b23
  | 27 => b27
  | 30 => b30
  | 34 => b34
  | _ => false

/-- Every constant `constantAt` gives is known on the level; none is only for the text handle
    below 27 and an action without a haptic. -/
def tableSound (a : Action) (b23 b27 b30 b34 : Bool) : Bool :=
  match constantAt a b23 b27 b30 b34 with
  | some c => known c b23 b27 b30 b34
  | none => a == .other || (a == .textHandleMove && !b27)

theorem table_sound (a : Action) (b23 b27 b30 b34 : Bool) : tableSound a b23 b27 b30 b34 = true := by
  cases a <;> cases b23 <;> cases b27 <;> cases b30 <;> cases b34 <;> rfl

theorem known_le (c : Nat) (l : Int) (hl : 21 ≤ l)
    (h : known c (decide (23 ≤ l)) (decide (27 ≤ l)) (decide (30 ≤ l)) (decide (34 ≤ l)) = true) :
    (addedIn c : Int) ≤ l := by
  unfold known at h
  split at h <;> simp_all <;> omega

/-- `android_platform_feedback.rs` (L73-L113): from API 21 on, the constant of every action exists
    on the level of the device (it was added at that level or before), and an action has no
    constant only when it is the text handle below API 27 or has no haptic at all. -/
theorem android_constant_known_on_level (a : Action) (l : Int) (hl : 21 ≤ l) :
    (∀ c, hapticConstant a l = some c → (addedIn c : Int) ≤ l) ∧
    (hapticConstant a l = none → a = .other ∨ (a = .textHandleMove ∧ l < 27)) := by
  have hs := table_sound a (decide (23 ≤ l)) (decide (27 ≤ l)) (decide (30 ≤ l)) (decide (34 ≤ l))
  unfold tableSound at hs
  constructor
  · intro c hc
    unfold hapticConstant at hc
    rw [hc] at hs
    exact known_le c l hl hs
  · intro hn
    unfold hapticConstant at hn
    rw [hn] at hs
    cases a <;> simp_all <;> omega

/-- `android_platform_feedback.rs` (L53-L113): the rows of the table for API 34, 30, 27, 23 and
    22, and every level from 34 on plays the constants of 34. -/
theorem android_constant_rows (a : Action) (l : Int) (h : 34 ≤ l) :
    allActions.map (hapticConstant · 34) =
      [some 6, some 0, some 27, some 21, some 22, some 16, some 17, some 23, some 26, some 26,
        some 9, none] ∧
    allActions.map (hapticConstant · 30) =
      [some 6, some 0, some 4, some 6, some 4, some 16, some 17, some 0, some 6, some 6, some 9,
        none] ∧
    allActions.map (hapticConstant · 27) =
      [some 6, some 0, some 4, some 6, some 4, some 1, some 0, some 0, some 6, some 6, some 9,
        none] ∧
    allActions.map (hapticConstant · 23) =
      [some 6, some 0, some 4, some 6, some 4, some 1, some 0, some 0, some 6, some 6, none, none] ∧
    allActions.map (hapticConstant · 22) =
      [some 1, some 0, some 4, some 1, some 4, some 1, some 0, some 0, some 4, some 4, none, none] ∧
    hapticConstant a l = hapticConstant a 34 := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, ?_⟩
  unfold hapticConstant
  have h1 : decide (23 ≤ l) = true := by simp; omega
  have h2 : decide (27 ≤ l) = true := by simp; omega
  have h3 : decide (30 ≤ l) = true := by simp; omega
  have h4 : decide (34 ≤ l) = true := by simp; omega
  rw [h1, h2, h3, h4]; rfl

inductive FType | none | auto | sound | haptic
  deriving DecidableEq, Repr

/-- What `perform` does with the view: the sound effect it plays (`CLICK` 0) or the haptic
    constant it performs, and its answer. -/
inductive Call | sound (effect : Nat) | haptic (constant : Nat)
  deriving DecidableEq, Repr

/-- `AndroidPlatformFeedback::perform` with a view that answers `performs`. -/
def perform (a : Action) (t : FType) (l : Int) (performs : Bool) : Bool × List Call :=
  let playSound := t == .auto || t == .sound
  let vibrate := t == .auto || t == .haptic
  if a == .click && playSound then (true, [.sound 0])
  else if !vibrate then (false, [])
  else match hapticConstant a l with
    | some c => (performs, [.haptic c])
    | none => (false, [])

/-- `android_platform_feedback.rs` (L136-L154): `None` and `Sound` never vibrate and only a click
    sounds; a click with `Auto` or `Sound` plays the click sound and nothing else; a haptic is one
    call whose answer is the answer of the view; no call plays a sound and a haptic. -/
theorem android_perform_sound_or_haptic (a : Action) (l : Int) (p : Bool) :
    perform a .none l p = (false, []) ∧
    (a ≠ .click → perform a .sound l p = (false, [])) ∧
    perform .click .auto l p = (true, [.sound 0]) ∧
    perform .click .sound l p = (true, [.sound 0]) ∧
    (∀ c, hapticConstant a l = some c → perform a .haptic l p = (p, [.haptic c])) ∧
    (perform a .haptic l p).2.length ≤ 1 ∧ (perform a .auto l p).2.length ≤ 1 := by
  refine ⟨?_, ?_, rfl, rfl, ?_, ?_, ?_⟩
  · cases a <;> rfl
  · intro h; cases a <;> simp_all [perform]
  · intro c hc
    cases a <;> simp_all [perform]
  · simp only [perform]; split
    · simp
    · split
      · simp
      · split <;> simp
  · simp only [perform]; split
    · simp
    · split
      · simp
      · split <;> simp

end FerroLean.Src.Android.FerroUI.Android.HapticsP17
