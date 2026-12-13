/-!
  # src/iOS/FerroUI.iOS :: `ios_platform_feedback.rs` (#1835, #1837)

  The haptic feedback of iOS through the three feedback generators of UIKit: the table of the
  haptic of each action (the selection tick, an impact of a style, the notification of success or
  of an error), the plan of a feedback type (only a click sounds, only `Haptic` and `Auto` play a
  haptic), the values of the styles and kinds as UIKit has them, and the generators: one per kind,
  created the first time that kind plays, and prepared only once they exist.
-/

namespace FerroLean.Src.IOS.FerroUI.IOS.HapticsP17

inductive Action
  | click | hold | selectionChanged | toggleOn | toggleOff | confirm | reject | thresholdReached
  | alignment | levelChanged | textHandleMove | other
  deriving DecidableEq, Repr

/-- `ImpactStyle` and `NotificationKind`, by the values of `UIImpactFeedbackStyle` and
    `UINotificationFeedbackType`. -/
inductive Style | light | medium | heavy | soft | rigid
  deriving DecidableEq, Repr

def Style.value : Style → Nat
  | .light => 0 | .medium => 1 | .heavy => 2 | .soft => 3 | .rigid => 4

inductive Kind | success | warning | error
  deriving DecidableEq, Repr

def Kind.value : Kind → Nat
  | .success => 0 | .warning => 1 | .error => 2

inductive Haptic
  | selection
  | impact (s : Style)
  | notification (k : Kind)
  deriving DecidableEq, Repr

/-- `feedback_to_haptic`: the table `HAPTICS`. -/
def toHaptic : Action → Option Haptic
  | .click => some (.impact .light)
  | .hold => some (.impact .medium)
  | .selectionChanged => some .selection
  | .toggleOn => some (.impact .light)
  | .toggleOff => some (.impact .light)
  | .confirm => some (.notification .success)
  | .reject => some (.notification .error)
  | .thresholdReached => some (.impact .medium)
  | .alignment => some (.impact .rigid)
  | .levelChanged => some .selection
  | .textHandleMove => some .selection
  | .other => none

/-- `ios_platform_feedback.rs` (L15-L90): the styles are 0..4 and the kinds 0..2 as in UIKit; the
    eleven actions all have a haptic and any other none; the notification plays only for a
    confirmation (success) and a refusal (error), and a snap is the rigid impact. -/
theorem ios_haptic_table (a : Action) (k : Kind) (h : toHaptic a = some (.notification k)) :
    [Style.light, .medium, .heavy, .soft, .rigid].map Style.value = List.range 5 ∧
    [Kind.success, .warning, .error].map Kind.value = List.range 3 ∧
    (a ≠ .other ↔ (toHaptic a).isSome) ∧
    ((a = .confirm ∧ k = .success) ∨ (a = .reject ∧ k = .error)) ∧
    toHaptic .alignment = some (.impact .rigid) := by
  refine ⟨rfl, rfl, ?_, ?_, rfl⟩
  · cases a <;> simp [toHaptic]
  · cases a <;> simp_all [toHaptic]

inductive FType | none | auto | sound | haptic
  deriving DecidableEq, Repr

/-- `feedback_plan`: whether the click sound plays, and the haptic. -/
def plan (a : Action) (t : FType) : Bool × Option Haptic :=
  let playSound := t == .sound || t == .auto
  let vibrate := t == .haptic || t == .auto
  (a == .click && playSound, if vibrate then toHaptic a else none)

/-- `ios_platform_feedback.rs` (L56-L66): only a click sounds, with `Sound` or `Auto`; only
    `Haptic` and `Auto` play the haptic of the table; `None` plays nothing. -/
