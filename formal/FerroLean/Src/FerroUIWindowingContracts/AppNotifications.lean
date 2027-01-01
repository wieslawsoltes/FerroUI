/-!
  # src/FerroUI.Base :: `platform/notifications/app_notification.rs`, `app_notification_manager.rs` (#1866)

  The system notifications of the core: the button styles and the `useButtonStyle` of the toast
  XML (`toast_button_style`), the characters the toast XML is written with (`escape_xml`: the five
  markup characters as entities, the control characters XML 1.0 does not allow left out), and the
  defaults of a service and the manager (`register_with`, `setting`, `request_permission`, and the
  click that launched the application, kept once `register` took it).
-/

namespace FerroLean.Src.FerroUIWindowingContracts.AppNotifications

inductive ButtonStyle | default | success | critical deriving DecidableEq, Repr

/-- `toast_button_style`: the `hint-buttonStyle` of a style, none for the default. -/
def ButtonStyle.toast : ButtonStyle → Option String
  | .default => none
  | .success => some "Success"
  | .critical => some "Critical"

/-- `useButtonStyle="true"` is written when a button has a style of its own. -/
def usesButtonStyle (buttons : List ButtonStyle) : Bool := buttons.any (fun b => (b.toast).isSome)

/-- `app_notification.rs` (L136-L142, L647-L649): the default style has no hint, success and
    critical have theirs; the toast asks for button styles exactly when a button has a style, never
    for buttons of the default style alone. -/
theorem button_style_hint (n : Nat) :
    ButtonStyle.default.toast = none ∧ ButtonStyle.success.toast = some "Success" ∧
    ButtonStyle.critical.toast = some "Critical" ∧
    usesButtonStyle (List.replicate n .default) = false ∧
    usesButtonStyle [.default, .critical] = true := by
  refine ⟨rfl, rfl, rfl, ?_, rfl⟩
  induction n with
  | zero => rfl
  | succ n ih => simp [List.replicate_succ, usesButtonStyle, ButtonStyle.toast] at *

/-- `escape_xml` for one character. -/
def escapeChar (c : Char) : List Char :=
  if c = '&' then "&amp;".toList
  else if c = '<' then "&lt;".toList
  else if c = '>' then "&gt;".toList
  else if c = Char.ofNat 34 then "&quot;".toList
  else if c = '\'' then "&apos;".toList
  else if c.toNat < 32 ∧ c ≠ '\t' ∧ c ≠ '\n' ∧ c ≠ '\r' then []
  else [c]

def escapeXml : List Char → List Char
  | [] => []
  | c :: cs => escapeChar c ++ escapeXml cs

/-- What the toast XML may hold in a text: no raw `<`, `>`, `"` or `'`, and no control character
    but tab, line feed and carriage return. -/
def allowed (c : Char) : Prop :=
  c ≠ '<' ∧ c ≠ '>' ∧ c ≠ Char.ofNat 34 ∧ c ≠ '\'' ∧ (c.toNat < 32 → c = '\t' ∨ c = '\n' ∨ c = '\r')

instance (c : Char) : Decidable (allowed c) := by unfold allowed; infer_instance

theorem escape_char_allowed (c : Char) : ∀ x ∈ escapeChar c, allowed x := by
  intro x hx
  unfold escapeChar at hx
  split at hx
  · simp at hx; rcases hx with h | h | h | h | h <;> subst h <;> decide
  · split at hx
    · simp at hx; rcases hx with h | h | h | h <;> subst h <;> decide
    · split at hx
      · simp at hx; rcases hx with h | h | h | h <;> subst h <;> decide
      · split at hx
        · simp at hx; rcases hx with h | h | h | h | h | h <;> subst h <;> decide
        · split at hx
          · simp at hx; rcases hx with h | h | h | h | h | h <;> subst h <;> decide
          · split at hx
            · simp at hx
            · simp at hx; subst hx
              rename_i h1 h2 h3 h4 h5 h6
              refine ⟨h2, h3, h4, h5, fun hl => ?_⟩
              by_cases a : x = '\t'
              · exact Or.inl a
              · by_cases b : x = '\n'
                · exact Or.inr (Or.inl b)
                · by_cases d : x = '\r'
                  · exact Or.inr (Or.inr d)
                  · exact absurd ⟨hl, a, b, d⟩ h6

/-- `app_notification.rs` (L1010-L1024): every character of an escaped text is allowed in the
    toast XML, whatever the text: Windows shows no notification whose XML does not load. -/
