//! Passkeys on Windows (#1821, docs/porting/native-os-integration.md): `ICredentialImpl` over the
//! WebAuthn API of the system (`webauthn.h`, Windows Hello and security keys).
//!
//! The options arrive as the WebAuthn JSON of the relying party's server; they are read here
//! (`make_credential_request`, `get_assertion_request`) into the structures of `webauthn.h`, and
//! the answer of the system is written back as `RegistrationResponseJSON` or
//! `AuthenticationResponseJSON` (`registration`, `assertion`). The client data is made here too:
//! `clientDataJSON` with the challenge of the options and the origin `https://<rp id>`, which the
//! server checks.
//!
//! `WebAuthNAuthenticatorMakeCredential` and `WebAuthNAuthenticatorGetAssertion` block until the user
//! is done with the system's dialog, which is modal to the window of the top level: they run on a
//! thread of their own, and the future of the UI thread waits for it. Dropping the future cancels
//! the dialog (`WebAuthNCancelCurrentOperation`). `webauthn.dll` (Windows 10 1903 and later) is
//! loaded on the first call, so a process that uses no passkey never loads it.

use ferroui_windowing_contracts::platform::{CredentialError, PasskeyAssertion, PasskeyRegistration};

// ------------------------------------------------------------------------------------------------
// JSON: a reader of the options and a writer of strings. Small, so that passkeys do not bring a
// JSON library into every Windows application.
// ------------------------------------------------------------------------------------------------

/// A JSON value.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

/// How deep arrays and objects may nest.
const MAX_DEPTH: u32 = 64;

impl Json {
    /// Parses `text` as one JSON value.
    pub(crate) fn parse(text: &str) -> Result<Json, String> {
        let mut parser = Parser { bytes: text.as_bytes(), at: 0, depth: 0 };
        let value = parser.value()?;
        parser.skip_whitespace();
        if parser.at != parser.bytes.len() {
            return Err(parser.error("the end of the text"));
        }
        Ok(value)
    }

    /// The member `key` of an object.
    pub(crate) fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(members) => members.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    pub(crate) fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(text) => Some(text),
            _ => None,
        }
    }

    pub(crate) fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(number) => Some(*number),
            _ => None,
        }
    }

    pub(crate) fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(value) => Some(*value),
            _ => None,
        }
    }

    pub(crate) fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
    depth: u32,
}

impl Parser<'_> {
    fn error(&self, expected: &str) -> String {
        format!("expected {expected} at byte {}", self.at)
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.bytes.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn expect(&mut self, byte: u8) -> Result<(), String> {
        self.skip_whitespace();
        if self.bytes.get(self.at) == Some(&byte) {
            self.at += 1;
            Ok(())
        } else {
            Err(self.error(&format!("'{}'", byte as char)))
        }
    }

    fn value(&mut self) -> Result<Json, String> {
        self.skip_whitespace();
        match self.bytes.get(self.at) {
            Some(b'{') => self.nested(Self::object),
            Some(b'[') => self.nested(Self::array),
            Some(b'"') => self.string().map(Json::String),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => self.number(),
            _ => Err(self.error("a value")),
        }
    }

    fn nested(&mut self, parse: fn(&mut Self) -> Result<Json, String>) -> Result<Json, String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("the JSON nests too deeply".into());
        }
        let value = parse(self);
        self.depth -= 1;
        value
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(self.error(word))
        }
    }

    fn object(&mut self) -> Result<Json, String> {
        self.at += 1;
        let mut members = Vec::new();
        self.skip_whitespace();
        if self.bytes.get(self.at) == Some(&b'}') {
            self.at += 1;
            return Ok(Json::Object(members));
        }
        loop {
            self.skip_whitespace();
            if self.bytes.get(self.at) != Some(&b'"') {
                return Err(self.error("a member name"));
            }
            let name = self.string()?;
            self.expect(b':')?;
            let value = self.value()?;
            members.push((name, value));
            self.skip_whitespace();
            match self.bytes.get(self.at) {
                Some(b',') => self.at += 1,
                Some(b'}') => {
                    self.at += 1;
                    return Ok(Json::Object(members));
                }
                _ => return Err(self.error("',' or '}'")),
            }
        }
    }

    fn array(&mut self) -> Result<Json, String> {
        self.at += 1;
        let mut items = Vec::new();
        self.skip_whitespace();
        if self.bytes.get(self.at) == Some(&b']') {
            self.at += 1;
            return Ok(Json::Array(items));
        }
        loop {
            items.push(self.value()?);
            self.skip_whitespace();
            match self.bytes.get(self.at) {
                Some(b',') => self.at += 1,
                Some(b']') => {
                    self.at += 1;
                    return Ok(Json::Array(items));
                }
                _ => return Err(self.error("',' or ']'")),
            }
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self.bytes.get(self.at..self.at + 4).ok_or_else(|| self.error("four hex digits"))?;
        let text = std::str::from_utf8(digits).map_err(|_| self.error("four hex digits"))?;
        let value = u32::from_str_radix(text, 16).map_err(|_| self.error("four hex digits"))?;
        self.at += 4;
        Ok(value)
    }

    fn string(&mut self) -> Result<String, String> {
        // At the opening quote.
        self.at += 1;
        let mut out: Vec<u8> = Vec::new();
        loop {
            let byte = *self.bytes.get(self.at).ok_or_else(|| self.error("the end of a string"))?;
            self.at += 1;
            match byte {
                b'"' => break,
                b'\\' => {
                    let escape = *self.bytes.get(self.at).ok_or_else(|| self.error("an escape"))?;
                    self.at += 1;
                    let c = match escape {
                        b'"' => '"',
                        b'\\' => '\\',
                        b'/' => '/',
                        b'b' => '\u{8}',
                        b'f' => '\u{c}',
                        b'n' => '\n',
                        b'r' => '\r',
                        b't' => '\t',
                        b'u' => {
                            let first = self.hex4()?;
                            let code = if (0xD800..0xDC00).contains(&first) {
                                // A surrogate pair.
                                if self.bytes.get(self.at..self.at + 2) != Some(b"\\u") {
                                    return Err(self.error("the second half of a surrogate pair"));
                                }
                                self.at += 2;
                                let second = self.hex4()?;
                                if !(0xDC00..0xE000).contains(&second) {
                                    return Err(self.error("the second half of a surrogate pair"));
                                }
                                0x10000 + ((first - 0xD800) << 10) + (second - 0xDC00)
                            } else {
                                first
                            };
                            char::from_u32(code).ok_or_else(|| self.error("a character"))?
                        }
                        _ => return Err(self.error("an escape")),
                    };
                    let mut buffer = [0u8; 4];
                    out.extend_from_slice(c.encode_utf8(&mut buffer).as_bytes());
                }
                byte if byte < 0x20 => return Err(self.error("no control character in a string")),
                // The text is UTF-8: the bytes of a character are copied as they are.
                byte => out.push(byte),
            }
        }
        String::from_utf8(out).map_err(|_| self.error("UTF-8"))
    }

    fn number(&mut self) -> Result<Json, String> {
        let start = self.at;
        while matches!(self.bytes.get(self.at), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
            self.at += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at]).map_err(|_| self.error("a number"))?;
        text.parse::<f64>().map(Json::Number).map_err(|_| self.error("a number"))
    }
}

