//! Passkeys through the credential service of the platform (#1821): Credential Manager on Android,
//! AuthenticationServices on iOS and macOS, `webauthn.h` on Windows and `navigator.credentials` in
//! the browser (docs/porting/native-os-integration.md). An optional feature of the platform
//! implementation of a top level, which `CredentialManager` of the controls uses; a platform
//! without it (Linux) answers "not supported".
//!
//! The options and the results are the JSON shapes of WebAuthn Level 3
//! (`PublicKeyCredentialCreationOptionsJSON`, `PublicKeyCredentialRequestOptionsJSON`,
//! `RegistrationResponseJSON`, `AuthenticationResponseJSON`): what a relying party's server
//! produces and verifies, what Android's Credential Manager and the browser take as they are, and
//! what the Apple and Windows implementations read their fields from. Binary members (the
//! challenge, the user handle, the credential ids) are base64url without padding.

use crate::input::LocalBoxFuture;
use std::fmt;

/// Writes `text` as a JSON string.
fn json_string(text: &str) -> String {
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

/// Whether `text` is base64url without padding: the encoding of the binary members.
fn is_base64url(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
}

/// Whether `json` looks like a JSON object: what the core checks before handing it to the
/// platform, which parses it.
fn is_json_object(json: &str) -> bool {
    let trimmed = json.trim();
    trimmed.starts_with('{') && trimmed.ends_with('}')
}

/// The descriptor of a credential in an allow or exclude list.
fn credential_descriptors(ids: &[String]) -> String {
    let items: Vec<String> =
        ids.iter().map(|id| format!("{{\"type\":\"public-key\",\"id\":{}}}", json_string(id))).collect();
    format!("[{}]", items.join(","))
}

/// The options of a passkey registration (`navigator.credentials.create({ publicKey })`): the
/// WebAuthn `PublicKeyCredentialCreationOptionsJSON`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasskeyCreationOptions {
    json: String,
}

impl PasskeyCreationOptions {
    /// The options as the relying party's server sent them (a `PublicKeyCredentialCreationOptionsJSON`).
    pub fn from_json(json: impl Into<String>) -> Self {
        Self { json: json.into() }
    }

    /// The options of a discoverable passkey (a resident key, with user verification preferred,
    /// ES256 then RS256, no attestation) for the user `user_name` of the relying party `rp_id`.
    /// `user_id` and `challenge` are base64url without padding; `exclude_credentials` are the ids
    /// of the user's passkeys already registered, which the platform will not create again.
    pub fn new(
        rp_id: &str,
        rp_name: &str,
        user_id: &str,
        user_name: &str,
        user_display_name: &str,
        challenge: &str,
        exclude_credentials: &[String],
    ) -> Self {
        let json = format!(
            "{{\"rp\":{{\"id\":{},\"name\":{}}},\"user\":{{\"id\":{},\"name\":{},\"displayName\":{}}},\
             \"challenge\":{},\"pubKeyCredParams\":[{{\"type\":\"public-key\",\"alg\":-7}},{{\"type\":\"public-key\",\"alg\":-257}}],\
             \"timeout\":60000,\"excludeCredentials\":{},\
             \"authenticatorSelection\":{{\"residentKey\":\"required\",\"requireResidentKey\":true,\"userVerification\":\"preferred\"}},\
             \"attestation\":\"none\"}}",
            json_string(rp_id),
            json_string(rp_name),
            json_string(user_id),
            json_string(user_name),
            json_string(user_display_name),
            json_string(challenge),
            credential_descriptors(exclude_credentials),
        );
        Self { json }
    }

    /// The options as JSON.
    pub fn json(&self) -> &str {
        &self.json
    }

    /// Checks what the core can check before the platform parses the options.
    pub fn validate(&self) -> Result<(), CredentialError> {
        if !is_json_object(&self.json) {
            return Err(CredentialError::InvalidOptions("the creation options are not a JSON object".into()));
        }
        for member in ["\"rp\"", "\"user\"", "\"challenge\""] {
            if !self.json.contains(member) {
                return Err(CredentialError::InvalidOptions(format!("the creation options have no {member}")));
            }
        }
        Ok(())
    }
}

/// The options of a passkey sign-in (`navigator.credentials.get({ publicKey })`): the WebAuthn
/// `PublicKeyCredentialRequestOptionsJSON`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasskeyRequestOptions {
    json: String,
}

