/-!
  # src/iOS/FerroUI.iOS :: `webauthn_json.rs` (#1821)

  The WebAuthn JSON of the passkeys of iOS: base64url (`base64url_encode` without padding,
  `base64url_decode` with or without it, standard base64 accepted too), the defaults of the options
  AuthenticationServices takes, `attachment_name`, and `credential_error`, which reads an
  `NSError` of `ASAuthorizationErrorDomain`. Bytes and characters are modelled by their codes.
-/

namespace FerroLean.Src.IOS.FerroUI.IOS.WebAuthnJsonP17

/-- `ALPHABET` of `base64url_encode`. -/
def alphabet : List Nat :=
  "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".toList.map Char.toNat

/-- The symbol of a 6-bit value. -/
def sym (i : Nat) : Nat := alphabet.getD i 0

/-- `value` of `base64url_decode`: the 6 bits of a symbol of base64url or of standard base64. -/
def value (b : Nat) : Option Nat :=
  if 65 ≤ b ∧ b ≤ 90 then some (b - 65)
  else if 97 ≤ b ∧ b ≤ 122 then some (b - 97 + 26)
  else if 48 ≤ b ∧ b ≤ 57 then some (b - 48 + 52)
  else if b = 45 ∨ b = 43 then some 62
  else if b = 95 ∨ b = 47 then some 63
  else none

/-- `base64url_encode`: each chunk of 3 bytes becomes 4 symbols, a last chunk of 1 or 2 bytes 2 or
    3 symbols, and there is no padding. -/
def encode : List Nat → List Nat
  | a :: b :: c :: rest =>
    let bits := a * 65536 + b * 256 + c
    [sym (bits / 262144 % 64), sym (bits / 4096 % 64), sym (bits / 64 % 64), sym (bits % 64)] ++
      encode rest
  | [a, b] =>
    let bits := a * 65536 + b * 256
    [sym (bits / 262144 % 64), sym (bits / 4096 % 64), sym (bits / 64 % 64)]
  | [a] =>
    let bits := a * 65536
    [sym (bits / 262144 % 64), sym (bits / 4096 % 64)]
  | [] => []

/-- The bytes of the 6-bit values of one chunk (`bits.to_be_bytes()[1..chunk.len()]`). -/
def decodeChunk : List Nat → List Nat
  | [a, b, c, d] =>
    let bits := a * 262144 + b * 4096 + c * 64 + d
    [bits / 65536 % 256, bits / 256 % 256, bits % 256]
  | [a, b, c] =>
    let bits := a * 262144 + b * 4096 + c * 64
    [bits / 65536 % 256, bits / 256 % 256]
  | [a, b] => [(a * 262144 + b * 4096) / 65536 % 256]
  | _ => []

def decodeValues : List Nat → List Nat
  | a :: b :: c :: d :: rest => decodeChunk [a, b, c, d] ++ decodeValues rest
  | rest => decodeChunk rest

/-- `base64url_decode`: the padding `=` is dropped, one symbol alone in a last chunk cannot hold
    a byte, and a symbol of neither alphabet fails the whole text. -/
def decode (text : List Nat) : Option (List Nat) :=
  let t := (text.reverse.dropWhile (· == 61)).reverse
  if t.length % 4 = 1 then none else (t.mapM value).map decodeValues

def ascii (s : String) : List Nat := s.toList.map Char.toNat

/-- `webauthn_json.rs` (L215-L253): the alphabet has 64 distinct symbols and `value` inverts it;
    `+` and `/` of standard base64 read as `-` and `_`, and the padding is no symbol. -/
theorem ios_base64url_alphabet_value_inverse :
    alphabet.length = 64 ∧ alphabet.Nodup ∧
    (∀ i : Fin 64, value (sym i.val) = some i.val) ∧
    value 43 = value 45 ∧ value 47 = value 95 ∧ value 61 = none := by
  decide

