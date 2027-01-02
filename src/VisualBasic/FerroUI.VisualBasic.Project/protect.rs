//! The protection of a project against looking at it ([MS-OVBA] 2.4.3 and 2.4.4). It hides the
//! sources from a reader, and keeps no secrets: the sources are in the file as they are.

use sha1::{Digest, Sha1};

/// The password of a protected project.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum StoredPassword {
    #[default]
    None,
    /// What the password becomes with a key of four bytes.
    Hash { key: [u8; 4], hash: [u8; 20] },
    /// The password itself, as some programs write it.
    Plain(Vec<u8>),
}

/// Who can look at a project.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Protection {
    /// The user locked the project.
    pub by_user: bool,
    /// The application locked it.
    pub by_host: bool,
    /// The editor locked it.
    pub by_editor: bool,
    pub password: StoredPassword,
    pub is_visible: bool,
}

impl Default for Protection {
    fn default() -> Self {
        Self { by_user: false, by_host: false, by_editor: false, password: StoredPassword::None, is_visible: true }
    }
}

fn hash_of(password: &[u8], key: [u8; 4]) -> [u8; 20] {
    Sha1::new().chain_update(password).chain_update(key).finalize().into()
}

impl StoredPassword {
    /// Keeps a password. The key can be any bytes.
    pub(crate) fn new(password: &[u8], key: [u8; 4]) -> Self {
        Self::Hash { key, hash: hash_of(password, key) }
    }

    pub(crate) fn fits(&self, password: &[u8]) -> bool {
        match self {
            Self::None => true,
            Self::Hash { key, hash } => hash_of(password, *key) == *hash,
            Self::Plain(own) => own == password,
        }
    }

    fn to_bytes(&self) -> Vec<u8> {
        match self {
            Self::None => vec![0],
            Self::Plain(password) => password.iter().copied().chain([0]).collect(),
            Self::Hash { key, hash } => {
                // Bytes that are 0 are written as 1, and a bit tells which ones.
                let content: Vec<u8> = key.iter().chain(hash).copied().collect();
                let bits = content.iter().enumerate().fold(0_u32, |bits, (at, byte)| bits | u32::from(*byte != 0) << at);
                let mut bytes = vec![0xFF];
                bytes.extend_from_slice(&bits.to_le_bytes()[..3]);
                bytes.extend(content.iter().map(|byte| (*byte).max(1)));
                bytes.push(0);
                bytes
            }
        }
    }

    fn from_bytes(bytes: &[u8]) -> Self {
        let Some((0, content)) = bytes.split_last() else { return Self::None };
        if let ([0xFF, one, two, three, rest @ ..], 28) = (content, content.len()) {
            let bits = u32::from_le_bytes([*one, *two, *three, 0]);
            let mut whole = [0; 24];
            for (at, byte) in rest.iter().enumerate() {
                whole[at] = if bits >> at & 1 == 1 { *byte } else { 0 };
            }
            if let (Some(key), Some(hash)) = (whole.first_chunk(), whole.last_chunk()) {
                return Self::Hash { key: *key, hash: *hash };
            }
        }
        if content.is_empty() {
            Self::None
        } else {
            Self::Plain(content.to_vec())
        }
    }
}

/// The sum of the letters of the identifier of the project.
fn key_of(id: &str) -> u8 {
    id.bytes().fold(0, u8::wrapping_add)
}

/// Hides bytes, and gives them as hexadecimal digits.
fn hide(data: &[u8], id: &str, seed: u8) -> String {
    let key = key_of(id);
    let mut bytes = vec![seed, seed ^ 2, seed ^ key];
    let (mut plain, mut one, mut two) = (key, seed ^ key, seed ^ 2);
    let ignored = vec![seed; usize::from(seed & 6) / 2];
    let length = (data.len() as u32).to_le_bytes();
    for byte in ignored.iter().chain(&length).chain(data) {
        let hidden = byte ^ two.wrapping_add(plain);
        bytes.push(hidden);
        (two, one, plain) = (one, hidden, *byte);
    }
    bytes.iter().map(|byte| format!("{byte:02X}")).collect()
}

