//! Agile encryption, the one of Office 2010 and later ([MS-OFFCRYPTO] 2.3.4.10 to 2.3.4.15).
//!
//! The archive is encrypted with a key that is random, and that key with one that is made of the
//! password.

use crate::cipher::{hash, keyed_hash, password_hash, sized, start_of, Cipher, BLOCK};
use crate::{is_same, random, random_list, EncryptionError, HashAlgorithm, Result};
use ferroui_openxml::Element;

/// What the archive is encrypted in pieces of.
const SEGMENT: usize = 4096;

/// Which key or start of a chain is made of a hash.
const VERIFIER: [u8; 8] = [0xFE, 0xA7, 0xD2, 0x76, 0x3B, 0x4B, 0x9E, 0x79];
const VERIFIER_HASH: [u8; 8] = [0xD7, 0xAA, 0x0F, 0x6D, 0x30, 0x61, 0x34, 0x4E];
const KEY: [u8; 8] = [0x14, 0x6E, 0x0B, 0xE7, 0xAB, 0xAC, 0xD0, 0xD6];
const INTEGRITY_KEY: [u8; 8] = [0x5F, 0xB2, 0xAD, 0x01, 0x0C, 0xB9, 0xE1, 0xF6];
const INTEGRITY_VALUE: [u8; 8] = [0xA0, 0x67, 0x7F, 0x02, 0xB2, 0x2C, 0x84, 0x33];

/// What the number of an attribute may not be above: nobody waits for more rounds.
const MAX_ROUNDS: u32 = 10_000_000;

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

fn to_base64(bytes: &[u8]) -> String {
    let mut text = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let number = chunk.iter().fold(0, |number, byte| number << 8 | u32::from(*byte)) << (8 * (3 - chunk.len()));
        for digit in 0..4 {
            let index = number >> (18 - 6 * digit) & 63;
            text.push(if digit <= chunk.len() { char::from(DIGITS[index as usize]) } else { '=' });
        }
    }
    text
}

fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut bytes = Vec::with_capacity(text.len() / 4 * 3);
    let (mut number, mut bits) = (0_u32, 0);
    for digit in text.bytes().filter(|byte| !byte.is_ascii_whitespace() && *byte != b'=') {
        let value = DIGITS.iter().position(|known| *known == digit)?;
        number = number << 6 | value as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            bytes.push((number >> bits) as u8);
        }
    }
    Some(bytes)
}

/// The size of the archive and its encrypted bytes.
pub(crate) fn split_package(package: &[u8]) -> Result<(usize, &[u8])> {
    let short = EncryptionError::Damaged("its content is too short");
    let (length, data) = package.split_first_chunk().ok_or(short)?;
    let length = usize::try_from(u64::from_le_bytes(*length));
    Ok((length.map_err(|_| EncryptionError::Damaged("its content has an impossible length"))?, data))
}

/// How something is encrypted: what the attributes of `keyData` and of `encryptedKey` say.
struct Form {
    salt: Vec<u8>,
    key_length: usize,
    hash: HashAlgorithm,
}

fn named<'e>(element: &'e Element, name: &str) -> Result<&'e Element> {
    element.child_local(name).ok_or(EncryptionError::Damaged("its description has gaps"))
}

fn attribute<'e>(element: &'e Element, name: &str) -> Result<&'e str> {
    element.attr(name).ok_or(EncryptionError::Damaged("its description has gaps"))
}

fn bytes_of(element: &Element, name: &str) -> Result<Vec<u8>> {
    from_base64(attribute(element, name)?).ok_or(EncryptionError::Damaged("its description is not text in Base64"))
}

/// The same for bytes that are encrypted: whole blocks of them.
fn blocks_of(element: &Element, name: &str) -> Result<Vec<u8>> {
    let bytes = bytes_of(element, name)?;
    if bytes.is_empty() || bytes.len() % BLOCK != 0 {
        return Err(EncryptionError::Damaged("a value of its description has the wrong length"));
    }
    Ok(bytes)
}