/-- `webauthn_json.rs` (L215-L253): `n` bytes encode to `ceil(4n/3)` symbols without padding, a
    length the decoder always takes (never 1 more than a multiple of 4); decoding inverts encoding
    (here for the 16 bytes 0..15, a challenge, and a user handle), with or without padding, and a
    text with a symbol of neither alphabet or a lone last symbol is refused. -/
theorem ios_base64url_roundtrip_and_lengths (bytes : List Nat) :
    (encode bytes).length = (4 * bytes.length + 2) / 3 ∧
    (4 * bytes.length + 2) / 3 % 4 ≠ 1 ∧
    decode (encode (List.range 16)) = some (List.range 16) ∧
    encode (ascii "user") = ascii "dXNlcg" ∧
    decode (ascii "dXNlcg==") = some (ascii "user") ∧
    decode (ascii "dXN!cg") = none ∧
    decode (ascii "dXNlc") = none := by
  refine ⟨?_, by omega, by decide, by decide, by decide, by decide, by decide⟩
  induction bytes using encode.induct <;> simp [encode] <;> omega

/-- `attachment_name`: `ASAuthorizationPublicKeyCredentialAttachment` 0 is "platform", 1
    "cross-platform"; another value or none is no member. -/
def attachmentName : Option Int → Option String
  | some 0 => some "platform"
  | some 1 => some "cross-platform"
  | _ => none

/-- The defaults of the options: `userVerification` "preferred" and `attestation` "none". -/
def userVerificationOf (member : Option String) : String := member.getD "preferred"
def attestationOf (member : Option String) : String := member.getD "none"

/-- `webauthn_json.rs` (L297-L351): an absent `userVerification` is "preferred" and an absent
    `attestation` "none", as WebAuthn says, and a given one is kept; the attachment of a result is
    named only for the two values AuthenticationServices defines. -/
theorem ios_webauthn_defaults_and_attachment (v : String) (n : Int) (h : n ≠ 0 ∧ n ≠ 1) :
    userVerificationOf none = "preferred" ∧ attestationOf none = "none" ∧
    userVerificationOf (some v) = v ∧
    attachmentName (some 0) = some "platform" ∧
    attachmentName (some 1) = some "cross-platform" ∧
    attachmentName (some n) = none ∧ attachmentName none = none := by
  refine ⟨rfl, rfl, rfl, rfl, rfl, ?_, rfl⟩
  unfold attachmentName
  split
  · rename_i heq; cases heq; exact absurd rfl h.1
  · rename_i heq; cases heq; exact absurd rfl h.2
  · rfl

/-- The kinds of `CredentialError`. -/
inductive CredentialError
  | notSupported | cancelled | noCredentials | alreadyRegistered | invalidOptions | platform
  deriving DecidableEq, Repr

/-- `AUTHORIZATION_ERROR_DOMAIN`. -/
def authorizationErrorDomain : String := "com.apple.AuthenticationServices.AuthorizationError"

/-- `credential_error`: the error of a failed request from the domain and code of its `NSError`. -/
def credentialError (domain : String) (code : Int) : CredentialError :=
  if domain ≠ authorizationErrorDomain then .platform
  else if code = 1001 then .cancelled
  else if code = 1003 then .noCredentials
  else if code = 1006 then .alreadyRegistered
  else .platform

/-- `webauthn_json.rs` (L398-L416): a cancel (1001) is `Cancelled`, a request nothing could answer
    (1003) `NoCredentials`, a matched excluded credential (1006) `AlreadyRegistered`; any other
    code, and any code of another domain, is a failure of the platform. -/
theorem ios_authorization_errors_map (domain : String) (code : Int)
    (h : domain ≠ authorizationErrorDomain) :
    credentialError authorizationErrorDomain 1001 = .cancelled ∧
    credentialError authorizationErrorDomain 1003 = .noCredentials ∧
    credentialError authorizationErrorDomain 1006 = .alreadyRegistered ∧
    credentialError authorizationErrorDomain 1004 = .platform ∧
    credentialError domain code = .platform := by
  refine ⟨by decide, by decide, by decide, by decide, ?_⟩
  simp [credentialError, h]

end FerroLean.Src.IOS.FerroUI.IOS.WebAuthnJsonP17
