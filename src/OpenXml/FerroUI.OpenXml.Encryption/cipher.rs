//! AES, and the hashes with what they need of the two ways of encryption.

use crate::{EncryptionError, HashAlgorithm, Result};
use aes::cipher::{BlockCipherDecrypt, BlockCipherEncrypt, KeyInit};
use aes::{Aes128, Aes192, Aes256, Block};
use hmac::{Hmac, Mac};
use sha1::Sha1;
use sha2::{Digest, Sha256, Sha384, Sha512};

pub(crate) const BLOCK: usize = 16;

/// AES with a key of any of its lengths.
pub(crate) enum Cipher {
    Short(Box<Aes128>),
    Middle(Box<Aes192>),
    Long(Box<Aes256>),
}

impl Cipher {
    pub(crate) fn new(key: &[u8]) -> Result<Self> {
        let invalid = |_| EncryptionError::Unsupported(format!("a key with {} bits", key.len() * 8));
        Ok(match key.len() {
            16 => Self::Short(Box::new(Aes128::new_from_slice(key).map_err(invalid)?)),
            24 => Self::Middle(Box::new(Aes192::new_from_slice(key).map_err(invalid)?)),
            _ => Self::Long(Box::new(Aes256::new_from_slice(key).map_err(invalid)?)),
        })
    }

    fn encrypt(&self, blocks: &mut [Block]) {
        match self {
            Self::Short(aes) => aes.encrypt_blocks(blocks),
            Self::Middle(aes) => aes.encrypt_blocks(blocks),
            Self::Long(aes) => aes.encrypt_blocks(blocks),
        }
    }

    fn decrypt(&self, blocks: &mut [Block]) {
        match self {
            Self::Short(aes) => aes.decrypt_blocks(blocks),
            Self::Middle(aes) => aes.decrypt_blocks(blocks),
            Self::Long(aes) => aes.decrypt_blocks(blocks),
        }
    }

    /// Encrypts whole blocks, each for itself. What is left after the last one stays as it is.
    pub(crate) fn encrypt_single(&self, data: &mut [u8]) {
        self.encrypt(Block::slice_as_chunks_mut(data).0);
    }

    pub(crate) fn decrypt_single(&self, data: &mut [u8]) {
        self.decrypt(Block::slice_as_chunks_mut(data).0);
    }

    /// Encrypts whole blocks, each with the one before it.
    pub(crate) fn encrypt_chain(&self, start: [u8; BLOCK], data: &mut [u8]) {
        let mut before = Block::from(start);
        for block in Block::slice_as_chunks_mut(data).0 {
            mix(block, &before);
            self.encrypt(std::slice::from_mut(block));
            before = *block;
        }
    }

    pub(crate) fn decrypt_chain(&self, start: [u8; BLOCK], data: &mut [u8]) {
        const AT_ONCE: usize = 32;
        let mut before = Block::from(start);
        for blocks in Block::slice_as_chunks_mut(data).0.chunks_mut(AT_ONCE) {
            let mut encrypted = [Block::default(); AT_ONCE];
            encrypted[..blocks.len()].copy_from_slice(blocks);
            self.decrypt(blocks);
            for (block, encrypted) in blocks.iter_mut().zip(encrypted) {
                mix(block, &before);
                before = encrypted;
            }
        }
    }
}

fn mix(block: &mut Block, other: &Block) {
    for (byte, other) in block.iter_mut().zip(other) {
        *byte ^= other;
    }
}

/// The hash of some parts after each other.
pub(crate) fn hash(algorithm: HashAlgorithm, parts: &[&[u8]]) -> Vec<u8> {
    fn run<D: Digest>(parts: &[&[u8]]) -> Vec<u8> {
        let mut hash = D::new();
        for part in parts {
            hash.update(part);
        }
        hash.finalize().to_vec()
    }
    match algorithm {
        HashAlgorithm::Sha1 => run::<Sha1>(parts),
        HashAlgorithm::Sha256 => run::<Sha256>(parts),
        HashAlgorithm::Sha384 => run::<Sha384>(parts),
        HashAlgorithm::Sha512 => run::<Sha512>(parts),
    }
}

/// The hash of data that only somebody with the key can make.
pub(crate) fn keyed_hash(algorithm: HashAlgorithm, key: &[u8], data: &[u8]) -> Vec<u8> {
    macro_rules! run {
        ($hash:ty) => {
            // A key may have any length.
            Hmac::<$hash>::new_from_slice(key).map(|mac| mac.chain_update(data).finalize().into_bytes().to_vec())
        };
    }
    let hash = match algorithm {
        HashAlgorithm::Sha1 => run!(Sha1),
        HashAlgorithm::Sha256 => run!(Sha256),
        HashAlgorithm::Sha384 => run!(Sha384),
        HashAlgorithm::Sha512 => run!(Sha512),
    };
    hash.unwrap_or_default()
}

/// The hash of a password in both ways of encryption: of the salt and its text, and then again and
/// again of the number of the round and the hash.
pub(crate) fn password_hash(algorithm: HashAlgorithm, password: &str, salt: &[u8], rounds: u32) -> Vec<u8> {
    let text: Vec<u8> = password.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut value = hash(algorithm, &[salt, &text]);
    for round in 0..rounds {
        value = hash(algorithm, &[&round.to_le_bytes(), &value]);
    }
    value
}

/// A value with another length: its beginning, or with a number after its end.
pub(crate) fn sized(mut value: Vec<u8>, length: usize, filler: u8) -> Vec<u8> {
    value.resize(length, filler);
    value
}

/// The first block of a value.
pub(crate) fn start_of(value: &[u8], filler: u8) -> [u8; BLOCK] {
    let mut start = [filler; BLOCK];
    for (to, from) in start.iter_mut().zip(value) {
        *to = *from;
    }
    start
}
