/-!
  # src/Browser/FerroUI.Browser :: passkeys in the browser (#1821)

  - `browser_credential_impl.rs`: the rejections of `navigator.credentials` as `CredentialError`,
    and `ConditionalMediation`, which keeps at most one conditional request waiting per view.
  - `interop/passkeys_helper.rs` with `webapp/modules/ferroui/passkeys.ts`: a conditional request
    is named by its number on both sides, and only the request that waits under a number is
    aborted or settled under it; the binary members of the options are base64url, padded to a
    multiple of 4 before `atob`, and an empty user handle is none.
-/

namespace FerroLean.Src.Browser.FerroUI.Browser.CredentialsP17

/-! ## `browser_credential_impl.rs` -/

inductive CredentialError
  | notSupported | cancelled | noCredentials | alreadyRegistered | invalidOptions | platform
  deriving DecidableEq, Repr

inductive Operation
  | create
  | get
  deriving DecidableEq, Repr

/-- `credential_error`: the `DOMException` name of a rejection as `CredentialError`. -/
def credentialError (name : String) (operation : Operation) : CredentialError :=
  if name = "NotAllowedError" ∨ name = "AbortError" then .cancelled
  else if name = "InvalidStateError" ∧ operation = .create then .alreadyRegistered
  else if name = "NotSupportedError" then .notSupported
  else if name = "SecurityError" ∨ name = "TypeError" ∨ name = "SyntaxError" ∨
      name = "EncodingError" ∨ name = "InvalidCharacterError" then .invalidOptions
  else .platform

/-- `browser_credential_impl.rs` (L283-L294): a refusal or an abort of the browser is a cancel, an
    `InvalidStateError` is an already registered passkey only for a creation, a browser without
    the feature is `NotSupported`, a refused option `InvalidOptions`, and any other name a failure
    of the platform. -/
theorem browser_rejections_map_to_errors (op : Operation) :
    credentialError "NotAllowedError" op = .cancelled ∧
    credentialError "AbortError" op = .cancelled ∧
    credentialError "InvalidStateError" .create = .alreadyRegistered ∧
    credentialError "InvalidStateError" .get = .platform ∧
    credentialError "NotSupportedError" op = .notSupported ∧
    credentialError "SecurityError" op = .invalidOptions ∧
    credentialError "UnknownError" op = .platform := by
  cases op <;> decide

/-- What `ConditionalMediation` tells the page. -/
inductive Event
  | abort (request : Nat)
  | waitingChanged (waiting : Bool)
  deriving DecidableEq, Repr

structure Mediation where
  last : Nat
  waiting : Option Nat
  deriving DecidableEq, Repr

def u32Max : Nat := 4294967295

/-- `begin`: the next request number (`wrapping_add(1).max(1)`); a request that waited is
    aborted, otherwise the page learns that one waits. -/
def begin (m : Mediation) : Mediation × List Event :=
  let request := max ((m.last + 1) % (u32Max + 1)) 1
  ({ last := request, waiting := some request },
   match m.waiting with
   | some previous => [.abort previous]
   | none => [.waitingChanged true])

/-- `end` (the drop of a `ConditionalRequest`): only the request that waits ends; an unsettled
    one is aborted on the page. -/
def finish (m : Mediation) (request : Nat) (settled : Bool) : Mediation × List Event :=
  if m.waiting ≠ some request then (m, [])
  else ({ m with waiting := none },
        (if settled then [] else [.abort request]) ++ [.waitingChanged false])

/-- `abort_waiting`: a creation, a modal sign-in or the disposal of the view ends the request
    that waits. -/
def abortWaiting (m : Mediation) : Mediation × List Event :=
  match m.waiting with
  | some request => finish m request false
  | none => (m, [])

/-- `browser_credential_impl.rs` (L92-L150): at most one conditional request waits (the newest),
    a new one aborts the one that waited, the page hears that one waits only when none did, a
    request that is no longer the one that waits ends nothing, a settled request is not aborted,
    and a modal request ends the waiting one; the numbers are never 0. -/