impl PasskeyRequestOptions {
    /// The options as the relying party's server sent them (a `PublicKeyCredentialRequestOptionsJSON`).
    pub fn from_json(json: impl Into<String>) -> Self {
        Self { json: json.into() }
    }

    /// The options of a sign-in to the relying party `rp_id` with user verification preferred.
    /// `challenge` is base64url without padding; `allow_credentials` are the ids of the passkeys
    /// the server accepts, empty to let the user choose any passkey of the relying party (a
    /// discoverable credential).
    pub fn new(rp_id: &str, challenge: &str, allow_credentials: &[String]) -> Self {
        let json = format!(
            "{{\"rpId\":{},\"challenge\":{},\"timeout\":60000,\"allowCredentials\":{},\"userVerification\":\"preferred\"}}",
            json_string(rp_id),
            json_string(challenge),
            credential_descriptors(allow_credentials),
        );
        Self { json }
    }

    /// The options as JSON.
    pub fn json(&self) -> &str {
        &self.json
    }

    /// Checks what the core can check before the platform parses the options.
    pub fn validate(&self) -> Result<(), CredentialError> {
        if !is_json_object(&self.json) {
            return Err(CredentialError::InvalidOptions("the request options are not a JSON object".into()));
        }
        if !self.json.contains("\"challenge\"") {
            return Err(CredentialError::InvalidOptions("the request options have no \"challenge\"".into()));
        }
        Ok(())
    }
}

/// A passkey the platform created: the WebAuthn `RegistrationResponseJSON` the relying party's
/// server verifies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasskeyRegistration {
    /// The id of the credential, base64url.
    pub credential_id: String,
    /// The response as JSON.
    pub response_json: String,
}

/// A sign-in the platform made with a passkey: the WebAuthn `AuthenticationResponseJSON` the
/// relying party's server verifies.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PasskeyAssertion {
    /// The id of the credential that signed, base64url.
    pub credential_id: String,
    /// The user handle of the credential, base64url, when the platform gives it (a discoverable
    /// credential).
    pub user_handle: Option<String>,
    /// The response as JSON.
    pub response_json: String,
}

impl PasskeyRegistration {
    /// Checks the shape of what a platform implementation returns.
    pub fn validate(&self) -> Result<(), CredentialError> {
        if !is_base64url(&self.credential_id) || !is_json_object(&self.response_json) {
            return Err(CredentialError::Platform("the platform returned a malformed registration".into()));
        }
        Ok(())
    }
}

impl PasskeyAssertion {
    /// Checks the shape of what a platform implementation returns.
    pub fn validate(&self) -> Result<(), CredentialError> {
        let user_handle_ok = self.user_handle.as_deref().is_none_or(is_base64url);
        if !is_base64url(&self.credential_id) || !user_handle_ok || !is_json_object(&self.response_json) {
            return Err(CredentialError::Platform("the platform returned a malformed assertion".into()));
        }
        Ok(())
    }
}

/// Why a passkey operation did not complete.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum CredentialError {
    /// The top level has no credential service of the platform (Linux, or a system too old).
    NotSupported,
    /// The user closed the credential UI.
    Cancelled,
    /// No passkey of the relying party matches the request.
    NoCredentials,
    /// A passkey in the exclude list already exists on the authenticator.
    AlreadyRegistered,
    /// The options are not ones the platform takes; why.
    InvalidOptions(String),
    /// The platform failed; its message.
    Platform(String),
}

impl fmt::Display for CredentialError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotSupported => f.write_str("the platform has no passkey service"),
            Self::Cancelled => f.write_str("the user cancelled"),
            Self::NoCredentials => f.write_str("no passkey matches the request"),
            Self::AlreadyRegistered => f.write_str("the passkey is already registered"),
            Self::InvalidOptions(message) => write!(f, "invalid passkey options: {message}"),
            Self::Platform(message) => write!(f, "the passkey service failed: {message}"),
        }
    }
}

impl std::error::Error for CredentialError {}

/// The credential service of the platform, an optional feature of the platform implementation of a
/// top level: the platform shows its own UI (account chooser, biometric prompt) anchored to the
/// window; FerroUI draws none.
pub trait ICredentialImpl {
    /// Whether the system has a passkey service (the version of Android or Windows, a browser with
    /// WebAuthn). `true` by default.
    fn is_supported(&self) -> bool {
        true
    }

