/-!
  # src/FerroUI.Base :: text services of the platform (#1792, #1817)

  - `input/text_input/text_input_content_type.rs`: the 25 content types with their discriminants,
    the autofill kinds (`UserName` .. `CountryName`, 11..24) and `keyboard_content_type`, which
    maps every kind to the keyboard kind (0..10) it is typed with; `is_password`.
  - `platform/i_text_menu_impl.rs`: the command set `TextMenuCommands` (one bit per command,
    `contains`, `with`) and `TextMenuKind` (`Touch` is the default).
  - `platform/i_autofill_impl.rs`: the `Debug` of an `AutofillField` never shows the value of a
    password field, and an autofill is not the password service unless it says so.
-/

namespace FerroLean.Src.FerroUI.Base.PlatformTextServicesP17

/-- `TextInputContentType`, in the order of its discriminants. -/
inductive ContentType
  | normal | alpha | digits | pin | number | email | url | name | password | social | search
  | userName | newPassword | oneTimeCode | telephoneNumber | givenName | middleName | familyName
  | streetAddress | addressLine1 | addressLine2 | addressCity | addressState | postalCode
  | countryName
  deriving DecidableEq, Repr

namespace ContentType

/-- The discriminant (`Normal = 0` .. `CountryName = 24`). -/
def code : ContentType → Nat
  | .normal => 0 | .alpha => 1 | .digits => 2 | .pin => 3 | .number => 4 | .email => 5
  | .url => 6 | .name => 7 | .password => 8 | .social => 9 | .search => 10 | .userName => 11
  | .newPassword => 12 | .oneTimeCode => 13 | .telephoneNumber => 14 | .givenName => 15
  | .middleName => 16 | .familyName => 17 | .streetAddress => 18 | .addressLine1 => 19
  | .addressLine2 => 20 | .addressCity => 21 | .addressState => 22 | .postalCode => 23
  | .countryName => 24

/-- Every content type, in the order of the discriminants. -/
def all : List ContentType :=
  [.normal, .alpha, .digits, .pin, .number, .email, .url, .name, .password, .social, .search,
   .userName, .newPassword, .oneTimeCode, .telephoneNumber, .givenName, .middleName, .familyName,
   .streetAddress, .addressLine1, .addressLine2, .addressCity, .addressState, .postalCode,
   .countryName]

/-- The member with the discriminant `n` (the `*_from` of the C ABI and of the markup). -/
def ofCode (n : Nat) : Option ContentType := all.find? (fun t => t.code == n)

/-- `keyboard_content_type`: the keyboard kind an autofill kind is typed with. -/
def keyboard : ContentType → ContentType
  | .newPassword => .password
  | .oneTimeCode | .telephoneNumber => .digits
  | .givenName | .middleName | .familyName => .name
  | .userName | .streetAddress | .addressLine1 | .addressLine2 | .addressCity | .addressState
  | .postalCode | .countryName => .normal
  | t => t

/-- `is_password`: `Password` or `NewPassword`. -/
def isPassword : ContentType → Bool
  | .password | .newPassword => true
  | _ => false

end ContentType

open ContentType

/-- `text_input_content_type.rs` (L101-L122): `keyboard_content_type` lands on a keyboard kind
    (discriminant 0..10), is idempotent, keeps every keyboard kind, and a content type is a
    password exactly when its keyboard kind is `Password`. -/
theorem content_type_keyboard_kind_idempotent_and_privacy (t : ContentType) :
    (keyboard t).code ≤ 10 ∧
    keyboard (keyboard t) = keyboard t ∧
    (t.code ≤ 10 → keyboard t = t) ∧
    (t.isPassword = true ↔ keyboard t = .password) := by
  cases t <;> decide

/-- `text_input_content_type.rs` (L11-L91): the discriminants are 0..24 without a gap, every
    member is found again from its discriminant, and no member has a larger one. -/
theorem content_type_codes_roundtrip (t : ContentType) (n : Nat) (h : 24 < n) :
    ofCode t.code = some t ∧ all.map code = List.range 25 ∧ ofCode n = none := by
  refine ⟨by cases t <;> decide, by decide, ?_⟩
  unfold ofCode
  rw [List.find?_eq_none]
  intro x _
  cases x <;> simp [code] <;> omega

