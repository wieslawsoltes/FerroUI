//! What protects a presentation. The password to open it encrypts the whole file. The password to
//! modify it and the mark that it is final only keep it from being changed by mistake: a program that
//! does not ask can change the file.

use super::Presentation;
use ferroui_openxml::password::{self, HashAlgorithm};
use ferroui_openxml::properties::{CustomProperties, CustomValue};
use ferroui_openxml::{Element, Error, Ns, Package, Result};
use ferroui_openxml_encryption::{decrypt, encrypt, is_encrypted, EncryptionError};
use std::fmt;
use std::sync::Arc;

/// The custom property of a presentation that is final, and what its status says then.
const FINAL: &str = "_MarkAsFinal";
const FINAL_STATUS: &str = "Final";
/// How often the hash of a new password is made again.
const ROUNDS: u32 = 100_000;
/// More rounds than any program asks for would only keep the user waiting.
const MOST_ROUNDS: u32 = 10_000_000;

/// A password that is not written into logs.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct Password(Arc<str>);

impl fmt::Debug for Password {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("Password(..)")
    }
}

/// The hash of a password, in the attributes of Office or in the ones of ISO/IEC 29500.
struct Verifier {
    algorithm: HashAlgorithm,
    salt: Vec<u8>,
    hash: Vec<u8>,
    rounds: u32,
}

impl Verifier {
    fn read(element: &Element) -> Option<Self> {
        let either = |names: [&str; 2]| names.into_iter().find_map(|name| element.attr(name));
        Some(Self {
            algorithm: HashAlgorithm::parse(either(["cryptAlgorithmSid", "algorithmName"])?.trim())?,
            salt: password::from_base64(either(["saltData", "saltValue"])?)?,
            hash: password::from_base64(either(["hashData", "hashValue"])?)?,
            rounds: either(["spinCount", "spinValue"])?.trim().parse().ok()?,
        })
    }

    fn accepts(&self, password: &str) -> bool {
        password::hash(self.algorithm, password, &self.salt, self.rounds.min(MOST_ROUNDS)) == self.hash
    }
}

/// Whether the properties of a file say that it is final.
pub(super) fn is_final(package: &Package) -> bool {
    let properties = CustomProperties::read(package).unwrap_or_default();
    matches!(properties.get(FINAL), Some(CustomValue::Boolean(true)))
}

impl Presentation {
    /// Opens a file that is encrypted. It is encrypted with the same password when it is saved.
    /// [`needs_password`](Self::needs_password) says whether a file is.
    pub fn open_with_password(bytes: &[u8], password: &str) -> std::result::Result<Self, EncryptionError> {
        let mut presentation = if crate::binary::is_binary(bytes) {
            crate::binary::open(bytes, Some(password)).map_err(crate::binary::OpenError::into_encryption)?
        } else {
            let opened = Self::open(decrypt(bytes, password)?);
            opened.map_err(|_| EncryptionError::Damaged("there is no presentation in it"))?
        };
        presentation.set_password(Some(password));
        Ok(presentation)
    }

    /// Whether a file can only be opened with a password.
    pub fn needs_password(bytes: &[u8]) -> bool {
        is_encrypted(bytes) || crate::binary::needs_password(bytes)
    }

    /// The password that is needed to open the file, when it has one.
    pub fn password(&self) -> Option<&str> {
        self.password.as_ref().map(|password| &*password.0)
    }

    /// Sets the password that is needed to open the file, which encrypts it, or takes it away.
    pub fn set_password(&mut self, password: Option<&str>) {
        self.password = password.filter(|password| !password.is_empty()).map(|password| Password(password.into()));
    }

    /// The bytes of a file in the form of the presentation, encrypted when it has a password.
    pub(super) fn file_of(&self, mut package: Package) -> Result<Vec<u8>> {
        if package.is_strict() != self.is_strict {
            package.set_strict(self.is_strict)?;
        }
        let archive = package.save()?;
        match self.password() {
            Some(password) => encrypt(&archive, password).map_err(|error| Error::Io(error.to_string())),
            None => Ok(archive),
        }
    }

    /// Whether a password is needed to change the presentation. Without it, it can be looked at.
    pub fn has_write_password(&self) -> bool {
        self.root().child_local("modifyVerifier").is_some()
    }

    /// Whether a password is the one to change the presentation with. Every one is when none was set.
    pub fn accepts_write_password(&self, password: &str) -> bool {
        let Some(element) = self.root().child_local("modifyVerifier") else { return true };
        Verifier::read(element).is_some_and(|verifier| verifier.accepts(password))
    }

    /// Sets the password to change the presentation with, or takes it away.
    pub fn set_write_password(&mut self, password: Option<&str>) {
        let verifier = password.filter(|password| !password.is_empty()).map(|password| {
            let algorithm = HashAlgorithm::Sha512;
            let salt = password::salt();
            let hash = password::hash(algorithm, password, &salt, ROUNDS);
            Element::new(Ns::P, "modifyVerifier")
                .with_attr("cryptProviderType", "rsaAES")
                .with_attr("cryptAlgorithmClass", "hash")
                .with_attr("cryptAlgorithmType", "typeAny")
                .with_attr("cryptAlgorithmSid", "14")
                .with_attr("spinCount", ROUNDS.to_string())
                .with_attr("saltData", password::to_base64(&salt))
                .with_attr("hashData", password::to_base64(&hash))
        });
        self.set_root_child("modifyVerifier", verifier);
    }

    /// Whether the author said that the presentation is finished.
    pub fn is_final(&self) -> bool {
        self.is_final
    }

    /// Says that the presentation is finished, or that it is not.
    pub fn set_final(&mut self, value: bool) {
        if self.is_final == value {
            return;
        }
        self.is_final = value;
        let mut custom = self.custom_properties();
        custom.items.retain(|(name, _)| !name.eq_ignore_ascii_case(FINAL));
        let mut properties = (*self.properties).clone();
        if value {
            custom.items.push((FINAL.into(), CustomValue::Boolean(true)));
            properties.content_status = Some(FINAL_STATUS.into());
        } else if properties.content_status.as_deref() == Some(FINAL_STATUS) {
            properties.content_status = None;
        }
        custom.write(Arc::make_mut(&mut self.package));
        self.set_properties(properties);
    }
}