impl Form {
    fn read(element: &Element) -> Result<Self> {
        let (cipher, chaining) = (attribute(element, "cipherAlgorithm")?, attribute(element, "cipherChaining")?);
        if cipher != "AES" || chaining != "ChainingModeCBC" {
            return Err(EncryptionError::Unsupported(format!("the cipher {cipher} with {chaining}")));
        }
        let name = attribute(element, "hashAlgorithm")?;
        let hash = HashAlgorithm::parse(name);
        let key_bits: usize = attribute(element, "keyBits")?.parse().unwrap_or(0);
        if !matches!(key_bits, 128 | 192 | 256) {
            return Err(EncryptionError::Unsupported(format!("a key with {key_bits} bits")));
        }
        Ok(Self {
            salt: bytes_of(element, "saltValue")?,
            key_length: key_bits / 8,
            hash: hash.ok_or_else(|| EncryptionError::Unsupported(format!("the hash {name}")))?,
        })
    }

    fn new(salt: Vec<u8>, key_bits: u32, hash: HashAlgorithm) -> Self {
        Self { salt, key_length: key_bits as usize / 8, hash }
    }

    /// The attributes of the element, with the numbers in the order of Office.
    fn attributes(&self) -> String {
        format!(
            "saltSize=\"{}\" blockSize=\"{BLOCK}\" keyBits=\"{}\" hashSize=\"{}\" cipherAlgorithm=\"AES\" \
             cipherChaining=\"ChainingModeCBC\" hashAlgorithm=\"{}\" saltValue=\"{}\"",
            self.salt.len(),
            self.key_length * 8,
            hash(self.hash, &[]).len(),
            self.hash.name().replace('-', ""),
            to_base64(&self.salt),
        )
    }

    /// A cipher with a key that is made of the hash of the password.
    fn cipher_for(&self, password: &[u8], purpose: [u8; 8]) -> Result<Cipher> {
        Cipher::new(&sized(hash(self.hash, &[password, &purpose]), self.key_length, 0x36))
    }

    /// Where the chain begins for a piece of the archive, or for something else about it.
    fn start(&self, purpose: &[u8]) -> [u8; BLOCK] {
        start_of(&hash(self.hash, &[&self.salt, purpose]), 0x36)
    }
}

pub(crate) fn decrypt(info: &[u8], package: &[u8], password: &str) -> Result<Vec<u8>> {
    let text = info.get(4..).unwrap_or_default();
    let description = Element::parse_bytes(text).map_err(|_| EncryptionError::Damaged("its description cannot be read"))?;
    let archive = Form::read(named(&description, "keyData")?)?;
    let encryptors = named(&description, "keyEncryptors")?.elements();
    let mut keys = encryptors.filter_map(|encryptor| encryptor.child_local("encryptedKey"));
    // The one of a certificate has no rounds.
    let Some(own) = keys.find(|key| key.attr("spinCount").is_some()) else {
        return Err(EncryptionError::Unsupported("a certificate".into()));
    };
    let form = Form::read(own)?;
    let rounds: u32 = attribute(own, "spinCount")?.parse().unwrap_or(u32::MAX);
    if rounds > MAX_ROUNDS {
        return Err(EncryptionError::Damaged("the password is hashed too often"));
    }
    let hashed = password_hash(form.hash, password, &form.salt, rounds);
    let start = start_of(&form.salt, 0x36);
    let open = |name: &str, purpose: [u8; 8]| -> Result<Vec<u8>> {
        let mut value = blocks_of(own, name)?;
        form.cipher_for(&hashed, purpose)?.decrypt_chain(start, &mut value);
        Ok(value)
    };
    let mut verifier = open("encryptedVerifierHashInput", VERIFIER)?;
    verifier.truncate(form.salt.len());
    let expected = open("encryptedVerifierHashValue", VERIFIER_HASH)?;
    let known = hash(form.hash, &[&verifier]);
    if !is_same(&known, expected.get(..known.len()).unwrap_or_default()) {
        return Err(EncryptionError::WrongPassword);
    }
    let key = open("encryptedKeyValue", KEY)?;
    let long = EncryptionError::Damaged("its key is too short");
    let cipher = Cipher::new(key.get(..archive.key_length).ok_or(long)?)?;

    if let Some(integrity) = description.child_local("dataIntegrity") {
        let open = |name: &str, purpose: [u8; 8]| -> Result<Vec<u8>> {
            let mut value = blocks_of(integrity, name)?;
            cipher.decrypt_chain(archive.start(&purpose), &mut value);
            value.truncate(known_length(archive.hash));
            Ok(value)
        };
        let (key, value) = (open("encryptedHmacKey", INTEGRITY_KEY)?, open("encryptedHmacValue", INTEGRITY_VALUE)?);
        if !is_same(&keyed_hash(archive.hash, &key, package), &value) {
            return Err(EncryptionError::Damaged("its content was changed"));
        }
    }

    let (length, data) = split_package(package)?;
    let mut data = data.to_vec();
    for (number, segment) in data.chunks_mut(SEGMENT).enumerate() {
        cipher.decrypt_chain(archive.start(&(number as u32).to_le_bytes()), segment);
    }
    if data.len() < length {
        return Err(EncryptionError::Damaged("its content is too short"));
    }
    data.truncate(length);
    Ok(data)
}

