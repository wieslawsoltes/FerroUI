//! Pure-Rust (`#![forbid(unsafe_code)]`) cryptography and safe archive extraction:
//! - SHA-256 (FIPS 180-4) and SHA-512 (FIPS 180-4)
//! - BLAKE2b-512 (RFC 7693, used by Minisign prehashed `ED` signatures)
//! - Ed25519 signature verification (RFC 8032) + Minisign public key / `.minisig` verification
//! - Base64 encoder/decoder
//! - ZipSlip / TarSlip-safe `.tar.gz` and `.zip` single-binary extraction

use flate2::read::{DeflateDecoder, GzDecoder};
use std::io::Read;
use std::path::{Component, Path};

// ---------------------------------------------------------------------------
// SHA-256 (FIPS 180-4)
// ---------------------------------------------------------------------------

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Compute SHA-256 digest of `data`.
pub fn sha256(data: &[u8]) -> [u8; 32] {
    let mut h: [u32; 8] = [
        0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab,
        0x5be0cd19,
    ];
    let bit_len = (data.len() as u64).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 72);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 64 != 56 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(64) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            w[i] = u32::from_be_bytes([
                chunk[i * 4],
                chunk[i * 4 + 1],
                chunk[i * 4 + 2],
                chunk[i * 4 + 3],
            ]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 32];
    for (i, word) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
}

/// Lowercase hexadecimal SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    hex_encode(&sha256(data))
}

pub fn hex_encode(bytes: &[u8]) -> String {
    let mut s = String::with_capacity(bytes.len() * 2);
    for b in bytes {
        s.push_str(&format!("{b:02x}"));
    }
    s
}

/// Constant-time equality comparison for digests.
pub fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let mut diff = 0u8;
    for (x, y) in a.iter().zip(b.iter()) {
        diff |= x ^ y;
    }
    diff == 0
}

// ---------------------------------------------------------------------------
// SHA-512 (FIPS 180-4) — used by Ed25519
// ---------------------------------------------------------------------------

const SHA512_K: [u64; 80] = [
    0x428a2f98d728ae22, 0x7137449123ef65cd, 0xb5c0fbcfec4d3b2f, 0xe9b5dba58189dbbc,
    0x3956c25bf348b538, 0x59f111f1b605d019, 0x923f82a4af194f9b, 0xab1c5ed5da6d8118,
    0xd807aa98a3030242, 0x12835b0145706fbe, 0x243185be4ee4b28c, 0x550c7dc3d5ffb4e2,
    0x72be5d74f27b896f, 0x80deb1fe3b1696b1, 0x9bdc06a725c71235, 0xc19bf174cf692694,
    0xe49b69c19ef14ad2, 0xefbe4786384f25e3, 0x0fc19dc68b8cd5b5, 0x240ca1cc77ac9c65,
    0x2de92c6f592b0275, 0x4a7484aa6ea6e483, 0x5cb0a9dcbd41fbd4, 0x76f988da831153b5,
    0x983e5152ee66dfab, 0xa831c66d2db43210, 0xb00327c898fb213f, 0xbf597fc7beef0ee4,
    0xc6e00bf33da88fc2, 0xd5a79147930aa725, 0x06ca6351e003826f, 0x142929670a0e6e70,
    0x27b70a8546d22ffc, 0x2e1b21385c26c926, 0x4d2c6dfc5ac42aed, 0x53380d139d95b3df,
    0x650a73548baf63de, 0x766a0abb3c77b2a8, 0x81c2c92e47edaee6, 0x92722c851482353b,
    0xa2bfe8a14cf10364, 0xa81a664bbc423001, 0xc24b8b70d0f89791, 0xc76c51a30654be30,
    0xd192e819d6ef5218, 0xd69906245565a910, 0xf40e35855771202a, 0x106aa07032bbd1b8,
    0x19a4c116b8d2d0c8, 0x1e376c085141ab53, 0x2748774cdf8eeb99, 0x34b0bcb5e19b48a8,
    0x391c0cb3c5c95a63, 0x4ed8aa4ae3418acb, 0x5b9cca4f7763e373, 0x682e6ff3d6b2b8a3,
    0x748f82ee5defb2fc, 0x78a5636f43172f60, 0x84c87814a1f0ab72, 0x8cc702081a6439ec,
    0x90befffa23631e28, 0xa4506cebde82bde9, 0xbef9a3f7b2c67915, 0xc67178f2e372532b,
    0xca273eceea26619c, 0xd186b8c721c0c207, 0xeada7dd6cde0eb1e, 0xf57d4f7fee6ed178,
    0x06f067aa72176fba, 0x0a637dc5a2c898a6, 0x113f9804bef90dae, 0x1b710b35131c471b,
    0x28db77f523047d84, 0x32caab7b40c72493, 0x3c9ebe0a15c9bebc, 0x431d67c49c100d4c,
    0x4cc5d4becb3e42b6, 0x597f299cfc657e2a, 0x5fcb6fab3ad6faec, 0x6c44198c4a475817,
];