theorem xml_escape_allowed (s : List Char) : ∀ x ∈ escapeXml s, allowed x := by
  induction s with
  | nil => intro x hx; simp [escapeXml] at hx
  | cons c cs ih =>
    intro x hx
    simp only [escapeXml, List.mem_append] at hx
    rcases hx with h | h
    · exact escape_char_allowed c x h
    · exact ih x h

inductive Setting | enabled | unsupported deriving DecidableEq, Repr

inductive Error | notSupported deriving DecidableEq, Repr

/-- The defaults of `IAppNotificationManagerImpl`: the setting, the permission and
    `register_with` (whether it registers). -/
def defaultSetting (supported : Bool) : Setting := if supported then .enabled else .unsupported

def defaultPermission (supported : Bool) : Bool := defaultSetting supported == .enabled

def defaultRegisterWith (supported : Bool) : Except Error Bool :=
  if !supported then .error .notSupported else .ok true

/-- The manager: no service is `Unsupported`, and its permission is `false`. -/
def managerSetting (service : Option Bool) : Setting := service.elim .unsupported defaultSetting

/-- The launch activation the manager keeps: taken from the service by `register`, once. -/
def registerTakes (kept : Option Nat) (fromService : Option Nat) : Option Nat :=
  match fromService with
  | some a => some a
  | none => kept

/-- `app_notification_manager.rs` (L110-L160, L248-L292, L378-L383): a supported platform is
    enabled and grants at once, an unsupported one is unsupported, refuses and fails `register_with`
    with `NotSupported`; without a service the manager reports `Unsupported`; the click that
    launched the application is kept by `register` and a later `register` without one keeps it. -/
theorem default_service_fails_closed (kept : Option Nat) (a : Nat) :
    defaultSetting true = .enabled ∧ defaultPermission true = true ∧
    defaultSetting false = .unsupported ∧ defaultPermission false = false ∧
    defaultRegisterWith false = .error .notSupported ∧ defaultRegisterWith true = .ok true ∧
    managerSetting none = .unsupported ∧
    registerTakes kept (some a) = some a ∧ registerTakes (some a) none = some a := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl, rfl⟩

/-- What waits for an activation (`CompletionGuard`): how many hold it (the arguments and the
    deferrals the handlers took), and how often the platform was told that it is done. -/
def release : Nat × Nat → Nat × Nat
  | (0, told) => (0, told)
  | (1, told) => (0, told + 1)
  | (n + 2, told) => (n + 1, told)

def releases : Nat → Nat × Nat → Nat × Nat
  | 0, s => s
  | k + 1, s => releases k (release s)

theorem releases_none_left (k told : Nat) : releases k (0, told) = (0, told) := by
  induction k with
  | zero => rfl
  | succ k ih => simpa [releases, release] using ih

/-- `app_notification_manager.rs` (L55-L120): the platform is told that an activation was handled
    exactly once, when the last of those who hold it lets go: never while the arguments or a
    deferral are still held, and never again after that. -/
theorem activation_completes_once (deferrals k : Nat) :
    releases k (deferrals + 1, 0) = (deferrals + 1 - k, if deferrals < k then 1 else 0) := by
  induction k generalizing deferrals with
  | zero => simp [releases]
  | succ k ih =>
    cases deferrals with
    | zero => simp [releases, release, releases_none_left]
    | succ n =>
      simp only [releases, release, ih n]
      refine Prod.ext (by simp) ?_
      simp only [Nat.succ_lt_succ_iff]

inductive Importance | min | low | default | high deriving DecidableEq, Repr

/-- `NotificationManager.IMPORTANCE_*` of an importance, in the order of its declaration. -/
def Importance.level : Importance → Nat
  | .min => 1
  | .low => 2
  | .default => 3
  | .high => 4

/-- Whether a channel of the importance makes a sound. -/
def Importance.sounds : Importance → Bool
  | .default | .high => true
  | _ => false

/-- `app_notification_channel.rs` (L5-L14): the importances of a channel keep their order as the
    numbers of Android, no two of them are the same number, all are among its four levels, and a
    channel makes a sound exactly from the default importance on. -/
theorem channel_importance_ordered (a b : Importance) :
    Importance.min.level < Importance.low.level ∧
    Importance.low.level < Importance.default.level ∧
    Importance.default.level < Importance.high.level ∧ (a.level = b.level ↔ a = b) ∧
    1 ≤ a.level ∧ a.level ≤ 4 ∧ (a.sounds = true ↔ Importance.default.level ≤ a.level) := by
  cases a <;> cases b <;> decide

end FerroLean.Src.FerroUIWindowingContracts.AppNotifications
