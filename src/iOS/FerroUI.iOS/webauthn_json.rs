//! The WebAuthn JSON of the passkeys of iOS (#1821): reads the members of the creation and request
//! options AuthenticationServices takes, and writes its results as the `RegistrationResponseJSON`
//! and `AuthenticationResponseJSON` a relying party's server verifies. Logic only: it builds and is
//! tested on every system.

use ferroui_windowing_contracts::platform::{CredentialError, PasskeyAssertion, PasskeyRegistration};

/// A JSON value, as far as the options need it.
#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Json {
    /// Parses `text`: one JSON value with nothing but white space around it.
    pub fn parse(text: &str) -> Result<Json, String> {
        let mut parser = Parser { bytes: text.as_bytes(), at: 0 };
        let value = parser.value(0)?;
        parser.space();
        if parser.at != parser.bytes.len() {
            return Err(format!("unexpected text at {}", parser.at));
        }
        Ok(value)
    }

    /// The member `key` of an object.
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(members) => members.iter().find(|(name, _)| name == key).map(|(_, value)| value),
            _ => None,
        }
    }

    /// The text of a string.
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(text) => Some(text),
            _ => None,
        }
    }

    /// The items of an array.
    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(items) => Some(items),
            _ => None,
        }
    }
}

struct Parser<'a> {
    bytes: &'a [u8],
    at: usize,
}

/// How deep arrays and objects may nest: options are shallow.
const MAX_DEPTH: usize = 64;

impl Parser<'_> {
    fn space(&mut self) {
        while matches!(self.bytes.get(self.at), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.at += 1;
        }
    }

    fn eat(&mut self, byte: u8) -> Result<(), String> {
        self.space();
        if self.bytes.get(self.at) == Some(&byte) {
            self.at += 1;
            Ok(())
        } else {
            Err(format!("expected '{}' at {}", byte as char, self.at))
        }
    }

    fn literal(&mut self, word: &str, value: Json) -> Result<Json, String> {
        if self.bytes[self.at..].starts_with(word.as_bytes()) {
            self.at += word.len();
            Ok(value)
        } else {
            Err(format!("unexpected text at {}", self.at))
        }
    }

    fn value(&mut self, depth: usize) -> Result<Json, String> {
        if depth > MAX_DEPTH {
            return Err("the JSON nests too deeply".into());
        }
        self.space();
        match self.bytes.get(self.at) {
            Some(b'{') => {
                self.at += 1;
                let mut members = Vec::new();
                self.space();
                if self.bytes.get(self.at) == Some(&b'}') {
                    self.at += 1;
                    return Ok(Json::Object(members));
                }
                loop {
                    self.space();
                    let name = self.string()?;
                    self.eat(b':')?;
                    let value = self.value(depth + 1)?;
                    members.push((name, value));
                    self.space();
                    match self.bytes.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b'}') => {
                            self.at += 1;
                            return Ok(Json::Object(members));
                        }
                        _ => return Err(format!("expected ',' or '}}' at {}", self.at)),
                    }
                }
            }
            Some(b'[') => {
                self.at += 1;
                let mut items = Vec::new();
                self.space();
                if self.bytes.get(self.at) == Some(&b']') {
                    self.at += 1;
                    return Ok(Json::Array(items));
                }
                loop {
                    items.push(self.value(depth + 1)?);
                    self.space();
                    match self.bytes.get(self.at) {
                        Some(b',') => self.at += 1,
                        Some(b']') => {
                            self.at += 1;
                            return Ok(Json::Array(items));
                        }
                        _ => return Err(format!("expected ',' or ']' at {}", self.at)),
                    }
                }
            }
            Some(b'"') => Ok(Json::String(self.string()?)),
            Some(b't') => self.literal("true", Json::Bool(true)),
            Some(b'f') => self.literal("false", Json::Bool(false)),
            Some(b'n') => self.literal("null", Json::Null),
            Some(b'-' | b'0'..=b'9') => {
                let start = self.at;
                while matches!(self.bytes.get(self.at), Some(b'-' | b'+' | b'.' | b'e' | b'E' | b'0'..=b'9')) {
                    self.at += 1;
                }
                let text = std::str::from_utf8(&self.bytes[start..self.at]).map_err(|error| error.to_string())?;
                text.parse().map(Json::Number).map_err(|_| format!("invalid number at {start}"))
            }
            _ => Err(format!("unexpected text at {}", self.at)),
        }
    }

    fn hex4(&mut self) -> Result<u32, String> {
        let digits = self.bytes.get(self.at..self.at + 4).ok_or("a short \\u escape")?;
        let text = std::str::from_utf8(digits).map_err(|error| error.to_string())?;
        let value = u32::from_str_radix(text, 16).map_err(|_| format!("invalid \\u escape at {}", self.at))?;
        self.at += 4;
        Ok(value)
    }

    fn string(&mut self) -> Result<String, String> {
        if self.bytes.get(self.at) != Some(&b'"') {
            return Err(format!("expected a string at {}", self.at));
        }
        self.at += 1;
        let mut out = String::new();
        loop {
            let start = self.at;
            while matches!(self.bytes.get(self.at), Some(byte) if *byte != b'"' && *byte != b'\\') {
                self.at += 1;
            }
            out.push_str(std::str::from_utf8(&self.bytes[start..self.at]).map_err(|error| error.to_string())?);
            match self.bytes.get(self.at) {
                Some(b'"') => {
                    self.at += 1;
                    return Ok(out);
                }
                Some(b'\\') => {
                    self.at += 1;
                    let escape = *self.bytes.get(self.at).ok_or("an unfinished escape")?;
                    self.at += 1;
                    match escape {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{8}'),
                        b'f' => out.push('\u{c}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let mut code = self.hex4()?;
                            if (0xD800..0xDC00).contains(&code) && self.bytes[self.at..].starts_with(b"\\u") {
                                self.at += 2;
                                let low = self.hex4()?;
                                code = 0x10000 + ((code - 0xD800) << 10) + (low.wrapping_sub(0xDC00) & 0x3FF);
                            }
                            out.push(char::from_u32(code).unwrap_or('\u{FFFD}'));
                        }
                        _ => return Err(format!("invalid escape at {}", self.at - 1)),
                    }
                }
                _ => return Err("an unterminated string".into()),
            }
        }
    }
}

