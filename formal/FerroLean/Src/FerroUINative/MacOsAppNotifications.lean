/-!
  # src/FerroUI.Native :: `app_notification_manager.rs` (#1866)

  The notifications of macOS (`UNUserNotificationCenter`): the sound, the interruption level and
  the presentation while the application is in front (`plays_sound`, `interruption_level`,
  `presentation_options`, also before macOS 11), what becomes of the activations on the UI thread
  (`Activations`: raised while registered, the one before the first `register` kept as the launch
  activation and taken once), the setting of an authorization status, and the shown notifications
  a removal by tag or group finds (`RemovalPlan::matches`).
-/

namespace FerroLean.Src.FerroUINative.MacOsAppNotifications

inductive Scenario | default | reminder | alarm | incomingCall | urgent deriving DecidableEq, Repr

def allScenarios : List Scenario := [.default, .reminder, .alarm, .incomingCall, .urgent]

def levelPassive : Nat := 0
def levelTimeSensitive : Nat := 2

/-- `interruption_level`. -/
def interruptionLevel (s : Scenario) (high suppressed : Bool) : Option Nat :=
  if suppressed then some levelPassive
  else if s == .alarm || s == .incomingCall || s == .urgent || high then some levelTimeSensitive
  else none

/-- `plays_sound`. -/
def playsSound (muted suppressed : Bool) : Bool := !muted && !suppressed

def presentSound : Nat := 2
def presentAlert : Nat := 4
def presentList : Nat := 8
def presentBanner : Nat := 16

/-- `presentation_options`. -/
def presentationOptions (suppressed lists : Bool) : Nat :=
  match suppressed, lists with
  | false, true => presentSound + presentList + presentBanner
  | true, true => presentList
  | false, false => presentSound + presentAlert
  | true, false => 0

/-- `app_notification_manager.rs` (L163-L193): a suppressed display is passive, plays no sound and
    goes to the list only (nowhere before macOS 11); otherwise alarms, calls, urgent notifications
    and the high priority are time sensitive and the others have the default level; a shown
    notification has its sound, list entry and banner (the alert before macOS 11). -/
theorem mac_presentation_and_level :
    (∀ s ∈ allScenarios, ∀ high ∈ [false, true],
      interruptionLevel s high true = some 0 ∧
      (interruptionLevel s high false = some 2 ↔ (s ≠ .default ∧ s ≠ .reminder) ∨ high = true) ∧
      (interruptionLevel s high false = none ↔ (s = .default ∨ s = .reminder) ∧ high = false)) ∧
    playsSound false false = true ∧ playsSound true false = false ∧ playsSound false true = false ∧
    presentationOptions false true = 26 ∧ presentationOptions true true = 8 ∧
    presentationOptions false false = 6 ∧ presentationOptions true false = 0 := by
  decide

/-- `Activations`: registered, registered once in this process, and the launch activation. -/
structure Activations where
  registered : Bool
  wasRegistered : Bool
  launch : Option Nat
  deriving DecidableEq, Repr

/-- `deliver`: the activation to raise, and the state afterwards. -/
def deliver (st : Activations) (a : Nat) : Option Nat × Activations :=
  if st.registered then (some a, st)
  else if !st.wasRegistered then (none, { st with launch := some a })
  else (none, st)

def register (st : Activations) : Activations := { st with registered := true, wasRegistered := true }

def unregister (st : Activations) : Activations := { st with registered := false, launch := none }

def takeLaunch (st : Activations) : Option Nat × Activations := (st.launch, { st with launch := none })

def start : Activations := ⟨false, false, none⟩

/-- `app_notification_manager.rs` (L342-L378): the click that launched the application, before
    the first `register`, is kept and taken once by `register`; while registered every activation
    is raised; after `unregister` activations are dropped, not kept as a launch activation. -/
theorem mac_activations_launch_once (a b : Nat) :
    (deliver start a).1 = none ∧
    (takeLaunch (register (deliver start a).2)).1 = some a ∧
    (takeLaunch (takeLaunch (register (deliver start a).2)).2).1 = none ∧
    (deliver (register start) b).1 = some b ∧
    (deliver (unregister (register start)) b).1 = none ∧
    (deliver (unregister (register start)) b).2.launch = none := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl⟩

inductive Setting | disabledForApplication | enabled | notDetermined deriving DecidableEq, Repr

/-- `setting_of_status` (`UNAuthorizationStatus`). -/
def settingOfStatus (status : Int) : Setting :=
  if status = 1 then .disabledForApplication
  else if 2 ≤ status ∧ status ≤ 4 then .enabled
  else .notDetermined

/-- `RemovalPlan::Matching`: by tag, by thread (group), on the notifications of FerroUI only. -/
def matching (tag thread : Option String) (own : Bool) (shownThread shownTag : String) : Bool :=
  own && tag.all (· == shownTag) && thread.all (· == shownThread)

/-- `app_notification_manager.rs` (L381-L389, L425-L437): denied is disabled, authorized,
    provisional and ephemeral are enabled, and a status not reported yet is not determined; a
    removal by tag removes the notifications of FerroUI with that tag in every thread, one by
    group those in its thread, and never a notification of another source. -/
theorem mac_setting_and_removal (thread tag : String) :
    settingOfStatus 0 = .notDetermined ∧ settingOfStatus 1 = .disabledForApplication ∧
    settingOfStatus 2 = .enabled ∧ settingOfStatus 4 = .enabled ∧ settingOfStatus 5 = .notDetermined ∧
    matching (some tag) none true thread tag = true ∧
    matching none (some thread) true thread tag = true ∧
    matching (some tag) none false thread tag = false ∧
    matching none (some "g") true "h" tag = false := by
  refine ⟨by decide, by decide, by decide, by decide, by decide, ?_, ?_, rfl, by simp [matching]⟩
  · simp [matching]
  · simp [matching]

/-- The sender of the message a notification shows (`conversation_plan` of
    `app_notification_conversation.rs`): of the last message of someone other than the user of the
    device; the senders of the messages, oldest first, `none` for the user. -/
def shownSender : List (Option String) → Option String
  | [] => none
  | m :: ms => (shownSender ms).or m

/-- Whether an action brings the application to the front (`action_plans`): not in the background,
    or to open a URI. -/
def toFront (background opensUri : Bool) : Bool := !background || opensUri

/-- `app_notification_conversation.rs` and `app_notification_manager.rs`: the sender shown is one
    of the conversation, the newest message of another one decides, an answer of the user changes
    nothing, and a conversation of the user alone has no sender; only a button in the background
    that opens no URI leaves the application where it is. -/
theorem mac_sender_and_background (ms : List (Option String)) (s : String) :
    (shownSender ms = some s → some s ∈ ms) ∧ shownSender (ms ++ [some s]) = some s ∧
    shownSender (ms ++ [none]) = shownSender ms ∧ shownSender [none, none] = none ∧
    (∀ b u, toFront b u = false ↔ b = true ∧ u = false) := by
  refine ⟨?_, ?_, ?_, rfl, by decide⟩
  · induction ms with
    | nil => simp [shownSender]
    | cons m ms ih =>
      intro h
      rcases Option.or_eq_some_iff.mp h with h | ⟨_, h⟩
      · exact List.mem_cons_of_mem m (ih h)
      · exact h ▸ List.mem_cons_self
  · induction ms with
    | nil => rfl
    | cons m ms ih => simp [shownSender, ih]
  · induction ms with
    | nil => rfl
    | cons m ms ih => simp [shownSender, ih]

end FerroLean.Src.FerroUINative.MacOsAppNotifications
