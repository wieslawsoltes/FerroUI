/-!
  # src/FerroUI.Native :: `mac_os_platform_feedback.rs` (#1837)

  The haptic feedback of the Force Touch trackpad: a value that snaps (`SelectionChanged`,
  `Alignment`) plays the pattern `Alignment` (1), a level that changes plays `LevelChange` (2), and
  every other action, and every feedback that is not `Haptic` or `Auto`, plays nothing; the answer
  is the answer of the native top level.
-/

namespace FerroLean.Src.FerroUI.Native.MacOsHapticsP17

inductive Action
  | click | hold | selectionChanged | toggleOn | toggleOff | confirm | reject | thresholdReached
  | alignment | levelChanged | textHandleMove | other
  deriving DecidableEq, Repr

def allActions : List Action :=
  [.click, .hold, .selectionChanged, .toggleOn, .toggleOff, .confirm, .reject, .thresholdReached,
    .alignment, .levelChanged, .textHandleMove, .other]

inductive FType | none | auto | sound | haptic
  deriving DecidableEq, Repr

/-- `FrnHapticFeedbackPattern`: Generic 0, Alignment 1, LevelChange 2. -/
def generic : Nat := 0
def alignmentPattern : Nat := 1
def levelChangePattern : Nat := 2

/-- `haptic_pattern`. -/
def hapticPattern (a : Action) (t : FType) : Option Nat :=
  if !(t == .haptic || t == .auto) then none
  else if a = .selectionChanged ∨ a = .alignment then some alignmentPattern
  else if a = .levelChanged then some levelChangePattern
  else none

/-- `MacPlatformFeedback::perform` with a native side that answers `native`. -/
def perform (a : Action) (t : FType) (native : Nat → Bool) : Bool :=
  match hapticPattern a t with
  | some p => native p
  | none => false

/-- `mac_os_platform_feedback.rs` (L12-L24): the three patterns have the values of AppKit; only a
    snap and a level change play one, and only for `Haptic` or `Auto`; the pattern is never the
    generic one. -/
theorem mac_haptic_patterns (a : Action) (t : FType) (p : Nat) (h : hapticPattern a t = some p) :
    [generic, alignmentPattern, levelChangePattern] = List.range 3 ∧
    (t = .haptic ∨ t = .auto) ∧
    ((a = .selectionChanged ∨ a = .alignment) ∧ p = 1 ∨ a = .levelChanged ∧ p = 2) ∧
    p ≠ generic ∧
    allActions.map (hapticPattern · .auto) =
      [none, none, some 1, none, none, none, none, none, some 1, some 2, none, none] ∧
    allActions.map (hapticPattern · .sound) = allActions.map (fun _ => none) := by
  have ht : t = .haptic ∨ t = .auto := by cases t <;> simp_all [hapticPattern]
  refine ⟨rfl, ht, ?_, ?_, rfl, rfl⟩ <;>
    rcases ht with rfl | rfl <;> cases a <;> simp_all [hapticPattern, alignmentPattern,
      levelChangePattern, generic] <;> omega

/-- `mac_os_platform_feedback.rs` (L49-L53): a feedback with a pattern answers what the native
    top level answers for that pattern; one without answers `false` and asks nothing. -/
theorem mac_perform_answers_native (a : Action) (t : FType) (n : Nat → Bool) :
    (∀ p, hapticPattern a t = some p → perform a t n = n p) ∧
    (hapticPattern a t = none → perform a t n = false) ∧
    perform .click .haptic n = false ∧ perform .levelChanged .sound n = false := by
  refine ⟨fun p h => by simp [perform, h], fun h => by simp [perform, h], rfl, rfl⟩

end FerroLean.Src.FerroUI.Native.MacOsHapticsP17
