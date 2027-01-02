//! Office files with a password to open them ([MS-OFFCRYPTO], [MS-CFB]).
//!
//! An encrypted `.docx`, `.xlsx` or `.pptx` is no ZIP archive. It is a [`compound`] file with the
//! encrypted archive in one of its streams, and how it was encrypted in another:
//!
//! ```
//! # fn main() -> Result<(), ferroui_openxml_encryption::EncryptionError> {
//! use ferroui_openxml_encryption::{decrypt, encrypt, is_encrypted};
//!
//! let archive = b"PK... the bytes of a workbook".to_vec();
//! let file = encrypt(&archive, "a password")?;
//! assert!(is_encrypted(&file));
//! assert_eq!(decrypt(&file, "a password")?, archive);
//! assert!(decrypt(&file, "another one").is_err());
//! # Ok(())
//! # }
//! ```
//!
//! Both ways of encryption that Office has for these files are read and written: agile encryption
//! (Office 2010 and later) and standard encryption (Office 2007). Files that are protected by a
//! server for rights management, or with a certificate only, cannot be opened with a password.
//!
//! The files of other programs that are embedded in documents, workbooks and presentations are in
//! compound files too: [`embedded`] reads and makes them.
//!
//! The crate has no dependency on the UI crates.

#![forbid(unsafe_code)]

mod agile;
mod cipher;
pub mod compound;
mod data_spaces;
pub mod embedded;
mod standard;
#[cfg(test)]
mod tests;

use compound::{CompoundFile, CompoundWriter};
pub use ferroui_openxml::password::HashAlgorithm;
use std::fmt;

/// The password of workbooks that were only protected against changes: Excel encrypts them, and
/// opens them without a question.
pub const WORKBOOK_DEFAULT_PASSWORD: &str = "VelvetSweatshop";

const INFO: &str = "EncryptionInfo";
const PACKAGE: &str = "EncryptedPackage";

/// Why a file cannot be opened or written.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum EncryptionError {
    /// The file is not encrypted, or it is no Office file.
    NotEncrypted,
    WrongPassword,
    /// What the file is encrypted with and this crate cannot open.
    Unsupported(String),
    Damaged(&'static str),
    /// The file is larger than a compound file can be.
    TooLarge,
    /// The system has no random numbers.
    Random(String),
}

impl fmt::Display for EncryptionError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NotEncrypted => f.write_str("the file is not encrypted"),
            Self::WrongPassword => f.write_str("the password is not correct"),
            Self::Unsupported(what) => write!(f, "the file is protected by {what}, which cannot be opened"),
            Self::Damaged(what) => write!(f, "the encrypted file is damaged: {what}"),
            Self::TooLarge => f.write_str("the file is too large to be encrypted"),
            Self::Random(reason) => write!(f, "there are no random numbers for the encryption: {reason}"),
        }
    }
}

impl std::error::Error for EncryptionError {}

pub type Result<T> = std::result::Result<T, EncryptionError>;

/// How a file is encrypted.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Protection {
    /// The way of Office 2010 and later: AES with chained blocks, and a check whether anybody
    /// changed the file.
    Agile {
        /// 128, 192 or 256.
        key_bits: u32,
        hash: HashAlgorithm,
        /// How often the password is hashed: what makes guessing slow.
        rounds: u32,
    },
    /// The way of Office 2007: AES with single blocks, and SHA-1.
    Standard {
        /// 128, 192 or 256.
        key_bits: u32,
    },
}

impl Default for Protection {
    /// What Office writes.
    fn default() -> Self {
        Self::Agile { key_bits: 256, hash: HashAlgorithm::Sha512, rounds: 100_000 }
    }
}

/// Whether a file needs a password to be opened.
pub fn is_encrypted(bytes: &[u8]) -> bool {
    CompoundFile::open(bytes).is_ok_and(|file| file.has(PACKAGE))
}

/// The archive in an encrypted file.
pub fn decrypt(bytes: &[u8], password: &str) -> Result<Vec<u8>> {
    let file = CompoundFile::open(bytes)?;
    if !file.has(PACKAGE) {
        return Err(EncryptionError::NotEncrypted);
    }
    if !file.has(INFO) {
        return Err(EncryptionError::Unsupported("rights management".into()));
    }
    let info = file.stream(INFO)?;
    let package = file.stream(PACKAGE)?;
    let short = EncryptionError::Damaged("its description is too short");
    let (version, rest) = info.split_at_checked(4).ok_or(short)?;
    let version = (u16::from_le_bytes([version[0], version[1]]), u16::from_le_bytes([version[2], version[3]]));
    match version {
        (4, 4) => agile::decrypt(rest, &package, password),
        (2..=4, 2) => standard::decrypt(rest, &package, password),
        (major, minor) => Err(EncryptionError::Unsupported(format!("encryption of version {major}.{minor}"))),
    }
}

/// An encrypted file with an archive in it, as Office writes it.
pub fn encrypt(archive: &[u8], password: &str) -> Result<Vec<u8>> {
    encrypt_with(archive, password, Protection::default())
}

pub fn encrypt_with(archive: &[u8], password: &str, protection: Protection) -> Result<Vec<u8>> {
    let (info, package) = match protection {
        Protection::Agile { key_bits, hash, rounds } => agile::encrypt(archive, password, key_bits, hash, rounds)?,
        Protection::Standard { key_bits } => standard::encrypt(archive, password, key_bits)?,
    };
    let mut file = CompoundWriter::new();
    let standard_bits = match protection {
        Protection::Standard { key_bits } => Some(key_bits),
        Protection::Agile { .. } => None,
    };
    data_spaces::add(&mut file, standard_bits);
    file.add(INFO, info);
    file.add(PACKAGE, package);
    file.finish()
}

/// Random bytes of the system.
fn random<const N: usize>() -> Result<[u8; N]> {
    let mut bytes = [0; N];
    getrandom::fill(&mut bytes).map_err(|error| EncryptionError::Random(error.to_string()))?;
    Ok(bytes)
}

/// The same bytes as a list: their number is not known before.
fn random_list(count: usize) -> Result<Vec<u8>> {
    let mut bytes = vec![0; count];
    getrandom::fill(&mut bytes).map_err(|error| EncryptionError::Random(error.to_string()))?;
    Ok(bytes)
}

/// Whether two values are the same. It takes as long for a first as for a last byte that differs.
fn is_same(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0, |all, (a, b)| all | (a ^ b)) == 0
}