theorem browser_conditional_mediation_single_waiter (m : Mediation) (p r : Nat) (s : Bool)
    (h : r ≠ p) :
    (begin m).1.waiting = some (begin m).1.last ∧
    1 ≤ (begin m).1.last ∧
    (begin ⟨m.last, some p⟩).2 = [.abort p] ∧
    (begin ⟨m.last, none⟩).2 = [.waitingChanged true] ∧
    finish ⟨m.last, some p⟩ r s = (⟨m.last, some p⟩, []) ∧
    finish ⟨m.last, some p⟩ p true = (⟨m.last, none⟩, [.waitingChanged false]) ∧
    abortWaiting ⟨m.last, some p⟩ = (⟨m.last, none⟩, [.abort p, .waitingChanged false]) ∧
    abortWaiting ⟨m.last, none⟩ = (⟨m.last, none⟩, []) := by
  refine ⟨rfl, by simp only [begin]; exact Nat.le_max_right _ _, rfl, rfl, ?_, ?_, ?_, rfl⟩
  · simp [finish, Ne.symm h]
  · simp [finish]
  · simp [abortWaiting, finish]

/-! ## `interop/passkeys_helper.rs` and `passkeys.ts` -/

/-- The conditional requests of the page (`conditionalRequests` of `passkeys.ts`): the number of a
    request and its controller. -/
abbrev Requests := List (Nat × Nat)

def lookup (requests : Requests) (n : Nat) : Option Nat := (requests.find? (·.1 == n)).map (·.2)

/-- `getConditional(options, request)`: the controller of the request under its number. -/
def getConditional (requests : Requests) (n controller : Nat) : Requests :=
  (n, controller) :: requests.filter (·.1 != n)

/-- `settle`: the number goes only if it still names this controller. -/
def settle (requests : Requests) (n controller : Nat) : Requests :=
  if lookup requests n = some controller then requests.filter (·.1 != n) else requests

/-- `abortConditional(request)`: the controller under the number is aborted and forgotten; the
    aborted controller, if any. -/
def abortConditional (requests : Requests) (n : Nat) : Requests × Option Nat :=
  (requests.filter (·.1 != n), lookup requests n)

/-- `interop/passkeys_helper.rs` (L20-L24, L57-L59): the helper hands the same request number to
    `getConditional` and `abortConditional`, so an abort reaches the controller of that request and
    no other; an unknown number aborts nothing, and the settle of a request that a newer one under
    the same number replaced keeps the newer one. -/
theorem passkeys_helper_request_numbers (rs : Requests) (n m c d : Nat) (h : n ≠ m) :
    (abortConditional (getConditional rs n c) n).2 = some c ∧
    lookup (abortConditional (getConditional rs n c) n).1 n = none ∧
    lookup (abortConditional (getConditional [(n, c)] n d) m).1 n = some d ∧
    abortConditional [] n = ([], none) ∧
    (c ≠ d → lookup (settle (getConditional rs n d) n c) n = some d) := by
  refine ⟨by simp [abortConditional, getConditional, lookup], ?_, ?_, rfl, ?_⟩
  · simp [abortConditional, lookup, List.find?_eq_none]
  · simp [abortConditional, getConditional, lookup, Ne.symm h, h]
  · intro hcd
    simp [settle, getConditional, lookup, Ne.symm hcd]

/-- `fromBase64Url`: the padding `"===".slice((length + 3) % 4)`. -/
def padding (length : Nat) : Nat := 3 - (length + 3) % 4

/-- `resultOf`: a user handle that is not a nonempty string is none. -/
def userHandleOf (handle : Option String) : Option String :=
  match handle with
  | some h => if h = "" then none else some h
  | none => none

/-- `passkeys.ts` (L30-L58, L124-L131, L188-L222): the padding makes every base64url text a
    multiple of 4 that `atob` reads, adding at most 3 symbols and none to a text that has no need;
    an empty user handle is none, a given one kept. -/
theorem passkeys_ts_padding_and_user_handle (length : Nat) (h : String) (hh : h ≠ "") :
    (length + padding length) % 4 = 0 ∧ padding length ≤ 3 ∧
    (length % 4 = 0 → padding length = 0) ∧
    userHandleOf (some "") = none ∧ userHandleOf none = none ∧
    userHandleOf (some h) = some h := by
  refine ⟨by unfold padding; omega, by unfold padding; omega, by unfold padding; omega, rfl, rfl, ?_⟩
  simp [userHandleOf, hh]

end FerroLean.Src.Browser.FerroUI.Browser.CredentialsP17