/-! ## `TextMenuCommands` and `TextMenuKind` (`platform/i_text_menu_impl.rs`) -/

/-- The bits of `CUT`, `COPY`, `PASTE`, `SELECT_ALL`, `UNDO`, `REDO` and `DELETE`. -/
def commandBits : List Nat := [1, 2, 4, 8, 16, 32, 64]

/-- `TextMenuCommands::contains`: every command of `other` is in the set. -/
def contains (set other : Nat) : Bool := (set &&& other) == other

/-- `TextMenuCommands::with`: the set with `other` added when `condition` holds. -/
def withIf (set other : Nat) (condition : Bool) : Nat := if condition then set ||| other else set

/-- `TextMenuCommands::is_empty`. -/
def isEmpty (set : Nat) : Bool := set == 0

/-- `i_text_menu_impl.rs` (L29-L52): the seven commands are distinct single bits; for every set of
    them, adding a command makes the set contain it, adding nothing keeps the set, the empty set
    contains nothing but itself, and a set with a command is not empty. -/
theorem text_menu_commands_single_bits_and_with (s : Fin 128) (c : Fin 7) :
    commandBits.Nodup ∧
    (∀ i : Fin 7, ∀ j : Fin 7, i ≠ j → (commandBits[i]! &&& commandBits[j]!) = 0) ∧
    contains (withIf s.val commandBits[c]! true) commandBits[c]! = true ∧
    withIf s.val commandBits[c]! false = s.val ∧
    contains 0 commandBits[c]! = false ∧
    isEmpty (withIf s.val commandBits[c]! true) = false := by
  refine ⟨by decide, by decide, ?_, ?_, ?_, ?_⟩ <;> revert s c <;> decide

/-- `TextMenuKind`: `Touch` (the default) and `Context`, with the values the C ABI gives them. -/
inductive TextMenuKind
  | touch
  | context
  deriving DecidableEq, Repr

def TextMenuKind.code : TextMenuKind → Nat
  | .touch => 0
  | .context => 1

def TextMenuKind.ofCode : Nat → Option TextMenuKind
  | 0 => some .touch
  | 1 => some .context
  | _ => none

/-- `#[default] Touch` of `TextMenuKind`. -/
def TextMenuKind.default : TextMenuKind := .touch

/-- `i_text_menu_impl.rs` (L61-L71): the kind of a text menu is `Touch` by default, the two kinds
    have distinct values, and each is found again from its value; any other value is none. -/
theorem text_menu_kind_default_touch_and_codes (k : TextMenuKind) (n : Nat) (h : 1 < n) :
    TextMenuKind.default = .touch ∧ TextMenuKind.default.code = 0 ∧
    TextMenuKind.ofCode k.code = some k ∧ TextMenuKind.ofCode n = none ∧
    TextMenuKind.touch.code ≠ TextMenuKind.context.code := by
  refine ⟨rfl, rfl, by cases k <;> rfl, ?_, by decide⟩
  match n, h with
  | n + 2, _ => rfl

/-! ## The value of an autofill field (`platform/i_autofill_impl.rs`) -/

/-- The value the `Debug` of an `AutofillField` shows: `<password>` for the value of a password
    field, the value itself otherwise. -/
def debugValue (isPassword : Bool) (value : Option String) : Option String :=
  match value with
  | some _ => if isPassword then some "<password>" else value
  | none => none

/-- `IAutofillImpl::is_password_service` of an implementation that does not override it. -/
def defaultIsPasswordService : Bool := false

/-- `i_autofill_impl.rs` (L35-L50, L96-L98): the `Debug` of a password field never shows its
    value (whatever it is), shows the value of any other field, and an autofill is not the
    password service of the platform unless it says so. -/
theorem autofill_field_debug_redacts_passwords (v : String) (value : Option String) :
    debugValue true (some v) = some "<password>" ∧
    debugValue false value = value ∧
    debugValue true none = none ∧
    defaultIsPasswordService = false := by
  refine ⟨rfl, ?_, rfl, rfl⟩
  cases value <;> rfl

end FerroLean.Src.FerroUI.Base.PlatformTextServicesP17
