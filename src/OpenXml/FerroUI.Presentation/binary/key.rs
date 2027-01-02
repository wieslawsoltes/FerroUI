//! Files of the binary format with a password: RC4 with a key of the cryptographic interface of
//! Windows ([MS-OFFCRYPTO] 2.3.5). It protects nothing any more, and is only read here: a file that
//! is saved has the encryption of today.

use super::record::{u32_at, Reader};
use ferroui_openxml_encryption::EncryptionError;
use sha1::{Digest, Sha1};

/// The password of files that are only protected against changes: programs encrypt them with it, and
/// open them without a question ([MS-OFFCRYPTO] 2.4.2.3).
const DEFAULT_PASSWORD: &str = "/01Hannes Ruescher/01";
const RC4: u32 = 0x6801;
const VERIFIER: usize = 16;
const HASH: usize = 20;

/// What the parts of a file are decrypted with.
pub(super) struct LegacyKey {
    hash: [u8; HASH],
    /// How many bytes the key of a part has.
    length: usize,
}

impl LegacyKey {
    /// The key of a file, from what the file says about its encryption.
    pub fn open(info: &[u8], password: Option<&str>) -> Result<Self, EncryptionError> {
        let short = || EncryptionError::Damaged("its description is too short");
        let mut info = Reader::new(info);
        let _version_and_flags = info.take(8).ok_or_else(short)?;
        let header_size = info.u32().ok_or_else(short)? as usize;
        let header = info.take(header_size).ok_or_else(short)?;
        let (algorithm, bits) = (u32_at(header, 8), u32_at(header, 16));
        if algorithm != RC4 {
            return Err(EncryptionError::Unsupported(format!("the cipher {algorithm:#x}")));
        }
        let salt_size = info.u32().ok_or_else(short)? as usize;
        let salt = info.take(salt_size).ok_or_else(short)?;
        let verifier = info.take(VERIFIER).ok_or_else(short)?;
        let _hash_size = info.u32();
        let expected = info.take(HASH).ok_or_else(short)?;
        let length = if bits == 0 { 5 } else { (bits as usize / 8).clamp(5, 16) };
        let accepted = |password: &str| {
            let text: Vec<u8> = password.encode_utf16().flat_map(u16::to_le_bytes).collect();
            let hash = Sha1::new().chain_update(salt).chain_update(text).finalize().into();
            let key = Self { hash, length };
            // Both are encrypted after each other.
            let data = key.decrypt(0, &[verifier, expected].concat());
            let (verifier, expected) = data.split_at(VERIFIER);
            (Sha1::digest(verifier)[..] == *expected).then_some(key)
        };
        let passwords = password.into_iter().chain([DEFAULT_PASSWORD]);
        passwords.into_iter().find_map(accepted).ok_or(EncryptionError::WrongPassword)
    }

    /// A new key for a password, and what a file says about it.
    #[cfg(test)]
    pub fn protect(password: &str) -> (Self, Vec<u8>) {
        let salt = [7; 16];
        let text: Vec<u8> = password.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let key = Self { hash: Sha1::new().chain_update(salt).chain_update(text).finalize().into(), length: 16 };
        let verifier = [3; VERIFIER];
        let both = key.decrypt(0, &[&verifier[..], &Sha1::digest(verifier)[..]].concat());
        let header = [0, 0, RC4, 0x8004, 128, 1, 0, 0].map(u32::to_le_bytes).concat();
        let size = (header.len() as u32).to_le_bytes();
        let (salt_size, hash_size) = (16_u32.to_le_bytes(), (HASH as u32).to_le_bytes());
        let (verifier, hash) = both.split_at(VERIFIER);
        let parts = [&[0; 8][..], &size, &header, &salt_size, &salt, verifier, &hash_size, hash];
        (key, parts.concat())
    }

    /// Decrypts a part, each of which has a key of its own.
    pub fn decrypt(&self, part: u32, data: &[u8]) -> Vec<u8> {
        let hash = Sha1::new().chain_update(self.hash).chain_update(part.to_le_bytes()).finalize();
        let mut key = [0; 16];
        key[..self.length].copy_from_slice(&hash[..self.length]);
        // Only the shortest key is filled up with zeros.
        rc4(if self.length == 5 { &key } else { &key[..self.length] }, data)
    }
}

/// The cipher RC4, which is the same in both directions.
fn rc4(key: &[u8], data: &[u8]) -> Vec<u8> {
    let mut state: [u8; 256] = std::array::from_fn(|index| index as u8);
    let mut other = 0_u8;
    for index in 0..state.len() {
        other = other.wrapping_add(state[index]).wrapping_add(key[index % key.len()]);
        state.swap(index, usize::from(other));
    }
    let (mut index, mut other) = (0_u8, 0_u8);
    let mut next = || {
        index = index.wrapping_add(1);
        other = other.wrapping_add(state[usize::from(index)]);
        state.swap(usize::from(index), usize::from(other));
        state[usize::from(state[usize::from(index)].wrapping_add(state[usize::from(other)]))]
    };
    data.iter().map(|byte| byte ^ next()).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_cipher_is_the_known_one() {
        // The well-known examples of the cipher.
        assert_eq!(rc4(b"Key", b"Plaintext"), [0xBB, 0xF3, 0x16, 0xE8, 0xD9, 0x40, 0xAF, 0x0A, 0xD3]);
        assert_eq!(rc4(b"Wiki", &rc4(b"Wiki", b"pedia")), b"pedia");
        assert!(LegacyKey::open(&[0; 20], Some("secret")).is_err());
    }
}
