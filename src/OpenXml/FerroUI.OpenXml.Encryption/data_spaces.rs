//! The streams that say which other stream is encrypted ([MS-OFFCRYPTO] 2.1 and 2.3.4.1).

use crate::compound::CompoundWriter;

const SPACE: &str = "StrongEncryptionDataSpace";
const TRANSFORM: &str = "StrongEncryptionTransform";

/// A text after its length, with zeros up to a multiple of four bytes.
fn text(value: &str) -> Vec<u8> {
    let text: Vec<u8> = value.encode_utf16().flat_map(u16::to_le_bytes).collect();
    let mut bytes = (text.len() as u32).to_le_bytes().to_vec();
    bytes.extend(text);
    bytes.resize(bytes.len().next_multiple_of(4), 0);
    bytes
}

fn numbers(numbers: &[u32]) -> Vec<u8> {
    numbers.iter().flat_map(|number| number.to_le_bytes()).collect()
}

/// The versions of what reads, updates and writes: 1.0.
const VERSIONS: [u32; 3] = [1; 3];

/// `standard_bits` is the length of the key of standard encryption.
pub(crate) fn add(file: &mut CompoundWriter, standard_bits: Option<u32>) {
    let add = |file: &mut CompoundWriter, name: &str, parts: &[Vec<u8>]| {
        file.add(&format!("\u{6}DataSpaces/{name}"), parts.concat());
    };
    add(file, "Version", &[text("Microsoft.Container.DataSpaces"), numbers(&VERSIONS)]);
    let entry = [numbers(&[1, 0]), text(crate::PACKAGE), text(SPACE)].concat();
    add(file, "DataSpaceMap", &[numbers(&[8, 1, entry.len() as u32 + 4]), entry]);
    add(file, &format!("DataSpaceInfo/{SPACE}"), &[numbers(&[8, 1]), text(TRANSFORM)]);
    let id = text("{FF9A3F03-56EF-4613-BDD5-5A41C1D07246}");
    // The name of the cipher is in UTF-8; agile encryption says it elsewhere.
    let name = standard_bits.map_or(String::new(), |bits| format!("AES {bits}"));
    let mut cipher = numbers(&[name.len() as u32]);
    cipher.extend(name.bytes());
    cipher.resize(cipher.len().next_multiple_of(4), 0);
    add(
        file,
        &format!("TransformInfo/{TRANSFORM}/\u{6}Primary"),
        &[
            numbers(&[id.len() as u32 + 8, 1]),
            id,
            text("Microsoft.Container.EncryptionTransform"),
            numbers(&VERSIONS),
            cipher,
            numbers(&[if standard_bits.is_some() { 16 } else { 0 }, 0, 4]),
        ],
    );
}