/// `text` as a JSON string.
pub(crate) fn json_string(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

// ------------------------------------------------------------------------------------------------
// base64url, the encoding of the binary members.
// ------------------------------------------------------------------------------------------------

const BASE64URL: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";

/// `bytes` as base64url without padding.
pub(crate) fn base64url_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let value = (u32::from(chunk[0]) << 16)
            | (u32::from(*chunk.get(1).unwrap_or(&0)) << 8)
            | u32::from(*chunk.get(2).unwrap_or(&0));
        let symbols = chunk.len() + 1;
        for index in 0..symbols {
            out.push(BASE64URL[(value >> (18 - 6 * index) & 0x3F) as usize] as char);
        }
    }
    out
}

/// The bytes of base64url (or base64) text, with or without padding; `None` when it is not.
pub(crate) fn base64url_decode(text: &str) -> Option<Vec<u8>> {
    let text = text.trim_end_matches('=');
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    let mut buffer: u32 = 0;
    let mut bits = 0;
    for byte in text.bytes() {
        let value = match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        };
        buffer = (buffer << 6) | u32::from(value);
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((buffer >> bits) as u8);
            buffer &= (1 << bits) - 1;
        }
    }
    // One symbol alone cannot hold a byte.
    if text.len() % 4 == 1 {
        return None;
    }
    Some(out)
}

// ------------------------------------------------------------------------------------------------
// The options of the relying party, read for `webauthn.h`.
// ------------------------------------------------------------------------------------------------

/// The constants of `webauthn.h` the requests use, declared here so that the mapping is tested on
/// any host.
pub(crate) mod constants {
    pub(crate) const ATTACHMENT_ANY: u32 = 0;
    pub(crate) const ATTACHMENT_PLATFORM: u32 = 1;
    pub(crate) const ATTACHMENT_CROSS_PLATFORM: u32 = 2;
    pub(crate) const USER_VERIFICATION_REQUIRED: u32 = 1;
    pub(crate) const USER_VERIFICATION_PREFERRED: u32 = 2;
    pub(crate) const USER_VERIFICATION_DISCOURAGED: u32 = 3;
    pub(crate) const ATTESTATION_NONE: u32 = 1;
    pub(crate) const ATTESTATION_INDIRECT: u32 = 2;
    pub(crate) const ATTESTATION_DIRECT: u32 = 3;
    pub(crate) const TRANSPORT_USB: u32 = 1;
    pub(crate) const TRANSPORT_NFC: u32 = 2;
    pub(crate) const TRANSPORT_BLE: u32 = 4;
    pub(crate) const TRANSPORT_INTERNAL: u32 = 0x10;
    pub(crate) const TRANSPORT_HYBRID: u32 = 0x20;
    pub(crate) const COSE_ES256: i32 = -7;
    pub(crate) const COSE_RS256: i32 = -257;
}

use constants::*;

/// The time the system's dialog waits when the options name none.
const DEFAULT_TIMEOUT_MS: u32 = 60_000;

/// The longest user handle WebAuthn allows.
const MAX_USER_ID_BYTES: usize = 64;

/// A credential of an allow or exclude list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CredentialDescriptor {
    pub(crate) id: Vec<u8>,
    /// The `WEBAUTHN_CTAP_TRANSPORT_*` flags of its `transports`.
    pub(crate) transports: u32,
}

/// What `WebAuthNAuthenticatorMakeCredential` takes, read from the creation options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct MakeCredentialRequest {
    pub(crate) rp_id: String,
    pub(crate) rp_name: String,
    pub(crate) user_id: Vec<u8>,
    pub(crate) user_name: String,
    pub(crate) user_display_name: String,
    /// The challenge as base64url without padding, as the client data carries it.
    pub(crate) challenge: String,
    pub(crate) algorithms: Vec<i32>,
    pub(crate) timeout_ms: u32,
    pub(crate) exclude: Vec<CredentialDescriptor>,
    pub(crate) attachment: u32,
    pub(crate) require_resident_key: bool,
    pub(crate) prefer_resident_key: bool,
    pub(crate) user_verification: u32,
    pub(crate) attestation: u32,
}

/// What `WebAuthNAuthenticatorGetAssertion` takes, read from the request options.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct GetAssertionRequest {
    pub(crate) rp_id: String,
    pub(crate) challenge: String,
    pub(crate) timeout_ms: u32,
    pub(crate) allow: Vec<CredentialDescriptor>,
    pub(crate) user_verification: u32,
}

fn invalid(message: impl Into<String>) -> CredentialError {
    CredentialError::InvalidOptions(message.into())
}

/// The options themselves: the JSON, or its member `publicKey` when the server wrapped them as
/// `navigator.credentials` takes them.
fn options_object(json: &str) -> Result<Json, CredentialError> {
    let value = Json::parse(json).map_err(|error| invalid(format!("the options are not JSON: {error}")))?;
    let inner = match value.get("publicKey") {
        Some(inner @ Json::Object(_)) => Some(inner.clone()),
        _ => None,
    };
    let value = inner.unwrap_or(value);
    match value {
        Json::Object(_) => Ok(value),
        _ => Err(invalid("the options are not a JSON object")),
    }
}

fn required_str<'a>(value: &'a Json, key: &str, what: &str) -> Result<&'a str, CredentialError> {
    value.get(key).and_then(Json::as_str).filter(|text| !text.is_empty()).ok_or_else(|| invalid(format!("the options have no {what}")))
}

/// The challenge as base64url without padding; it must decode to at least 16 bytes, as WebAuthn
/// asks.
fn challenge_of(options: &Json) -> Result<String, CredentialError> {
    let text = required_str(options, "challenge", "challenge")?;
    let bytes = base64url_decode(text).ok_or_else(|| invalid("the challenge is not base64url"))?;
    if bytes.len() < 16 {
        return Err(invalid("the challenge is shorter than 16 bytes"));
    }
    Ok(base64url_encode(&bytes))
}

fn timeout_of(options: &Json) -> u32 {
    options
        .get("timeout")
        .and_then(Json::as_f64)
        .filter(|timeout| *timeout > 0.0)
        .map_or(DEFAULT_TIMEOUT_MS, |timeout| timeout.min(f64::from(u32::MAX)) as u32)
}

/// The `WEBAUTHN_USER_VERIFICATION_REQUIREMENT_*` of `userVerification` ("preferred" when absent,
/// as in WebAuthn).
pub(crate) fn user_verification_of(value: Option<&str>) -> u32 {
    match value {
        Some("required") => USER_VERIFICATION_REQUIRED,
        Some("discouraged") => USER_VERIFICATION_DISCOURAGED,
        _ => USER_VERIFICATION_PREFERRED,
    }
}