pub fn sha512(data: &[u8]) -> [u8; 64] {
    let mut h: [u64; 8] = [
        0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
        0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
    ];
    let bit_len = (data.len() as u128).wrapping_mul(8);
    let mut padded = Vec::with_capacity(data.len() + 144);
    padded.extend_from_slice(data);
    padded.push(0x80);
    while padded.len() % 128 != 112 {
        padded.push(0);
    }
    padded.extend_from_slice(&bit_len.to_be_bytes());

    for chunk in padded.chunks_exact(128) {
        let mut w = [0u64; 80];
        for i in 0..16 {
            w[i] = u64::from_be_bytes([
                chunk[i * 8],
                chunk[i * 8 + 1],
                chunk[i * 8 + 2],
                chunk[i * 8 + 3],
                chunk[i * 8 + 4],
                chunk[i * 8 + 5],
                chunk[i * 8 + 6],
                chunk[i * 8 + 7],
            ]);
        }
        for i in 16..80 {
            let s0 = w[i - 15].rotate_right(1) ^ w[i - 15].rotate_right(8) ^ (w[i - 15] >> 7);
            let s1 = w[i - 2].rotate_right(19) ^ w[i - 2].rotate_right(61) ^ (w[i - 2] >> 6);
            w[i] = w[i - 16].wrapping_add(s0).wrapping_add(w[i - 7]).wrapping_add(s1);
        }
        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut hh] = h;
        for i in 0..80 {
            let s1 = e.rotate_right(14) ^ e.rotate_right(18) ^ e.rotate_right(41);
            let ch = (e & f) ^ ((!e) & g);
            let t1 = hh
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA512_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(28) ^ a.rotate_right(34) ^ a.rotate_right(39);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let t2 = s0.wrapping_add(maj);

            hh = g;
            g = f;
            f = e;
            e = d.wrapping_add(t1);
            d = c;
            c = b;
            b = a;
            a = t1.wrapping_add(t2);
        }
        h[0] = h[0].wrapping_add(a);
        h[1] = h[1].wrapping_add(b);
        h[2] = h[2].wrapping_add(c);
        h[3] = h[3].wrapping_add(d);
        h[4] = h[4].wrapping_add(e);
        h[5] = h[5].wrapping_add(f);
        h[6] = h[6].wrapping_add(g);
        h[7] = h[7].wrapping_add(hh);
    }

    let mut out = [0u8; 64];
    for (i, word) in h.iter().enumerate() {
        out[i * 8..i * 8 + 8].copy_from_slice(&word.to_be_bytes());
    }
    out
}

// ---------------------------------------------------------------------------
// BLAKE2b-512 (RFC 7693) — used for Minisign prehashed (`ED`) signatures
// ---------------------------------------------------------------------------

const BLAKE2B_IV: [u64; 8] = [
    0x6a09e667f3bcc908, 0xbb67ae8584caa73b, 0x3c6ef372fe94f82b, 0xa54ff53a5f1d36f1,
    0x510e527fade682d1, 0x9b05688c2b3e6c1f, 0x1f83d9abfb41bd6b, 0x5be0cd19137e2179,
];

const BLAKE2B_SIGMA: [[usize; 16]; 12] = [
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
    [11, 8, 12, 0, 5, 2, 15, 13, 10, 14, 3, 6, 7, 1, 9, 4],
    [7, 9, 3, 1, 13, 12, 11, 14, 2, 6, 5, 10, 4, 0, 15, 8],
    [9, 0, 5, 7, 2, 4, 10, 15, 14, 1, 11, 12, 6, 8, 3, 13],
    [2, 12, 6, 10, 0, 11, 8, 3, 4, 13, 7, 5, 15, 14, 1, 9],
    [12, 5, 1, 15, 14, 13, 4, 10, 0, 7, 6, 3, 9, 2, 8, 11],
    [13, 11, 7, 14, 12, 1, 3, 9, 5, 0, 15, 4, 8, 6, 2, 10],
    [6, 15, 14, 9, 11, 3, 0, 8, 12, 2, 13, 7, 1, 4, 10, 5],
    [10, 2, 8, 4, 7, 6, 1, 5, 15, 11, 9, 14, 3, 12, 13, 0],
    [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15],
    [14, 10, 4, 8, 9, 15, 13, 6, 1, 12, 0, 2, 11, 7, 5, 3],
];

pub fn blake2b_512(data: &[u8]) -> [u8; 64] {
    let mut h = BLAKE2B_IV;
    h[0] ^= 0x01010040; // unkeyed, 64-byte digest
    let mut offset = 0usize;
    let total = data.len();
    loop {
        let mut block = [0u8; 128];
        let remaining = total.saturating_sub(offset);
        let is_last = remaining <= 128;
        let take = remaining.min(128);
        block[..take].copy_from_slice(&data[offset..offset + take]);
        offset += take;
        blake2b_compress(&mut h, &block, offset as u128, is_last);
        if is_last {
            break;
        }
    }
    let mut out = [0u8; 64];
    for (i, w) in h.iter().enumerate() {
        out[i * 8..i * 8 + 8].copy_from_slice(&w.to_le_bytes());
    }
    out
}

fn blake2b_compress(h: &mut [u64; 8], block: &[u8; 128], t: u128, last: bool) {
    let mut m = [0u64; 16];
    for i in 0..16 {
        m[i] = u64::from_le_bytes([
            block[i * 8],
            block[i * 8 + 1],
            block[i * 8 + 2],
            block[i * 8 + 3],
            block[i * 8 + 4],
            block[i * 8 + 5],
            block[i * 8 + 6],
            block[i * 8 + 7],
        ]);
    }
    let mut v = [0u64; 16];
    v[..8].copy_from_slice(h);
    v[8..].copy_from_slice(&BLAKE2B_IV);
    v[12] ^= t as u64;
    v[13] ^= (t >> 64) as u64;
    if last {
        v[14] = !v[14];
    }
    let g = |v: &mut [u64; 16], a: usize, b: usize, c: usize, d: usize, x: u64, y: u64| {
        v[a] = v[a].wrapping_add(v[b]).wrapping_add(x);
        v[d] = (v[d] ^ v[a]).rotate_right(32);
        v[c] = v[c].wrapping_add(v[d]);
        v[b] = (v[b] ^ v[c]).rotate_right(24);
        v[a] = v[a].wrapping_add(v[b]).wrapping_add(y);
        v[d] = (v[d] ^ v[a]).rotate_right(16);
        v[c] = v[c].wrapping_add(v[d]);
        v[b] = (v[b] ^ v[c]).rotate_right(63);
    };
    for s in &BLAKE2B_SIGMA {
        g(&mut v, 0, 4, 8, 12, m[s[0]], m[s[1]]);
        g(&mut v, 1, 5, 9, 13, m[s[2]], m[s[3]]);
        g(&mut v, 2, 6, 10, 14, m[s[4]], m[s[5]]);
        g(&mut v, 3, 7, 11, 15, m[s[6]], m[s[7]]);
        g(&mut v, 0, 5, 10, 15, m[s[8]], m[s[9]]);
        g(&mut v, 1, 6, 11, 12, m[s[10]], m[s[11]]);
        g(&mut v, 2, 7, 8, 13, m[s[12]], m[s[13]]);
        g(&mut v, 3, 4, 9, 14, m[s[14]], m[s[15]]);
    }
    for i in 0..8 {
        h[i] ^= v[i] ^ v[i + 8];
    }
}