    /// Creates a passkey (`navigator.credentials.create`). Called on the UI thread, within the
    /// user's gesture where the application called from one (the browser needs it).
    fn create_passkey(&self, options: PasskeyCreationOptions) -> LocalBoxFuture<Result<PasskeyRegistration, CredentialError>>;

    /// Signs in with a passkey (`navigator.credentials.get`). Called on the UI thread, within the
    /// user's gesture where the application called from one.
    fn get_passkey(&self, options: PasskeyRequestOptions) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>>;

    /// Whether the platform lists passkeys in the autofill suggestions of a sign-in field
    /// (conditional mediation; `PublicKeyCredential.isConditionalMediationAvailable` in the
    /// browser). `false` by default.
    fn is_conditional_mediation_available(&self) -> LocalBoxFuture<bool> {
        Box::pin(std::future::ready(false))
    }

    /// Signs in with a passkey the user picks from the autofill suggestions of a sign-in field of
    /// the top level (`navigator.credentials.get({ mediation: "conditional" })`). Shows no UI of
    /// its own and needs no gesture: started when the sign-in form is shown, it waits until the
    /// user picks a passkey. At most one waits per top level: a new one, a `create_passkey` or a
    /// `get_passkey` ends the one that waits with [`CredentialError::Cancelled`], and dropping the
    /// future ends it as well. [`CredentialError::NotSupported`] by default.
    fn get_passkey_conditional(
        &self,
        _options: PasskeyRequestOptions,
    ) -> LocalBoxFuture<Result<PasskeyAssertion, CredentialError>> {
        Box::pin(std::future::ready(Err(CredentialError::NotSupported)))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strings_are_escaped_in_the_json_of_the_options() {
        assert_eq!(json_string("a\"b\\c\n\u{1}"), "\"a\\\"b\\\\c\\n\\u0001\"");
        let options = PasskeyCreationOptions::new(
            "example.com",
            "Example \"Shop\"",
            "dXNlcg",
            "ana@example.com",
            "Ana",
            "Y2hhbGxlbmdl",
            &["Y3JlZA".to_string()],
        );
        assert!(options.json().contains("\"rp\":{\"id\":\"example.com\",\"name\":\"Example \\\"Shop\\\"\"}"));
        assert!(options.json().contains("\"excludeCredentials\":[{\"type\":\"public-key\",\"id\":\"Y3JlZA\"}]"));
        assert!(options.json().contains("\"residentKey\":\"required\""));
        assert_eq!(Ok(()), options.validate());

        let request = PasskeyRequestOptions::new("example.com", "Y2hhbGxlbmdl", &[]);
        assert_eq!(
            request.json(),
            "{\"rpId\":\"example.com\",\"challenge\":\"Y2hhbGxlbmdl\",\"timeout\":60000,\"allowCredentials\":[],\"userVerification\":\"preferred\"}"
        );
        assert_eq!(Ok(()), request.validate());
    }

    #[test]
    fn options_without_their_required_members_are_invalid() {
        assert!(matches!(PasskeyCreationOptions::from_json("[]").validate(), Err(CredentialError::InvalidOptions(_))));
        assert!(matches!(
            PasskeyCreationOptions::from_json("{\"rp\":{},\"user\":{}}").validate(),
            Err(CredentialError::InvalidOptions(_))
        ));
        assert!(matches!(PasskeyRequestOptions::from_json("{}").validate(), Err(CredentialError::InvalidOptions(_))));
    }

    #[test]
    fn results_are_checked_for_their_shape() {
        let registration = PasskeyRegistration { credential_id: "abc-_1".into(), response_json: "{}".into() };
        assert_eq!(Ok(()), registration.validate());
        let bad = PasskeyRegistration { credential_id: "a+b/".into(), response_json: "{}".into() };
        assert!(bad.validate().is_err());
        let assertion =
            PasskeyAssertion { credential_id: "abc".into(), user_handle: Some("dXNlcg".into()), response_json: "{}".into() };
        assert_eq!(Ok(()), assertion.validate());
        let bad = PasskeyAssertion { credential_id: "abc".into(), user_handle: Some("=".into()), response_json: "{}".into() };
        assert!(bad.validate().is_err());
    }
}