/// The transport flags of a `transports` list.
pub(crate) fn transports_of(value: Option<&Json>) -> u32 {
    value.and_then(Json::as_array).unwrap_or(&[]).iter().filter_map(Json::as_str).fold(0, |flags, name| {
        flags
            | match name {
                "usb" => TRANSPORT_USB,
                "nfc" => TRANSPORT_NFC,
                "ble" => TRANSPORT_BLE,
                "internal" => TRANSPORT_INTERNAL,
                "hybrid" | "cable" => TRANSPORT_HYBRID,
                _ => 0,
            }
    })
}

fn descriptors_of(value: Option<&Json>, what: &str) -> Result<Vec<CredentialDescriptor>, CredentialError> {
    let mut descriptors = Vec::new();
    for item in value.and_then(Json::as_array).unwrap_or(&[]) {
        if item.get("type").and_then(Json::as_str).is_some_and(|kind| kind != "public-key") {
            continue;
        }
        let id = item
            .get("id")
            .and_then(Json::as_str)
            .and_then(base64url_decode)
            .filter(|id| !id.is_empty())
            .ok_or_else(|| invalid(format!("a credential of {what} has no base64url id")))?;
        descriptors.push(CredentialDescriptor { id, transports: transports_of(item.get("transports")) });
    }
    Ok(descriptors)
}

/// Reads the creation options (`PublicKeyCredentialCreationOptionsJSON`).
pub(crate) fn make_credential_request(json: &str) -> Result<MakeCredentialRequest, CredentialError> {
    let options = options_object(json)?;
    let rp = options.get("rp").ok_or_else(|| invalid("the options have no rp"))?;
    let rp_id = required_str(rp, "id", "rp.id")?.to_owned();
    let rp_name = rp.get("name").and_then(Json::as_str).unwrap_or(rp_id.as_str()).to_owned();
    let user = options.get("user").ok_or_else(|| invalid("the options have no user"))?;
    let user_id = base64url_decode(required_str(user, "id", "user.id")?)
        .filter(|id| !id.is_empty() && id.len() <= MAX_USER_ID_BYTES)
        .ok_or_else(|| invalid("user.id is not base64url of 1 to 64 bytes"))?;
    let user_name = required_str(user, "name", "user.name")?.to_owned();
    let user_display_name = user.get("displayName").and_then(Json::as_str).unwrap_or(user_name.as_str()).to_owned();
    let challenge = challenge_of(&options)?;
    let mut algorithms: Vec<i32> = options
        .get("pubKeyCredParams")
        .and_then(Json::as_array)
        .unwrap_or(&[])
        .iter()
        .filter(|parameter| parameter.get("type").and_then(Json::as_str).is_none_or(|kind| kind == "public-key"))
        .filter_map(|parameter| parameter.get("alg").and_then(Json::as_f64))
        .filter(|alg| alg.fract() == 0.0 && *alg >= f64::from(i32::MIN) && *alg <= f64::from(i32::MAX))
        .map(|alg| alg as i32)
        .collect();
    if algorithms.is_empty() {
        // WebAuthn's default when the list is empty.
        algorithms = vec![COSE_ES256, COSE_RS256];
    }
    let exclude = descriptors_of(options.get("excludeCredentials"), "excludeCredentials")?;
    let selection = options.get("authenticatorSelection");
    let member = |key: &str| selection.and_then(|selection| selection.get(key));
    let attachment = match member("authenticatorAttachment").and_then(Json::as_str) {
        Some("platform") => ATTACHMENT_PLATFORM,
        Some("cross-platform") => ATTACHMENT_CROSS_PLATFORM,
        _ => ATTACHMENT_ANY,
    };
    let (require_resident_key, prefer_resident_key) = match member("residentKey").and_then(Json::as_str) {
        Some("required") => (true, false),
        Some("preferred") => (false, true),
        Some("discouraged") => (false, false),
        _ => (member("requireResidentKey").and_then(Json::as_bool).unwrap_or(false), false),
    };
    let user_verification = user_verification_of(member("userVerification").and_then(Json::as_str));
    let attestation = match options.get("attestation").and_then(Json::as_str) {
        Some("indirect") => ATTESTATION_INDIRECT,
        Some("direct" | "enterprise") => ATTESTATION_DIRECT,
        _ => ATTESTATION_NONE,
    };
    Ok(MakeCredentialRequest {
        rp_id,
        rp_name,
        user_id,
        user_name,
        user_display_name,
        challenge,
        algorithms,
        timeout_ms: timeout_of(&options),
        exclude,
        attachment,
        require_resident_key,
        prefer_resident_key,
        user_verification,
        attestation,
    })
}

/// Reads the request options (`PublicKeyCredentialRequestOptionsJSON`).
pub(crate) fn get_assertion_request(json: &str) -> Result<GetAssertionRequest, CredentialError> {
    let options = options_object(json)?;
    let rp_id = required_str(&options, "rpId", "rpId (an application has no origin to take it from)")?.to_owned();
    Ok(GetAssertionRequest {
        rp_id,
        challenge: challenge_of(&options)?,
        timeout_ms: timeout_of(&options),
        allow: descriptors_of(options.get("allowCredentials"), "allowCredentials")?,
        user_verification: user_verification_of(options.get("userVerification").and_then(Json::as_str)),
    })
}

/// The origin an application signs for: the relying party's own HTTPS origin.
pub(crate) fn origin_of(rp_id: &str) -> String {
    format!("https://{rp_id}")
}

/// The `clientDataJSON` of a ceremony (`webauthn.create` or `webauthn.get`).
pub(crate) fn client_data_json(kind: &str, challenge: &str, origin: &str) -> String {
    format!(
        "{{\"type\":{},\"challenge\":{},\"origin\":{},\"crossOrigin\":false}}",
        json_string(kind),
        json_string(challenge),
        json_string(origin)
    )
}

/// The versions of the option structures for the API version of the system: the creation options
/// 3 and the assertion options 4 of API 1 (with the cancellation id and the credential lists),
/// and 4 and 5 from API 3 (with `bPreferResidentKey`).
pub(crate) fn option_versions(api_version: u32) -> (u32, u32) {
    if api_version >= 3 {
        (4, 5)
    } else {
        (3, 4)
    }
}

/// The attachment and the transports of the transport the system used.
fn attachment_and_transports(transport: Option<u32>) -> (Option<&'static str>, Vec<&'static str>) {
    let Some(transport) = transport else {
        return (None, Vec::new());
    };
    let names: Vec<&'static str> = [
        (TRANSPORT_USB, "usb"),
        (TRANSPORT_NFC, "nfc"),
        (TRANSPORT_BLE, "ble"),
        (TRANSPORT_INTERNAL, "internal"),
        (TRANSPORT_HYBRID, "hybrid"),
    ]
    .into_iter()
    .filter(|(flag, _)| transport & flag != 0)
    .map(|(_, name)| name)
    .collect();
    let attachment = if transport & TRANSPORT_INTERNAL != 0 {
        Some("platform")
    } else if names.is_empty() {
        None
    } else {
        Some("cross-platform")
    };
    (attachment, names)
}