// ---------------------------------------------------------------------------
// Pure-Rust Ed25519 verification (RFC 8032) over GF(2^255 - 19)
// ---------------------------------------------------------------------------

/// Element of `GF(2^255 - 19)` represented in 5x51-bit limbs (radix `2^51`).
#[derive(Debug, Clone, Copy)]
struct Fe([u64; 5]);

const MASK51: u64 = (1u64 << 51) - 1;

impl Fe {
    const ZERO: Self = Self([0, 0, 0, 0, 0]);
    const ONE: Self = Self([1, 0, 0, 0, 0]);

    fn from_bytes(bytes: &[u8; 32]) -> Self {
        let load8 = |off: usize| -> u64 {
            u64::from_le_bytes([
                bytes[off],
                bytes[off + 1],
                bytes[off + 2],
                bytes[off + 3],
                bytes[off + 4],
                bytes[off + 5],
                bytes[off + 6],
                bytes[off + 7],
            ])
        };
        let l0 = load8(0) & MASK51;
        let l1 = (load8(6) >> 3) & MASK51;
        let l2 = (load8(12) >> 6) & MASK51;
        let l3 = (load8(19) >> 1) & MASK51;
        let l4 = (load8(24) >> 12) & MASK51;
        Self([l0, l1, l2, l3, l4])
    }

    fn reduce(&self) -> Self {
        let mut h = self.0;
        let c0 = h[0] >> 51;
        h[0] &= MASK51;
        h[1] += c0;
        let c1 = h[1] >> 51;
        h[1] &= MASK51;
        h[2] += c1;
        let c2 = h[2] >> 51;
        h[2] &= MASK51;
        h[3] += c2;
        let c3 = h[3] >> 51;
        h[3] &= MASK51;
        h[4] += c3;
        let c4 = h[4] >> 51;
        h[4] &= MASK51;
        h[0] += c4 * 19;
        let c0b = h[0] >> 51;
        h[0] &= MASK51;
        h[1] += c0b;
        Self(h)
    }

    fn to_bytes(&self) -> [u8; 32] {
        let mut h = self.reduce().reduce().0;
        // Subtract p = 2^255 - 19 if h >= p.
        let mut q = (h[0] + 19) >> 51;
        q = (h[1] + q) >> 51;
        q = (h[2] + q) >> 51;
        q = (h[3] + q) >> 51;
        q = (h[4] + q) >> 51;
        h[0] += 19 * q;
        let c0 = h[0] >> 51;
        h[0] &= MASK51;
        h[1] += c0;
        let c1 = h[1] >> 51;
        h[1] &= MASK51;
        h[2] += c1;
        let c2 = h[2] >> 51;
        h[2] &= MASK51;
        h[3] += c2;
        let c3 = h[3] >> 51;
        h[3] &= MASK51;
        h[4] += c3;
        h[4] &= MASK51;

        let mut out = [0u8; 32];
        let v0 = h[0] | (h[1] << 51);
        let v1 = (h[1] >> 13) | (h[2] << 38);
        let v2 = (h[2] >> 26) | (h[3] << 25);
        let v3 = (h[3] >> 39) | (h[4] << 12);
        out[0..8].copy_from_slice(&v0.to_le_bytes());
        out[8..16].copy_from_slice(&v1.to_le_bytes());
        out[16..24].copy_from_slice(&v2.to_le_bytes());
        out[24..32].copy_from_slice(&v3.to_le_bytes());
        out
    }

    fn add(&self, o: &Self) -> Self {
        Self([
            self.0[0] + o.0[0],
            self.0[1] + o.0[1],
            self.0[2] + o.0[2],
            self.0[3] + o.0[3],
            self.0[4] + o.0[4],
        ])
        .reduce()
    }

    fn sub(&self, o: &Self) -> Self {
        let b = o.reduce().0;
        let a = self.reduce().0;
        // Add 2*p to avoid underflow before reducing.
        const P2_0: u64 = 0xfffffffffffda;
        const P2_N: u64 = 0xffffffffffffe;
        Self([
            (a[0] + P2_0) - b[0],
            (a[1] + P2_N) - b[1],
            (a[2] + P2_N) - b[2],
            (a[3] + P2_N) - b[3],
            (a[4] + P2_N) - b[4],
        ])
        .reduce()
    }

    fn neg(&self) -> Self {
        Self::ZERO.sub(self)
    }

    fn mul(&self, o: &Self) -> Self {
        let a = self.reduce().0;
        let b = o.reduce().0;
        let a0 = a[0] as u128;
        let a1 = a[1] as u128;
        let a2 = a[2] as u128;
        let a3 = a[3] as u128;
        let a4 = a[4] as u128;
        let b0 = b[0] as u128;
        let b1 = b[1] as u128;
        let b2 = b[2] as u128;
        let b3 = b[3] as u128;
        let b4 = b[4] as u128;

        let b1_19 = b1 * 19;
        let b2_19 = b2 * 19;
        let b3_19 = b3 * 19;
        let b4_19 = b4 * 19;

        let mut t0 = a0 * b0 + a1 * b4_19 + a2 * b3_19 + a3 * b2_19 + a4 * b1_19;
        let mut t1 = a0 * b1 + a1 * b0 + a2 * b4_19 + a3 * b3_19 + a4 * b2_19;
        let mut t2 = a0 * b2 + a1 * b1 + a2 * b0 + a3 * b4_19 + a4 * b3_19;
        let mut t3 = a0 * b3 + a1 * b2 + a2 * b1 + a3 * b0 + a4 * b4_19;
        let mut t4 = a0 * b4 + a1 * b3 + a2 * b2 + a3 * b1 + a4 * b0;

        let m = MASK51 as u128;
        t1 += t0 >> 51;
        t0 &= m;
        t2 += t1 >> 51;
        t1 &= m;
        t3 += t2 >> 51;
        t2 &= m;
        t4 += t3 >> 51;
        t3 &= m;
        t0 += (t4 >> 51) * 19;
        t4 &= m;
        t1 += t0 >> 51;
        t0 &= m;
        Self([t0 as u64, t1 as u64, t2 as u64, t3 as u64, t4 as u64])
    }

