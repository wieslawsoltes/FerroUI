//! The hashes of passwords that protect documents, sheets and presentations against changes
//! (ECMA-376 Part 1, 17.15.1.29, 18.2.29 and 19.2.1.19). They do not encrypt anything.

use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};
use std::hash::{BuildHasher, Hasher};

/// The hash function of a password.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum HashAlgorithm {
    Sha1,
    Sha256,
    Sha384,
    #[default]
    Sha512,
}

impl HashAlgorithm {
    /// The algorithm of a name such as `SHA-512`, or of a number of the older attributes.
    pub fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "SHA-1" | "SHA1" | "4" => Self::Sha1,
            "SHA-256" | "SHA256" | "12" => Self::Sha256,
            "SHA-384" | "SHA384" | "13" => Self::Sha384,
            "SHA-512" | "SHA512" | "14" => Self::Sha512,
            _ => return None,
        })
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Sha1 => "SHA-1",
            Self::Sha256 => "SHA-256",
            Self::Sha384 => "SHA-384",
            Self::Sha512 => "SHA-512",
        }
    }

    fn digest(self, parts: [&[u8]; 2]) -> Vec<u8> {
        fn run<D: Digest>(parts: [&[u8]; 2]) -> Vec<u8> {
            let mut hash = D::new();
            for part in parts {
                hash.update(part);
            }
            hash.finalize().to_vec()
        }
        match self {
            Self::Sha1 => run::<Sha1>(parts),
            Self::Sha256 => run::<Sha256>(parts),
            Self::Sha384 => run::<Sha384>(parts),
            Self::Sha512 => run::<Sha512>(parts),
        }
    }
}

/// The hash of a password: of the salt and its UTF-16 text, and then again and again of the hash
/// and the number of the round.
pub fn hash(algorithm: HashAlgorithm, password: &str, salt: &[u8], rounds: u32) -> Vec<u8> {
    let text: Vec<u8> = password.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut hash = algorithm.digest([salt, &text]);
    for round in 0..rounds {
        hash = algorithm.digest([&hash, &round.to_le_bytes()]);
    }
    hash
}

/// The key that Word makes of a password before it hashes it: the one of its older files, as
/// eight hexadecimal digits.
pub fn word_key(password: &str) -> String {
    const FIRST: [u16; 15] = [
        0xE1F0, 0x1D0F, 0xCC9C, 0x84C0, 0x110C, 0x0E10, 0xF1CE, 0x313E, 0x1872, 0xE139, 0xD40F, 0x84F9, 0x280C,
        0xA96A, 0x4EC3,
    ];
    const BITS: [[u16; 7]; 15] = [
        [0xAEFC, 0x4DD9, 0x9BB2, 0x2745, 0x4E8A, 0x9D14, 0x2A09],
        [0x7B61, 0xF6C2, 0xFDA5, 0xEB6B, 0xC6F7, 0x9DCF, 0x2BBF],
        [0x4563, 0x8AC6, 0x05AD, 0x0B5A, 0x16B4, 0x2D68, 0x5AD0],
        [0x0375, 0x06EA, 0x0DD4, 0x1BA8, 0x3750, 0x6EA0, 0xDD40],
        [0xD849, 0xA0B3, 0x5147, 0xA28E, 0x553D, 0xAA7A, 0x44D5],
        [0x6F45, 0xDE8A, 0xAD35, 0x4A4B, 0x9496, 0x390D, 0x721A],
        [0xEB23, 0xC667, 0x9CEF, 0x29FF, 0x53FE, 0xA7FC, 0x5FD9],
        [0x47D3, 0x8FA6, 0x0F6D, 0x1EDA, 0x3DB4, 0x7B68, 0xF6D0],
        [0xB861, 0x60E3, 0xC1C6, 0x93AD, 0x377B, 0x6EF6, 0xDDEC],
        [0x45A0, 0x8B40, 0x06A1, 0x0D42, 0x1A84, 0x3508, 0x6A10],
        [0xAA51, 0x4483, 0x8906, 0x022D, 0x045A, 0x08B4, 0x1168],
        [0x76B4, 0xED68, 0xCAF1, 0x85C3, 0x1BA7, 0x374E, 0x6E9C],
        [0x3730, 0x6E60, 0xDCC0, 0xA9A1, 0x4363, 0x86C6, 0x1DAD],
        [0x3331, 0x6662, 0xCCC4, 0x89A9, 0x0373, 0x06E6, 0x0DCC],
        [0x1021, 0x2042, 0x4084, 0x8108, 0x1231, 0x2462, 0x48C4],
    ];
    let bytes: Vec<u8> = password
        .encode_utf16()
        .take(15)
        .map(|unit| match unit.to_le_bytes() {
            [0, high] => high,
            [low, _] => low,
        })
        .collect();
    let Some(first) = bytes.len().checked_sub(1) else {
        return "00000000".into();
    };
    let mut high = FIRST[first];
    for (index, byte) in bytes.iter().enumerate() {
        for (bit, value) in BITS[15 - bytes.len() + index].iter().enumerate() {
            if byte & (1 << bit) != 0 {
                high ^= value;
            }
        }
    }
    let turn = |low: u16| ((low >> 14) & 1) | ((low << 1) & 0x7FFF);
    let low = bytes.iter().rev().fold(0, |low, byte| turn(low) ^ u16::from(*byte));
    let low = turn(low) ^ bytes.len() as u16 ^ 0xCE4B;
    let key = (u32::from(high) << 16) | u32::from(low);
    key.to_le_bytes().iter().map(|byte| format!("{byte:02X}")).collect()
}