/// Decodes base64url, with or without padding (standard base64 is accepted too).
pub fn base64url_decode(text: &str) -> Option<Vec<u8>> {
    fn value(byte: u8) -> Option<u32> {
        Some(match byte {
            b'A'..=b'Z' => byte - b'A',
            b'a'..=b'z' => byte - b'a' + 26,
            b'0'..=b'9' => byte - b'0' + 52,
            b'-' | b'+' => 62,
            b'_' | b'/' => 63,
            _ => return None,
        } as u32)
    }
    let text = text.trim_end_matches('=');
    if text.len() % 4 == 1 {
        return None;
    }
    let mut out = Vec::with_capacity(text.len() * 3 / 4);
    for chunk in text.as_bytes().chunks(4) {
        let mut bits = 0u32;
        for (index, byte) in chunk.iter().enumerate() {
            bits |= value(*byte)? << (18 - 6 * index);
        }
        let bytes = bits.to_be_bytes();
        out.extend_from_slice(&bytes[1..chunk.len()]);
    }
    Some(out)
}

/// Encodes base64url without padding: the binary members of the WebAuthn JSON.
pub fn base64url_encode(bytes: &[u8]) -> String {
    const ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789-_";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let bits = chunk.iter().enumerate().fold(0u32, |bits, (index, byte)| bits | (*byte as u32) << (16 - 8 * index));
        for index in 0..=chunk.len() {
            out.push(ALPHABET[(bits >> (18 - 6 * index) & 63) as usize] as char);
        }
    }
    out
}

fn invalid(message: &str) -> CredentialError {
    CredentialError::InvalidOptions(message.into())
}

fn text_member<'a>(json: &'a Json, path: &[&str]) -> Option<&'a str> {
    path.iter().try_fold(json, |value, key| value.get(key))?.as_str()
}

fn binary_member(json: &Json, path: &[&str], name: &str) -> Result<Vec<u8>, CredentialError> {
    let text = text_member(json, path).ok_or_else(|| invalid(&format!("the options have no {name}")))?;
    base64url_decode(text).ok_or_else(|| invalid(&format!("{name} is not base64url")))
}

