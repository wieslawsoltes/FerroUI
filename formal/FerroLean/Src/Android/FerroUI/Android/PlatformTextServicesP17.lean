import FerroLean.Src.FerroUI.Base.PlatformTextServicesP17

/-!
  # src/Android/FerroUI.Android :: text services of the platform (#1792, #1818, #1821)

  - `platform/android_autofill.rs`: the autofill hints and the input types of the virtual
    structure of a form, and the virtual ids of its fields.
  - `platform/android_text_menu.rs`: the items of the floating text toolbar and the item a click
    runs.
  - `platform/android_credentials.rs`: the result kinds of `CredentialHelper`, the user handle in
    the ids of an assertion, and the exception types of Credential Manager as `CredentialError`.
-/

namespace FerroLean.Src.Android.FerroUI.Android.PlatformTextServicesP17

open FerroLean.Src.FerroUI.Base.PlatformTextServicesP17
open FerroLean.Src.FerroUI.Base.PlatformTextServicesP17.ContentType

/-! ## `android_autofill.rs` -/

/-- `autofill_hint`: the `View.AUTOFILL_HINT_*` (and androidx) hint of a field. -/
def autofillHint (t : ContentType) (isPassword : Bool) : Option String :=
  match t with
  | .userName => some "username"
  | .password => some "password"
  | .newPassword => some "newPassword"
  | .oneTimeCode => some "smsOTPCode"
  | .email => some "emailAddress"
  | .telephoneNumber => some "phone"
  | .name => some "name"
  | .givenName => some "personGivenName"
  | .middleName => some "personMiddleName"
  | .familyName => some "personFamilyName"
  | .streetAddress | .addressLine1 => some "streetAddress"
  | .addressLine2 => some "extendedAddress"
  | .addressCity => some "addressLocality"
  | .addressState => some "addressRegion"
  | .postalCode => some "postalCode"
  | .countryName => some "addressCountry"
  | .pin => none
  | .normal | .alpha | .digits | .number | .url | .social | .search =>
    if isPassword then some "password" else none

/-- The `InputType` classes and variations of `android_input_method.rs`. -/
def classText : Nat := 0x1
def classNumber : Nat := 0x2
def classPhone : Nat := 0x3
def variationUri : Nat := 0x10
def variationEmail : Nat := 0x20
def variationPersonName : Nat := 0x60
def variationPostalAddress : Nat := 0x70
def variationPassword : Nat := 0x80
def numberVariationPassword : Nat := 0x10

/-- `input_type`: the input type of a field of the virtual structure. -/
def inputType (t : ContentType) (isSecret : Bool) : Nat :=
  let numeric := match t.keyboard with
    | .digits | .pin | .number => true
    | _ => false
  if isSecret then
    (if numeric then classNumber ||| numberVariationPassword else classText ||| variationPassword)
  else match t with
    | .email => classText ||| variationEmail
    | .url => classText ||| variationUri
    | .name | .givenName | .middleName | .familyName => classText ||| variationPersonName
    | .telephoneNumber => classPhone
    | .streetAddress | .addressLine1 | .addressLine2 | .addressCity | .addressState
    | .postalCode | .countryName => classText ||| variationPostalAddress
    | _ => if numeric then classNumber else classText

/-- `android_autofill.rs` (L45-L118): every autofill kind (11..24) has a hint, a PIN never has
    one, a keyboard kind has the password hint exactly when the field is a password box; a
    secret field is always of a password variation (numeric or text), and every input type has
    one of the classes text, number or phone. -/
theorem android_autofill_hints_and_input_types (t : ContentType) (p s : Bool) :
    (11 ≤ t.code → (autofillHint t p).isSome = true) ∧
    autofillHint .pin p = none ∧
    autofillHint .normal p = (if p then some "password" else none) ∧
    (inputType t true = 0x12 ∨ inputType t true = 0x81) ∧
    ((inputType t s) &&& 0xF = 1 ∨ (inputType t s) &&& 0xF = 2 ∨ (inputType t s) &&& 0xF = 3) := by
  cases t <;> cases p <;> cases s <;> decide

/-- The largest `i32`. -/
def i32Max : Nat := 2147483647

