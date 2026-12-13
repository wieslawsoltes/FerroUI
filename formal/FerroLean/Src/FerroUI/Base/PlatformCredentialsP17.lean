/-!
  # src/FerroUI.Base :: `platform/i_credential_impl.rs` (#1821)

  The core of the passkeys: the WebAuthn JSON of the options the core builds (`json_string`, the
  creation and request options of `new`), the checks before the platform parses the options
  (`validate`), the checks of what a platform returns (`PasskeyRegistration::validate`,
  `PasskeyAssertion::validate`, `is_base64url`), and the defaults of `ICredentialImpl`.
  Characters are modelled by their code points.
-/

namespace FerroLean.Src.FerroUI.Base.PlatformCredentialsP17

/-- A lowercase hexadecimal digit (`{:04x}`). -/
def hexDigit (n : Nat) : Nat := if n < 10 then 48 + n else 87 + n

theorem hexDigit_ge (n : Nat) : 48 ≤ hexDigit n := by
  unfold hexDigit
  split <;> omega

/-- `json_string` for one character: the escapes of `"`, `\`, `\n`, `\r`, `\t`, `\u00XX` for the
    other control characters, the character itself otherwise. -/
def escapeChar (c : Nat) : List Nat :=
  if c = 34 then [92, 34]
  else if c = 92 then [92, 92]
  else if c = 10 then [92, 110]
  else if c = 13 then [92, 114]
  else if c = 9 then [92, 116]
  else if c < 32 then [92, 117, 48, 48, hexDigit (c / 16), hexDigit (c % 16)]
  else [c]

/-- `json_string`: the escaped characters between quotes. -/
def jsonString (text : List Nat) : List Nat := 34 :: (text.flatMap escapeChar) ++ [34]

/-- `i_credential_impl.rs` (L18-L34): an escaped character never holds a control character, a
    quote comes out only escaped (`\"`), and any other printable character stays itself; so a
    string written by `json_string` cannot end the JSON string early. -/
theorem json_string_escapes_controls_and_quotes (c : Nat) :
    (∀ d ∈ escapeChar c, 32 ≤ d) ∧
    (34 ∈ escapeChar c → escapeChar c = [92, 34]) ∧
    (32 ≤ c → c ≠ 34 → c ≠ 92 → escapeChar c = [c]) ∧
    jsonString [97, 34, 98, 92, 99, 10, 1] =
      [34, 97, 92, 34, 98, 92, 92, 99, 92, 110, 92, 117, 48, 48, 48, 49, 34] := by
  refine ⟨?_, ?_, ?_, by decide⟩
  · intro d hd
    unfold escapeChar at hd
    repeat' split at hd
    all_goals simp [hexDigit] at hd
    all_goals (try split at hd) <;> (try split at hd) <;> omega
  · intro h
    by_cases h34 : c = 34
    · simp [escapeChar, h34]
    · exfalso
      unfold escapeChar at h
      rw [if_neg h34] at h
      have a := hexDigit_ge (c / 16)
      have b := hexDigit_ge (c % 16)
      repeat' split at h
      all_goals simp at h
      all_goals omega
  · intro h1 h2 h3
    have h4 : c ≠ 10 := by omega
    have h5 : c ≠ 13 := by omega
    have h6 : c ≠ 9 := by omega
    have h7 : ¬ c < 32 := by omega
    simp [escapeChar, h2, h3, h4, h5, h6, h7]

/-- A byte of base64url: a letter, a digit, `-` or `_`. -/
def isB64Char (b : Nat) : Bool :=
  (65 ≤ b && b ≤ 90) || (97 ≤ b && b ≤ 122) || (48 ≤ b && b ≤ 57) || b == 45 || b == 95

/-- `is_base64url`: not empty, and base64url bytes only. -/
def isBase64Url (text : List Nat) : Bool := !text.isEmpty && text.all isB64Char

/-- `i_credential_impl.rs` (L37-L39): base64url without padding is a nonempty text of letters,
    digits, `-` and `_`; `+`, `/` and the padding `=` of standard base64 are refused. -/
theorem is_base64url_alphabet_only (text : List Nat) :
    (isBase64Url text = true ↔ text ≠ [] ∧ ∀ b ∈ text, isB64Char b = true) ∧
    isBase64Url [97, 98, 99, 45, 95, 49] = true ∧
    isBase64Url [97, 43, 98, 47] = false ∧
    isBase64Url [61] = false ∧ isBase64Url [] = false := by
  refine ⟨?_, by decide, by decide, by decide, by decide⟩
  cases text with
  | nil => simp [isBase64Url]
  | cons b rest => simp [isBase64Url, List.all_eq_true]

