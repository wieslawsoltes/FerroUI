//! Standard encryption, the one of Office 2007 ([MS-OFFCRYPTO] 2.3.4.5 to 2.3.4.9).

use crate::cipher::{hash, password_hash, Cipher, BLOCK};
use crate::{is_same, random, EncryptionError, HashAlgorithm, Result};

const ROUNDS: u32 = 50_000;
const SHA1: usize = 20;
/// The numbers of AES with keys of 128, 192 and 256 bits.
const ALGORITHMS: [(u32, u32); 3] = [(0x660E, 128), (0x660F, 192), (0x6610, 256)];
const PROVIDER: &str = "Microsoft Enhanced RSA and AES Cryptographic Provider";

/// A cursor over numbers and bytes.
struct Input<'a>(&'a [u8]);

impl<'a> Input<'a> {
    fn bytes(&mut self, count: usize) -> Result<&'a [u8]> {
        let short = EncryptionError::Damaged("its description is too short");
        let (bytes, rest) = self.0.split_at_checked(count).ok_or(short)?;
        self.0 = rest;
        Ok(bytes)
    }

    fn number(&mut self) -> Result<u32> {
        let bytes = self.bytes(4)?;
        Ok(u32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]))
    }
}

fn key(password: &str, salt: &[u8], length: usize) -> Vec<u8> {
    let sha1 = HashAlgorithm::Sha1;
    let value = password_hash(sha1, password, salt, ROUNDS);
    let value = hash(sha1, &[&value, &0_u32.to_le_bytes()]);
    let half = |filler: u8| {
        let mut block = [filler; 64];
        for (byte, value) in block.iter_mut().zip(&value) {
            *byte ^= value;
        }
        hash(sha1, &[&block])
    };
    let mut key = half(0x36);
    key.extend(half(0x5C));
    key.truncate(length);
    key
}

pub(crate) fn decrypt(info: &[u8], package: &[u8], password: &str) -> Result<Vec<u8>> {
    let mut info = Input(info);
    let _flags = info.number()?;
    let header_size = info.number()? as usize;
    let mut header = Input(info.bytes(header_size)?);
    let (_flags, _extra, algorithm) = (header.number()?, header.number()?, header.number()?);
    let Some((_, key_bits)) = ALGORITHMS.iter().find(|known| known.0 == algorithm) else {
        return Err(EncryptionError::Unsupported(format!("the cipher {algorithm:#x}")));
    };
    let salt_size = info.number()? as usize;
    let salt = info.bytes(salt_size)?;
    let mut verifier = info.bytes(BLOCK)?.to_vec();
    let _hash_size = info.number()?;
    let mut expected = info.bytes(2 * BLOCK)?.to_vec();
    let cipher = Cipher::new(&key(password, salt, *key_bits as usize / 8))?;
    cipher.decrypt_single(&mut verifier);
    cipher.decrypt_single(&mut expected);
    if !is_same(&hash(HashAlgorithm::Sha1, &[&verifier]), &expected[..SHA1]) {
        return Err(EncryptionError::WrongPassword);
    }
    let (length, data) = crate::agile::split_package(package)?;
    let mut data = data.to_vec();
    cipher.decrypt_single(&mut data);
    if data.len() < length {
        return Err(EncryptionError::Damaged("its content is too short"));
    }
    data.truncate(length);
    Ok(data)
}

pub(crate) fn encrypt(archive: &[u8], password: &str, key_bits: u32) -> Result<(Vec<u8>, Vec<u8>)> {
    let Some((algorithm, _)) = ALGORITHMS.iter().find(|known| known.1 == key_bits) else {
        return Err(EncryptionError::Unsupported(format!("a key with {key_bits} bits")));
    };
    let salt: [u8; BLOCK] = random()?;
    let mut verifier: [u8; BLOCK] = random()?;
    let mut hashed = hash(HashAlgorithm::Sha1, &[&verifier]);
    hashed.resize(2 * BLOCK, 0);
    let cipher = Cipher::new(&key(password, &salt, key_bits as usize / 8))?;
    cipher.encrypt_single(&mut verifier);
    cipher.encrypt_single(&mut hashed);

    // The cipher is AES of the cryptographic interface of the system.
    const FLAGS: u32 = 0x24;
    let mut header = Vec::new();
    for number in [FLAGS, 0, *algorithm, 0x8004, key_bits, 0x18, 0, 0] {
        header.extend(u32::to_le_bytes(number));
    }
    header.extend(PROVIDER.encode_utf16().chain([0]).flat_map(u16::to_le_bytes));
    let mut info = vec![4, 0, 2, 0];
    info.extend(FLAGS.to_le_bytes());
    info.extend((header.len() as u32).to_le_bytes());
    info.extend(header);
    info.extend((BLOCK as u32).to_le_bytes());
    info.extend(salt);
    info.extend(verifier);
    info.extend((SHA1 as u32).to_le_bytes());
    info.extend(hashed);

    let mut package = Vec::with_capacity(archive.len() + 8 + BLOCK);
    package.extend((archive.len() as u64).to_le_bytes());
    package.extend(archive);
    package.resize(8 + archive.len().next_multiple_of(BLOCK), 0);
    cipher.encrypt_single(&mut package[8..]);
    Ok((info, package))
}