/-- `State::virtual_id`: the next virtual id, `checked_add(1).unwrap_or(1)`. -/
def nextVirtualId (last : Nat) : Nat := if last + 1 ≤ i32Max then last + 1 else 1

/-- `android_autofill.rs` (L160-L168): a new virtual id is always a positive `i32`, it follows the
    last one, and after the largest `i32` it wraps to 1 instead of overflowing. -/
theorem android_autofill_virtual_ids_positive_i32 (last : Nat) (h : last ≤ i32Max) :
    1 ≤ nextVirtualId last ∧ nextVirtualId last ≤ i32Max ∧
    (last < i32Max → nextVirtualId last = last + 1) ∧
    nextVirtualId i32Max = 1 := by
  unfold nextVirtualId i32Max at *
  refine ⟨?_, ?_, ?_, by decide⟩ <;> split <;> omega

/-! ## `android_text_menu.rs` -/

/-- The items of the toolbar: `ITEM_CUT` 1, `ITEM_COPY` 2, `ITEM_PASTE` 3, `ITEM_SELECT_ALL` 4,
    as bits `1 << item` of the commands (`CUT` 1, `COPY` 2, `PASTE` 4, `SELECT_ALL` 8). -/
def items (commands : Nat) : Nat :=
  (if commands &&& 1 = 1 then 1 <<< 1 else 0) |||
  (if commands &&& 2 = 2 then 1 <<< 2 else 0) |||
  (if commands &&& 4 = 4 then 1 <<< 3 else 0) |||
  (if commands &&& 8 = 8 then 1 <<< 4 else 0)

/-- `AndroidTextMenu::show` refuses a menu with no item and no selected text. -/
def shows (commands : Nat) (hasSelectedText : Bool) : Bool := items commands != 0 || hasSelectedText

/-- The command an item runs (`item_clicked`); another item runs nothing. -/
inductive Command
  | cut | copy | paste | selectAll
  deriving DecidableEq, Repr

def commandOf : Nat → Option Command
  | 1 => some .cut
  | 2 => some .copy
  | 3 => some .paste
  | 4 => some .selectAll
  | _ => none

/-- `android_text_menu.rs` (L27-L44, L88-L120): the toolbar shows an item exactly for Cut, Copy,
    Paste and Select All of the commands (Undo, Redo and Delete have none), a menu with neither an
    item nor selected text is refused, and each item runs its own command. -/
theorem android_text_menu_items_and_commands (c : Fin 128) (n : Nat) (h : 4 < n) :
    (items c.val = 0 ↔ c.val &&& 15 = 0) ∧
    items (c.val &&& 112) = 0 ∧
    shows 0 false = false ∧ shows 0 true = true ∧
    commandOf 1 = some .cut ∧ commandOf 2 = some .copy ∧ commandOf 3 = some .paste ∧
    commandOf 4 = some .selectAll ∧ commandOf 0 = none ∧ commandOf n = none := by
  refine ⟨?_, ?_, rfl, rfl, rfl, rfl, rfl, rfl, rfl, ?_⟩
  · revert c; decide
  · revert c; decide
  · match n, h with
    | n + 5, _ => rfl

/-! ## `android_credentials.rs` -/

/-- `MIN_SDK` and the result kinds of `CredentialHelper`. -/
def minSdk : Nat := 34
def kindRegistration : Nat := 1
def kindAssertion : Nat := 2
def kindError : Nat := 3

/-- The kinds of `CredentialError`. -/
inductive CredentialError
  | notSupported | cancelled | noCredentials | alreadyRegistered | invalidOptions | platform
  deriving DecidableEq, Repr

/-- The last segment of an exception type (`rsplit(['.', '/'])`). -/
def lastSegment (kind : String) : String :=
  String.mk (kind.toList.reverse.takeWhile (fun c => c != '.' && c != '/')).reverse

/-- `credential_error` over the name of the type. -/
def errorOfName (name : String) : CredentialError :=
  if name = "TYPE_USER_CANCELED" ∨ name = "TYPE_NOT_ALLOWED_ERROR" ∨ name = "TYPE_ABORT_ERROR" then
    .cancelled
  else if name = "TYPE_NO_CREDENTIAL" then .noCredentials
  else if name = "TYPE_INVALID_STATE_ERROR" then .alreadyRegistered
  else if name = "TYPE_SECURITY_ERROR" ∨ name = "TYPE_SYNTAX_ERROR" ∨ name = "TYPE_TYPE_ERROR" ∨
      name = "TYPE_DATA_ERROR" ∨ name = "TYPE_ENCODING_ERROR" ∨ name = "TYPE_CONSTRAINT_ERROR" ∨
      name = "TYPE_NOT_SUPPORTED_ERROR" ∨ name = "IllegalArgumentException" ∨
      name = "JSONException" then .invalidOptions
  else .platform

