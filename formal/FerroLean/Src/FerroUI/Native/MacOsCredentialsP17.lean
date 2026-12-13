/-!
  # src/FerroUI.Native :: `mac_os_credentials.rs` (#1821)

  The `ICredentialImpl` of a macOS top level over `IFrnPasskeys` of the native library: the
  `FrnPasskeyError` the native side reports as `CredentialError`, the completion that takes the
  first outcome only, the outcome of `Completed` (it needs the credential id and the response),
  and the request that is cancelled when its future is dropped before it ended.
-/

namespace FerroLean.Src.FerroUI.Native.MacOsCredentialsP17

/-- `FrnPasskeyError` of `frn.idl`, by value. -/
def errNotSupported : Nat := 0
def errCancelled : Nat := 1
def errNoCredentials : Nat := 2
def errAlreadyRegistered : Nat := 3
def errInvalidOptions : Nat := 4
def errPlatform : Nat := 5

inductive CredentialError
  | notSupported | cancelled | noCredentials | alreadyRegistered | invalidOptions | platform
  deriving DecidableEq, Repr

/-- `credential_error`: a value of `FrnPasskeyError` as `CredentialError`; a value the enum does
    not name is a failure of the platform. -/
def credentialError (error : Nat) : CredentialError :=
  if error = 0 then .notSupported
  else if error = 1 then .cancelled
  else if error = 2 then .noCredentials
  else if error = 3 then .alreadyRegistered
  else if error = 4 then .invalidOptions
  else .platform

/-- `mac_os_credentials.rs` (L26-L35): each of the six native errors maps to the error of the same
    name, the six map to six distinct errors, and any other value is a failure of the platform. -/
theorem mac_native_errors_map_one_to_one (e : Nat) (h : 5 < e) :
    credentialError errNotSupported = .notSupported ∧
    credentialError errCancelled = .cancelled ∧
    credentialError errNoCredentials = .noCredentials ∧
    credentialError errAlreadyRegistered = .alreadyRegistered ∧
    credentialError errInvalidOptions = .invalidOptions ∧
    credentialError errPlatform = .platform ∧
    ((List.range 6).map credentialError).Nodup ∧
    credentialError e = .platform := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, rfl, by decide, ?_⟩
  unfold credentialError
  repeat' (rw [if_neg (by omega)])

/-- An outcome of a request: a credential, or the value of a native error. -/
inductive Outcome
  | credential (id : Nat)
  | error (e : Nat)
  deriving DecidableEq, Repr

/-- `PasskeyEvents::finish`: the completion keeps the first outcome; later ones are dropped. -/
def finish (completion : Option Outcome) (outcome : Outcome) : Option Outcome :=
  match completion with
  | some first => some first
  | none => some outcome

/-- `completed`: a credential only with both the credential id and the response JSON; otherwise a
    failure of the platform (the value 5). -/
def completed (credentialId responseJson : Option Nat) : Outcome :=
  match credentialId, responseJson with
  | some id, some _ => .credential id
  | _, _ => .error errPlatform

/-- `Drop for PendingRequest`: the native request is cancelled only while it runs (the poll that
    takes the outcome forgets the request). -/
def cancelsOnDrop (outcomeTaken : Bool) : Bool := !outcomeTaken

/-- `mac_os_credentials.rs` (L54-L120): the completion takes the first outcome and keeps it
    whatever the native side reports later; `Completed` without a credential id or a response is a
    failure of the platform; dropping the future cancels the request only before its outcome. -/
theorem mac_completion_first_outcome_wins (outcomes : List Outcome) (o : Outcome) (j : Nat) :
    outcomes.foldl finish (some o) = some o ∧
    (o :: outcomes).foldl finish none = some o ∧
    completed (some j) none = .error errPlatform ∧
    completed none (some j) = .error errPlatform ∧
    completed (some j) (some 0) = .credential j ∧
    cancelsOnDrop true = false ∧ cancelsOnDrop false = true := by
  have keep : ∀ l : List Outcome, l.foldl finish (some o) = some o := by
    intro l
    induction l with
    | nil => rfl
    | cons x xs ih => simp only [List.foldl_cons, finish]; exact ih
  refine ⟨keep outcomes, ?_, rfl, rfl, rfl, rfl, rfl⟩
  simp only [List.foldl_cons, finish]
  exact keep outcomes

end FerroLean.Src.FerroUI.Native.MacOsCredentialsP17