fn show(text: &str) -> Option<Vec<u8>> {
    let digits = text.as_bytes().chunks(2).map(|pair| u8::from_str_radix(std::str::from_utf8(pair).ok()?, 16).ok());
    let bytes: Vec<u8> = digits.collect::<Option<_>>()?;
    let [seed, version, key, rest @ ..] = bytes.as_slice() else { return None };
    let (mut plain, mut one, mut two) = (key ^ seed, *key, *version);
    let mut shown = Vec::with_capacity(rest.len());
    for byte in rest {
        let own = byte ^ two.wrapping_add(plain);
        shown.push(own);
        (two, one, plain) = (one, *byte, own);
    }
    let content = shown.get(usize::from(seed & 6) / 2..)?;
    let (length, data) = content.split_first_chunk::<4>()?;
    data.get(..u32::from_le_bytes(*length) as usize).map(<[u8]>::to_vec)
}

impl Protection {
    /// Reads the values of `CMG`, `DPB` and `GC`.
    pub(crate) fn from_texts(state: &str, password: &str, visible: &str) -> Self {
        let state = show(state).and_then(|state| state.first().copied()).unwrap_or(0);
        Self {
            by_user: state & 1 != 0,
            by_host: state & 2 != 0,
            by_editor: state & 4 != 0,
            password: show(password).map_or(StoredPassword::None, |bytes| StoredPassword::from_bytes(&bytes)),
            is_visible: show(visible).is_none_or(|visible| visible.first() != Some(&0)),
        }
    }

    /// The values of `CMG`, `DPB` and `GC`.
    pub(crate) fn to_texts(&self, id: &str) -> [String; 3] {
        let state = u8::from(self.by_user) | u8::from(self.by_host) << 1 | u8::from(self.by_editor) << 2;
        // Any seeds will do. These give the lengths that Office accepts.
        [
            hide(&[state, 0, 0, 0], id, 0x07),
            hide(&self.password.to_bytes(), id, 0x0E),
            hide(&[if self.is_visible { 0xFF } else { 0 }], id, 0x15),
        ]
    }

    /// Whether the editor asks for the password before it shows the sources.
    pub fn is_locked(&self) -> bool {
        self.by_user || self.by_host || self.by_editor || !self.is_visible
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The values of [MS-OVBA] 3.1.6.
    #[test]
    fn example_of_the_specification() {
        let id = "{917DED54-440B-4FD1-A5C1-74ACF261E600}";
        assert_eq!(show("0705D8E3D8EDDBF1DBF1DBF1DBF1").as_deref(), Some(&[0, 0, 0, 0][..]));
        assert_eq!(show("0E0CD1ECDFF4E7F5E7F5E7").as_deref(), Some(&[0][..]));
        assert_eq!(show("1517CAF1D6F9D7F9D706").as_deref(), Some(&[0xFF][..]));
        let protection = Protection::from_texts("0705D8E3D8EDDBF1DBF1DBF1DBF1", "0E0CD1ECDFF4E7F5E7F5E7", "1517CAF1D6F9D7F9D706");
        assert_eq!(protection, Protection::default());
        assert!(!protection.is_locked());
        let texts = protection.to_texts(id);
        // The seeds, the version and the sum of the identifier are those of the example.
        assert!(texts[0].starts_with("0705D8") && texts[1].starts_with("0E0CD1") && texts[2].starts_with("1517CA"));
        assert_eq!(Protection::from_texts(&texts[0], &texts[1], &texts[2]), protection);
    }

    #[test]
    fn passwords() {
        for key in [[1, 2, 3, 4], [0, 0, 0, 0], [0, 7, 0, 255]] {
            let password = StoredPassword::new(b"secret", key);
            let protection = Protection { by_user: true, by_editor: true, password, ..Protection::default() };
            let [state, hash, visible] = protection.to_texts("{00000000-0000-0000-0000-000000000000}");
            let back = Protection::from_texts(&state, &hash, &visible);
            assert_eq!(back, protection);
            assert!(back.is_locked() && back.password.fits(b"secret") && !back.password.fits(b"Secret"));
        }
        let plain = StoredPassword::Plain(b"word".to_vec());
        assert_eq!(StoredPassword::from_bytes(&plain.to_bytes()), plain);
        // Damaged values are no protection.
        assert_eq!(Protection::from_texts("", "0", "zz"), Protection::default());
    }
}
