import FerroLean.Src.FerroUI.Base.PlatformTextServicesP17

/-!
  # src/Browser/FerroUI.Browser :: the autofill of a view (#1820)

  - `browser_autofill.rs`: the `autocomplete` token of a field, the `webauthn` token of a sign-in
    field while a conditional passkey request waits, the `name` of a mirror input, its input type,
    and the numbers of the forms of the page.
  - `interop/autofill_helper.rs`: a form the page cannot make has an empty id, which is no form.
  - `webapp/modules/ferroui/autofill.ts`: the `name` of a token, what is a fill of the browser,
    and the attributes `attachInput` gives the hidden input element.
-/

namespace FerroLean.Src.Browser.FerroUI.Browser.AutofillP17

open FerroLean.Src.FerroUI.Base.PlatformTextServicesP17
open FerroLean.Src.FerroUI.Base.PlatformTextServicesP17.ContentType

/-- `autocomplete_token`: the HTML autofill token of a field. -/
def autocompleteToken (t : ContentType) (isPassword : Bool) : Option String :=
  match t with
  | .userName => some "username"
  | .password => some "current-password"
  | .newPassword => some "new-password"
  | .oneTimeCode => some "one-time-code"
  | .email => some "email"
  | .telephoneNumber => some "tel"
  | .name => some "name"
  | .givenName => some "given-name"
  | .middleName => some "additional-name"
  | .familyName => some "family-name"
  | .streetAddress => some "street-address"
  | .addressLine1 => some "address-line1"
  | .addressLine2 => some "address-line2"
  | .addressCity => some "address-level2"
  | .addressState => some "address-level1"
  | .postalCode => some "postal-code"
  | .countryName => some "country-name"
  | .pin => none
  | .normal | .alpha | .digits | .number | .url | .social | .search =>
    if isPassword then some "current-password" else none

/-- `mirror_input_type`: the `type` of the mirror input of a field. -/
def mirrorInputType (t : ContentType) (isPassword : Bool) : String :=
  if isPassword || t.isPassword then "password"
  else match t with
    | .email => "email"
    | .telephoneNumber => "tel"
    | _ => "text"

/-- `browser_autofill.rs` (L52-L116): every autofill kind (11..24) has a token, a PIN none, a
    keyboard kind the current password exactly when the field is a password box; the tokens of the
    kinds are distinct but for the shared password, and a password field is always mirrored by a
    password input, so the browser never shows its value. -/
theorem browser_autocomplete_tokens_and_password_inputs (t : ContentType) (p : Bool) :
    (11 ≤ t.code → (autocompleteToken t p).isSome = true) ∧
    autocompleteToken .pin p = none ∧
    autocompleteToken .search p = (if p then some "current-password" else none) ∧
    ((ContentType.all.filterMap (fun k => autocompleteToken k false)).eraseDups.length =
      (ContentType.all.filterMap (fun k => autocompleteToken k false)).length) ∧
    mirrorInputType t true = "password" ∧
    (t.isPassword = true → mirrorInputType t p = "password") := by
  refine ⟨?_, ?_, ?_, by decide, ?_, ?_⟩ <;> cases t <;> cases p <;> decide

/-- `webauthn_token`: the token without a trailing ` webauthn`, which a sign-in field gets back
    while a conditional request waits. -/
def suffix : List Char := " webauthn".toList

def stripSuffix (token : List Char) : List Char :=
  if suffix.isSuffixOf token then token.take (token.length - suffix.length) else token

def webauthnToken (token : List Char) (conditional : Bool) : List Char :=
  let base := stripSuffix token
  if !conditional then base
  else if base = "username".toList ∨ base = "email".toList ∨ base = "current-password".toList then
    base ++ suffix
  else base

/-- `field_name`: the field name of a token (before its first space). -/
def fieldName (token : List Char) : List Char := token.takeWhile (· != ' ')

/-- The tokens `autocomplete_token` gives. -/
def tokens : List (List Char) :=
  ["username", "current-password", "new-password", "one-time-code", "email", "tel", "name",
   "given-name", "additional-name", "family-name", "street-address", "address-line1",
   "address-line2", "address-level2", "address-level1", "postal-code", "country-name"].map
   String.toList

/-- `browser_autofill.rs` (L86-L103): only the user name, the email and the current password get
    ` webauthn`, and only while a conditional request waits; adding it twice adds it once, taking it
    off gives the token back, and the `name` of a field is its token without it. -/