/// Sixteen bytes that are different each time.
pub fn salt() -> [u8; 16] {
    let mut salt = [0; 16];
    for half in salt.chunks_mut(8) {
        // The keys of a new state are random.
        let state = std::collections::hash_map::RandomState::new().build_hasher().finish();
        half.copy_from_slice(&state.to_le_bytes());
    }
    salt
}

const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn to_base64(data: &[u8]) -> String {
    let mut text = String::with_capacity(data.len().div_ceil(3) * 4);
    for group in data.chunks(3) {
        let at = |index: usize| u32::from(group.get(index).copied().unwrap_or(0));
        let bits = at(0) << 16 | at(1) << 8 | at(2);
        for digit in 0..4 {
            if digit <= group.len() {
                text.push(DIGITS[(bits >> (18 - 6 * digit) & 63) as usize] as char);
            } else {
                text.push('=');
            }
        }
    }
    text
}

/// The data of a base 64 text; absent when it is none. White space does not count.
pub fn from_base64(text: &str) -> Option<Vec<u8>> {
    let mut data = Vec::with_capacity(text.len() / 4 * 3);
    let (mut bits, mut count) = (0_u32, 0);
    for byte in text.bytes().filter(|byte| !byte.is_ascii_whitespace() && *byte != b'=') {
        let digit = DIGITS.iter().position(|digit| *digit == byte)?;
        bits = bits << 6 | digit as u32;
        count += 6;
        if count >= 8 {
            count -= 8;
            data.push((bits >> count) as u8);
        }
    }
    Some(data)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base_64_goes_both_ways() {
        for (data, text) in [("", ""), ("f", "Zg=="), ("fo", "Zm8="), ("foo", "Zm9v"), ("foobar", "Zm9vYmFy")] {
            assert_eq!(to_base64(data.as_bytes()), text);
            assert_eq!(from_base64(text).as_deref(), Some(data.as_bytes()));
        }
        assert_eq!(from_base64("a*b"), None);
    }

    #[test]
    fn a_word_key_is_that_of_the_older_files() {
        // The example of ECMA-376 Part 4, 14.7.1: the key of "Example" is 0x64CEED7E.
        assert_eq!(word_key("Example"), "7EEDCE64");
        assert_eq!(word_key(""), "00000000");
    }

    #[test]
    fn hashes_depend_on_everything() {
        let one = hash(HashAlgorithm::Sha512, "secret", b"salt", 10);
        assert_eq!(one.len(), 64);
        assert_ne!(one, hash(HashAlgorithm::Sha512, "secret", b"salt", 11));
        assert_ne!(one, hash(HashAlgorithm::Sha512, "secret", b"Salt", 10));
        assert_ne!(one, hash(HashAlgorithm::Sha512, "Secret", b"salt", 10));
        assert_ne!(salt(), salt());
    }
}