    fn sq(&self) -> Self {
        self.mul(self)
    }

    fn pow_22523(&self) -> Self {
        // Compute x^((p - 5) / 8) = x^(2^252 - 3).
        let x2 = self.sq();
        let x9 = x2.sq().sq().mul(self);
        let x11 = x9.mul(&x2);
        let x22 = x11.sq();
        let x_5_0 = x22.mul(&x9);
        let x_10_5 = x_5_0.pow2k(5);
        let x_10_0 = x_10_5.mul(&x_5_0);
        let x_20_10 = x_10_0.pow2k(10);
        let x_20_0 = x_20_10.mul(&x_10_0);
        let x_40_20 = x_20_0.pow2k(20);
        let x_40_0 = x_40_20.mul(&x_20_0);
        let x_50_10 = x_40_0.pow2k(10);
        let x_50_0 = x_50_10.mul(&x_10_0);
        let x_100_50 = x_50_0.pow2k(50);
        let x_100_0 = x_100_50.mul(&x_50_0);
        let x_200_100 = x_100_0.pow2k(100);
        let x_200_0 = x_200_100.mul(&x_100_0);
        let x_250_50 = x_200_0.pow2k(50);
        let x_250_0 = x_250_50.mul(&x_50_0);
        x_250_0.pow2k(2).mul(self)
    }

    fn invert(&self) -> Self {
        // x^(p - 2) = x^(2^255 - 21) = (x^(2^252 - 3))^8 * x^3? Better: use standard addition chain.
        let z2 = self.sq();
        let z9 = z2.sq().sq().mul(self);
        let z11 = z9.mul(&z2);
        let z2_5_0 = z11.sq().mul(&z9);
        let z2_10_0 = z2_5_0.pow2k(5).mul(&z2_5_0);
        let z2_20_0 = z2_10_0.pow2k(10).mul(&z2_10_0);
        let z2_40_0 = z2_20_0.pow2k(20).mul(&z2_20_0);
        let z2_50_0 = z2_40_0.pow2k(10).mul(&z2_10_0);
        let z2_100_0 = z2_50_0.pow2k(50).mul(&z2_50_0);
        let z2_200_0 = z2_100_0.pow2k(100).mul(&z2_100_0);
        let z2_250_0 = z2_200_0.pow2k(50).mul(&z2_50_0);
        z2_250_0.pow2k(5).mul(&z11)
    }

    fn pow2k(&self, k: usize) -> Self {
        let mut r = *self;
        for _ in 0..k {
            r = r.sq();
        }
        r
    }

    fn is_zero(&self) -> bool {
        self.to_bytes().iter().all(|&b| b == 0)
    }

    fn is_negative(&self) -> bool {
        (self.to_bytes()[0] & 1) == 1
    }
}

/// Twisted Edwards curve constant `d = -121665 / 121666 mod p`.
fn ed_d() -> Fe {
    Fe::from_bytes(&[
        0xa3, 0x78, 0x59, 0x13, 0xca, 0x4d, 0xeb, 0x75, 0xab, 0xd8, 0x41, 0x41, 0x4d, 0x0a, 0x70,
        0x00, 0x98, 0xe8, 0x79, 0x77, 0x79, 0x40, 0xc7, 0x8c, 0x73, 0xfe, 0x6f, 0x2b, 0xee, 0x6c,
        0x03, 0x52,
    ])
}

/// `sqrt(-1) mod p`.
fn ed_sqrt_m1() -> Fe {
    Fe::from_bytes(&[
        0xb0, 0xa0, 0x0e, 0x4a, 0x27, 0x1b, 0xee, 0xc4, 0x78, 0xe4, 0x2f, 0xad, 0x06, 0x18, 0x43,
        0x2f, 0xa7, 0xd7, 0xfb, 0x3d, 0x99, 0x00, 0x4d, 0x2b, 0x0b, 0xdf, 0xc1, 0x4f, 0x80, 0x24,
        0x83, 0x2b,
    ])
}

/// Extended homogeneous Edwards point `(X : Y : Z : T)` with `x = X/Z, y = Y/Z, xy = T/Z`.
#[derive(Debug, Clone, Copy)]
struct ExtPoint {
    x: Fe,
    y: Fe,
    z: Fe,
    t: Fe,
}

impl ExtPoint {
    fn identity() -> Self {
        Self { x: Fe::ZERO, y: Fe::ONE, z: Fe::ONE, t: Fe::ZERO }
    }

    fn basepoint() -> Self {
        let mut by = [0u8; 32];
        by[0] = 0x58;
        for b in &mut by[1..32] {
            *b = 0x66;
        }
        // Standard RFC 8032 compressed basepoint B (y = 4/5 mod p, x positive).
        Self::decompress(&by).expect("valid RFC 8032 basepoint")
    }

    fn decompress(bytes: &[u8; 32]) -> Option<Self> {
        let sign = (bytes[31] >> 7) != 0;
        let mut y_bytes = *bytes;
        y_bytes[31] &= 0x7f;
        let y = Fe::from_bytes(&y_bytes);
        // Reject non-canonical y >= p.
        if y.to_bytes() != y_bytes {
            return None;
        }
        let y2 = y.sq();
        let u = y2.sub(&Fe::ONE);
        let v = ed_d().mul(&y2).add(&Fe::ONE);
        let v3 = v.sq().mul(&v);
        let v7 = v3.sq().mul(&v);
        let mut x = u.mul(&v3).mul(&u.mul(&v7).pow_22523());
        let check = v.mul(&x.sq());
        if !check.sub(&u).is_zero() {
            if check.add(&u).is_zero() {
                x = x.mul(&ed_sqrt_m1());
            } else {
                return None;
            }
        }
        if x.is_zero() && sign {
            return None;
        }
        if x.is_negative() != sign {
            x = x.neg();
        }
        Some(Self { x, y, z: Fe::ONE, t: x.mul(&y) })
    }

