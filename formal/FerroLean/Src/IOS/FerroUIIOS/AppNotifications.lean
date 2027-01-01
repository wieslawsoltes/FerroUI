/-!
  # src/iOS/FerroUI.iOS :: `app_notification_manager.rs` (#1866)

  The notifications of iOS (`UNUserNotificationCenter`): the text box a button sends
  (`sent_text_box`: the one its input id names, or, when no button names one, the first text box
  for the first button; none for a button that opens a URI), the response to an action
  (`response`: the arguments of the notification for a tap on it, a button's URI or its arguments
  with the typed text), the interruption level and the setting of an authorization status.
-/

namespace FerroLean.Src.IOS.FerroUIIOS.AppNotifications

/-- A button: its invoke URI ("" is none) and the id of the text box it names. -/
structure Button where
  uri : Option String
  inputId : Option String
  deriving DecidableEq, Repr

/-- `sent_text_box`: the id of the text box the button at `index` sends. -/
def sentTextBox (buttons : List Button) (boxes : List String) (index : Nat) : Option String :=
  match buttons[index]? with
  | none => none
  | some b =>
    if b.uri.any (fun u => !u.isEmpty) then none
    else match b.inputId with
      | some id => boxes.find? (· == id)
      | none =>
        if index = 0 then
          if buttons.any (fun c => c.inputId.any (fun id => boxes.contains id)) then none
          else boxes.head?
        else none

/-- `app_notification_manager.rs` (L173-L204): a button that opens a URI sends nothing; a button
    sends the text box it names, and nothing when no box has that id; when no button names a text
    box, the first button sends the first one and the others none; once a button names one, the
    first button without an input id sends none. -/
theorem ios_sent_text_box :
    sentTextBox [⟨some "https://a", some "r"⟩] ["r"] 0 = none ∧
    sentTextBox [⟨none, none⟩, ⟨none, some "r"⟩] ["q", "r"] 1 = some "r" ∧
    sentTextBox [⟨none, some "x"⟩] ["r"] 0 = none ∧
    sentTextBox [⟨none, none⟩, ⟨none, none⟩] ["q", "r"] 0 = some "q" ∧
    sentTextBox [⟨none, none⟩, ⟨none, none⟩] ["q", "r"] 1 = none ∧
    sentTextBox [⟨none, none⟩, ⟨none, some "r"⟩] ["q", "r"] 0 = none ∧
    sentTextBox [⟨some "", none⟩] ["q"] 0 = some "q" ∧
    sentTextBox [] ["q"] 0 = none := by
  decide

/-- The action of a response. -/
inductive Action
  | defaultAction
  | button (index : Nat)
  | other
  deriving DecidableEq, Repr

/-- What the user info of a notification holds. -/
structure UserInfo where
  arguments : Option String
  button : Nat → Option String
  uri : Nat → Option String
  input : Nat → Option String

inductive Response
  | activation (argument : String) (input : List (String × String))
  | openUri (uri : String)
  deriving DecidableEq, Repr

/-- `response`. -/
def response (action : Action) (info : UserInfo) (userText : Option String) : Option Response :=
  match action with
  | .defaultAction => info.arguments.map (fun a => .activation a [])
  | .button i =>
    match info.button i with
    | none => none
    | some argument =>
      match info.uri i with
      | some u => some (.openUri u)
      | none =>
        some (.activation argument
          (match userText, info.input i with
           | some t, some id => [(id, t)]
           | _, _ => []))
  | .other => none

/-- `app_notification_manager.rs` (L297-L313): a tap on the notification activates with its
    arguments and no input, a notification of another source (no arguments) is none; a button of
    another source is none; a button with a URI opens it whatever was typed; a button with a text
    box activates with its arguments and the typed text under the box's id, and without typed text
    with no input; a dismissal is no activation. -/
theorem ios_response (info : UserInfo) (i : Nat) (t : String) (a id u : String)
    (ha : info.button i = some a) :
    response .defaultAction ⟨some a, info.button, info.uri, info.input⟩ none = some (.activation a []) ∧
    response .defaultAction ⟨none, info.button, info.uri, info.input⟩ none = none ∧
    response (.button i) ⟨info.arguments, fun _ => none, info.uri, info.input⟩ (some t) = none ∧
    response (.button i) ⟨info.arguments, info.button, fun _ => some u, info.input⟩ (some t) =
      some (.openUri u) ∧
    response (.button i) ⟨info.arguments, info.button, fun _ => none, fun _ => some id⟩ (some t) =
      some (.activation a [(id, t)]) ∧
    response (.button i) ⟨info.arguments, info.button, fun _ => none, fun _ => some id⟩ none =
      some (.activation a []) ∧
    response .other info (some t) = none := by
  refine ⟨rfl, rfl, rfl, ?_, ?_, ?_, rfl⟩ <;> simp [response, ha]

inductive Scenario | default | reminder | alarm | incomingCall | urgent deriving DecidableEq, Repr

/-- `interruption_level`: passive (0) when the display is suppressed, time sensitive (2) for
    alarms, calls, urgent notifications and the high priority. -/
def interruptionLevel (s : Scenario) (high suppressed : Bool) : Option Nat :=
  if suppressed then some 0
  else if s == .alarm || s == .incomingCall || s == .urgent || high then some 2
  else none

inductive Setting | disabledForApplication | enabled | notDetermined deriving DecidableEq, Repr

/-- `setting_of_status`. -/
def settingOfStatus (status : Int) : Setting :=
  if status = 1 then .disabledForApplication
  else if 2 ≤ status ∧ status ≤ 4 then .enabled
  else .notDetermined

/-- `app_notification_manager.rs` (L157-L170, L316-L323): a suppressed display is passive in every
    scenario; the urgent scenarios and the high priority are time sensitive; a reminder of the
    default priority keeps the default level; denied is disabled, authorized, provisional and
    ephemeral are enabled, and any other status is not determined. -/
theorem ios_level_and_setting (s : Scenario) (high : Bool) (st : Int) :
    interruptionLevel s high true = some 0 ∧
    interruptionLevel .alarm false false = some 2 ∧ interruptionLevel .reminder true false = some 2 ∧
    interruptionLevel .reminder false false = none ∧
    (settingOfStatus st = .enabled ↔ 2 ≤ st ∧ st ≤ 4) ∧
    settingOfStatus 1 = .disabledForApplication ∧ settingOfStatus 0 = .notDetermined := by
  refine ⟨rfl, rfl, rfl, rfl, ?_, by decide, by decide⟩
  unfold settingOfStatus
  constructor
  · intro h
    split at h
    · cases h
    · split at h
      · assumption
      · cases h
  · intro h
    have : st ≠ 1 := by omega
    simp [this, h]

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
theorem ios_sender_and_background (ms : List (Option String)) (s : String) :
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

end FerroLean.Src.IOS.FerroUIIOS.AppNotifications