/-- `CredentialError`, the kinds of a failed passkey operation. -/
inductive CredentialError
  | notSupported
  | cancelled
  | noCredentials
  | alreadyRegistered
  | invalidOptions
  | platform
  deriving DecidableEq, Repr

/-- `PasskeyCreationOptions::validate` over what it finds: a JSON object, then the members
    `"rp"`, `"user"` and `"challenge"` in that order. -/
def validateCreation (isObject hasRp hasUser hasChallenge : Bool) : Option CredentialError :=
  if !isObject then some .invalidOptions
  else if !hasRp then some .invalidOptions
  else if !hasUser then some .invalidOptions
  else if !hasChallenge then some .invalidOptions
  else none

/-- `PasskeyRequestOptions::validate`: a JSON object with a `"challenge"`. -/
def validateRequest (isObject hasChallenge : Bool) : Option CredentialError :=
  if !isObject || !hasChallenge then some .invalidOptions else none

/-- The members `PasskeyCreationOptions::new` writes, in order. -/
def builtCreationMembers : List String :=
  ["rp", "user", "challenge", "pubKeyCredParams", "timeout", "excludeCredentials",
   "authenticatorSelection", "attestation"]

/-- The COSE algorithms and the timeout `new` asks for: ES256, then RS256, 60 seconds. -/
def builtAlgorithms : List Int := [-7, -257]
def builtTimeoutMs : Nat := 60000

/-- `i_credential_impl.rs` (L72-L114, L134-L158): the options pass the core's check exactly when
    they are an object with every required member, and fail closed as invalid options otherwise;
    the options `new` writes have the required members, ES256 before RS256 and a 60 s timeout. -/
theorem passkey_options_validate_fail_closed (o r u c : Bool) :
    (validateCreation o r u c = none ↔ (o = true ∧ r = true ∧ u = true ∧ c = true)) ∧
    (validateCreation o r u c ≠ none → validateCreation o r u c = some .invalidOptions) ∧
    (validateRequest o c = none ↔ (o = true ∧ c = true)) ∧
    (["rp", "user", "challenge"].all (fun m => builtCreationMembers.contains m)) = true ∧
    builtAlgorithms = [-7, -257] ∧ builtTimeoutMs = 60000 := by
  refine ⟨?_, ?_, ?_, by decide, rfl, rfl⟩ <;>
    cases o <;> cases r <;> cases u <;> cases c <;> decide

/-- `PasskeyRegistration::validate`: a base64url credential id and a JSON object. -/
def registrationValid (idB64 responseObject : Bool) : Bool := idB64 && responseObject

/-- `PasskeyAssertion::validate`: also a user handle that is absent or base64url. -/
def assertionValid (idB64 : Bool) (handle : Option Bool) (responseObject : Bool) : Bool :=
  idB64 && (handle.getD true) && responseObject

/-- The failure of a malformed result: the platform failed. -/
def resultCheck (valid : Bool) : Option CredentialError := if valid then none else some .platform

/-- `i_credential_impl.rs` (L184-L203): what a platform returns is accepted only with a base64url
    id, a JSON object and (for an assertion) a user handle that is absent or base64url; anything
    else is a failure of the platform, never a success. -/
theorem passkey_results_checked_for_shape (i h r : Bool) (handle : Option Bool) :
    (registrationValid i r = true ↔ (i = true ∧ r = true)) ∧
    (assertionValid i handle r = true ↔ (i = true ∧ handle ≠ some false ∧ r = true)) ∧
    assertionValid true none true = true ∧
    resultCheck (assertionValid i (some false) r) = some .platform ∧
    resultCheck (registrationValid false h) = some .platform := by
  refine ⟨?_, ?_, rfl, ?_, ?_⟩
  · cases i <;> cases r <;> decide
  · cases i <;> cases r <;> cases handle with
    | none => decide
    | some b => cases b <;> decide
  · cases i <;> cases r <;> rfl
  · cases h <;> rfl

/-- The defaults of `ICredentialImpl`: supported, no conditional mediation, and a conditional
    sign-in that is not supported. -/
def defaultIsSupported : Bool := true
def defaultConditionalMediation : Bool := false
def defaultConditional : Except CredentialError Unit := .error .notSupported

/-- `i_credential_impl.rs` (L240-L274): an implementation that overrides nothing is supported for
    modal passkeys only: conditional mediation is unavailable and a conditional sign-in fails
    with `NotSupported`. -/
theorem credential_impl_defaults_modal_only :
    defaultIsSupported = true ∧ defaultConditionalMediation = false ∧
    defaultConditional = .error .notSupported := ⟨rfl, rfl, rfl⟩

end FerroLean.Src.FerroUI.Base.PlatformCredentialsP17
