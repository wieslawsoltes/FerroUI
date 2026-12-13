/-!
  # src/Browser/FerroUI.Browser :: the haptic feedback of the page (#1838)

  - `browser_platform_feedback.rs`: only the strong moments vibrate (a long press, a
    confirmation, a refusal, a threshold reached), each with one short pattern of at most 100 ms
    that starts and ends with a vibration, and only for a `Haptic` or `Auto` feedback; the answer
    is the answer of the browser.
  - `webapp/modules/ferroui/feedback.ts`: `FeedbackHelper.vibrate` answers `false` without
    `navigator.vibrate`, before the user has interacted with the page and when the call throws.
  - `interop/feedback_helper.rs`: the feedback of a page is the answer of that function for the
    pattern, so a page without `vibrate` (Safari, desktop Firefox) never performs one.
-/

namespace FerroLean.Src.Browser.FerroUI.Browser.HapticsP17

inductive Action
  | click | hold | selectionChanged | toggleOn | toggleOff | confirm | reject | thresholdReached
  | alignment | levelChanged | textHandleMove | other
  deriving DecidableEq, Repr

def allActions : List Action :=
  [.click, .hold, .selectionChanged, .toggleOn, .toggleOff, .confirm, .reject, .thresholdReached,
    .alignment, .levelChanged, .textHandleMove, .other]

inductive FType | none | auto | sound | haptic
  deriving DecidableEq, Repr

/-- `vibration_pattern`: milliseconds of vibration and pause. -/
def pattern (a : Action) (t : FType) : Option (List Nat) :=
  if !(t == .haptic || t == .auto) then none else
  match a with
  | .hold => some [25]
  | .confirm => some [15]
  | .reject => some [20, 60, 20]
  | .thresholdReached => some [12]
  | _ => none

/-- `browser_platform_feedback.rs` (L15-L33): only a hold, a confirmation, a refusal and a
    threshold reached vibrate, only for `Haptic` or `Auto`; every pattern lasts at most 100 ms,
    has an odd length (it starts and ends with a vibration) and no zero step; `Sound` and `None`
    never vibrate. -/
theorem browser_strong_moments_only (a : Action) (t : FType) (p : List Nat)
    (h : pattern a t = some p) :
    (t = .haptic ∨ t = .auto) ∧
    (a = .hold ∨ a = .confirm ∨ a = .reject ∨ a = .thresholdReached) ∧
    p.foldl (· + ·) 0 ≤ 100 ∧ p.length % 2 = 1 ∧ (∀ x ∈ p, 0 < x) ∧
    allActions.map (pattern · .haptic) =
      [none, some [25], none, none, none, some [15], some [20, 60, 20], some [12], none, none,
        none, none] ∧
    allActions.map (pattern · .sound) = allActions.map (fun _ => none) := by
  have ht : t = .haptic ∨ t = .auto := by
    cases t <;> simp_all [pattern]
  refine ⟨ht, ?_, ?_, ?_, ?_, rfl, rfl⟩ <;>
    rcases ht with rfl | rfl <;> cases a <;> simp_all [pattern] <;> subst h <;> decide

/-- What a feedback does with the vibrator: the pattern it gives it, and the answer. -/
def perform (a : Action) (t : FType) (vibrator : List Nat → Bool) : Bool × List (List Nat) :=
  match pattern a t with
  | some p => (vibrator p, [p])
  | none => (false, [])

/-- `browser_platform_feedback.rs` (L65-L72): a feedback with a pattern asks the vibrator once and
    answers what it answers; one without asks nothing and answers `false`. -/
theorem browser_perform_answers_vibrator (a : Action) (t : FType) (v : List Nat → Bool) :
    (∀ p, pattern a t = some p → perform a t v = (v p, [p])) ∧
    (pattern a t = none → perform a t v = (false, [])) ∧
    (perform a t v).2.length ≤ 1 := by
  refine ⟨fun p h => by simp [perform, h], fun h => by simp [perform, h], ?_⟩
  unfold perform; split <;> simp

/-- The page as `FeedbackHelper.vibrate` sees it: `navigator`, its `vibrate`, its
    `userActivation` (`none` where the browser has none), whether the call throws, and what
    `navigator.vibrate` answers. -/
structure Page where
  hasNavigator : Bool
  hasVibrate : Bool
  userActivation : Option Bool
  throws : Bool
  answer : Bool
  deriving DecidableEq, Repr

/-- `FeedbackHelper.vibrate`. -/
def tsVibrate (page : Page) : Bool :=
  if !page.hasNavigator || !page.hasVibrate then false
  else if page.userActivation = some false then false
  else if page.throws then false
  else page.answer

/-- `feedback.ts` (L8-L19): the page vibrates only with `navigator.vibrate`, after the user has
    interacted with it (or where the browser does not tell), and when the call does not throw; it
    then answers what `navigator.vibrate` answers. -/
theorem ts_vibrate_feature_detected (page : Page) :
    (tsVibrate page = true ↔
      (page.hasNavigator = true ∧ page.hasVibrate = true ∧ page.userActivation ≠ some false ∧
        page.throws = false ∧ page.answer = true)) ∧
    tsVibrate { page with hasVibrate := false } = false ∧
    tsVibrate { page with userActivation := some false } = false := by
  refine ⟨?_, by simp [tsVibrate], by simp [tsVibrate]⟩
  rcases page with ⟨n, v, u, th, ans⟩
  cases n <;> cases v <;> cases th <;> cases ans <;> rcases u with _ | _ | _ <;> simp [tsVibrate]

/-- The feedback of a page through the `vibrate` binding of `feedback_helper.rs`. -/
def pagePerform (a : Action) (t : FType) (page : Page) : Bool :=
  (perform a t (fun _ => tsVibrate page)).1

/-- `interop/feedback_helper.rs` (L6-L12): through the binding, a page without `vibrate` or
    before any interaction performs no feedback of any action or type, and a page that vibrates
    performs exactly the strong moments of `Haptic` and `Auto`. -/
theorem helper_page_feedback (a : Action) (t : FType) (page : Page) :
    pagePerform a t { page with hasVibrate := false } = false ∧
    pagePerform a t { page with userActivation := some false } = false ∧
    (tsVibrate page = true → (pagePerform a t page = (pattern a t).isSome)) := by
  refine ⟨?_, ?_, ?_⟩
  · unfold pagePerform perform; split <;> simp [tsVibrate]
  · unfold pagePerform perform; split <;> simp [tsVibrate]
  · intro h; unfold pagePerform perform; split <;> simp_all

end FerroLean.Src.Browser.FerroUI.Browser.HapticsP17