theorem browser_webauthn_token_roundtrip :
    webauthnToken "username".toList true = "username webauthn".toList ∧
    webauthnToken "new-password".toList true = "new-password".toList ∧
    (∀ t ∈ tokens, webauthnToken (webauthnToken t true) true = webauthnToken t true) ∧
    (∀ t ∈ tokens, webauthnToken (webauthnToken t true) false = t) ∧
    (∀ t ∈ tokens, fieldName (webauthnToken t true) = t) := by
  decide

/-- The number of the next form of the page (`last_form.wrapping_add(1).max(1)` on a `u32`). -/
def u32Max : Nat := 4294967295

def nextForm (last : Nat) : Nat := max ((last + 1) % (u32Max + 1)) 1

/-- `browser_autofill.rs` (L252-L266): a form of the page always has a number of 1 or more that
    fits a `u32`, the next after the last, and after the largest `u32` the numbers start at 1. -/
theorem browser_page_form_numbers (last : Nat) (h : last ≤ u32Max) :
    1 ≤ nextForm last ∧ nextForm last ≤ u32Max ∧
    (last < u32Max → nextForm last = last + 1) ∧ nextForm u32Max = 1 := by
  unfold nextForm u32Max at *
  refine ⟨by omega, ?_, ?_, by decide⟩
  · have : (last + 1) % 4294967296 < 4294967296 := Nat.mod_lt _ (by decide)
    omega
  · intro hl
    rw [Nat.mod_eq_of_lt (by omega)]
    omega

/-- `create_form` of the helper answers the `id` attribute of the form, empty when it cannot make
    one; `AutofillPage::create_form` reads an empty id as no form. -/
def pageForm (id : String) : Option String := if id = "" then none else some id

/-- `interop/autofill_helper.rs` (L12-L15) with `browser_autofill.rs` (L146-L149): an empty id of
    the helper is no form, so no field is ever put into a form the page does not have; any other
    id is the form. -/
theorem autofill_helper_empty_id_is_no_form (id : String) (h : id ≠ "") :
    pageForm "" = none ∧ pageForm id = some id ∧
    pageForm "ferroui-autofill-1-1" = some "ferroui-autofill-1-1" := by
  refine ⟨rfl, ?_, by decide⟩
  simp [pageForm, h]

/-! ## `webapp/modules/ferroui/autofill.ts` -/

/-- `fieldName` of `autofill.ts`: the first word of the trimmed token. -/
def tsFieldName (token : List Char) : List Char :=
  (token.dropWhile (· == ' ')).takeWhile (· != ' ')

/-- `isAutofillInput`: a plain `input` event is a fill; an `InputEvent` is one only when it
    replaces the text of an element that shows it is autofilled. -/
def isAutofillInput (isInputEvent isReplacement isAutofilled : Bool) : Bool :=
  !isInputEvent || (isReplacement && isAutofilled)

/-- The attributes `attachInput` leaves on the hidden input element: (`autocomplete`, `name`,
    `form`); `none` is an attribute removed. -/
def attachInput (formId token : Option (List Char)) (isPasswordInput : Bool) :
    Option (List Char) × Option (List Char) × Option (List Char) :=
  match formId, token with
  | some f, some t => (some t, some (tsFieldName t), some f)
  | _, _ => (if isPasswordInput then some "new-password".toList else none, none, none)

/-- `autofill.ts` (L49-L58, L109-L125): typed text (an `InputEvent` that inserts) is never taken
    for a fill, a plain `input` event always is; an input put into a form gets the token, its
    field name and the form; taken out of the form it keeps no name and no form, and a masked one
    only the `new-password` token its mask asks for. -/
theorem autofill_ts_fill_detection_and_attributes (r a p : Bool) :
    isAutofillInput true false a = false ∧
    isAutofillInput false r a = true ∧
    isAutofillInput true true true = true ∧
    attachInput (some "f".toList) (some "username webauthn".toList) p =
      (some "username webauthn".toList, some "username".toList, some "f".toList) ∧
    attachInput none (some "email".toList) p =
      (if p then some "new-password".toList else none, none, none) ∧
    tsFieldName "  email webauthn".toList = "email".toList := by
  refine ⟨by cases a <;> rfl, by cases r <;> cases a <;> rfl, rfl, by cases p <;> decide,
    by cases p <;> rfl,
    by decide⟩

end FerroLean.Src.Browser.FerroUI.Browser.AutofillP17
