/-!
  # src/FerroUI.Controls :: `text_menu.rs`, `autofill.rs`, `credential_manager.rs` (#1792, #1817, #1821)

  - `TextMenu`: when a text control shows the text menu of the platform (the choice
    `UseSystemMenu`, a `ContextFlyout` of the control's own, the feature of the top level), what
    a read-only control offers, the kind of a context request, and the first text control class
    that answers.
  - `Autofill`: which text boxes are fields, what value of a field the platform sees, how the
    sessions of matching forms end, and that a fill of the platform is not reported back to it.
  - `CredentialManager`: the calls fail closed (no service, invalid options) before the platform
    is asked, and what the platform returns is checked before it is a success.
-/

namespace FerroLean.Src.FerroUI.Controls.TextServicesP17

/-! ## `text_menu.rs` -/

/-- `TextMenu::platform_menu`: the menu of the platform is used when the choice says so, the
    control has no `ContextFlyout` of its own (set or bound locally), and its top level has one. -/
def usesPlatformMenu (useSystemMenu ownFlyout hasTopLevel hasFeature : Bool) : Bool :=
  useSystemMenu && !ownFlyout && hasTopLevel && hasFeature

/-- The bits of `TextMenuCommands` (`CUT`, `COPY`, `PASTE`, `SELECT_ALL`, `DELETE`). -/
def cut : Nat := 1
def copy : Nat := 2
def paste : Nat := 4
def selectAll : Nat := 8
def delete : Nat := 64

/-- `TextMenu::read_only_target`: Copy when there is a selection to copy, and Select All; the
    selected text only with Copy. -/
def readOnlyCommands (canCopy : Bool) : Nat := (if canCopy then copy else 0) ||| selectAll

def readOnlySelectedText (canCopy : Bool) (text : String) : Option String :=
  if canCopy then some text else none

/-- The kind of a context request: a long press (`is_holding`) is a touch request. -/
inductive Kind
  | touch
  | context
  deriving DecidableEq, Repr

def kindOf (isHolding : Bool) : Kind := if isHolding then .touch else .context

/-- `try_show_for_context_request` over the answers of the text control classes initialised on
    the thread, in their order: the first class the control belongs to decides. -/
def firstAnswer : List (Option Bool) → Bool
  | [] => false
  | some shown :: _ => shown
  | none :: rest => firstAnswer rest

/-- `text_menu.rs` (L56-L70): the menu of the platform is used only when the choice says so, the
    control has no menu of its own and the top level has the feature; a `ContextFlyout` of the
    control always wins, and `UseSystemMenu = false` keeps the framework's menus. -/
theorem text_menu_platform_menu_choice (u o t f : Bool) :
    (usesPlatformMenu u o t f = true ↔ (u = true ∧ o = false ∧ t = true ∧ f = true)) ∧
    usesPlatformMenu u true t f = false ∧
    usesPlatformMenu false o t f = false := by
  cases u <;> cases o <;> cases t <;> cases f <;> decide

/-- `text_menu.rs` (L107-L127, L149-L162): a read-only control never offers Cut, Paste or Delete,
    always offers Select All, offers Copy and its selected text together; a long press asks for a
    touch menu; the first text control class that answers decides, and none means not shown. -/
theorem text_menu_read_only_target_and_first_answer (canCopy : Bool) (text : String)
    (rest : List (Option Bool)) (b : Bool) :
    readOnlyCommands canCopy &&& (cut ||| paste ||| delete) = 0 ∧
    readOnlyCommands canCopy &&& selectAll = selectAll ∧
    (readOnlyCommands canCopy &&& copy = copy ↔ canCopy = true) ∧
    ((readOnlySelectedText canCopy text).isSome = canCopy) ∧
    kindOf true = .touch ∧ kindOf false = .context ∧
    firstAnswer [] = false ∧
    firstAnswer (none :: some b :: rest) = b ∧
    firstAnswer [none, none] = false := by
  refine ⟨?_, ?_, ?_, ?_, rfl, rfl, rfl, rfl, rfl⟩ <;> cases canCopy <;> first | decide | rfl

/-! ## `autofill.rs` -/

/-- `Autofill::is_field`: the choice says so and the text box can be typed in. -/
def isField (isEnabled isReadOnly : Bool) : Bool := isEnabled && !isReadOnly

/-- `Form::field`: a password box or a password content type is a password field, and its value
    reaches only the password service of the platform. -/
def fieldValue (hasPasswordChar contentIsPassword givesPasswords : Bool) (text : String) :
    Option String :=
  if (hasPasswordChar || contentIsPassword) && !givesPasswords then none else some text

/-- A session at the end of `Autofill::end`: whether its form matches, and whether its top level
    is still alive. -/
structure Session where
  isMatch : Bool
  alive : Bool
  deriving DecidableEq, Repr

/-- The sessions `end` takes out of the list: those that match and those of closed top levels. -/
def ended (sessions : List Session) : List Session :=
  sessions.filter (fun s => s.isMatch || !s.alive)

/-- The sessions that stay open. -/
def remaining (sessions : List Session) : List Session :=
  sessions.filter (fun s => !(s.isMatch || !s.alive))

/-- The sessions the platform hears of (a commit or a cancel): only those that match. -/
def notified (sessions : List Session) : List Session :=
  (ended sessions).filter (fun s => s.isMatch)

/-- `on_text_changed`: the platform hears of a change unless it filled the field itself
    (`FILLING`), and only for a field of an open session. -/
def reportsChange (filling inSession field : Bool) : Bool := !filling && inSession && field

/-- `autofill.rs` (L94-L96, L291-L297): a read-only or disabled text box is no field, and a
    password field gives its value to nothing but the password service of the platform. -/
theorem autofill_fields_and_password_values (e r p c g : Bool) (text : String) :
    (isField e r = true ↔ (e = true ∧ r = false)) ∧
    ((p = true ∨ c = true) → g = false → fieldValue p c g text = none) ∧
    fieldValue p c true text = some text ∧
    fieldValue false false g text = some text := by
  refine ⟨by cases e <;> cases r <;> decide, ?_, ?_, ?_⟩
  · intro h hg
    subst hg
    rcases h with h | h <;> subst h <;> simp [fieldValue]
  · simp [fieldValue]
  · simp [fieldValue]

/-- `autofill.rs` (L173-L182, L224-L243): ending sessions takes out every matching session and
    every session of a closed top level, keeps the others, tells the platform of the matching ones
    only, and loses none; a change the platform filled in itself is not reported back to it. -/
theorem autofill_end_partitions_sessions (sessions : List Session) (i f : Bool) :
    (ended sessions).length + (remaining sessions).length = sessions.length ∧
    (∀ s ∈ remaining sessions, s.isMatch = false ∧ s.alive = true) ∧
    (∀ s ∈ notified sessions, s ∈ ended sessions ∧ s.isMatch = true) ∧
    reportsChange true i f = false := by
  refine ⟨?_, ?_, ?_, by simp [reportsChange]⟩
  · induction sessions with
    | nil => rfl
    | cons s rest ih =>
      cases hm : s.isMatch <;> cases ha : s.alive <;>
        simp [ended, remaining, hm, ha] at ih ⊢ <;> omega
  · intro s hs
    simp [remaining] at hs
    cases hm : s.isMatch <;> cases ha : s.alive <;> simp_all
  · intro s hs
    simp [notified] at hs
    exact ⟨hs.1, hs.2⟩

/-! ## `credential_manager.rs` -/

/-- Why a passkey operation did not complete (`CredentialError`). -/
inductive CredentialError
  | notSupported
  | cancelled
  | noCredentials
  | alreadyRegistered
  | invalidOptions
  | platform
  deriving DecidableEq, Repr

/-- What the platform answered: a result of a valid or malformed shape, or an error. -/
inductive Answer
  | ok (wellFormed : Bool)
  | error (e : CredentialError)
  deriving DecidableEq, Repr

/-- `CredentialManager::create_passkey` / `get_passkey` / `get_passkey_conditional`: `none` is a
    success; `asked` says whether the platform was asked. -/
def call (hasImpl isSupported optionsValid : Bool) (answer : Answer) :
    Option CredentialError × Bool :=
  if !(hasImpl && isSupported) then (some .notSupported, false)
  else if !optionsValid then (some .invalidOptions, false)
  else match answer with
    | .error e => (some e, true)
    | .ok true => (none, true)
    | .ok false => (some .platform, true)

/-- `credential_manager.rs` (L26-L112): without the service of the platform every call is
    `NotSupported` and the platform is not asked; invalid options are refused before the platform
    is asked; an error of the platform passes through; a malformed result is a failure of the
    platform; only a well-formed result is a success. -/
theorem credential_manager_fails_closed (h s v : Bool) (a : Answer) (e : CredentialError) :
    ((h && s) = false → call h s v a = (some .notSupported, false)) ∧
    call true true false a = (some .invalidOptions, false) ∧
    call true true true (.error e) = (some e, true) ∧
    call true true true (.ok false) = (some .platform, true) ∧
    ((call h s v a).1 = none ↔ (h = true ∧ s = true ∧ v = true ∧ a = .ok true)) := by
  refine ⟨?_, rfl, rfl, rfl, ?_⟩
  · intro hs
    simp [call, hs]
  · cases h <;> cases s <;> cases v <;> simp [call] <;>
      cases a with
      | ok w => cases w <;> simp
      | error e => simp

end FerroLean.Src.FerroUI.Controls.TextServicesP17
