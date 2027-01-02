//! Reading of little-endian values. Every read is checked: `None` is the end of the data.

/// A position in some data.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Bytes<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Bytes<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, at: 0 }
    }

    /// The data from an offset on.
    pub fn from(data: &'a [u8], at: usize) -> Option<Self> {
        (at <= data.len()).then_some(Self { data, at })
    }

    pub fn remaining(&self) -> usize {
        self.data.len() - self.at
    }

    /// What was not read yet.
    pub fn rest(&self) -> &'a [u8] {
        &self.data[self.at..]
    }

    pub fn take(&mut self, count: usize) -> Option<&'a [u8]> {
        let taken = self.rest().get(..count)?;
        self.at += count;
        Some(taken)
    }

    pub fn skip(&mut self, count: usize) -> Option<()> {
        self.take(count).map(|_| ())
    }

    fn array<const N: usize>(&mut self) -> Option<[u8; N]> {
        self.take(N)?.try_into().ok()
    }

    pub fn u8(&mut self) -> Option<u8> {
        self.array::<1>().map(|[byte]| byte)
    }

    pub fn u16(&mut self) -> Option<u16> {
        self.array().map(u16::from_le_bytes)
    }

    pub fn i16(&mut self) -> Option<i16> {
        self.array().map(i16::from_le_bytes)
    }

    pub fn u32(&mut self) -> Option<u32> {
        self.array().map(u32::from_le_bytes)
    }

    pub fn i32(&mut self) -> Option<i32> {
        self.array().map(i32::from_le_bytes)
    }

    /// A number that is finite.
    pub fn f32(&mut self) -> Option<f64> {
        let value = self.array().map(f32::from_le_bytes)?;
        value.is_finite().then_some(f64::from(value))
    }

    /// A 16-bit integer as a coordinate.
    pub fn short(&mut self) -> Option<f64> {
        self.i16().map(f64::from)
    }

    /// A 32-bit integer as a coordinate.
    pub fn long(&mut self) -> Option<f64> {
        self.i32().map(f64::from)
    }

    /// A count of things of `size` bytes each, as far as there is data for them.
    pub fn count(&self, count: u32, size: usize) -> Option<usize> {
        let count = usize::try_from(count).ok()?;
        (count <= self.remaining() / size.max(1)).then_some(count)
    }

    /// UTF-16 text of `count` units.
    pub fn utf16(&mut self, count: usize) -> Option<Vec<u16>> {
        let data = self.take(count.checked_mul(2)?)?;
        Some(
            data.as_chunks::<2>()
                .0
                .iter()
                .map(|unit| u16::from_le_bytes(*unit))
                .collect(),
        )
    }
}

/// Text up to the first zero.
pub(crate) fn until_zero(units: &[u16]) -> String {
    let end = units
        .iter()
        .position(|unit| *unit == 0)
        .unwrap_or(units.len());
    String::from_utf16_lossy(&units[..end])
}