def credentialError (kind : String) : CredentialError := errorOfName (lastSegment kind)

/-- `android_credentials.rs` (L32-L60): the error of an exception is read from the last segment
    of its type (after `.` or `/`), so the framework and androidx types of the same kind map
    alike: a cancel or a timeout is `Cancelled`, a matched excluded passkey `AlreadyRegistered`,
    a refused option `InvalidOptions`, and anything unknown a failure of the platform. -/
theorem android_credential_errors_by_last_segment :
    credentialError "android.credentials.CreateCredentialException.TYPE_USER_CANCELED" = .cancelled ∧
    credentialError "androidx.credentials.TYPE_GET_PUBLIC_KEY_CREDENTIAL_DOM_EXCEPTION/androidx.credentials.TYPE_NOT_ALLOWED_ERROR" = .cancelled ∧
    credentialError "android.credentials.GetCredentialException.TYPE_NO_CREDENTIAL" = .noCredentials ∧
    credentialError "androidx.credentials.TYPE_CREATE_PUBLIC_KEY_CREDENTIAL_DOM_EXCEPTION/androidx.credentials.TYPE_INVALID_STATE_ERROR" = .alreadyRegistered ∧
    credentialError "java.lang.IllegalArgumentException" = .invalidOptions ∧
    credentialError "android.credentials.CreateCredentialException.TYPE_NO_CREATE_OPTIONS" = .platform ∧
    credentialError "android.credentials.GetCredentialException.TYPE_INTERRUPTED" = .platform ∧
    lastSegment "TYPE_NO_CREDENTIAL" = "TYPE_NO_CREDENTIAL" := by
  decide

/-- The ids of an assertion (`"id handle"`): the credential id and the user handle, if any. -/
def splitIds (ids : List Char) : List Char × Option (List Char) :=
  match ids.span (· != ' ') with
  | (id, []) => (id, none)
  | (id, _ :: []) => (id, none)
  | (id, _ :: handle) => (id, some handle)

/-- `assertion_from` / `registration_from` over the kind of the result: `true` is a result of the
    expected kind (with both texts), `false` an error. -/
def resultOk (expected kind : Nat) (hasFirst hasSecond : Bool) : Bool :=
  kind == expected && hasFirst && hasSecond

/-- `android_credentials.rs` (L13-L21, L63-L113): the result kinds are distinct, a result is a
    success only with the kind the request expects and both of its texts (an error kind or another
    kind is a failure), the user handle follows the first space of the ids and an empty one is
    none, and passkeys need API level 34. -/
theorem android_credential_results_and_ids (k : Nat) (f s : Bool) :
    [kindRegistration, kindAssertion, kindError].Nodup ∧
    resultOk kindRegistration kindError f s = false ∧
    resultOk kindAssertion kindRegistration f s = false ∧
    (resultOk kindAssertion k f s = true ↔ (k = 2 ∧ f = true ∧ s = true)) ∧
    splitIds "Y3JlZA dXNlcg".toList = ("Y3JlZA".toList, some "dXNlcg".toList) ∧
    splitIds "Y3JlZA ".toList = ("Y3JlZA".toList, none) ∧
    splitIds "Y3JlZA".toList = ("Y3JlZA".toList, none) ∧
    minSdk = 34 := by
  refine ⟨by decide, ?_, ?_, ?_, by decide, by decide, by decide, rfl⟩
  · simp [resultOk, kindRegistration, kindError]
  · simp [resultOk, kindRegistration, kindAssertion]
  · simp [resultOk, kindAssertion]
    constructor
    · intro h; exact ⟨h.1.1, h.1.2, h.2⟩
    · intro h; exact ⟨⟨h.1, h.2.1⟩, h.2.2⟩

end FerroLean.Src.Android.FerroUI.Android.PlatformTextServicesP17
