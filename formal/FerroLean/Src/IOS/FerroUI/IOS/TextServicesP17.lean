/-!
  # src/iOS/FerroUI.iOS :: `ios_autofill.rs`, `ios_text_menu.rs`, `ios_credentials.rs`

  - The password AutoFill of iOS (#1819): the implementation follows the focused field of a form
    and ends the editing of the keyboard when that form is committed.
  - The edit menu of iOS (#1792): the standard edit actions of UIKit and what a responder answers
    and runs while a menu is open.
  - Passkeys through AuthenticationServices (#1821): one outcome per request, a request that ends
    without one is cancelled, and the credential lists are set only when they name credentials.
-/

namespace FerroLean.Src.IOS.FerroUI.IOS.TextServicesP17

/-! ## `ios_autofill.rs` -/

/-- The state of `IosAutofill`: the session of the focused field, if a field of a form has it. -/
abbrev Focus := Option Nat

/-- `focus_changed`: the session of the focused field, or none when the focus left its fields. -/
def focusChanged (session : Nat) (hasField : Bool) : Focus := if hasField then some session else none

/-- `commit`: the new focus and whether the editing of the keyboard ends. -/
def commit (focus : Focus) (session : Nat) : Focus × Bool :=
  if focus = some session then (none, true) else (focus, false)

/-- `cancel`: the new focus; a cancel never ends the editing. -/
def cancel (focus : Focus) (session : Nat) : Focus :=
  if focus = some session then none else focus

/-- `is_password_service`: the values go nowhere but to the keyboard of iOS. -/
def isPasswordService : Bool := true

/-- `ios_autofill.rs` (L43-L77): the editing ends only for the commit of the form whose field has
    the focus, and once: a second commit, the commit of another form, or a cancel ends nothing and
    keeps the focus of another form; a focus outside the fields leaves no session. -/
theorem ios_autofill_commit_ends_focused_editing_once (focus : Focus) (s t : Nat) (h : s ≠ t) :
    commit (focusChanged s true) s = (none, true) ∧
    (commit (commit (focusChanged s true) s).1 s).2 = false ∧
    commit (focusChanged s true) t = (some s, false) ∧
    cancel (focusChanged s true) t = some s ∧
    cancel (focusChanged s true) s = none ∧
    focusChanged s false = none ∧
    ((commit focus s).2 = true ↔ focus = some s) ∧
    isPasswordService = true := by
  refine ⟨by simp [commit, focusChanged], by simp [commit, focusChanged], ?_, ?_, ?_, rfl, ?_, rfl⟩
  · simp [commit, focusChanged, h]
  · simp [cancel, focusChanged, h]
  · simp [cancel, focusChanged]
  · unfold commit; split <;> simp_all

/-! ## `ios_text_menu.rs` -/

/-- The actions a responder is asked about: the standard edit actions of UIKit and any other. -/
inductive Action
  | cut | copy | paste | selectAll | delete | other
  deriving DecidableEq, Repr

/-- `command_of`: the bit of `TextMenuCommands` of a standard edit action. -/
def commandOf : Action → Option Nat
  | .cut => some 1
  | .copy => some 2
  | .paste => some 4
  | .selectAll => some 8
  | .delete => some 64
  | .other => none

def contains (set bit : Nat) : Bool := (set &&& bit) == bit

/-- `can_perform`: `none` for an action that is not a standard edit action, otherwise whether the
    open menu (`CURRENT`, its commands) offers it; `none` when no menu is open. -/
def canPerform (current : Option Nat) (action : Action) : Option Bool :=
  match commandOf action with
  | none => none
  | some bit => current.map (fun commands => contains commands bit)

/-- `responder_can_perform`: the answer of the open menu, else that of the superclass. -/
def responderCanPerform (current : Option Nat) (action : Action) (superclass : Bool) : Bool :=
  (canPerform current action).getD superclass

/-- `perform`: whether the action runs on the control of the open menu. -/
def perform (current : Option Nat) (action : Action) : Bool :=
  match commandOf action, current with
  | some bit, some commands => contains commands bit
  | _, _ => false

/-- `show`: a menu with no command and no selected text is refused. -/
def shows (commands : Nat) (hasSelectedText : Bool) : Bool := commands != 0 || hasSelectedText

/-- `ios_text_menu.rs` (L32-L72, L167-L233): while a menu is open a responder answers a standard
    edit action by the commands of that menu and runs exactly the actions it offers; without a
    menu, and for any other action, the superclass answers and nothing runs; a menu with nothing
    to show is refused. -/
theorem ios_text_menu_responder_answers (commands : Nat) (a : Action) (sup : Bool) :
    responderCanPerform none a sup = sup ∧
    responderCanPerform (some commands) .other sup = sup ∧
    perform none a = false ∧ perform (some commands) .other = false ∧
    perform (some commands) a = responderCanPerform (some commands) a false ∧
    responderCanPerform (some 2) .copy false = true ∧
    responderCanPerform (some 2) .paste true = false ∧
    shows 0 false = false ∧ shows 0 true = true := by
  refine ⟨?_, rfl, ?_, rfl, ?_, rfl, rfl, rfl, rfl⟩ <;> cases a <;> rfl

/-! ## `ios_credentials.rs` -/

/-- The outcome a request delivers (`completion`): taken once by the first `finish`. -/
structure Delegate where
  completion : Bool
  delivered : List Nat
  deriving DecidableEq, Repr

/-- `PasskeyDelegate::finish`: the first outcome is sent; later ones find no completion. -/
def finish (d : Delegate) (outcome : Nat) : Delegate :=
  if d.completion then { completion := false, delivered := d.delivered ++ [outcome] } else d

/-- `PasskeyDelegate::cancel`: the completion is dropped without an outcome. -/
def cancelDelegate (d : Delegate) : Delegate := { d with completion := false }

/-- The future of `perform`: a completion dropped without an outcome is a cancel (0 stands for
    `Cancelled`). -/
def awaited (received : Option Nat) : Nat := received.getD 0

/-- `registration_request` / `assertion_request`: a credential list is set only when it names
    credentials (and, for the excluded ones, when the system has the property). -/
def setsList (supported : Bool) (count : Nat) : Bool := supported && count != 0

/-- `ios_credentials.rs` (L120-L187, L263-L283): a request delivers at most one outcome (the
    first), a cancelled request delivers none and its future resolves as cancelled, and an empty
    allow or exclude list is not set (any passkey of the relying party may answer). -/
theorem ios_passkey_request_single_outcome (outcomes : List Nat) (o : Nat) (count : Nat) :
    (outcomes.foldl finish ⟨true, []⟩).delivered.length ≤ 1 ∧
    (finish (finish ⟨true, []⟩ o) 7).delivered = [o] ∧
    (outcomes.foldl finish (cancelDelegate ⟨true, []⟩)).delivered = [] ∧
    awaited none = 0 ∧ awaited (some o) = o ∧
    setsList true 0 = false ∧ setsList false count = false ∧
    (setsList true count = true ↔ count ≠ 0) := by
  refine ⟨?_, by simp [finish], ?_, rfl, rfl, rfl, rfl, by simp [setsList]⟩
  · cases outcomes with
    | nil => simp
    | cons x rest =>
      simp only [List.foldl_cons]
      have hf : finish ⟨true, []⟩ x = ⟨false, [x]⟩ := by simp [finish]
      rw [hf]
      have : ∀ l : List Nat, (l.foldl finish ⟨false, [x]⟩) = ⟨false, [x]⟩ := by
        intro l
        induction l with
        | nil => rfl
        | cons y ys ih => simp only [List.foldl_cons]; simp [finish] at ih ⊢; exact ih
      rw [this]; simp
  · have : ∀ l : List Nat, (l.foldl finish ⟨false, []⟩) = ⟨false, []⟩ := by
      intro l
      induction l with
      | nil => rfl
      | cons y ys ih => simp only [List.foldl_cons]; simp [finish] at ih ⊢; exact ih
    simp [cancelDelegate, this]

end FerroLean.Src.IOS.FerroUI.IOS.TextServicesP17