/// The ids of a list of credential descriptors (`excludeCredentials`, `allowCredentials`).
fn credential_ids(json: &Json, key: &str) -> Result<Vec<Vec<u8>>, CredentialError> {
    let Some(items) = json.get(key).and_then(Json::as_array) else {
        return Ok(Vec::new());
    };
    items
        .iter()
        .map(|item| {
            let id = item.get("id").and_then(Json::as_str).ok_or_else(|| invalid(&format!("an item of {key} has no id")))?;
            base64url_decode(id).ok_or_else(|| invalid(&format!("an id of {key} is not base64url")))
        })
        .collect()
}

/// What a passkey registration asks AuthenticationServices for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreationRequest {
    pub rp_id: String,
    pub challenge: Vec<u8>,
    pub user_id: Vec<u8>,
    pub user_name: String,
    pub user_display_name: Option<String>,
    pub exclude_credentials: Vec<Vec<u8>>,
    /// `required`, `preferred` or `discouraged`.
    pub user_verification: String,
    /// `none`, `indirect`, `direct` or `enterprise`.
    pub attestation: String,
}

impl CreationRequest {
    /// Reads a `PublicKeyCredentialCreationOptionsJSON`.
    pub fn from_json(json: &str) -> Result<Self, CredentialError> {
        let json = Json::parse(json).map_err(CredentialError::InvalidOptions)?;
        let rp_id = text_member(&json, &["rp", "id"]).ok_or_else(|| invalid("the options have no rp.id"))?;
        let user_name = text_member(&json, &["user", "name"]).ok_or_else(|| invalid("the options have no user.name"))?;
        Ok(Self {
            rp_id: rp_id.to_owned(),
            challenge: binary_member(&json, &["challenge"], "challenge")?,
            user_id: binary_member(&json, &["user", "id"], "user.id")?,
            user_name: user_name.to_owned(),
            user_display_name: text_member(&json, &["user", "displayName"]).map(str::to_owned),
            exclude_credentials: credential_ids(&json, "excludeCredentials")?,
            user_verification: text_member(&json, &["authenticatorSelection", "userVerification"])
                .unwrap_or("preferred")
                .to_owned(),
            attestation: text_member(&json, &["attestation"]).unwrap_or("none").to_owned(),
        })
    }
}

/// What a passkey sign-in asks AuthenticationServices for.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AssertionRequest {
    /// The relying party: `rpId` of the options. The core does not require it, but
    /// AuthenticationServices does.
    pub rp_id: String,
    pub challenge: Vec<u8>,
    pub allow_credentials: Vec<Vec<u8>>,
    pub user_verification: String,
}

impl AssertionRequest {
    /// Reads a `PublicKeyCredentialRequestOptionsJSON`.
    pub fn from_json(json: &str) -> Result<Self, CredentialError> {
        let json = Json::parse(json).map_err(CredentialError::InvalidOptions)?;
        let rp_id = text_member(&json, &["rpId"]).ok_or_else(|| invalid("the options have no rpId"))?;
        Ok(Self {
            rp_id: rp_id.to_owned(),
            challenge: binary_member(&json, &["challenge"], "challenge")?,
            allow_credentials: credential_ids(&json, "allowCredentials")?,
            user_verification: text_member(&json, &["userVerification"]).unwrap_or("preferred").to_owned(),
        })
    }
}

/// `authenticatorAttachment` of a result: AuthenticationServices reports it from iOS 16.6 and
/// macOS 13.5 (`ASAuthorizationPublicKeyCredentialAttachment`: 0 platform, 1 cross-platform).
pub fn attachment_name(attachment: Option<isize>) -> Option<&'static str> {
    match attachment? {
        0 => Some("platform"),
        1 => Some("cross-platform"),
        _ => None,
    }
}

/// The `RegistrationResponseJSON` of a new passkey. The members AuthenticationServices does not
/// give separately (`authenticatorData`, `publicKey`, `publicKeyAlgorithm`) are in the attestation
/// object, which servers read.
pub fn registration(
    credential_id: &[u8],
    client_data_json: &[u8],
    attestation_object: &[u8],
    attachment: Option<&str>,
) -> PasskeyRegistration {
    let id = base64url_encode(credential_id);
    let attachment = attachment.map(|name| format!(",\"authenticatorAttachment\":\"{name}\"")).unwrap_or_default();
    let response_json = format!(
        "{{\"id\":\"{id}\",\"rawId\":\"{id}\",\"type\":\"public-key\",\"response\":{{\"clientDataJSON\":\"{}\",\
         \"attestationObject\":\"{}\",\"transports\":[\"hybrid\",\"internal\"]}}{attachment},\"clientExtensionResults\":{{}}}}",
        base64url_encode(client_data_json),
        base64url_encode(attestation_object),
    );
    PasskeyRegistration { credential_id: id, response_json }
}

