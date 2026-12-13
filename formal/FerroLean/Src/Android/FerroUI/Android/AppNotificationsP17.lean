/-!
  # src/Android/FerroUI.Android :: `platform/android_app_notification_manager.rs` (#1866)

  The notifications of Android: the flags and the category of a notification
  (`notification_spec`: high importance for the urgent scenarios and the high priority, the silent
  channel, the suppressed display, the time stamp, and a notification that a tap does not remove),
  the time until it expires (rounded up to a millisecond, none for an expiration in the past), the
  text box a button sends, the removals as `NotificationHelper.remove` reads them, and the setting
  of what `NotificationHelper.setting` answers.
-/

namespace FerroLean.Src.Android.FerroUI.Android.AppNotificationsP17

inductive Scenario | default | reminder | alarm | incomingCall | urgent deriving DecidableEq, Repr

def allScenarios : List Scenario := [.default, .reminder, .alarm, .incomingCall, .urgent]

def flagHigh : Nat := 1
def flagSilent : Nat := 2
def flagSuppressDisplay : Nat := 4
def flagShowWhen : Nat := 8
def flagStays : Nat := 16

def bit (b : Bool) (flag : Nat) : Nat := if b then flag else 0

/-- The flags of `notification_spec`. -/
def flags (s : Scenario) (high muted suppress hasTime hasInputs : Bool) : Nat :=
  bit (s != .default || high) flagHigh + bit muted flagSilent + bit suppress flagSuppressDisplay +
    bit hasTime flagShowWhen + bit (s != .default || hasInputs) flagStays

/-- `Notification.CATEGORY_*` of a scenario. -/
def category : Scenario → Option String
  | .default => none
  | .reminder => some "reminder"
  | .alarm => some "alarm"
  | .incomingCall => some "call"
  | .urgent => some "msg"

def hasFlag (fl flag : Nat) : Bool := (fl / flag) % 2 == 1

/-- `android_app_notification_manager.rs` (L21-L27, L140-L162): every scenario but the default,
    and the high priority, is high importance and stays after a tap, as a notification with text
    boxes does; each other flag is set exactly by its own setting; the flags stay below 32; only
    the default scenario has no category. -/
theorem android_flags_and_category :
    ∀ s ∈ allScenarios, ∀ high ∈ [false, true], ∀ muted ∈ [false, true],
      ∀ suppress ∈ [false, true], ∀ t ∈ [false, true], ∀ inputs ∈ [false, true],
        flags s high muted suppress t inputs < 32 ∧
        hasFlag (flags s high muted suppress t inputs) flagHigh = (s != .default || high) ∧
        hasFlag (flags s high muted suppress t inputs) flagSilent = muted ∧
        hasFlag (flags s high muted suppress t inputs) flagSuppressDisplay = suppress ∧
        hasFlag (flags s high muted suppress t inputs) flagShowWhen = t ∧
        hasFlag (flags s high muted suppress t inputs) flagStays = (s != .default || inputs) ∧
        ((category s).isNone = (s == .default)) := by
  decide

/-- The ticks of a millisecond. -/
def ticksPerMillisecond : Int := 10000

/-- The time until a notification expires, in milliseconds, from the ticks left. -/
def timeoutMillis (left : Int) : Int :=
  if 0 < left then (left + ticksPerMillisecond - 1) / ticksPerMillisecond else 0

/-- `android_app_notification_manager.rs` (L164-L168): an expiration in the past, or now, sets no
    timeout; a later one is rounded up, so the notification never goes before its expiration and
    lasts less than a millisecond longer. -/
theorem android_timeout_rounds_up (left : Int) :
    (left ≤ 0 → timeoutMillis left = 0) ∧
    (0 < left → left ≤ timeoutMillis left * 10000 ∧ timeoutMillis left * 10000 < left + 10000) ∧
    timeoutMillis 1 = 1 ∧ timeoutMillis 10000 = 1 ∧ timeoutMillis 10001 = 2 := by
  refine ⟨fun h => by simp [timeoutMillis]; omega, fun h => ?_, by decide, by decide, by decide⟩
  simp only [timeoutMillis, ticksPerMillisecond, if_pos h]
  omega

/-- The text box a button sends (`input` of `ButtonSpec`): none with an invoke URI, else the box
    its input id names, where one has that id. -/
def sentInput (invokeUri : Option String) (inputId : Option String) (boxes : List String) :
    Option String :=
  match invokeUri with
  | some u => if u.isEmpty then (inputId.filter (fun id => boxes.contains id)) else none
  | none => inputId.filter (fun id => boxes.contains id)

/-- The removals and what `NotificationHelper.remove` reads: kind, id, tag, group. -/
inductive Removal
  | id (n : Nat)
  | tag (t : String) (group : Option String)
  | group (g : String)
  | all
  deriving DecidableEq, Repr

def removalArgs : Removal → Nat × Nat × Option String × Option String
  | .id n => (0, n, none, none)
  | .tag t none => (1, 0, some t, none)
  | .tag t (some g) => (2, 0, some t, some g)
  | .group g => (3, 0, none, some g)
  | .all => (4, 0, none, none)

inductive Setting | enabled | notDetermined | disabledForApplication deriving DecidableEq, Repr

/-- `setting_of`. -/
def settingOf (v : Int) : Setting :=
  if v = 0 then .enabled else if v = 2 then .notDetermined else .disabledForApplication

/-- `android_app_notification_manager.rs` (L170-L179, L224-L241): a button that opens a URI sends
    no text box and one names a text box only where it exists; each removal is read as its own
    kind (0 to 4) with only its own values, so two removals read alike only when they are equal;
    the helper's 0 is enabled, 2 not asked yet, and any other answer a refusal. -/
theorem android_inputs_removals_setting (r1 r2 : Removal) (id : String) (boxes : List String) :
    sentInput (some "https://example.org") (some id) boxes = none ∧
    sentInput none (some "reply") ["reply"] = some "reply" ∧
    sentInput none (some "other") ["reply"] = none ∧
    (removalArgs r1 = removalArgs r2 → r1 = r2) ∧
    settingOf 0 = .enabled ∧ settingOf 2 = .notDetermined ∧ settingOf 1 = .disabledForApplication ∧
    settingOf (-1) = .disabledForApplication := by
  refine ⟨rfl, by decide, by decide, ?_, rfl, rfl, rfl, rfl⟩
  intro h
  cases r1 with
  | id n => cases r2 <;> simp_all [removalArgs] <;> split at h <;> simp_all
  | tag t g => cases g <;> cases r2 <;> simp_all [removalArgs] <;> (try split at h) <;> simp_all
  | group g => cases r2 <;> simp_all [removalArgs] <;> split at h <;> simp_all
  | all => cases r2 <;> simp_all [removalArgs] <;> split at h <;> simp_all

end FerroLean.Src.Android.FerroUI.Android.AppNotificationsP17