fn known_length(algorithm: HashAlgorithm) -> usize {
    hash(algorithm, &[]).len()
}

pub(crate) fn encrypt(
    archive: &[u8],
    password: &str,
    key_bits: u32,
    algorithm: HashAlgorithm,
    rounds: u32,
) -> Result<(Vec<u8>, Vec<u8>)> {
    if !matches!(key_bits, 128 | 192 | 256) {
        return Err(EncryptionError::Unsupported(format!("a key with {key_bits} bits")));
    }
    let rounds = rounds.min(MAX_ROUNDS);
    let form = Form::new(random::<BLOCK>()?.to_vec(), key_bits, algorithm);
    let own = Form::new(random::<BLOCK>()?.to_vec(), key_bits, algorithm);
    let key = random_list(form.key_length)?;
    let cipher = Cipher::new(&key)?;

    let mut package = Vec::with_capacity(archive.len() + 8 + BLOCK);
    package.extend((archive.len() as u64).to_le_bytes());
    package.extend(archive);
    package.resize(8 + archive.len().next_multiple_of(BLOCK), 0);
    for (number, segment) in package[8..].chunks_mut(SEGMENT).enumerate() {
        cipher.encrypt_chain(form.start(&(number as u32).to_le_bytes()), segment);
    }

    let whole = |value: Vec<u8>| {
        let length = value.len().next_multiple_of(BLOCK);
        sized(value, length, 0)
    };
    let integrity_key = random_list(known_length(algorithm))?;
    let integrity = keyed_hash(algorithm, &integrity_key, &package);
    let close = |value: Vec<u8>, purpose: [u8; 8]| {
        let mut value = whole(value);
        cipher.encrypt_chain(form.start(&purpose), &mut value);
        to_base64(&value)
    };
    let (integrity_key, integrity) = (close(integrity_key, INTEGRITY_KEY), close(integrity, INTEGRITY_VALUE));

    let hashed = password_hash(algorithm, password, &own.salt, rounds);
    let close = |value: Vec<u8>, purpose: [u8; 8]| -> Result<String> {
        let mut value = whole(value);
        own.cipher_for(&hashed, purpose)?.encrypt_chain(start_of(&own.salt, 0x36), &mut value);
        Ok(to_base64(&value))
    };
    let verifier = random::<BLOCK>()?.to_vec();
    let verifier_hash = close(hash(algorithm, &[&verifier]), VERIFIER_HASH)?;
    let (verifier, key) = (close(verifier, VERIFIER)?, close(key, KEY)?);

    let text = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\r\n\
         <encryption xmlns=\"http://schemas.microsoft.com/office/2006/encryption\" \
         xmlns:p=\"http://schemas.microsoft.com/office/2006/keyEncryptor/password\" \
         xmlns:c=\"http://schemas.microsoft.com/office/2006/keyEncryptor/certificate\">\
         <keyData {}/>\
         <dataIntegrity encryptedHmacKey=\"{integrity_key}\" encryptedHmacValue=\"{integrity}\"/>\
         <keyEncryptors><keyEncryptor uri=\"http://schemas.microsoft.com/office/2006/keyEncryptor/password\">\
         <p:encryptedKey spinCount=\"{rounds}\" {} encryptedVerifierHashInput=\"{verifier}\" \
         encryptedVerifierHashValue=\"{verifier_hash}\" encryptedKeyValue=\"{key}\"/>\
         </keyEncryptor></keyEncryptors></encryption>",
        form.attributes(),
        own.attributes(),
    );
    let mut info = vec![4, 0, 4, 0, 0x40, 0, 0, 0];
    info.extend(text.into_bytes());
    Ok((info, package))
}