    fn compress(&self) -> [u8; 32] {
        let z_inv = self.z.invert();
        let x = self.x.mul(&z_inv);
        let y = self.y.mul(&z_inv);
        let mut out = y.to_bytes();
        if x.is_negative() {
            out[31] |= 0x80;
        }
        out
    }

    fn add(&self, o: &Self) -> Self {
        let d2 = ed_d().add(&ed_d());
        let a = self.y.sub(&self.x).mul(&o.y.sub(&o.x));
        let b = self.y.add(&self.x).mul(&o.y.add(&o.x));
        let c = self.t.mul(&d2).mul(&o.t);
        let z2 = self.z.add(&self.z);
        let d = z2.mul(&o.z);
        let e = b.sub(&a);
        let f = d.sub(&c);
        let g = d.add(&c);
        let h = b.add(&a);
        Self { x: e.mul(&f), y: g.mul(&h), z: f.mul(&g), t: e.mul(&h) }
    }

    fn double(&self) -> Self {
        let a = self.x.sq();
        let b = self.y.sq();
        let c = self.z.sq();
        let c = c.add(&c);
        let h = a.add(&b);
        let x_plus_y = self.x.add(&self.y).sq();
        let e = h.sub(&x_plus_y);
        let g = a.sub(&b);
        let f = c.add(&g);
        Self { x: e.mul(&f), y: g.mul(&h), z: f.mul(&g), t: e.mul(&h) }
    }

    fn scalar_mul(&self, scalar_le: &[u8; 32]) -> Self {
        let mut acc = Self::identity();
        let mut base = *self;
        for byte in scalar_le {
            for bit in 0..8 {
                if (byte >> bit) & 1 == 1 {
                    acc = acc.add(&base);
                }
                base = base.double();
            }
        }
        acc
    }
}

/// Group order `L = 2^252 + 27742317777372353535851937790883648493` (little-endian bytes).
const ED25519_L: [u8; 32] = [
    0xed, 0xd3, 0xf5, 0x5c, 0x1a, 0x63, 0x12, 0x58, 0xd6, 0x9c, 0xf7, 0xa2, 0xde, 0xf9, 0xde, 0x14,
    0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x10,
];

fn is_canonical_scalar(s: &[u8; 32]) -> bool {
    for i in (0..32).rev() {
        if s[i] < ED25519_L[i] {
            return true;
        }
        if s[i] > ED25519_L[i] {
            return false;
        }
    }
    false
}

/// Reduce a 64-byte little-endian integer modulo `L` using schoolbook bit-by-bit Barrett/shift-sub.
fn reduce_mod_l(hash: &[u8; 64]) -> [u8; 32] {
    // Process from bit 511 down to 0 maintaining remainder r < L in 33 bytes (r[32] <= 1).
    let mut rem = [0u8; 33];
    for byte_idx in (0..64).rev() {
        for bit_idx in (0..8).rev() {
            // rem = rem * 2 + bit
            let mut carry = (hash[byte_idx] >> bit_idx) & 1;
            for b in &mut rem {
                let next = (*b >> 7) & 1;
                *b = (*b << 1) | carry;
                carry = next;
            }
            if ge_l(&rem) {
                sub_l(&mut rem);
            }
        }
    }
    let mut out = [0u8; 32];
    out.copy_from_slice(&rem[..32]);
    out
}

fn ge_l(rem: &[u8; 33]) -> bool {
    if rem[32] > 0 {
        return true;
    }
    for i in (0..32).rev() {
        if rem[i] > ED25519_L[i] {
            return true;
        }
        if rem[i] < ED25519_L[i] {
            return false;
        }
    }
    true
}

fn sub_l(rem: &mut [u8; 33]) {
    let mut borrow = 0u16;
    for i in 0..32 {
        let a = rem[i] as u16;
        let b = ED25519_L[i] as u16 + borrow;
        if a >= b {
            rem[i] = (a - b) as u8;
            borrow = 0;
        } else {
            rem[i] = (a + 256 - b) as u8;
            borrow = 1;
        }
    }
    rem[32] = rem[32].wrapping_sub(borrow as u8);
}

/// Verify an Ed25519 signature (RFC 8032) over `message` using `public_key` (32 bytes)
/// and `signature` (64 bytes).
pub fn verify_ed25519(public_key: &[u8; 32], message: &[u8], signature: &[u8; 64]) -> bool {
    let mut r_bytes = [0u8; 32];
    let mut s_bytes = [0u8; 32];
    r_bytes.copy_from_slice(&signature[..32]);
    s_bytes.copy_from_slice(&signature[32..]);

    if !is_canonical_scalar(&s_bytes) {
        return false;
    }
    let Some(a_point) = ExtPoint::decompress(public_key) else {
        return false;
    };
    let Some(r_point) = ExtPoint::decompress(&r_bytes) else {
        return false;
    };

    let mut hash_input = Vec::with_capacity(64 + message.len());
    hash_input.extend_from_slice(&r_bytes);
    hash_input.extend_from_slice(public_key);
    hash_input.extend_from_slice(message);
    let h = reduce_mod_l(&sha512(&hash_input));

    let lhs = ExtPoint::basepoint().scalar_mul(&s_bytes);
    let rhs = r_point.add(&a_point.scalar_mul(&h));
    constant_time_eq(&lhs.compress(), &rhs.compress())
}

// ---------------------------------------------------------------------------
// Minisign public key & signature verification + raw `ed25519:<base64>`
// ---------------------------------------------------------------------------

