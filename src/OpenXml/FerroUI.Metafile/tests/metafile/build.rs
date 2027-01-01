//! Builders of small metafiles.

/// Red, green and blue as the records of GDI have them.
pub const fn rgb(red: u8, green: u8, blue: u8) -> u32 {
    u32::from_le_bytes([red, green, blue, 0])
}

pub const BLACK: u32 = rgb(0, 0, 0);
pub const WHITE: u32 = rgb(255, 255, 255);
pub const RED: u32 = rgb(255, 0, 0);
pub const GREEN: u32 = rgb(0, 255, 0);
pub const BLUE: u32 = rgb(0, 0, 255);

pub const SRCCOPY: u32 = 0xCC_0020;
pub const SRCAND: u32 = 0x88_00C6;
pub const SRCPAINT: u32 = 0xEE_0086;
pub const SRCINVERT: u32 = 0x66_0046;
pub const PATCOPY: u32 = 0xF0_0021;
pub const DSTINVERT: u32 = 0x55_0009;
pub const BLACKNESS: u32 = 0x42;
pub const WHITENESS: u32 = 0xFF_0062;

pub fn words(values: &[i16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

pub fn longs(values: &[i32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

pub fn floats(values: &[f32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

pub fn utf16(text: &str) -> Vec<u8> {
    text.encode_utf16().flat_map(u16::to_le_bytes).collect()
}

fn low(value: u32) -> i16 {
    value as u16 as i16
}

fn high(value: u32) -> i16 {
    (value >> 16) as u16 as i16
}

/// A device-independent bitmap: its header with the table behind it, and its pixels.
#[derive(Clone)]
pub struct Dib {
    pub info: Vec<u8>,
    pub bits: Vec<u8>,
}

impl Dib {
    /// `table` has colors as blue, green, red and zero, or the masks of the channels.
    pub fn new(
        width: i32,
        height: i32,
        depth: i16,
        compression: i32,
        table: &[u32],
        bits: &[u8],
    ) -> Self {
        let mut info = longs(&[40, width, height]);
        info.extend(words(&[1, depth]));
        let colors = if depth <= 8 { table.len() as i32 } else { 0 };
        info.extend(longs(&[compression, bits.len() as i32, 0, 0, colors, 0]));
        info.extend(table.iter().flat_map(|entry| entry.to_le_bytes()));
        Self {
            info,
            bits: bits.to_vec(),
        }
    }

    /// Two pixels beside each other, red and blue.
    pub fn red_and_blue() -> Self {
        Self::new(2, 1, 24, 0, &[], &[0, 0, 255, 255, 0, 0, 0, 0])
    }

    /// The pixels behind the header.
    pub fn packed(&self) -> Vec<u8> {
        [&*self.info, &*self.bits].concat()
    }
}

/// A Windows metafile.
#[derive(Clone)]
pub struct Wmf {
    place: Option<[i16; 5]>,
    records: Vec<u8>,
}

impl Wmf {
    /// A file without the header for its place.
    pub fn bare() -> Self {
        Self {
            place: None,
            records: Vec::new(),
        }
    }

    /// A file whose unit is 1/96 inch.
    pub fn new(width: i16, height: i16) -> Self {
        Self::placed([0, 0, width, height], 96)
    }

    pub fn placed([left, top, right, bottom]: [i16; 4], inch: i16) -> Self {
        Self {
            place: Some([left, top, right, bottom, inch]),
            records: Vec::new(),
        }
    }

    pub fn bytes(mut self, function: u16, parameters: &[u8]) -> Self {
        let size = parameters.len().div_ceil(2) as u32 + 3;
        self.records.extend(size.to_le_bytes());
        self.records.extend(function.to_le_bytes());
        self.records.extend(parameters);
        if parameters.len() % 2 == 1 {
            self.records.push(0);
        }
        self
    }

    pub fn record(self, function: u16, parameters: &[i16]) -> Self {
        self.bytes(function, &words(parameters))
    }

    pub fn pen(self, style: i16, width: i16, color: u32) -> Self {
        self.record(0x02FA, &[style, width, 0, low(color), high(color)])
    }

    pub fn brush(self, style: i16, color: u32, hatch: i16) -> Self {
        self.record(0x02FC, &[style, low(color), high(color), hatch])
    }

    /// A font without a line below it, in the regular weight.
    pub fn font(self, height: i16, escapement: i16, charset: u8, name: &str) -> Self {
        let mut parameters = words(&[height, 0, escapement, escapement, 400]);
        parameters.extend([0, 0, 0, charset, 0, 0, 0, 0]);
        parameters.extend(name.bytes().chain([0]));
        self.bytes(0x02FB, &parameters)
    }

    pub fn select(self, number: i16) -> Self {
        self.record(0x012D, &[number])
    }

    pub fn delete(self, number: i16) -> Self {
        self.record(0x01F0, &[number])
    }

    /// Selects a pen that draws nothing, as the object with the number `number`.
    pub fn no_pen(self, number: i16) -> Self {
        self.pen(5, 0, BLACK).select(number)
    }

    pub fn rectangle(self, left: i16, top: i16, right: i16, bottom: i16) -> Self {
        self.record(0x041B, &[bottom, right, top, left])
    }

    pub fn text_color(self, color: u32) -> Self {
        self.record(0x0209, &[low(color), high(color)])
    }

    pub fn back_color(self, color: u32) -> Self {
        self.record(0x0201, &[low(color), high(color)])
    }

    /// The background of text and dashes is not drawn.
    pub fn transparent(self) -> Self {
        self.record(0x0102, &[1])
    }

    pub fn text(self, x: i16, y: i16, text: &[u8]) -> Self {
        let mut parameters = words(&[text.len() as i16]);
        parameters.extend(text);
        if text.len() % 2 == 1 {
            parameters.push(0);
        }
        parameters.extend(words(&[y, x]));
        self.bytes(0x0521, &parameters)
    }

    /// Text with options, the rectangle they are for, and the widths of its characters.
    pub fn ext_text(
        self,
        at: [i16; 2],
        options: i16,
        rect: Option<[i16; 4]>,
        text: &[u8],
        widths: &[i16],
    ) -> Self {
        let mut parameters = words(&[at[1], at[0], text.len() as i16, options]);
        parameters.extend(rect.map(|rect| words(&rect)).unwrap_or_default());
        parameters.extend(text);
        if text.len() % 2 == 1 {
            parameters.push(0);
        }
        parameters.extend(words(widths));
        self.bytes(0x0A32, &parameters)
    }

    /// Draws a part of a bitmap. Both rectangles are left, top, width and height.
    pub fn stretch_dib(self, operation: u32, dib: &Dib, from: [i16; 4], to: [i16; 4]) -> Self {
        let mut parameters = words(&[low(operation), high(operation), 0]);
        parameters.extend(words(&[
            from[3], from[2], from[1], from[0], to[3], to[2], to[1], to[0],
        ]));
        parameters.extend(dib.packed());
        self.bytes(0x0F43, &parameters)
    }

    pub fn pat_blt(self, operation: u32, [x, y, width, height]: [i16; 4]) -> Self {
        self.record(
            0x061D,
            &[low(operation), high(operation), height, width, y, x],
        )
    }

    pub fn build(&self) -> Vec<u8> {
        let mut data = Vec::new();
        if let Some([left, top, right, bottom, inch]) = self.place {
            data.extend([0xD7, 0xCD, 0xC6, 0x9A]);
            data.extend(words(&[0, left, top, right, bottom, inch, 0, 0, 0]));
        }
        let size = (self.records.len() as u32 + 18 + 6) / 2;
        data.extend(words(&[1, 9, 0x300, low(size), high(size), 16, 1000, 0, 0]));
        data.extend(&self.records);
        data.extend([3, 0, 0, 0, 0, 0]);
        data
    }
}

/// An enhanced metafile for a screen with 96 dots in an inch.
#[derive(Clone)]
pub struct Emf {
    /// The size in inches.
    size: [i32; 2],
    records: Vec<u8>,
    count: i32,
}

impl Emf {
    /// A picture of so many inches, whose pixels are 1/96 inch.
    pub fn new(width: i32, height: i32) -> Self {
        Self {
            size: [width, height],
            records: Vec::new(),
            count: 2,
        }
    }

    pub fn bytes(mut self, kind: u32, parameters: &[u8]) -> Self {
        let length = parameters.len().next_multiple_of(4);
        self.records.extend(kind.to_le_bytes());
        self.records.extend((length as u32 + 8).to_le_bytes());
        self.records.extend(parameters);
        self.records
            .extend(std::iter::repeat_n(0, length - parameters.len()));
        self.count += 1;
        self
    }

    pub fn record(self, kind: u32, parameters: &[i32]) -> Self {
        self.bytes(kind, &longs(parameters))
    }

    /// Selects an object of the file, or one that every device has.
    pub fn select(self, number: u32) -> Self {
        self.record(37, &[number as i32])
    }

    pub fn stock(self, number: u32) -> Self {
        self.select(0x8000_0000 | number)
    }

    pub fn no_pen(self) -> Self {
        self.stock(8)
    }

    /// Makes a brush and selects it.
    pub fn brush(self, number: u32, color: u32) -> Self {
        self.record(39, &[number as i32, 0, color as i32, 0])
            .select(number)
    }

    /// Makes a pen and selects it.
    pub fn pen(self, number: u32, style: i32, width: i32, color: u32) -> Self {
        self.record(38, &[number as i32, style, width, 0, color as i32])
            .select(number)
    }

    pub fn rectangle(self, left: i32, top: i32, right: i32, bottom: i32) -> Self {
        self.record(43, &[left, top, right, bottom])
    }

    /// Makes a font and selects it.
    pub fn font(self, number: u32, height: i32, escapement: i32, name: &str) -> Self {
        let mut parameters = longs(&[number as i32, height, 0, escapement, escapement, 400]);
        parameters.extend([0; 8]);
        let mut name = utf16(name);
        name.resize(64, 0);
        parameters.extend(name);
        self.bytes(82, &parameters).select(number)
    }

    /// Text of UTF-16 units with the distances between them.
    pub fn text(
        self,
        at: [i32; 2],
        options: i32,
        rect: [i32; 4],
        units: &[u8],
        spaces: &[i32],
    ) -> Self {
        let text_at = 76;
        let spaces_at = if spaces.is_empty() {
            0
        } else {
            text_at + units.len().next_multiple_of(4) as i32
        };
        let mut parameters = longs(&[0, 0, -1, -1, 2]);
        parameters.extend(floats(&[1.0, 1.0]));
        parameters.extend(longs(&[
            at[0],
            at[1],
            units.len() as i32 / 2,
            text_at,
            options,
        ]));
        parameters.extend(longs(&rect));
        parameters.extend(longs(&[spaces_at]));
        parameters.extend(units);
        parameters.resize(parameters.len().next_multiple_of(4), 0);
        parameters.extend(longs(spaces));
        self.bytes(84, &parameters)
    }

    /// The places of a bitmap that follows the fixed part of a record, which has `fixed` bytes with
    /// its header.
    pub fn places(fixed: usize, dib: &Dib) -> [i32; 4] {
        let (info, bits) = (dib.info.len(), dib.bits.len());
        [
            fixed as i32,
            info as i32,
            (fixed + info) as i32,
            bits as i32,
        ]
    }

    /// StretchBlt and the records like it, whose parameters are the same.
    pub fn stretch_blt(
        self,
        kind: u32,
        operation: u32,
        dib: &Dib,
        from: [i32; 4],
        to: [i32; 4],
    ) -> Self {
        let mut parameters = longs(&[0, 0, -1, -1]);
        parameters.extend(longs(&to));
        parameters.extend(longs(&[operation as i32, from[0], from[1]]));
        parameters.extend(floats(&[1.0, 0.0, 0.0, 1.0, 0.0, 0.0]));
        parameters.extend(longs(&[0, 0]));
        parameters.extend(longs(&Self::places(108, dib)));
        parameters.extend(longs(&[from[2], from[3]]));
        parameters.extend(dib.packed());
        self.bytes(kind, &parameters)
    }

    /// A comment with EMF+ records.
    pub fn plus(self, records: &Plus) -> Self {
        let mut parameters = longs(&[records.0.len() as i32 + 4]);
        parameters.extend(b"EMF+");
        parameters.extend(&records.0);
        self.bytes(70, &parameters)
    }

    pub fn build(&self) -> Vec<u8> {
        let [width, height] = self.size;
        let size = self.records.len() as i32 + 108 + 20;
        // The bounds in pixels, and the frame in hundredths of a millimeter.
        let mut data = longs(&[
            1,
            108,
            0,
            0,
            width * 96 - 1,
            height * 96 - 1,
            0,
            0,
            width * 2540,
            height * 2540,
        ]);
        data.extend(b" EMF");
        data.extend(longs(&[
            0x10000, size, self.count, 1, 0, 0, 0, 1920, 1080, 508, 286,
        ]));
        data.extend(longs(&[0, 0, 0, 508_000, 285_750]));
        data.extend(&self.records);
        data.extend(longs(&[14, 20, 0, 0, 20]));
        data
    }
}

/// EMF+ records.
#[derive(Clone, Default)]
pub struct Plus(pub Vec<u8>);

/// The version that the objects of EMF+ begin with.
pub const VERSION: i32 = 0xDBC0_1002_u32 as i32;

pub mod kind {
    pub const BRUSH: u16 = 0x100;
    pub const PEN: u16 = 0x200;
    pub const PATH: u16 = 0x300;
    pub const REGION: u16 = 0x400;
    pub const IMAGE: u16 = 0x500;
    pub const FONT: u16 = 0x600;
    pub const FORMAT: u16 = 0x700;
}

impl Plus {
    /// The header of a file that has EMF records with the same picture, or none.
    pub fn header(is_dual: bool) -> Self {
        Self::default().record(0x4001, u16::from(is_dual), &longs(&[VERSION, 1, 96, 96]))
    }

    pub fn record(self, kind: u16, flags: u16, data: &[u8]) -> Self {
        let length = data.len().next_multiple_of(4);
        self.sized(
            kind,
            flags,
            data.len(),
            &[data, &vec![0; length - data.len()]].concat(),
        )
    }

    /// A record that says another length of its data than it has.
    pub fn sized(mut self, kind: u16, flags: u16, length: usize, data: &[u8]) -> Self {
        self.0.extend(kind.to_le_bytes());
        self.0.extend(flags.to_le_bytes());
        self.0.extend((data.len() as u32 + 12).to_le_bytes());
        self.0.extend((length as u32).to_le_bytes());
        self.0.extend(data);
        self
    }

    /// An object: its kind with its number, and its data behind the version.
    pub fn object(self, name: u16, data: &[u8]) -> Self {
        self.record(0x4008, name, &[&longs(&[VERSION]), data].concat())
    }

    /// A brush of one color, in the values of alpha, red, green and blue.
    pub fn solid(self, number: u16, color: u32) -> Self {
        self.object(kind::BRUSH | number, &longs(&[0, color as i32]))
    }

    /// A pen of one color in the units of the coordinates. `rest` is what its flags say it has.
    pub fn pen(self, number: u16, color: u32, width: f32, flags: i32, rest: &[u8]) -> Self {
        let mut data = longs(&[0, flags, 0]);
        data.extend(floats(&[width]));
        data.extend(rest);
        data.extend(longs(&[VERSION, 0, color as i32]));
        self.object(kind::PEN | number, &data)
    }

    /// Fills a rectangle with a color.
    pub fn fill_rect(self, color: u32, rect: [f32; 4]) -> Self {
        self.record(
            0x400A,
            0x8000,
            &[longs(&[color as i32, 1]), floats(&rect)].concat(),
        )
    }

    pub fn fill_path(self, color: u32, number: u16) -> Self {
        self.record(0x4014, 0x8000 | number, &longs(&[color as i32]))
    }

    pub fn font(self, number: u16, size: f32, name: &str) -> Self {
        let mut data = floats(&[size]);
        data.extend(longs(&[2, 0, 0, name.encode_utf16().count() as i32]));
        data.extend(utf16(name));
        self.object(kind::FONT | number, &data)
    }
}