theorem ios_feedback_plan (a : Action) (t : FType) :
    ((plan a t).1 = true ↔ (a = .click ∧ (t = .sound ∨ t = .auto))) ∧
    ((plan a t).2 = if t = .haptic ∨ t = .auto then toHaptic a else none) ∧
    plan a .none = (false, none) ∧
    plan .click .auto = (true, some (.impact .light)) ∧ plan .hold .sound = (false, none) := by
  refine ⟨?_, ?_, ?_, rfl, rfl⟩
  · cases a <;> cases t <;> simp [plan]
  · cases t <;> simp [plan]
  · cases a <;> rfl

/-- The generator of a haptic: 0 selection, 1 notification, 2 + style the impact of a style. -/
def slot : Haptic → Nat
  | .selection => 0
  | .notification _ => 1
  | .impact s => 2 + s.value

/-- The generators that exist, and those prepared by the last `prepare`. -/
structure Generators where
  created : List Nat
  prepared : List Nat
  deriving DecidableEq, Repr

/-- `play`: the generator of the kind is created when it does not exist (`get_or_insert_with`). -/
def play (g : Generators) (h : Haptic) : Generators :=
  if slot h ∈ g.created then g else { g with created := g.created ++ [slot h] }

/-- `prepare`: the existing generators are prepared; none is created. -/
def prepare (g : Generators) : Generators := { g with prepared := g.created }

theorem play_keeps (hs : List Haptic) (g : Generators) (s : Nat) :
    s ∈ (hs.foldl play g).created ↔ s ∈ g.created ∨ s ∈ hs.map slot := by
  induction hs generalizing g with
  | nil => simp
  | cons h hs ih =>
    simp only [List.foldl_cons, List.map_cons, List.mem_cons]
    rw [ih]
    unfold play
    split
    · rename_i hm
      constructor
      · rintro (h1 | h1)
        · exact Or.inl h1
        · exact Or.inr (Or.inr h1)
      · rintro (h1 | rfl | h1)
        · exact Or.inl h1
        · exact Or.inl hm
        · exact Or.inr h1
    · simp only [List.mem_append, List.mem_singleton]
      constructor
      · rintro ((h1 | rfl) | h1)
        · exact Or.inl h1
        · exact Or.inr (Or.inl rfl)
        · exact Or.inr (Or.inr h1)
      · rintro (h1 | rfl | h1)
        · exact Or.inl (Or.inl h1)
        · exact Or.inl (Or.inr rfl)
        · exact Or.inr h1

theorem play_nodup (hs : List Haptic) (g : Generators) (hg : g.created.Nodup) :
    (hs.foldl play g).created.Nodup := by
  induction hs generalizing g with
  | nil => exact hg
  | cons h hs ih =>
    apply ih
    unfold play
    split
    · exact hg
    · rename_i hm
      exact List.pairwise_append.mpr ⟨hg, List.pairwise_singleton _ _, fun x hx y hy => by
        simp at hy; subst hy; intro e; subst e; exact hm hx⟩

/-- `ios_platform_feedback.rs` (L126-L210): after any haptics a generator exists exactly for the
    kinds that played, once each, at most seven; `prepare` prepares those and creates none. -/
theorem ios_generators_created_once (hs : List Haptic) (s : Nat) :
    (s ∈ (hs.foldl play ⟨[], []⟩).created ↔ s ∈ hs.map slot) ∧
    (hs.foldl play ⟨[], []⟩).created.Nodup ∧
    (prepare (hs.foldl play ⟨[], []⟩)).created = (hs.foldl play ⟨[], []⟩).created ∧
    (prepare (hs.foldl play ⟨[], []⟩)).prepared = (hs.foldl play ⟨[], []⟩).created ∧
    (∀ h, slot h < 7) ∧ prepare ⟨[], []⟩ = ⟨[], []⟩ := by
  refine ⟨?_, play_nodup hs _ List.nodup_nil, rfl, rfl, ?_, rfl⟩
  · rw [play_keeps]; simp
  · intro h; cases h with
    | selection => decide
    | notification k => exact (by decide : 1 < 7)
    | impact s => cases s <;> decide

end FerroLean.Src.IOS.FerroUI.IOS.HapticsP17