/// Verify a signature string in either:
/// - Raw Ed25519 format: `"ed25519:<base64_64_bytes>"` with `"ed25519:<base64_32_bytes>"` public key
/// - Standard Minisign format (multi-line `.minisig` + `RW...` public key, supporting both legacy
///   `Ed` and prehashed `ED` BLAKE2b-512 algorithms).
pub fn verify_release_signature(
    public_key_str: &str,
    signature_str: &str,
    payload: &[u8],
) -> Result<(), String> {
    let pk_trim = public_key_str.trim();
    let sig_trim = signature_str.trim();

    if let (Some(pk_b64), Some(sig_b64)) = (
        pk_trim.strip_prefix("ed25519:"),
        sig_trim.strip_prefix("ed25519:"),
    ) {
        let pk_bytes = base64_decode(pk_b64.trim())?;
        let sig_bytes = base64_decode(sig_b64.trim())?;
        let pk: [u8; 32] = pk_bytes
            .try_into()
            .map_err(|_| "ed25519 public key must be 32 bytes".to_string())?;
        let sig: [u8; 64] = sig_bytes
            .try_into()
            .map_err(|_| "ed25519 signature must be 64 bytes".to_string())?;
        if verify_ed25519(&pk, payload, &sig) {
            return Ok(());
        }
        return Err("Ed25519 signature verification failed".to_string());
    }

    verify_minisign(pk_trim, sig_trim, payload)
}