fn attachment_member(attachment: Option<&str>) -> String {
    attachment.map_or(String::new(), |attachment| format!(",\"authenticatorAttachment\":{}", json_string(attachment)))
}

/// The `RegistrationResponseJSON` of a passkey the system created.
pub(crate) fn registration(
    credential_id: &[u8],
    client_data_json: &str,
    attestation_object: &[u8],
    authenticator_data: &[u8],
    transport: Option<u32>,
) -> PasskeyRegistration {
    let id = base64url_encode(credential_id);
    let (attachment, transports) = attachment_and_transports(transport);
    let transports: Vec<String> = transports.into_iter().map(json_string).collect();
    let response_json = format!(
        "{{\"id\":{id},\"rawId\":{id},\"type\":\"public-key\",\"response\":{{\"clientDataJSON\":{},\
         \"attestationObject\":{},\"authenticatorData\":{},\"transports\":[{}]}}{},\"clientExtensionResults\":{{}}}}",
        json_string(&base64url_encode(client_data_json.as_bytes())),
        json_string(&base64url_encode(attestation_object)),
        json_string(&base64url_encode(authenticator_data)),
        transports.join(","),
        attachment_member(attachment),
        id = json_string(&id),
    );
    PasskeyRegistration { credential_id: id, response_json }
}

/// The `AuthenticationResponseJSON` of a sign-in the system made.
pub(crate) fn assertion(
    credential_id: &[u8],
    client_data_json: &str,
    authenticator_data: &[u8],
    signature: &[u8],
    user_handle: &[u8],
    transport: Option<u32>,
) -> PasskeyAssertion {
    let id = base64url_encode(credential_id);
    let user_handle = (!user_handle.is_empty()).then(|| base64url_encode(user_handle));
    let (attachment, _) = attachment_and_transports(transport);
    let user_handle_member =
        user_handle.as_deref().map_or(String::new(), |handle| format!(",\"userHandle\":{}", json_string(handle)));
    let response_json = format!(
        "{{\"id\":{id},\"rawId\":{id},\"type\":\"public-key\",\"response\":{{\"clientDataJSON\":{},\
         \"authenticatorData\":{},\"signature\":{}{}}}{},\"clientExtensionResults\":{{}}}}",
        json_string(&base64url_encode(client_data_json.as_bytes())),
        json_string(&base64url_encode(authenticator_data)),
        json_string(&base64url_encode(signature)),
        user_handle_member,
        attachment_member(attachment),
        id = json_string(&id),
    );
    PasskeyAssertion { credential_id: id, user_handle, response_json }
}

/// The error of an `HRESULT` of the WebAuthn API; `name` is what `WebAuthNGetErrorName` gives.
pub(crate) fn error_from_hresult(hresult: u32, name: &str) -> CredentialError {
    const NTE_EXISTS: u32 = 0x8009_000F;
    const NTE_NOT_FOUND: u32 = 0x8009_0011;
    const NTE_INVALID_PARAMETER: u32 = 0x8009_0027;
    const NTE_NOT_SUPPORTED: u32 = 0x8009_0029;
    const NTE_USER_CANCELLED: u32 = 0x8009_0036;
    const E_INVALIDARG: u32 = 0x8007_0057;
    const ERROR_CANCELLED: u32 = 0x8007_04C7;
    match hresult {
        NTE_USER_CANCELLED | ERROR_CANCELLED => CredentialError::Cancelled,
        NTE_EXISTS => CredentialError::AlreadyRegistered,
        NTE_NOT_FOUND => CredentialError::NoCredentials,
        NTE_NOT_SUPPORTED => CredentialError::NotSupported,
        NTE_INVALID_PARAMETER | E_INVALIDARG => {
            CredentialError::InvalidOptions(format!("Windows rejected the options ({})", describe(hresult, name)))
        }
        _ => CredentialError::Platform(describe(hresult, name)),
    }
}

fn describe(hresult: u32, name: &str) -> String {
    if name.is_empty() {
        format!("0x{hresult:08X}")
    } else {
        format!("{name}, 0x{hresult:08X}")
    }
}

#[cfg(windows)]
pub(crate) use imp::Win32Credentials;