/// The `AuthenticationResponseJSON` of a sign-in.
pub fn assertion(
    credential_id: &[u8],
    client_data_json: &[u8],
    authenticator_data: &[u8],
    signature: &[u8],
    user_handle: Option<&[u8]>,
    attachment: Option<&str>,
) -> PasskeyAssertion {
    let id = base64url_encode(credential_id);
    let user_handle = user_handle.filter(|handle| !handle.is_empty()).map(base64url_encode);
    let user_handle_member =
        user_handle.as_deref().map(|handle| format!(",\"userHandle\":\"{handle}\"")).unwrap_or_default();
    let attachment = attachment.map(|name| format!(",\"authenticatorAttachment\":\"{name}\"")).unwrap_or_default();
    let response_json = format!(
        "{{\"id\":\"{id}\",\"rawId\":\"{id}\",\"type\":\"public-key\",\"response\":{{\"clientDataJSON\":\"{}\",\
         \"authenticatorData\":\"{}\",\"signature\":\"{}\"{user_handle_member}}}{attachment},\"clientExtensionResults\":{{}}}}",
        base64url_encode(client_data_json),
        base64url_encode(authenticator_data),
        base64url_encode(signature),
    );
    PasskeyAssertion { credential_id: id, user_handle, response_json }
}

/// `ASAuthorizationErrorDomain`.
pub const AUTHORIZATION_ERROR_DOMAIN: &str = "com.apple.AuthenticationServices.AuthorizationError";

