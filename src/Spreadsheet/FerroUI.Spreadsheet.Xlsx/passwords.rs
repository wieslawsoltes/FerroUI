//! The passwords that protect sheets and workbooks against changes. Nothing is encrypted with them.

use ferroui_openxml::password::{from_base64, hash, salt, to_base64, HashAlgorithm};
use ferroui_spreadsheet_core::worksheet::PasswordHash;

/// How often Excel repeats the hash.
const ROUNDS: u32 = 100_000;
/// Files that ask for more would keep the application busy for minutes.
const MOST_ROUNDS: u32 = 10_000_000;

/// The hash that a file gets for a password.
pub fn password_hash(password: &str) -> PasswordHash {
    let (algorithm, salt) = (HashAlgorithm::Sha512, salt());
    PasswordHash::Salted {
        algorithm: algorithm.name().into(),
        hash: to_base64(&hash(algorithm, password, &salt, ROUNDS)).into(),
        salt: to_base64(&salt).into(),
        spin_count: ROUNDS,
    }
}

/// Whether a password is the one of a hash. An algorithm that is not known accepts none.
pub fn is_password(known: &PasswordHash, password: &str) -> bool {
    match known {
        PasswordHash::Legacy(known) => legacy_hash(password) == *known,
        PasswordHash::Salted { algorithm, hash: known, salt, spin_count } => {
            let parts = (HashAlgorithm::parse(algorithm), from_base64(known), from_base64(salt));
            let (Some(algorithm), Some(known), Some(salt)) = parts else {
                return false;
            };
            *spin_count <= MOST_ROUNDS && hash(algorithm, password, &salt, *spin_count) == known
        }
    }
}

/// The 16 bits of Excel 2010 and before.
fn legacy_hash(password: &str) -> u16 {
    let turn = |hash: u16| ((hash >> 14) & 1) | ((hash << 1) & 0x7FFF);
    // Characters beyond Latin-1 had no defined form here.
    let bytes: Vec<u16> = password.chars().map(|letter| u16::from(u8::try_from(letter).unwrap_or(b'?'))).collect();
    let hash = bytes.iter().rev().fold(0, |hash, byte| turn(hash) ^ byte);
    if bytes.is_empty() {
        0
    } else {
        turn(hash) ^ bytes.len() as u16 ^ 0xCE4B
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_password_is_known_by_its_hash() {
        let hash = password_hash("Päss wörd");
        assert!(is_password(&hash, "Päss wörd") && !is_password(&hash, "Pass word"));
        let odd = PasswordHash::Salted { algorithm: "MD2".into(), hash: "AA==".into(), salt: "AA==".into(), spin_count: 1 };
        assert!(!is_password(&odd, ""));
    }

    #[test]
    fn short_hashes_are_those_of_old_files() {
        assert!(is_password(&PasswordHash::Legacy(0x83AF), "password"));
        assert!(is_password(&PasswordHash::Legacy(0xCBEB), "test"));
        assert!(!is_password(&PasswordHash::Legacy(0xCBEB), "Test"));
    }
}