/// Verify a Minisign public key (`RW...` or two-line `.pub`) and `.minisig` block over `payload`.
pub fn verify_minisign(public_key_str: &str, minisig_text: &str, payload: &[u8]) -> Result<(), String> {
    // Public key line may be bare base64 (`RW...`) or a 2-line file starting with `untrusted comment:`.
    let pk_line = public_key_str
        .lines()
        .map(str::trim)
        .find(|l| !l.is_empty() && !l.starts_with("untrusted comment:"))
        .ok_or_else(|| "missing Minisign public key line".to_string())?;
    let pk_raw = base64_decode(pk_line)?;
    if pk_raw.len() != 42 || &pk_raw[0..2] != b"Ed" {
        return Err("invalid Minisign public key structure".to_string());
    }
    let pk_key_id = &pk_raw[2..10];
    let mut pk_ed = [0u8; 32];
    pk_ed.copy_from_slice(&pk_raw[10..42]);

    let lines: Vec<&str> = minisig_text
        .lines()
        .map(str::trim)
        .filter(|l| !l.is_empty())
        .collect();
    if lines.len() < 2 {
        return Err("invalid Minisign signature: expected at least 2 lines".to_string());
    }
    // Line 0: untrusted comment (optional if single-line base64), Line 1: signature
    let sig_idx = if lines[0].starts_with("untrusted comment:") { 1 } else { 0 };
    let sig_raw = base64_decode(lines[sig_idx])?;
    if sig_raw.len() != 74 {
        return Err(format!("invalid Minisign signature length: {}", sig_raw.len()));
    }
    let alg = &sig_raw[0..2];
    let sig_key_id = &sig_raw[2..10];
    if sig_key_id != pk_key_id {
        return Err("Minisign key ID mismatch".to_string());
    }
    let mut sig_ed = [0u8; 64];
    sig_ed.copy_from_slice(&sig_raw[10..74]);

    let verified = match alg {
        b"Ed" => verify_ed25519(&pk_ed, payload, &sig_ed),
        b"ED" => {
            let prehash = blake2b_512(payload);
            verify_ed25519(&pk_ed, &prehash, &sig_ed)
        }
        _ => return Err("unsupported Minisign signature algorithm".to_string()),
    };
    if !verified {
        return Err("Minisign primary signature verification failed".to_string());
    }

    // If trusted comment + global signature are present, verify global signature as well.
    if lines.len() >= sig_idx + 3 {
        if let Some(trusted_comment) = lines[sig_idx + 1].strip_prefix("trusted comment:") {
            let global_raw = base64_decode(lines[sig_idx + 2])?;
            let global_sig: [u8; 64] = global_raw
                .try_into()
                .map_err(|_| "invalid Minisign global signature length".to_string())?;
            let mut global_msg = Vec::with_capacity(64 + trusted_comment.len());
            global_msg.extend_from_slice(&sig_ed);
            global_msg.extend_from_slice(trusted_comment.trim_start().as_bytes());
            if !verify_ed25519(&pk_ed, &global_msg, &global_sig) {
                return Err("Minisign trusted-comment global signature verification failed".into());
            }
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Base64 (RFC 4648 standard)
// ---------------------------------------------------------------------------

const B64_ALPHABET: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(input: &[u8]) -> String {
    let mut out = String::with_capacity((input.len() + 2) / 3 * 4);
    for chunk in input.chunks(3) {
        let b0 = chunk[0] as u32;
        let b1 = if chunk.len() > 1 { chunk[1] as u32 } else { 0 };
        let b2 = if chunk.len() > 2 { chunk[2] as u32 } else { 0 };
        let triple = (b0 << 16) | (b1 << 8) | b2;
        out.push(B64_ALPHABET[((triple >> 18) & 0x3f) as usize] as char);
        out.push(B64_ALPHABET[((triple >> 12) & 0x3f) as usize] as char);
        if chunk.len() > 1 {
            out.push(B64_ALPHABET[((triple >> 6) & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
        if chunk.len() > 2 {
            out.push(B64_ALPHABET[(triple & 0x3f) as usize] as char);
        } else {
            out.push('=');
        }
    }
    out
}

pub fn base64_decode(input: &str) -> Result<Vec<u8>, String> {
    let clean: Vec<u8> = input
        .bytes()
        .filter(|b| !b.is_ascii_whitespace())
        .collect();
    if clean.len() % 4 != 0 {
        return Err("invalid base64 length".to_string());
    }
    let val = |b: u8| -> Result<u8, String> {
        match b {
            b'A'..=b'Z' => Ok(b - b'A'),
            b'a'..=b'z' => Ok(b - b'a' + 26),
            b'0'..=b'9' => Ok(b - b'0' + 52),
            b'+' => Ok(62),
            b'/' => Ok(63),
            _ => Err(format!("invalid base64 byte: 0x{b:02x}")),
        }
    };
    let mut out = Vec::with_capacity(clean.len() / 4 * 3);
    for chunk in clean.chunks_exact(4) {
        let v0 = val(chunk[0])?;
        let v1 = val(chunk[1])?;
        out.push((v0 << 2) | (v1 >> 4));
        if chunk[2] != b'=' {
            let v2 = val(chunk[2])?;
            out.push((v1 << 4) | (v2 >> 2));
            if chunk[3] != b'=' {
                let v3 = val(chunk[3])?;
                out.push((v2 << 6) | v3);
            }
        }
    }
    Ok(out)
}

// ---------------------------------------------------------------------------
// Path-traversal-safe archive extraction (.tar.gz and .zip)
// ---------------------------------------------------------------------------

/// Validate that an archive or template entry path is strictly relative without `..` or root prefixes.
pub fn validate_safe_relative_path(entry_path: &str) -> Result<(), String> {
    if entry_path.is_empty() || entry_path.contains('\0') {
        return Err("empty or NUL-containing archive entry path".to_string());
    }
    if entry_path.starts_with('/') || entry_path.starts_with('\\') {
        return Err(format!("absolute path rejected: `{entry_path}`"));
    }
    let bytes = entry_path.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        return Err(format!("drive-prefixed path rejected: `{entry_path}`"));
    }
    let normalized = entry_path.replace('\\', "/");
    let p = Path::new(&normalized);
    for comp in p.components() {
        match comp {
            Component::Normal(_) | Component::CurDir => {}
            Component::ParentDir | Component::RootDir | Component::Prefix(_) => {
                return Err(format!("path traversal rejected: `{entry_path}`"));
            }
        }
    }
    Ok(())
}

/// Extract a single named binary (matching file stem/name) from a `.tar.gz` archive safely.
pub fn extract_binary_from_tar_gz(archive_bytes: &[u8], expected_names: &[&str]) -> Result<Vec<u8>, String> {
    let mut decoder = GzDecoder::new(archive_bytes);
    let mut tar_bytes = Vec::new();
    decoder
        .read_to_end(&mut tar_bytes)
        .map_err(|e| format!("failed to decompress .tar.gz archive: {e}"))?;

    let mut pos = 0usize;
    while pos + 512 <= tar_bytes.len() {
        let header = &tar_bytes[pos..pos + 512];
        if header.iter().all(|&b| b == 0) {
            break;
        }
        let name_end = header[0..100].iter().position(|&b| b == 0).unwrap_or(100);
        let name_part = std::str::from_utf8(&header[0..name_end])
            .map_err(|_| "invalid UTF-8 tar entry name".to_string())?;
        let prefix_end = header[345..500].iter().position(|&b| b == 0).unwrap_or(155);
        let prefix_part = std::str::from_utf8(&header[345..345 + prefix_end]).unwrap_or("");
        let full_name = if prefix_part.is_empty() {
            name_part.to_string()
        } else {
            format!("{prefix_part}/{name_part}")
        };

        let size_str = std::str::from_utf8(&header[124..136])
            .unwrap_or("")
            .trim_matches(|c: char| c == '\0' || c.is_ascii_whitespace());
        let size = usize::from_str_radix(size_str, 8)
            .map_err(|_| format!("invalid tar octal size `{size_str}`"))?;
        let typeflag = header[156];

        pos += 512;
        if pos + size > tar_bytes.len() {
            return Err("truncated tar archive entry".to_string());
        }
        let data = &tar_bytes[pos..pos + size];
        let padded = (size + 511) & !511;
        pos += padded;

        validate_safe_relative_path(&full_name)?;
        // Reject symlinks/hardlinks when scanning for the executable.
        if typeflag == b'0' || typeflag == 0 {
            let file_name = Path::new(&full_name)
                .file_name()
                .and_then(|s| s.to_str())
                .unwrap_or("");
            if expected_names.iter().any(|&n| n == file_name) {
                return Ok(data.to_vec());
            }
        }
    }
    Err(format!(
        "archive did not contain expected binary ({})",
        expected_names.join(" or ")
    ))
}

/// Extract a single named binary from a `.zip` archive safely (supports Stored=0 and Deflate=8).
pub fn extract_binary_from_zip(archive_bytes: &[u8], expected_names: &[&str]) -> Result<Vec<u8>, String> {
    // Find End of Central Directory record (PK\x05\x06).
    let mut eocd = None;
    let min_pos = archive_bytes.len().saturating_sub(65_557);
    if archive_bytes.len() >= 22 {
        for i in (min_pos..=archive_bytes.len() - 22).rev() {
            if &archive_bytes[i..i + 4] == b"PK\x05\x06" {
                eocd = Some(i);
                break;
            }
        }
    }
    let eocd_pos = eocd.ok_or_else(|| "invalid zip archive: missing EOCD record".to_string())?;
    let total_entries = u16::from_le_bytes([archive_bytes[eocd_pos + 10], archive_bytes[eocd_pos + 11]]) as usize;
    let cd_offset = u32::from_le_bytes([
        archive_bytes[eocd_pos + 16],
        archive_bytes[eocd_pos + 17],
        archive_bytes[eocd_pos + 18],
        archive_bytes[eocd_pos + 19],
    ]) as usize;

    let mut pos = cd_offset;
    for _ in 0..total_entries {
        if pos + 46 > archive_bytes.len() || &archive_bytes[pos..pos + 4] != b"PK\x01\x02" {
            return Err("invalid zip central directory header".to_string());
        }
        let method = u16::from_le_bytes([archive_bytes[pos + 10], archive_bytes[pos + 11]]);
        let comp_size = u32::from_le_bytes([
            archive_bytes[pos + 20],
            archive_bytes[pos + 21],
            archive_bytes[pos + 22],
            archive_bytes[pos + 23],
        ]) as usize;
        let name_len = u16::from_le_bytes([archive_bytes[pos + 28], archive_bytes[pos + 29]]) as usize;
        let extra_len = u16::from_le_bytes([archive_bytes[pos + 30], archive_bytes[pos + 31]]) as usize;
        let comment_len = u16::from_le_bytes([archive_bytes[pos + 32], archive_bytes[pos + 33]]) as usize;
        let local_offset = u32::from_le_bytes([
            archive_bytes[pos + 42],
            archive_bytes[pos + 43],
            archive_bytes[pos + 44],
            archive_bytes[pos + 45],
        ]) as usize;

        if pos + 46 + name_len > archive_bytes.len() {
            return Err("truncated zip central directory entry".to_string());
        }
        let entry_name = std::str::from_utf8(&archive_bytes[pos + 46..pos + 46 + name_len])
            .map_err(|_| "invalid UTF-8 zip entry name".to_string())?;
        validate_safe_relative_path(entry_name)?;

        pos += 46 + name_len + extra_len + comment_len;

        let file_name = Path::new(entry_name)
            .file_name()
            .and_then(|s| s.to_str())
            .unwrap_or("");
        if expected_names.iter().any(|&n| n == file_name) {
            if local_offset + 30 > archive_bytes.len()
                || &archive_bytes[local_offset..local_offset + 4] != b"PK\x03\x04"
            {
                return Err("invalid zip local file header".to_string());
            }
            let l_name_len = u16::from_le_bytes([
                archive_bytes[local_offset + 26],
                archive_bytes[local_offset + 27],
            ]) as usize;
            let l_extra_len = u16::from_le_bytes([
                archive_bytes[local_offset + 28],
                archive_bytes[local_offset + 29],
            ]) as usize;
            let data_start = local_offset + 30 + l_name_len + l_extra_len;
            if data_start + comp_size > archive_bytes.len() {
                return Err("truncated zip file payload".to_string());
            }
            let comp_data = &archive_bytes[data_start..data_start + comp_size];
            return match method {
                0 => Ok(comp_data.to_vec()),
                8 => {
                    let mut dec = DeflateDecoder::new(comp_data);
                    let mut out = Vec::new();
                    dec.read_to_end(&mut out)
                        .map_err(|e| format!("zip deflate error: {e}"))?;
                    Ok(out)
                }
                other => Err(format!("unsupported zip compression method {other}")),
            };
        }
    }
    Err(format!(
        "zip archive did not contain expected binary ({})",
        expected_names.join(" or ")
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hex_decode(s: &str) -> Vec<u8> {
        (0..s.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&s[i..i + 2], 16).unwrap())
            .collect()
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
    }

    #[test]
    fn blake2b_matches_rfc7693_vector() {
        assert_eq!(
            hex_encode(&blake2b_512(b"abc")),
            "ba80a53f981c4d0d6a2797b69f12f6e94c212f14685ac4b74b12bb6fdbffa2d17d87c5392aab792dc252d5de4533cc9518d38aa8dbf1925ab92386edd4009923"
        );
    }

    #[test]
    fn ed25519_matches_rfc8032_test_vectors() {
        // RFC 8032 Section 7.1 TEST 1 (empty message)
        let pk1: [u8; 32] =
            hex_decode("d75a980182b10ab7d54bfed3c964073a0ee172f3daa62325af021a68f707511a")
                .try_into()
                .unwrap();
        let sig1: [u8; 64] = hex_decode(
            "e5564300c360ac729086e2cc806e828a84877f1eb8e5d974d873e06522490155\
             5fb8821590a33bacc61e39701cf9b46bd25bf5f0595bbe24655141438e7a100b",
        )
        .try_into()
        .unwrap();
        assert!(verify_ed25519(&pk1, b"", &sig1));
        assert!(!verify_ed25519(&pk1, b"tampered", &sig1));

        // RFC 8032 Section 7.1 TEST 2 (1-byte message 0x72)
        let pk2: [u8; 32] =
            hex_decode("3d4017c3e843895a92b70aa74d1b7ebc9c982ccf2ec4968cc0cd55f12af4660c")
                .try_into()
                .unwrap();
        let sig2: [u8; 64] = hex_decode(
            "92a009a9f0d4cab8720e820b5f642540a2b27b5416503f8fb3762223ebdb69da\
             085ac1e43e15996e458f3613d0f11d8c387b2eaeb4302aeeb00d291612bb0c00",
        )
        .try_into()
        .unwrap();
        assert!(verify_ed25519(&pk2, &[0x72], &sig2));
        let mut bad_sig = sig2;
        bad_sig[0] ^= 1;
        assert!(!verify_ed25519(&pk2, &[0x72], &bad_sig));

        // Also test ed25519:<base64> wrapper & Minisign wrapper around RFC vector 2.
        let pk_str = format!("ed25519:{}", base64_encode(&pk2));
        let sig_str = format!("ed25519:{}", base64_encode(&sig2));
        assert!(verify_release_signature(&pk_str, &sig_str, &[0x72]).is_ok());

        let mut ms_pk = Vec::new();
        ms_pk.extend_from_slice(b"Ed");
        ms_pk.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        ms_pk.extend_from_slice(&pk2);
        let mut ms_sig = Vec::new();
        ms_sig.extend_from_slice(b"Ed");
        ms_sig.extend_from_slice(&[1, 2, 3, 4, 5, 6, 7, 8]);
        ms_sig.extend_from_slice(&sig2);
        let minisig = format!("untrusted comment: test\n{}\n", base64_encode(&ms_sig));
        assert!(verify_minisign(&base64_encode(&ms_pk), &minisig, &[0x72]).is_ok());
    }

    #[test]
    fn path_traversal_guard_rejects_escape_paths() {
        assert!(validate_safe_relative_path("ferroui").is_ok());
        assert!(validate_safe_relative_path("bin/ferroui").is_ok());
        assert!(validate_safe_relative_path("../etc/passwd").is_err());
        assert!(validate_safe_relative_path("a/../../evil").is_err());
        assert!(validate_safe_relative_path("/usr/bin/ferroui").is_err());
        assert!(validate_safe_relative_path("C:\\Windows\\evil.exe").is_err());
    }
}
