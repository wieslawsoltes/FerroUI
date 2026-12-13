/-!
  # native/FerroUI.Native :: `src/OSX/FrnPasskeys.mm` (#1821)

  Passkeys through AuthenticationServices in the native library: `FrnStartPasskeyRequest` checks
  the WebAuthn JSON of the options and reports a failure at once (in a fixed order), a request
  reports exactly one of `Completed` or `Failed` (none once cancelled), an `NSError` of
  `ASAuthorizationErrorDomain` becomes a `FrnPasskeyError`, `FromBase64Url` pads to a multiple of
  4, and `AttachmentName` names the two attachments.
-/

namespace FerroLean.Native.FerroUINative.OSXPasskeysP17

/-- `FrnPasskeyError` by value: NotSupported 0, Cancelled 1, NoCredentials 2, AlreadyRegistered
    3, InvalidOptions 4, Platform 5. -/
def notSupported : Nat := 0
def cancelled : Nat := 1
def noCredentials : Nat := 2
def alreadyRegistered : Nat := 3
def invalidOptions : Nat := 4
def platform : Nat := 5

/-- `authorizationController:didCompleteWithError:`: the kind of an `NSError`. -/
def kindOfError (inAuthorizationDomain : Bool) (code : Int) : Nat :=
  if !inAuthorizationDomain then platform
  else if code = 1001 then cancelled
  else if code = 1003 then noCredentials
  else if code = 1006 then alreadyRegistered
  else platform

/-- `FrnPasskeys.mm` (L206-L221): within `ASAuthorizationErrorDomain` a cancel (1001), an
    unhandled request (1003) and a matched excluded credential (1006) are their own kinds; any
    other code, and any error of another domain, is `FrnPasskeyErrorPlatform`. -/
theorem native_passkey_error_kinds (code : Int) :
    kindOfError true 1001 = cancelled ∧ kindOfError true 1003 = noCredentials ∧
    kindOfError true 1006 = alreadyRegistered ∧ kindOfError true 1 = platform ∧
    kindOfError false code = platform ∧
    [notSupported, cancelled, noCredentials, alreadyRegistered, invalidOptions, platform] =
      List.range 6 := by
  refine ⟨by decide, by decide, by decide, by decide, rfl, rfl⟩

/-- What `FrnStartPasskeyRequest` does. -/
inductive Start
  | invalidArgument
  | failed (kind : Nat)
  | started
  deriving DecidableEq, Repr

/-- The checks of `FrnStartPasskeyRequest`, in their order: the arguments, the framework, the
    options as a JSON object, the relying party, the challenge, the user (for a creation), the ids
    of the credential lists, and macOS 12. -/
def start (create argsOk loaded macOS12 isObject hasRp challengeOk userOk listOk : Bool) :
    Start :=
  if !argsOk then .invalidArgument
  else if !loaded then .failed notSupported
  else if !macOS12 then .failed notSupported
  else if !isObject then .failed invalidOptions
  else if !hasRp then .failed invalidOptions
  else if !challengeOk then .failed invalidOptions
  else if create && !userOk then .failed invalidOptions
  else if !listOk then .failed invalidOptions
  else .started

/-- `FrnPasskeys.mm` (L288-L364): a request is started only when every check passes; a system
    without passkeys fails as `NotSupported` before the options are read, and malformed options
    (not an object, no relying party, a challenge or a credential id that is not base64url, a
    creation without its user) fail as `InvalidOptions`; the user is checked for a creation only. -/
theorem native_passkey_start_fails_closed (c a l m o r ch u li : Bool) :
    (start c a l m o r ch u li = .started ↔
      (a = true ∧ l = true ∧ m = true ∧ o = true ∧ r = true ∧ ch = true ∧
        (c = false ∨ u = true) ∧ li = true)) ∧
    start c true false m o r ch u li = .failed notSupported ∧
    start c true true true false r ch u li = .failed invalidOptions ∧
    start false true true true true true true false true = .started ∧
    start true true true true true true true false true = .failed invalidOptions := by
  refine ⟨?_, by simp [start], by simp [start], rfl, rfl⟩
  cases c <;> cases a <;> cases l <;> cases m <;> cases o <;> cases r <;> cases ch <;>
    cases u <;> cases li <;> decide

/-- The delegate of a request: whether it still holds the events, and what it reported. -/
structure Delegate where
  events : Bool
  reported : List Nat
  deriving DecidableEq, Repr

/-- `completeWithCredential:` / `failWith:`: the events are taken and told, once. -/
def report (d : Delegate) (r : Nat) : Delegate :=
  { events := false, reported := if d.events then d.reported ++ [r] else d.reported }

/-- `cancel`: the events are dropped; `Failed` is not sent. -/
def cancel (d : Delegate) : Delegate := { d with events := false }

/-- `FrnPasskeys.mm` (L128-L149, L223-L229): a request reports one outcome, the first; once
    cancelled it reports none. -/
theorem native_passkey_single_report (rs : List Nat) (r : Nat) :
    (rs.foldl report (report ⟨true, []⟩ r)).reported = [r] ∧
    (rs.foldl report (cancel ⟨true, []⟩)).reported = [] := by
  have keep : ∀ (l : List Nat) (xs : List Nat), (l.foldl report ⟨false, xs⟩) = ⟨false, xs⟩ := by
    intro l xs
    induction l with
    | nil => rfl
    | cons y ys ih => simp only [List.foldl_cons, report]; simpa using ih
  constructor
  · simp only [report]; simp [keep]
  · simp only [cancel]; simp [keep]

/-- `FromBase64Url`: `=` is appended while the length is not a multiple of 4. -/
def padded (length : Nat) : Nat := length + (4 - length % 4) % 4

/-- `AttachmentName`: 0 "platform", 1 "cross-platform", otherwise none. -/
def attachmentName (value : Int) : Option String :=
  if value = 0 then some "platform" else if value = 1 then some "cross-platform" else none

/-- `FrnPasskeys.mm` (L41-L52, L71-L77): the padded text is a multiple of 4 and at most 3 longer;
    only the two attachments AuthenticationServices defines are named. -/
theorem native_base64url_padding_and_attachment (length : Nat) (v : Int) (h : v ≠ 0 ∧ v ≠ 1) :
    padded length % 4 = 0 ∧ padded length ≤ length + 3 ∧
    (length % 4 = 0 → padded length = length) ∧
    attachmentName 0 = some "platform" ∧ attachmentName 1 = some "cross-platform" ∧
    attachmentName v = none := by
  refine ⟨by unfold padded; omega, by unfold padded; omega, by unfold padded; omega, rfl, rfl, ?_⟩
  simp [attachmentName, h.1, h.2]

end FerroLean.Native.FerroUINative.OSXPasskeysP17