#[cfg(windows)]
mod imp {
    use super::{
        assertion, client_data_json, error_from_hresult, get_assertion_request, make_credential_request, option_versions,
        origin_of, registration, CredentialDescriptor,
    };
    use ferroui_windowing_contracts::input::LocalBoxFuture;
    use ferroui_windowing_contracts::platform::{
        CredentialError, ICredentialImpl, PasskeyAssertion, PasskeyCreationOptions, PasskeyRegistration,
        PasskeyRequestOptions,
    };
    use ferroui_platform_core::threading::{Dispatcher, DispatcherPriority};
    use std::future::Future;
    use std::pin::Pin;
    use std::ptr::{null, null_mut};
    use std::sync::{Arc, Mutex, OnceLock, PoisonError};
    use std::task::{Context, Poll, Waker};
    use windows_sys::core::{GUID, HRESULT, PCWSTR};
    use windows_sys::Win32::Foundation::HWND;
    use windows_sys::Win32::Networking::WindowsWebServices::{
        WEBAUTHN_ASSERTION, WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS, WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS,
        WEBAUTHN_CLIENT_DATA, WEBAUTHN_CLIENT_DATA_CURRENT_VERSION, WEBAUTHN_COSE_CREDENTIAL_PARAMETER,
        WEBAUTHN_COSE_CREDENTIAL_PARAMETERS, WEBAUTHN_COSE_CREDENTIAL_PARAMETER_CURRENT_VERSION,
        WEBAUTHN_CREDENTIAL_ATTESTATION, WEBAUTHN_CREDENTIAL_EX, WEBAUTHN_CREDENTIAL_EX_CURRENT_VERSION,
        WEBAUTHN_CREDENTIAL_LIST, WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY, WEBAUTHN_HASH_ALGORITHM_SHA_256,
        WEBAUTHN_RP_ENTITY_INFORMATION, WEBAUTHN_RP_ENTITY_INFORMATION_CURRENT_VERSION,
        WEBAUTHN_USER_ENTITY_INFORMATION, WEBAUTHN_USER_ENTITY_INFORMATION_CURRENT_VERSION,
    };
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_SYSTEM32};

    type GetApiVersionNumber = unsafe extern "system" fn() -> u32;
    type MakeCredential = unsafe extern "system" fn(
        HWND,
        *const WEBAUTHN_RP_ENTITY_INFORMATION,
        *const WEBAUTHN_USER_ENTITY_INFORMATION,
        *const WEBAUTHN_COSE_CREDENTIAL_PARAMETERS,
        *const WEBAUTHN_CLIENT_DATA,
        *const WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS,
        *mut *mut WEBAUTHN_CREDENTIAL_ATTESTATION,
    ) -> HRESULT;
    type GetAssertion = unsafe extern "system" fn(
        HWND,
        PCWSTR,
        *const WEBAUTHN_CLIENT_DATA,
        *const WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS,
        *mut *mut WEBAUTHN_ASSERTION,
    ) -> HRESULT;
    type FreeCredentialAttestation = unsafe extern "system" fn(*const WEBAUTHN_CREDENTIAL_ATTESTATION);
    type FreeAssertion = unsafe extern "system" fn(*const WEBAUTHN_ASSERTION);
    type GetCancellationId = unsafe extern "system" fn(*mut GUID) -> HRESULT;
    type CancelCurrentOperation = unsafe extern "system" fn(*const GUID) -> HRESULT;
    type GetErrorName = unsafe extern "system" fn(HRESULT) -> PCWSTR;

    /// The functions of `webauthn.dll`, loaded on first use from the system directory.
    struct WebAuthnApi {
        version: u32,
        make_credential: MakeCredential,
        get_assertion: GetAssertion,
        free_credential_attestation: FreeCredentialAttestation,
        free_assertion: FreeAssertion,
        get_cancellation_id: GetCancellationId,
        cancel_current_operation: CancelCurrentOperation,
        get_error_name: GetErrorName,
    }

    impl WebAuthnApi {
        /// The API, or `None` before Windows 10 1903.
        fn get() -> Option<&'static WebAuthnApi> {
            static API: OnceLock<Option<WebAuthnApi>> = OnceLock::new();
            API.get_or_init(Self::load).as_ref()
        }

        fn load() -> Option<WebAuthnApi> {
            let name: Vec<u16> = "webauthn.dll".encode_utf16().chain(Some(0)).collect();
            // SAFETY: a null-terminated name; the module stays loaded for the process.
            let module = unsafe { LoadLibraryExW(name.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32) };
            if module.is_null() {
                return None;
            }
            macro_rules! function {
                ($name:literal, $type:ty) => {{
                    // SAFETY: the export of `webauthn.dll` has the signature of `webauthn.h`.
                    let address = unsafe { GetProcAddress(module, concat!($name, "\0").as_ptr()) }?;
                    unsafe { std::mem::transmute::<unsafe extern "system" fn() -> isize, $type>(address) }
                }};
            }
            let get_api_version_number = function!("WebAuthNGetApiVersionNumber", GetApiVersionNumber);
            Some(WebAuthnApi {
                // SAFETY: no arguments.
                version: unsafe { get_api_version_number() },
                make_credential: function!("WebAuthNAuthenticatorMakeCredential", MakeCredential),
                get_assertion: function!("WebAuthNAuthenticatorGetAssertion", GetAssertion),
                free_credential_attestation: function!("WebAuthNFreeCredentialAttestation", FreeCredentialAttestation),
                free_assertion: function!("WebAuthNFreeAssertion", FreeAssertion),
                get_cancellation_id: function!("WebAuthNGetCancellationId", GetCancellationId),
                cancel_current_operation: function!("WebAuthNCancelCurrentOperation", CancelCurrentOperation),
                get_error_name: function!("WebAuthNGetErrorName", GetErrorName),
            })
        }

        fn error(&self, hresult: HRESULT) -> CredentialError {
            // SAFETY: the name is a static string of the module, or null.
            let name = unsafe { (self.get_error_name)(hresult) };
            let name = if name.is_null() {
                String::new()
            } else {
                // SAFETY: a null-terminated UTF-16 string.
                let length = (0..).take_while(|&index| unsafe { *name.add(index) } != 0).count();
                String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(name, length) })
            };
            error_from_hresult(hresult as u32, &name)
        }
    }

    fn wide(text: &str) -> Vec<u16> {
        text.encode_utf16().chain(Some(0)).collect()
    }

    /// A copy of `length` bytes at `bytes`.
    unsafe fn copied(bytes: *const u8, length: u32) -> Vec<u8> {
        if bytes.is_null() || length == 0 {
            Vec::new()
        } else {
            // SAFETY: the caller passes a buffer of the system with its length.
            unsafe { std::slice::from_raw_parts(bytes, length as usize) }.to_vec()
        }
    }

    /// An allow or exclude list as `webauthn.h` takes it; the vectors own what the pointers point to.
    struct CredentialList {
        _ids: Vec<Vec<u8>>,
        _credentials: Vec<WEBAUTHN_CREDENTIAL_EX>,
        _pointers: Vec<*mut WEBAUTHN_CREDENTIAL_EX>,
        list: WEBAUTHN_CREDENTIAL_LIST,
    }

    impl CredentialList {
        fn new(descriptors: &[CredentialDescriptor]) -> Box<CredentialList> {
            let mut ids: Vec<Vec<u8>> = descriptors.iter().map(|descriptor| descriptor.id.clone()).collect();
            let mut credentials: Vec<WEBAUTHN_CREDENTIAL_EX> = ids
                .iter_mut()
                .zip(descriptors)
                .map(|(id, descriptor)| WEBAUTHN_CREDENTIAL_EX {
                    dwVersion: WEBAUTHN_CREDENTIAL_EX_CURRENT_VERSION,
                    cbId: id.len() as u32,
                    pbId: id.as_mut_ptr(),
                    pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY,
                    dwTransports: descriptor.transports,
                })
                .collect();
            let mut pointers: Vec<*mut WEBAUTHN_CREDENTIAL_EX> =
                credentials.iter_mut().map(|credential| credential as *mut WEBAUTHN_CREDENTIAL_EX).collect();
            let list = WEBAUTHN_CREDENTIAL_LIST { cCredentials: pointers.len() as u32, ppCredentials: pointers.as_mut_ptr() };
            // The heap buffers of the vectors do not move when they are moved into the box.
            Box::new(CredentialList { _ids: ids, _credentials: credentials, _pointers: pointers, list })
        }

        fn pointer(&mut self) -> *mut WEBAUTHN_CREDENTIAL_LIST {
            if self.list.cCredentials == 0 {
                null_mut()
            } else {
                &mut self.list
            }
        }
    }

    /// The client data of a ceremony: the JSON and the structure that points at it.
    struct ClientData {
        json: String,
        bytes: Vec<u8>,
    }

    impl ClientData {
        fn new(kind: &str, challenge: &str, rp_id: &str) -> ClientData {
            let json = client_data_json(kind, challenge, &origin_of(rp_id));
            ClientData { bytes: json.clone().into_bytes(), json }
        }

        fn structure(&mut self) -> WEBAUTHN_CLIENT_DATA {
            WEBAUTHN_CLIENT_DATA {
                dwVersion: WEBAUTHN_CLIENT_DATA_CURRENT_VERSION,
                cbClientDataJSON: self.bytes.len() as u32,
                pbClientDataJSON: self.bytes.as_mut_ptr(),
                pwszHashAlgId: WEBAUTHN_HASH_ALGORITHM_SHA_256,
            }
        }
    }

    /// Creates a passkey; blocks until the user is done with the system's dialog.
    fn make_credential(
        api: &WebAuthnApi,
        hwnd: isize,
        options: PasskeyCreationOptions,
        mut cancellation: GUID,
    ) -> Result<PasskeyRegistration, CredentialError> {
        let request = make_credential_request(options.json())?;
        let rp_id = wide(&request.rp_id);
        let rp_name = wide(&request.rp_name);
        let rp = WEBAUTHN_RP_ENTITY_INFORMATION {
            dwVersion: WEBAUTHN_RP_ENTITY_INFORMATION_CURRENT_VERSION,
            pwszId: rp_id.as_ptr(),
            pwszName: rp_name.as_ptr(),
            pwszIcon: null(),
        };
        let mut user_id = request.user_id.clone();
        let user_name = wide(&request.user_name);
        let user_display_name = wide(&request.user_display_name);
        let user = WEBAUTHN_USER_ENTITY_INFORMATION {
            dwVersion: WEBAUTHN_USER_ENTITY_INFORMATION_CURRENT_VERSION,
            cbId: user_id.len() as u32,
            pbId: user_id.as_mut_ptr(),
            pwszName: user_name.as_ptr(),
            pwszIcon: null(),
            pwszDisplayName: user_display_name.as_ptr(),
        };
        let mut parameters: Vec<WEBAUTHN_COSE_CREDENTIAL_PARAMETER> = request
            .algorithms
            .iter()
            .map(|&alg| WEBAUTHN_COSE_CREDENTIAL_PARAMETER {
                dwVersion: WEBAUTHN_COSE_CREDENTIAL_PARAMETER_CURRENT_VERSION,
                pwszCredentialType: WEBAUTHN_CREDENTIAL_TYPE_PUBLIC_KEY,
                lAlg: alg,
            })
            .collect();
        let parameters = WEBAUTHN_COSE_CREDENTIAL_PARAMETERS {
            cCredentialParameters: parameters.len() as u32,
            pCredentialParameters: parameters.as_mut_ptr(),
        };
        let mut client_data = ClientData::new("webauthn.create", &request.challenge, &request.rp_id);
        let client_data_structure = client_data.structure();
        let mut exclude = CredentialList::new(&request.exclude);
        let (make_version, _) = option_versions(api.version);
        let mut make_options = WEBAUTHN_AUTHENTICATOR_MAKE_CREDENTIAL_OPTIONS {
            dwVersion: make_version,
            dwTimeoutMilliseconds: request.timeout_ms,
            dwAuthenticatorAttachment: request.attachment,
            bRequireResidentKey: i32::from(request.require_resident_key),
            dwUserVerificationRequirement: request.user_verification,
            dwAttestationConveyancePreference: request.attestation,
            pCancellationId: &mut cancellation as *mut GUID,
            pExcludeCredentialList: exclude.pointer(),
            ..Default::default()
        };
        if make_version >= 4 {
            make_options.bPreferResidentKey = i32::from(request.prefer_resident_key);
        }
        let mut attestation: *mut WEBAUTHN_CREDENTIAL_ATTESTATION = null_mut();
        // SAFETY: every pointer points at a structure or buffer of this frame that lives through
        // the call.
        let hresult = unsafe {
            (api.make_credential)(
                hwnd as HWND,
                &rp,
                &user,
                &parameters,
                &client_data_structure,
                &make_options,
                &mut attestation,
            )
        };
        if hresult < 0 || attestation.is_null() {
            return Err(api.error(hresult));
        }
        // SAFETY: the system's attestation, freed below.
        let result = unsafe {
            let made = &*attestation;
            registration(
                &copied(made.pbCredentialId, made.cbCredentialId),
                &client_data.json,
                &copied(made.pbAttestationObject, made.cbAttestationObject),
                &copied(made.pbAuthenticatorData, made.cbAuthenticatorData),
                // The transport is there from version 3.
                (made.dwVersion >= 3).then_some(made.dwUsedTransport),
            )
        };
        // SAFETY: the attestation the call returned, once.
        unsafe { (api.free_credential_attestation)(attestation) };
        Ok(result)
    }

    /// Signs in with a passkey; blocks until the user is done with the system's dialog.
    fn get_assertion(
        api: &WebAuthnApi,
        hwnd: isize,
        options: PasskeyRequestOptions,
        mut cancellation: GUID,
    ) -> Result<PasskeyAssertion, CredentialError> {
        let request = get_assertion_request(options.json())?;
        let rp_id = wide(&request.rp_id);
        let mut client_data = ClientData::new("webauthn.get", &request.challenge, &request.rp_id);
        let client_data_structure = client_data.structure();
        let mut allow = CredentialList::new(&request.allow);
        let (_, get_version) = option_versions(api.version);
        let get_options = WEBAUTHN_AUTHENTICATOR_GET_ASSERTION_OPTIONS {
            dwVersion: get_version,
            dwTimeoutMilliseconds: request.timeout_ms,
            dwUserVerificationRequirement: request.user_verification,
            pCancellationId: &mut cancellation as *mut GUID,
            pAllowCredentialList: allow.pointer(),
            ..Default::default()
        };
        let mut signed: *mut WEBAUTHN_ASSERTION = null_mut();
        // SAFETY: every pointer points at a structure or buffer of this frame that lives through
        // the call.
        let hresult = unsafe {
            (api.get_assertion)(hwnd as HWND, rp_id.as_ptr(), &client_data_structure, &get_options, &mut signed)
        };
        if hresult < 0 || signed.is_null() {
            return Err(api.error(hresult));
        }
        // SAFETY: the system's assertion, freed below.
        let result = unsafe {
            let made = &*signed;
            assertion(
                &copied(made.Credential.pbId, made.Credential.cbId),
                &client_data.json,
                &copied(made.pbAuthenticatorData, made.cbAuthenticatorData),
                &copied(made.pbSignature, made.cbSignature),
                &copied(made.pbUserId, made.cbUserId),
                // The transport is there from version 4.
                (made.dwVersion >= 4).then_some(made.dwUsedTransport),
            )
        };
        // SAFETY: the assertion the call returned, once.
        unsafe { (api.free_assertion)(signed) };
        Ok(result)
    }

    /// What the UI thread and the thread of a ceremony share.
    struct Shared<T> {
        outcome: Option<Result<T, CredentialError>>,
        waker: Option<Waker>,
    }

    /// A ceremony as a future of the UI thread. Dropped before it completes, it cancels the
    /// system's dialog.
    struct Ceremony<T> {
        shared: Arc<Mutex<Shared<T>>>,
        cancellation: GUID,
        api: &'static WebAuthnApi,
        done: bool,
    }

    impl<T> Future for Ceremony<T> {
        type Output = Result<T, CredentialError>;

        fn poll(self: Pin<&mut Self>, context: &mut Context<'_>) -> Poll<Self::Output> {
            let this = self.get_mut();
            let mut shared = this.shared.lock().unwrap_or_else(PoisonError::into_inner);
            match shared.outcome.take() {
                Some(outcome) => {
                    this.done = true;
                    Poll::Ready(outcome)
                }
                None => {
                    shared.waker = Some(context.waker().clone());
                    Poll::Pending
                }
            }
        }
    }

    impl<T> Drop for Ceremony<T> {
        fn drop(&mut self) {
            if !self.done {
                // SAFETY: the id of the ceremony, which ends it when it is still running.
                unsafe { (self.api.cancel_current_operation)(&self.cancellation) };
            }
        }
    }

    /// Runs a ceremony on a thread of its own; the future completes on the UI thread.
    fn run<T: Send + 'static>(
        api: &'static WebAuthnApi,
        job: impl FnOnce(&'static WebAuthnApi, GUID) -> Result<T, CredentialError> + Send + 'static,
    ) -> LocalBoxFuture<Result<T, CredentialError>> {
        let mut cancellation: GUID = unsafe { std::mem::zeroed() };
        // SAFETY: a live out pointer.
        if unsafe { (api.get_cancellation_id)(&mut cancellation) } < 0 {
            return Box::pin(std::future::ready(Err(CredentialError::Platform(
                "Windows gave no cancellation id for the passkey dialog".into(),
            ))));
        }
        let shared = Arc::new(Mutex::new(Shared { outcome: None, waker: None }));
        let thread_shared = shared.clone();
        let spawned = std::thread::Builder::new().name("FerroUI passkey".into()).spawn(move || {
            // Boundary (#567): the top of the thread of the dialog; its failures are values.
            let outcome = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| job(api, cancellation)))
                .unwrap_or_else(|_| Err(CredentialError::Platform("the passkey dialog panicked".into())));
            thread_shared.lock().unwrap_or_else(PoisonError::into_inner).outcome = Some(outcome);
            // The continuation runs on the UI thread.
            Dispatcher::ui_thread().post(
                move || {
                    let waker = thread_shared.lock().unwrap_or_else(PoisonError::into_inner).waker.take();
                    if let Some(waker) = waker {
                        waker.wake();
                    }
                },
                DispatcherPriority::NORMAL,
            );
        });
        if let Err(error) = spawned {
            return Box::pin(std::future::ready(Err(CredentialError::Platform(format!(
                "the thread of the passkey dialog did not start: {error}"
            )))));
        }
        Box::pin(Ceremony { shared, cancellation, api, done: false })
    }

    /// `ICredentialImpl` of a window: the system's dialogs are modal to it.
    pub(crate) struct Win32Credentials {
        hwnd: isize,
    }

    impl Win32Credentials {
        pub(crate) fn new(hwnd: isize) -> Win32Credentials {
            Win32Credentials { hwnd }
        }
    }

    impl ICredentialImpl for Win32Credentials {
        fn is_supported(&self) -> bool {
            WebAuthnApi::get().is_some_and(|api| api.version >= 1)
        }

        fn create_passkey(&self, options: PasskeyCreationOptions) -> LocalBoxFuture<Result<PasskeyRegistration, CredentialError>> {
            // The options are read here first, so that bad ones fail without a thread.
            if let Err(error) = make_credential_request(options.json()) {
                return Box::pin(std::future::ready(Err(error)));
            }
            let Some(api) = WebAuthnApi::get() else {
                return Box::pin(std::future::ready(Err(CredentialError::NotSupported)));
            };
            let hwnd = self.hwnd;
            run(api, move |api, cancellation| make_credential(api, hwnd, options, cancellation))
        }

        fn get_passkey(&self, options: PasskeyRequestOptions) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
            if let Err(error) = get_assertion_request(options.json()) {
                return Box::pin(std::future::ready(Err(error)));
            }
            let Some(api) = WebAuthnApi::get() else {
                return Box::pin(std::future::ready(Err(CredentialError::NotSupported)));
            };
            let hwnd = self.hwnd;
            run(api, move |api, cancellation| get_assertion(api, hwnd, options, cancellation))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_base::platform::{PasskeyCreationOptions, PasskeyRequestOptions};

    const CHALLENGE: &str = "AAECAwQFBgcICQoLDA0ODw"; // the bytes 0 to 15

    #[test]
    fn json_values() {
        let value = Json::parse(r#" {"a": [1, -2.5e1, true, null], "b": "x\"é😀\n", "c": {}} "#).unwrap();
        assert_eq!(
            value.get("a"),
            Some(&Json::Array(vec![Json::Number(1.0), Json::Number(-25.0), Json::Bool(true), Json::Null]))
        );
        assert_eq!(value.get("b").and_then(Json::as_str), Some("x\"\u{e9}\u{1F600}\n"));
        assert_eq!(value.get("c"), Some(&Json::Object(Vec::new())));
        assert!(Json::parse("{\"a\":1,}").is_err());
        assert!(Json::parse("[1] 2").is_err());
        assert!(Json::parse("\"a\u{1}\"").is_err());
        assert!(Json::parse(&"[".repeat(100)).is_err());
        assert_eq!(Json::parse("\"caf\u{e9}\"").unwrap().as_str(), Some("caf\u{e9}"));
    }

    #[test]
    fn base64url_round_trips() {
        for bytes in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[0xFB, 0xFF, 0xBF]] {
            let text = base64url_encode(bytes);
            assert!(!text.contains('='));
            assert_eq!(base64url_decode(&text).as_deref(), Some(bytes));
        }
        assert_eq!(base64url_encode(&[0xFB, 0xFF, 0xBF]), "-_-_");
        assert_eq!(base64url_decode("+/+/").unwrap(), [0xFB, 0xFF, 0xBF]);
        assert_eq!(base64url_decode("Zm8=").unwrap(), b"fo");
        assert!(base64url_decode("a").is_none());
        assert!(base64url_decode("a b").is_none());
    }

    #[test]
    fn creation_options_of_the_core_builder() {
        let options = PasskeyCreationOptions::new(
            "example.com",
            "Example",
            "dXNlcg",
            "ana@example.com",
            "Ana",
            CHALLENGE,
            &["Y3JlZA".to_string()],
        );
        let request = make_credential_request(options.json()).unwrap();
        assert_eq!(request.rp_id, "example.com");
        assert_eq!(request.rp_name, "Example");
        assert_eq!(request.user_id, b"user");
        assert_eq!((request.user_name.as_str(), request.user_display_name.as_str()), ("ana@example.com", "Ana"));
        assert_eq!(request.challenge, CHALLENGE);
        assert_eq!(request.algorithms, [COSE_ES256, COSE_RS256]);
        assert_eq!(request.timeout_ms, 60_000);
        assert_eq!(request.exclude, [CredentialDescriptor { id: b"cred".to_vec(), transports: 0 }]);
        assert_eq!(request.attachment, ATTACHMENT_ANY);
        assert!(request.require_resident_key && !request.prefer_resident_key);
        assert_eq!(request.user_verification, USER_VERIFICATION_PREFERRED);
        assert_eq!(request.attestation, ATTESTATION_NONE);
    }

    #[test]
    fn creation_options_of_a_server() {
        let json = format!(
            r#"{{"publicKey":{{"rp":{{"id":"example.com"}},"user":{{"id":"AQI","name":"ana"}},"challenge":"{CHALLENGE}=",
            "pubKeyCredParams":[{{"type":"public-key","alg":-8}},{{"type":"other","alg":-7}}],"timeout":120000,
            "excludeCredentials":[{{"type":"public-key","id":"AQ","transports":["usb","internal","hybrid"]}}],
            "authenticatorSelection":{{"authenticatorAttachment":"platform","residentKey":"preferred","userVerification":"required"}},
            "attestation":"direct"}}}}"#
        );
        let request = make_credential_request(&json).unwrap();
        assert_eq!((request.rp_name.as_str(), request.user_display_name.as_str()), ("example.com", "ana"));
        assert_eq!(request.user_id, [1, 2]);
        assert_eq!(request.challenge, CHALLENGE);
        assert_eq!(request.algorithms, [-8]);
        assert_eq!(request.timeout_ms, 120_000);
        assert_eq!(request.exclude[0].transports, TRANSPORT_USB | TRANSPORT_INTERNAL | TRANSPORT_HYBRID);
        assert_eq!(request.attachment, ATTACHMENT_PLATFORM);
        assert!(!request.require_resident_key && request.prefer_resident_key);
        assert_eq!(request.user_verification, USER_VERIFICATION_REQUIRED);
        assert_eq!(request.attestation, ATTESTATION_DIRECT);
    }

    #[test]
    fn creation_options_that_windows_cannot_take() {
        let base = |rp: &str, user: &str, challenge: &str| {
            format!(r#"{{"rp":{rp},"user":{user},"challenge":"{challenge}"}}"#)
        };
        let user = r#"{"id":"AQ","name":"ana"}"#;
        assert!(make_credential_request(&base(r#"{"name":"x"}"#, user, CHALLENGE)).is_err());
        assert!(make_credential_request(&base(r#"{"id":"a.com"}"#, r#"{"id":"AQ"}"#, CHALLENGE)).is_err());
        assert!(make_credential_request(&base(r#"{"id":"a.com"}"#, r#"{"id":"","name":"x"}"#, CHALLENGE)).is_err());
        let long_id = base64url_encode(&[7u8; 65]);
        let long_user = format!(r#"{{"id":"{long_id}","name":"x"}}"#);
        assert!(make_credential_request(&base(r#"{"id":"a.com"}"#, &long_user, CHALLENGE)).is_err());
        // A challenge shorter than 16 bytes.
        assert!(make_credential_request(&base(r#"{"id":"a.com"}"#, user, "AQID")).is_err());
        assert!(matches!(make_credential_request("not json"), Err(CredentialError::InvalidOptions(_))));
        assert!(make_credential_request(&base(r#"{"id":"a.com"}"#, user, CHALLENGE)).is_ok());
    }

    #[test]
    fn request_options() {
        let options = PasskeyRequestOptions::new("example.com", CHALLENGE, &["AQ".to_string()]);
        let request = get_assertion_request(options.json()).unwrap();
        assert_eq!(
            request,
            GetAssertionRequest {
                rp_id: "example.com".into(),
                challenge: CHALLENGE.into(),
                timeout_ms: 60_000,
                allow: vec![CredentialDescriptor { id: vec![1], transports: 0 }],
                user_verification: USER_VERIFICATION_PREFERRED,
            }
        );
        let discouraged =
            format!(r#"{{"rpId":"a.com","challenge":"{CHALLENGE}","userVerification":"discouraged","allowCredentials":[]}}"#);
        let request = get_assertion_request(&discouraged).unwrap();
        assert!(request.allow.is_empty());
        assert_eq!(request.user_verification, USER_VERIFICATION_DISCOURAGED);
        // An application has no origin to take the relying party from.
        assert!(get_assertion_request(&format!(r#"{{"challenge":"{CHALLENGE}"}}"#)).is_err());
        let bad_id = format!(r#"{{"rpId":"a.com","challenge":"{CHALLENGE}","allowCredentials":[{{"id":"*"}}]}}"#);
        assert!(get_assertion_request(&bad_id).is_err());
    }

    #[test]
    fn client_data_and_versions() {
        assert_eq!(
            client_data_json("webauthn.get", CHALLENGE, &origin_of("example.com")),
            format!(r#"{{"type":"webauthn.get","challenge":"{CHALLENGE}","origin":"https://example.com","crossOrigin":false}}"#)
        );
        assert_eq!(option_versions(1), (3, 4));
        assert_eq!(option_versions(2), (3, 4));
        assert_eq!(option_versions(3), (4, 5));
        assert_eq!(option_versions(7), (4, 5));
    }

    #[test]
    fn responses_are_the_json_of_webauthn() {
        let made = registration(&[1, 2, 3], "{}", &[4], &[5], Some(TRANSPORT_INTERNAL));
        assert_eq!(made.credential_id, "AQID");
        assert_eq!(made.validate(), Ok(()));
        let value = Json::parse(&made.response_json).unwrap();
        assert_eq!(value.get("id").and_then(Json::as_str), Some("AQID"));
        assert_eq!(value.get("rawId").and_then(Json::as_str), Some("AQID"));
        assert_eq!(value.get("type").and_then(Json::as_str), Some("public-key"));
        assert_eq!(value.get("authenticatorAttachment").and_then(Json::as_str), Some("platform"));
        let response = value.get("response").unwrap();
        assert_eq!(response.get("clientDataJSON").and_then(Json::as_str), Some("e30"));
        assert_eq!(response.get("attestationObject").and_then(Json::as_str), Some("BA"));
        assert_eq!(response.get("authenticatorData").and_then(Json::as_str), Some("BQ"));
        assert_eq!(response.get("transports"), Some(&Json::Array(vec![Json::String("internal".into())])));

        let signed = assertion(&[1], "{}", &[2], &[3], &[4], None);
        assert_eq!(signed.user_handle.as_deref(), Some("BA"));
        assert_eq!(signed.validate(), Ok(()));
        let value = Json::parse(&signed.response_json).unwrap();
        assert!(value.get("authenticatorAttachment").is_none());
        let response = value.get("response").unwrap();
        assert_eq!(response.get("signature").and_then(Json::as_str), Some("Aw"));
        assert_eq!(response.get("userHandle").and_then(Json::as_str), Some("BA"));
        let without_handle = assertion(&[1], "{}", &[2], &[3], &[], Some(TRANSPORT_USB));
        assert_eq!(without_handle.user_handle, None);
        let value = Json::parse(&without_handle.response_json).unwrap();
        assert!(value.get("response").unwrap().get("userHandle").is_none());
        assert_eq!(value.get("authenticatorAttachment").and_then(Json::as_str), Some("cross-platform"));
    }

    #[test]
    fn errors_of_the_system() {
        assert_eq!(error_from_hresult(0x8009_0036, "NotAllowedError"), CredentialError::Cancelled);
        assert_eq!(error_from_hresult(0x8007_04C7, ""), CredentialError::Cancelled);
        assert_eq!(error_from_hresult(0x8009_000F, ""), CredentialError::AlreadyRegistered);
        assert_eq!(error_from_hresult(0x8009_0011, ""), CredentialError::NoCredentials);
        assert_eq!(error_from_hresult(0x8009_0029, ""), CredentialError::NotSupported);
        assert!(matches!(error_from_hresult(0x8009_0027, "x"), CredentialError::InvalidOptions(_)));
        assert_eq!(error_from_hresult(0x8000_4005, "E_FAIL"), CredentialError::Platform("E_FAIL, 0x80004005".into()));
    }
}
