//! The compression of the streams of a project ([MS-OVBA] 2.4.1): runs that were there before in
//! the same 4096 bytes are written as their distance and length.

use crate::ProjectError;

const CHUNK: usize = 4096;
/// The first byte of everything that is compressed.
const SIGNATURE: u8 = 1;

/// How many of the 16 bits of a copy have its distance, when so many bytes are before it.
fn distance_bits(before: usize) -> u32 {
    (before.max(1).next_power_of_two().trailing_zeros()).clamp(4, 12)
}

/// Unpacks a stream.
pub fn decompress(bytes: &[u8]) -> Result<Vec<u8>, ProjectError> {
    let damaged = ProjectError::Damaged("a compressed stream");
    let Some((&SIGNATURE, mut rest)) = bytes.split_first() else { return Err(damaged) };
    let mut data = Vec::with_capacity(bytes.len() * 3);
    while let Some((head, behind)) = rest.split_first_chunk::<2>() {
        let head = u16::from_le_bytes(*head);
        let size = usize::from(head & 0x0FFF) + 1;
        if head >> 12 & 7 != 3 {
            return Err(damaged);
        }
        // The last one can be cut off.
        let (chunk, behind) = behind.split_at(size.min(behind.len()));
        rest = behind;
        if head & 0x8000 == 0 {
            data.extend_from_slice(chunk);
            continue;
        }
        let start = data.len();
        let mut at = 0;
        'chunk: while let Some(flags) = chunk.get(at) {
            at += 1;
            for bit in 0..8 {
                if at >= chunk.len() || data.len() - start >= CHUNK {
                    break 'chunk;
                }
                if flags >> bit & 1 == 0 {
                    data.push(chunk[at]);
                    at += 1;
                    continue;
                }
                let Some(copy) = chunk.get(at..at + 2) else { return Err(damaged) };
                at += 2;
                let copy = u16::from_le_bytes([copy[0], copy[1]]);
                let length_bits = 16 - distance_bits(data.len() - start);
                let length = usize::from(copy & ((1 << length_bits) - 1)) + 3;
                let distance = usize::from(copy >> length_bits) + 1;
                if distance > data.len() - start {
                    return Err(damaged);
                }
                let from = data.len() - distance;
                for place in from..from + length {
                    data.push(data[place]);
                }
            }
        }
    }
    Ok(data)
}

/// Packs a stream.
pub fn compress(data: &[u8]) -> Vec<u8> {
    let mut bytes = vec![SIGNATURE];
    for chunk in data.chunks(CHUNK) {
        let packed = compress_chunk(chunk);
        // What does not become smaller is written as it is, filled up to its full size.
        let (flag, content) = if packed.len() < CHUNK { (0xB000, packed) } else { (0x3000, filled(chunk)) };
        bytes.extend_from_slice(&(flag | (content.len() - 1) as u16).to_le_bytes());
        bytes.extend_from_slice(&content);
    }
    bytes
}

fn filled(chunk: &[u8]) -> Vec<u8> {
    let mut chunk = chunk.to_vec();
    chunk.resize(CHUNK, 0);
    chunk
}

fn compress_chunk(chunk: &[u8]) -> Vec<u8> {
    const NONE: u16 = u16::MAX;
    let key = |at: usize| (usize::from(chunk[at]) << 4 ^ usize::from(chunk[at + 1]) << 2 ^ usize::from(chunk[at + 2])) & 0xFFF;
    // The last place of each beginning, and the one before each place.
    let (mut last, mut before) = ([NONE; 0x1000], [NONE; CHUNK]);
    let mut packed = Vec::with_capacity(chunk.len());
    let (mut at, mut flags, mut bit) = (0, 0, 8);
    while at < chunk.len() {
        if bit == 8 {
            flags = packed.len();
            packed.push(0);
            bit = 0;
        }
        let length_bits = 16 - distance_bits(at);
        let most = ((1 << length_bits) + 2).min(chunk.len() - at);
        let (mut length, mut distance) = (0, 0);
        let mut place = if most >= 3 { last[key(at)] } else { NONE };
        for _ in 0..64 {
            if place == NONE {
                break;
            }
            let from = usize::from(place);
            let same = (0..most).take_while(|step| chunk[from + step] == chunk[at + step]).count();
            if same > length {
                (length, distance) = (same, at - from);
            }
            place = before[from];
        }
        let step = if length >= 3 {
            packed[flags] |= 1 << bit;
            let copy = ((distance - 1) << length_bits | (length - 3)) as u16;
            packed.extend_from_slice(&copy.to_le_bytes());
            length
        } else {
            packed.push(chunk[at]);
            1
        };
        bit += 1;
        for place in at..at + step {
            if place + 2 < chunk.len() {
                before[place] = last[key(place)];
                last[key(place)] = place as u16;
            }
        }
        at += step;
    }
    packed
}

#[cfg(test)]
mod tests {
    use super::{compress, decompress};

    fn bytes(text: &str) -> Vec<u8> {
        text.split_whitespace().filter_map(|byte| u8::from_str_radix(byte, 16).ok()).collect()
    }

    /// The examples of [MS-OVBA] 3.2.
    #[test]
    fn examples_of_the_specification() {
        let none = "01 19 B0 00 61 62 63 64 65 66 67 68 00 69 6A 6B 6C 6D 6E 6F 70 00 71 72 73 74 75 76 2E";
        let normal = "01 2F B0 00 23 61 61 61 62 63 64 65 82 66 00 70 61 67 68 69 6A 01 38 08 61 6B 6C 00 20 6D 6E 6F \
            70 06 71 02 70 04 00 72 73 74 75 76 10 77 78 79 7A 00 2C";
        let most = "01 03 B0 02 61 45 00";
        let texts = [
            (none, "abcdefghijklmnopqrstuv.".to_owned()),
            (normal, "#aaabcdefaaaaghijaaaaaklaaamnopqaaaaaaaaaaaarstuvwxyzaaa".to_owned()),
            (most, "a".repeat(73)),
        ];
        for (packed, text) in texts {
            assert_eq!(decompress(&bytes(packed)).ok().as_deref(), Some(text.as_bytes()));
            assert_eq!(compress(text.as_bytes()), bytes(packed));
        }
    }

    #[test]
    fn what_is_packed_comes_back() {
        let mut state = 7_u32;
        let mut noise = |count: usize, letters: u32| -> Vec<u8> {
            let mut next = || {
                state = state.wrapping_mul(1_103_515_245).wrapping_add(12_345);
                (state >> 16) % letters
            };
            (0..count).map(|_| next() as u8).collect()
        };
        let mut list = vec![Vec::new(), vec![1], noise(4096, 256), noise(10_000, 256), noise(20_000, 3), noise(4097, 20)];
        list.push("    Debug.Print Cells(i, j).Value\r\n".repeat(900).into_bytes());
        for data in list {
            let packed = compress(&data);
            let mut back = decompress(&packed).unwrap_or_default();
            // A part that is not packed is filled up.
            assert!(back.len() >= data.len());
            back.truncate(data.len());
            assert!(back == data, "{} bytes", data.len());
        }
    }

    #[test]
    fn damaged_streams_are_mistakes_and_no_panics() {
        let packed = compress("Sub Main()\r\nEnd Sub\r\n".repeat(20).as_bytes());
        for end in 0..packed.len() {
            let _ = decompress(&packed[..end]);
            for bit in 0..8 {
                let mut other = packed.clone();
                other[end] ^= 1 << bit;
                let _ = decompress(&other);
            }
        }
        assert!(decompress(&[]).is_err());
        assert!(decompress(b"no stream").is_err());
    }
}
