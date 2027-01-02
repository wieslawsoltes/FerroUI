use crate::compound::{CompoundFile, CompoundWriter};
use crate::{decrypt, encrypt_with, is_encrypted, EncryptionError, HashAlgorithm, Protection};

/// Bytes that are different in every block.
fn content(length: usize) -> Vec<u8> {
    let mut number = 1_u32;
    let mut next = || {
        number = number.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (number >> 24) as u8
    };
    (0..length).map(|_| next()).collect()
}

/// As quick as it can be: the tests are not about the time that a guess needs.
fn agile(key_bits: u32, hash: HashAlgorithm) -> Protection {
    Protection::Agile { key_bits, hash, rounds: 10 }
}

#[test]
fn what_was_encrypted_can_be_opened() {
    use HashAlgorithm::{Sha1, Sha256, Sha384, Sha512};
    let protections = [
        agile(256, Sha512),
        agile(128, Sha1),
        agile(192, Sha384),
        agile(256, Sha256),
        Protection::Standard { key_bits: 128 },
        Protection::Standard { key_bits: 256 },
    ];
    for protection in protections {
        // Around the sizes of a block, of a segment, and of a stream with sectors of its own.
        for length in [0, 1, 15, 16, 17, 4_080, 4_088, 4_096, 4_097, 70_001] {
            let archive = content(length);
            let file = encrypt_with(&archive, "Pässwörd 密码", protection).unwrap();
            assert!(is_encrypted(&file));
            assert_eq!(decrypt(&file, "Pässwörd 密码").unwrap(), archive, "{protection:?} {length}");
            assert_eq!(decrypt(&file, "passwörd"), Err(EncryptionError::WrongPassword));
        }
    }
}

#[test]
fn a_change_of_the_content_is_found() {
    let mut file = encrypt_with(&content(20_000), "a", agile(256, HashAlgorithm::Sha512)).unwrap();
    // The content has the first large sectors.
    file[3_000] ^= 1;
    assert_eq!(decrypt(&file, "a"), Err(EncryptionError::Damaged("its content was changed")));
}

#[test]
fn streams_are_in_folders() {
    let streams = [
        ("Small", content(10)),
        ("Empty", Vec::new()),
        ("\u{6}Folder/Inner/Large", content(9_000)),
        ("\u{6}Folder/Inner/Just small", content(4_095)),
        ("\u{6}Folder/Just large", content(4_096)),
        ("another", content(64)),
        ("Zebra", content(65)),
    ];
    let mut writer = CompoundWriter::new();
    for (path, data) in &streams {
        writer.add(path, data.clone());
    }
    let bytes = writer.finish().unwrap();
    let file = CompoundFile::open(&bytes).unwrap();
    assert_eq!(file.streams().count(), streams.len());
    for (path, data) in &streams {
        assert_eq!(&file.stream(path).unwrap(), data, "{path}");
    }
    assert!(!file.has("Folder"));
    assert!(file.stream("Missing").is_err());
}

/// The header lists 109 sectors of the table, which is enough for 7 MB. More are in a list of their
/// own.
#[test]
fn large_files_have_a_list_of_their_tables() {
    for size in [7_000_000, 7_100_000, 7_200_000, 17_000_000] {
        let data = content(size);
        let mut writer = CompoundWriter::new();
        writer.add("Large", data.clone());
        writer.add("Small", vec![1, 2, 3]);
        let bytes = writer.finish().unwrap();
        let file = CompoundFile::open(&bytes).unwrap();
        assert!(file.stream("Large").unwrap() == data, "{size}");
        assert_eq!(file.stream("Small").unwrap(), [1, 2, 3]);
    }
}

#[test]
fn damaged_files_are_errors() {
    let file = encrypt_with(&content(9_000), "a", agile(128, HashAlgorithm::Sha1)).unwrap();
    for length in (0..file.len()).step_by(97) {
        assert!(decrypt(&file[..length], "a").is_err() || length + 512 > file.len(), "{length}");
    }
    let mut number = 7_usize;
    for _ in 0..2_000 {
        let mut file = file.clone();
        for _ in 0..3 {
            number = number.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
            // Mostly in the header and in the tables at the end.
            let at = if number % 3 == 0 { number / 3 % 512 } else { file.len() - 1 - number / 3 % 3_000 };
            file[at] = (number >> 16) as u8;
        }
        let _ = decrypt(&file, "a");
    }
    assert_eq!(decrypt(b"PK\x03\x04", "a"), Err(EncryptionError::NotEncrypted));
}
