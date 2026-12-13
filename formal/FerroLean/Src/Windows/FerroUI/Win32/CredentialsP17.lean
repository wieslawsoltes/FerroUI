/-!
  # src/Windows/FerroUI.Win32 :: `win32_credentials.rs` (#1821)

  Passkeys through `webauthn.h` (Windows Hello): base64url of the binary members, the options of
  the relying party as the constants of the WebAuthn API (user verification, attestation,
  resident key, transports, timeout, the bounds of the challenge and the user id), the versions
  of the option structures, the attachment of a result, and the `HRESULT`s of the API as
  `CredentialError`. Bytes are modelled by their codes.
-/

namespace FerroLean.Src.Windows.FerroUI.Win32.CredentialsP17

/-! ## base64url -/

def alphabet : List Nat :=
  "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_".toList.map Char.toNat

def sym (i : Nat) : Nat := alphabet.getD i 0

/-- `base64url_encode`: `chunk.len() + 1` symbols of each chunk of up to 3 bytes. -/
def encode : List Nat → List Nat
  | a :: b :: c :: rest =>
    let v := a * 65536 + b * 256 + c
    [sym (v / 262144 % 64), sym (v / 4096 % 64), sym (v / 64 % 64), sym (v % 64)] ++ encode rest
  | [a, b] =>
    let v := a * 65536 + b * 256
    [sym (v / 262144 % 64), sym (v / 4096 % 64), sym (v / 64 % 64)]
  | [a] => let v := a * 65536; [sym (v / 262144 % 64), sym (v / 4096 % 64)]
  | [] => []

/-- The 6 bits of a symbol of base64url or of standard base64. -/
def value (b : Nat) : Option Nat :=
  if 65 ≤ b ∧ b ≤ 90 then some (b - 65)
  else if 97 ≤ b ∧ b ≤ 122 then some (b - 97 + 26)
  else if 48 ≤ b ∧ b ≤ 57 then some (b - 48 + 52)
  else if b = 45 ∨ b = 43 then some 62
  else if b = 95 ∨ b = 47 then some 63
  else none

/-- One step of `base64url_decode`: 6 more bits in the buffer, and a byte out once 8 are there. -/
def step (state : List Nat × Nat × Nat) (v : Nat) : List Nat × Nat × Nat :=
  let (out, buffer, bits) := state
  let buffer := buffer * 64 + v
  let bits := bits + 6
  if 8 ≤ bits then
    let bits := bits - 8
    (out ++ [buffer / 2 ^ bits % 256], buffer % 2 ^ bits, bits)
  else (out, buffer, bits)

/-- `base64url_decode`: the padding is dropped, a symbol of neither alphabet fails, and one symbol
    alone in a last chunk cannot hold a byte. -/
def decode (text : List Nat) : Option (List Nat) :=
  let t := (text.reverse.dropWhile (· == 61)).reverse
  match t.mapM value with
  | none => none
  | some vs => if t.length % 4 = 1 then none else some (vs.foldl step ([], 0, 0)).1

def ascii (s : String) : List Nat := s.toList.map Char.toNat

/-- `win32_credentials.rs` (L291-L335): `n` bytes encode to `ceil(4n/3)` symbols, never a length
    the decoder refuses; the bit buffer of the decoder inverts the encoder (the 16 bytes 0..15 of
    a challenge, a user handle), reads the padded and the standard form alike, and refuses a
    foreign symbol or a lone last symbol. -/
theorem win32_base64url_roundtrip (bytes : List Nat) :
    (encode bytes).length = (4 * bytes.length + 2) / 3 ∧
    (4 * bytes.length + 2) / 3 % 4 ≠ 1 ∧
    decode (encode (List.range 16)) = some (List.range 16) ∧
    encode (List.range 16) = ascii "AAECAwQFBgcICQoLDA0ODw" ∧
    decode (ascii "dXNlcg==") = some (ascii "user") ∧
    decode (ascii "-_8") = decode (ascii "+/8") ∧
    decode (ascii "dXN lcg") = none ∧ decode (ascii "dXNlc") = none := by
  refine ⟨?_, by omega, by decide, by decide, by decide, by decide, by decide, by decide⟩
  induction bytes using encode.induct <;> simp [encode] <;> omega

/-! ## The options of the relying party -/

/-- `WEBAUTHN_USER_VERIFICATION_REQUIREMENT_*` of `userVerification`: required 1, preferred 2
    (also when absent), discouraged 3. -/
def userVerificationOf : Option String → Nat
  | some "required" => 1
  | some "discouraged" => 3
  | _ => 2

/-- `WEBAUTHN_ATTESTATION_CONVEYANCE_PREFERENCE_*` of `attestation`: none 1 (also absent or
    unknown), indirect 2, direct 3 (also enterprise). -/
def attestationOf : Option String → Nat
  | some "indirect" => 2
  | some "direct" => 3
  | some "enterprise" => 3
  | _ => 1

/-- `residentKey` (with `requireResidentKey` when absent) as (require, prefer). -/
def residentKeyOf (residentKey : Option String) (requireResidentKey : Option Bool) : Bool × Bool :=
  match residentKey with
  | some "required" => (true, false)
  | some "preferred" => (false, true)
  | some "discouraged" => (false, false)
  | _ => (requireResidentKey.getD false, false)

/-- `timeout_of`: a positive timeout, clamped to a `u32`; otherwise 60 seconds. -/
def timeoutOf (timeout : Option Nat) : Nat :=
  match timeout with
  | some t => if 0 < t then min t 4294967295 else 60000
  | none => 60000

/-- The bounds `challenge_of` and `make_credential_request` check: a challenge of at least 16
    bytes and a user id of 1 to 64 bytes. -/