/// The error of a failed request: the domain and code of its `NSError` and its description.
pub fn credential_error(domain: &str, code: isize, description: String) -> CredentialError {
    if domain != AUTHORIZATION_ERROR_DOMAIN {
        return CredentialError::Platform(description);
    }
    match code {
        // ASAuthorizationErrorCanceled
        1001 => CredentialError::Cancelled,
        // ASAuthorizationErrorNotHandled: nothing could answer the request.
        1003 => CredentialError::NoCredentials,
        // ASAuthorizationErrorMatchedExcludedCredential (iOS 18, macOS 15)
        1006 => CredentialError::AlreadyRegistered,
        // Unknown, InvalidResponse, Failed (an application without the associated domain of the
        // relying party), NotInteractive
        _ => CredentialError::Platform(description),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ferroui_windowing_contracts::platform::{PasskeyCreationOptions, PasskeyRequestOptions};

    #[test]
    fn json_values_parse() {
        let json = Json::parse(" {\"a\": [1, -2.5e1, true, false, null], \"b\": \"x\\\"\\u00e9\\ud83d\\ude00\\n\"} ").unwrap();
        assert_eq!(
            json.get("a"),
            Some(&Json::Array(vec![Json::Number(1.), Json::Number(-25.), Json::Bool(true), Json::Bool(false), Json::Null]))
        );
        assert_eq!(json.get("b").and_then(Json::as_str), Some("x\"\u{e9}\u{1F600}\n"));
        assert!(Json::parse("{\"a\":1,}").is_err());
        assert!(Json::parse("[1] 2").is_err());
        assert!(Json::parse("\"open").is_err());
        assert!(Json::parse(&"[".repeat(100)).is_err());
    }

    #[test]
    fn base64url_round_trips() {
        for bytes in [&b""[..], b"f", b"fo", b"foo", b"foob", b"fooba", b"foobar", &[0xfb, 0xff, 0xfe]] {
            let text = base64url_encode(bytes);
            assert!(!text.contains('='));
            assert_eq!(base64url_decode(&text).as_deref(), Some(bytes));
        }
        assert_eq!(base64url_encode(&[0xfb, 0xff, 0xfe]), "-__-");
        assert_eq!(base64url_decode("Zm9vYg==").as_deref(), Some(&b"foob"[..]));
        assert_eq!(base64url_decode("+//+").as_deref(), Some(&[0xfb, 0xff, 0xfe][..]));
        assert_eq!(base64url_decode("Z"), None);
        assert_eq!(base64url_decode("Zm9v!"), None);
    }

    #[test]
    fn creation_options_are_read() {
        let options = PasskeyCreationOptions::new(
            "example.com",
            "Example",
            "dXNlcg",
            "ana@example.com",
            "Ana",
            "Y2hhbGxlbmdl",
            &["Y3JlZA".to_string()],
        );
        let request = CreationRequest::from_json(options.json()).unwrap();
        assert_eq!(request.rp_id, "example.com");
        assert_eq!(request.challenge, b"challenge");
        assert_eq!(request.user_id, b"user");
        assert_eq!(request.user_name, "ana@example.com");
        assert_eq!(request.user_display_name.as_deref(), Some("Ana"));
        assert_eq!(request.exclude_credentials, vec![b"cred".to_vec()]);
        assert_eq!(request.user_verification, "preferred");
        assert_eq!(request.attestation, "none");
        assert!(matches!(
            CreationRequest::from_json("{\"rp\":{\"id\":\"a\"},\"user\":{\"name\":\"n\",\"id\":\"!\"},\"challenge\":\"YQ\"}"),
            Err(CredentialError::InvalidOptions(_))
        ));
    }

    #[test]
    fn request_options_are_read() {
        let options = PasskeyRequestOptions::new("example.com", "Y2hhbGxlbmdl", &["Y3JlZA".to_string()]);
        let request = AssertionRequest::from_json(options.json()).unwrap();
        assert_eq!(request.rp_id, "example.com");
        assert_eq!(request.challenge, b"challenge");
        assert_eq!(request.allow_credentials, vec![b"cred".to_vec()]);
        assert_eq!(request.user_verification, "preferred");
        assert!(matches!(AssertionRequest::from_json("{\"challenge\":\"YQ\"}"), Err(CredentialError::InvalidOptions(_))));
    }

    #[test]
    fn results_are_webauthn_json() {
        let created = registration(b"cred", b"{}", b"att", Some("platform"));
        assert_eq!(created.credential_id, "Y3JlZA");
        assert_eq!(Ok(()), created.validate());
        let json = Json::parse(&created.response_json).unwrap();
        assert_eq!(json.get("rawId").and_then(Json::as_str), Some("Y3JlZA"));
        assert_eq!(text_member(&json, &["response", "attestationObject"]), Some("YXR0"));
        assert_eq!(text_member(&json, &["authenticatorAttachment"]), Some("platform"));

        let signed = assertion(b"cred", b"{}", b"auth", b"sig", Some(b"user"), None);
        assert_eq!(signed.user_handle.as_deref(), Some("dXNlcg"));
        assert_eq!(Ok(()), signed.validate());
        let json = Json::parse(&signed.response_json).unwrap();
        assert_eq!(text_member(&json, &["response", "signature"]), Some("c2ln"));
        assert_eq!(text_member(&json, &["response", "userHandle"]), Some("dXNlcg"));
        assert_eq!(json.get("authenticatorAttachment"), None);

        let anonymous = assertion(b"cred", b"{}", b"auth", b"sig", Some(b""), None);
        assert_eq!(anonymous.user_handle, None);
        assert!(!anonymous.response_json.contains("userHandle"));
    }

    #[test]
    fn errors_map_to_credential_errors() {
        let domain = AUTHORIZATION_ERROR_DOMAIN;
        assert_eq!(credential_error(domain, 1001, String::new()), CredentialError::Cancelled);
        assert_eq!(credential_error(domain, 1003, String::new()), CredentialError::NoCredentials);
        assert_eq!(credential_error(domain, 1006, String::new()), CredentialError::AlreadyRegistered);
        assert_eq!(credential_error(domain, 1004, "domain".into()), CredentialError::Platform("domain".into()));
        assert_eq!(credential_error("NSCocoaErrorDomain", 1001, "x".into()), CredentialError::Platform("x".into()));
        assert_eq!(attachment_name(Some(0)), Some("platform"));
        assert_eq!(attachment_name(Some(1)), Some("cross-platform"));
        assert_eq!(attachment_name(None), None);
    }
}