def challengeOk (length : Nat) : Bool := 16 ≤ length
def userIdOk (length : Nat) : Bool := 1 ≤ length && length ≤ 64

/-- `win32_credentials.rs` (L366-L459, L494-L556): user verification is preferred unless the
    options require or discourage it, attestation none unless asked for, a resident key is never
    both required and preferred, the timeout is positive and fits a `u32` (60 s by default), and a
    challenge shorter than 16 bytes or a user id outside 1..64 bytes is refused. -/
theorem win32_options_constants (s : Option String) (r : Option String) (b : Option Bool)
    (t : Option Nat) (n : Nat) :
    userVerificationOf none = 2 ∧ userVerificationOf (some "required") = 1 ∧
    userVerificationOf (some "discouraged") = 3 ∧
    (1 ≤ userVerificationOf s ∧ userVerificationOf s ≤ 3) ∧
    attestationOf none = 1 ∧ attestationOf (some "enterprise") = 3 ∧
    (1 ≤ attestationOf s ∧ attestationOf s ≤ 3) ∧
    ¬ ((residentKeyOf r b).1 = true ∧ (residentKeyOf r b).2 = true) ∧
    (1 ≤ timeoutOf t ∧ timeoutOf t ≤ 4294967295) ∧ timeoutOf none = 60000 ∧
    (challengeOk n = true ↔ 16 ≤ n) ∧ (userIdOk n = true ↔ 1 ≤ n ∧ n ≤ 64) := by
  refine ⟨rfl, rfl, rfl, ?_, rfl, rfl, ?_, ?_, ?_, rfl, by simp [challengeOk], by simp [userIdOk]⟩
  · unfold userVerificationOf; split <;> omega
  · unfold attestationOf; split <;> omega
  · unfold residentKeyOf; split <;> simp
  · unfold timeoutOf; split
    · split <;> omega
    · omega

/-! ## Transports, versions and results -/

/-- The transport flags: usb 1, nfc 2, ble 4, internal 0x10, hybrid 0x20 (also "cable"). -/
def transportFlag : String → Nat
  | "usb" => 1
  | "nfc" => 2
  | "ble" => 4
  | "internal" => 0x10
  | "hybrid" => 0x20
  | "cable" => 0x20
  | _ => 0

/-- `transports_of`: the union of the flags of a `transports` list. -/
def transportsOf (names : List String) : Nat := names.foldl (fun flags n => flags ||| transportFlag n) 0

/-- The attachment of a result from the transport the system used: platform when it was internal,
    cross-platform for another known transport, none otherwise. -/
def attachmentOf : Option Nat → Option String
  | none => none
  | some t =>
    if t &&& 0x10 != 0 then some "platform"
    else if t &&& (1 ||| 2 ||| 4 ||| 0x20) != 0 then some "cross-platform"
    else none

/-- `option_versions`: the versions of the creation and assertion options for the API version. -/
def optionVersions (api : Nat) : Nat × Nat := if 3 ≤ api then (4, 5) else (3, 4)

/-- `win32_credentials.rs` (L462-L474, L589-L621): the transports of a list are the union of their
    flags (unknown names add none); a result over the internal transport is a platform one, over
    another known transport a cross-platform one, and none without a transport; API 3 and later
    use the option structures 4 and 5, earlier ones 3 and 4. -/
theorem win32_transports_attachment_versions (t : Fin 64) (api : Nat) :
    transportsOf ["usb", "hybrid", "carrier-pigeon"] = 0x21 ∧
    transportsOf ["internal", "cable"] = 0x30 ∧
    attachmentOf (some (t.val ||| 0x10)) = some "platform" ∧
    attachmentOf (some 0) = none ∧ attachmentOf none = none ∧
    attachmentOf (some 0x20) = some "cross-platform" ∧
    optionVersions api = (if 3 ≤ api then (4, 5) else (3, 4)) ∧
    optionVersions 1 = (3, 4) ∧ optionVersions 3 = (4, 5) := by
  refine ⟨by decide, by decide, ?_, by decide, rfl, by decide, rfl, rfl, rfl⟩
  revert t; decide

/-! ## `HRESULT`s -/

inductive CredentialError
  | notSupported | cancelled | noCredentials | alreadyRegistered | invalidOptions | platform
  deriving DecidableEq, Repr

/-- `error_from_hresult`. -/
def errorFromHresult (hresult : Nat) : CredentialError :=
  if hresult = 0x80090036 ∨ hresult = 0x800704C7 then .cancelled
  else if hresult = 0x8009000F then .alreadyRegistered
  else if hresult = 0x80090011 then .noCredentials
  else if hresult = 0x80090029 then .notSupported
  else if hresult = 0x80090027 ∨ hresult = 0x80070057 then .invalidOptions
  else .platform

/-- `win32_credentials.rs` (L679-L697): a cancel of the user or of the system is `Cancelled`, an
    existing credential `AlreadyRegistered`, none found `NoCredentials`, an unsupported request
    `NotSupported`, a rejected parameter `InvalidOptions`, and any other `HRESULT` (here `E_FAIL`)
    a failure of the platform. -/
theorem win32_hresults_map_to_errors :
    errorFromHresult 0x80090036 = .cancelled ∧ errorFromHresult 0x800704C7 = .cancelled ∧
    errorFromHresult 0x8009000F = .alreadyRegistered ∧
    errorFromHresult 0x80090011 = .noCredentials ∧
    errorFromHresult 0x80090029 = .notSupported ∧
    errorFromHresult 0x80090027 = .invalidOptions ∧
    errorFromHresult 0x80070057 = .invalidOptions ∧
    errorFromHresult 0x80004005 = .platform := by
  decide

end FerroLean.Src.Windows.FerroUI.Win32.CredentialsP17
