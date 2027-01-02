//! The shapes of a drawing ([MS-ODRAW]): what each one is, where it is, and a table with the
//! properties that differ from what is usual.

use super::record::{i16_at, i32_at, kind, u16_at, u32_at, Record};

/// The properties that are read, with their numbers ([MS-ODRAW] 2.3).
pub(super) mod property {
    pub const ROTATION: u16 = 0x0004;
    pub const TEXT_LEFT: u16 = 0x0081;
    pub const TEXT_TOP: u16 = 0x0082;
    pub const TEXT_RIGHT: u16 = 0x0083;
    pub const TEXT_BOTTOM: u16 = 0x0084;
    pub const TEXT_WRAP: u16 = 0x0085;
    pub const TEXT_ANCHOR: u16 = 0x0087;
    pub const TEXT_FLOW: u16 = 0x0088;
    pub const TEXT_TURN: u16 = 0x0089;
    pub const TEXT_FLAGS: u16 = 0x00BF;
    pub const WORD_ART_TEXT: u16 = 0x00C0;
    pub const WORD_ART_ALIGNMENT: u16 = 0x00C2;
    pub const WORD_ART_SIZE: u16 = 0x00C3;
    pub const WORD_ART_FONT: u16 = 0x00C5;
    pub const WORD_ART_FLAGS: u16 = 0x00FF;
    pub const CROP_TOP: u16 = 0x0100;
    pub const CROP_BOTTOM: u16 = 0x0101;
    pub const CROP_LEFT: u16 = 0x0102;
    pub const CROP_RIGHT: u16 = 0x0103;
    pub const PICTURE: u16 = 0x0104;
    pub const PICTURE_TRANSPARENT: u16 = 0x0107;
    pub const PICTURE_CONTRAST: u16 = 0x0108;
    pub const PICTURE_BRIGHTNESS: u16 = 0x0109;
    pub const PICTURE_FLAGS: u16 = 0x013F;
    pub const SPACE_LEFT: u16 = 0x0140;
    pub const SPACE_TOP: u16 = 0x0141;
    pub const SPACE_RIGHT: u16 = 0x0142;
    pub const SPACE_BOTTOM: u16 = 0x0143;
    pub const PATH_KIND: u16 = 0x0144;
    pub const VERTICES: u16 = 0x0145;
    pub const SEGMENTS: u16 = 0x0146;
    pub const ADJUST: u16 = 0x0147;
    pub const GUIDES: u16 = 0x0156;
    pub const FILL_KIND: u16 = 0x0180;
    pub const FILL_COLOR: u16 = 0x0181;
    pub const FILL_OPACITY: u16 = 0x0182;
    pub const FILL_BACK_COLOR: u16 = 0x0183;
    pub const FILL_BACK_OPACITY: u16 = 0x0184;
    pub const FILL_PICTURE: u16 = 0x0186;
    pub const FILL_ANGLE: u16 = 0x018B;
    pub const FILL_FOCUS: u16 = 0x018C;
    pub const FILL_TO_LEFT: u16 = 0x018D;
    pub const FILL_TO_TOP: u16 = 0x018E;
    pub const FILL_TO_RIGHT: u16 = 0x018F;
    pub const FILL_TO_BOTTOM: u16 = 0x0190;
    pub const FILL_SHADE_COLORS: u16 = 0x0197;
    pub const FILL_FLAGS: u16 = 0x01BF;
    pub const LINE_COLOR: u16 = 0x01C0;
    pub const LINE_OPACITY: u16 = 0x01C1;
    pub const LINE_WIDTH: u16 = 0x01CB;
    pub const LINE_STYLE: u16 = 0x01CD;
    pub const LINE_DASH: u16 = 0x01CE;
    pub const LINE_START: u16 = 0x01D0;
    pub const LINE_END: u16 = 0x01D1;
    pub const LINE_START_WIDTH: u16 = 0x01D2;
    pub const LINE_START_LENGTH: u16 = 0x01D3;
    pub const LINE_END_WIDTH: u16 = 0x01D4;
    pub const LINE_END_LENGTH: u16 = 0x01D5;
    pub const LINE_JOIN: u16 = 0x01D6;
    pub const LINE_CAP: u16 = 0x01D7;
    pub const LINE_FLAGS: u16 = 0x01FF;
    pub const SHADOW_COLOR: u16 = 0x0201;
    pub const SHADOW_OPACITY: u16 = 0x0204;
    pub const SHADOW_X: u16 = 0x0205;
    pub const SHADOW_Y: u16 = 0x0206;
    pub const SHADOW_SOFTNESS: u16 = 0x021C;
    pub const SHADOW_FLAGS: u16 = 0x023F;
    pub const MASTER_SHAPE: u16 = 0x0301;
    pub const NAME: u16 = 0x0380;
    pub const DESCRIPTION: u16 = 0x0381;
    pub const TABLE: u16 = 0x039F;
    pub const GROUP_FLAGS: u16 = 0x03BF;
}

/// The properties whose data is an array. Some programs do not count its head in the size.
const ARRAYS: [u16; 9] = [0x0145, 0x0146, 0x0151, 0x0152, 0x0155, 0x0156, 0x0157, 0x0197, 0x03A0];
/// Groups inside groups.
const DEEPEST: usize = 64;

/// A table of properties. Some have more data than a number.
#[derive(Clone, Debug, Default)]
pub(super) struct Properties<'a>(Vec<(u16, u32, &'a [u8])>);

impl<'a> Properties<'a> {
    pub fn read(record: Record<'a>) -> Self {
        let count = usize::from(record.instance).min(record.data.len() / 6);
        let (head, mut rest) = record.data.split_at(6 * count);
        let entries = head.as_chunks::<6>().0.iter().map(|entry| {
            let (id, value) = (u16_at(entry, 0), u32_at(entry, 2));
            let mut data = &[][..];
            if id & 0x8000 != 0 {
                let mut length = value as usize;
                if ARRAYS.contains(&(id & 0x3FFF)) && length > 0 {
                    let size = match u16_at(rest, 4) {
                        0xFFF0 => 4,
                        size => usize::from(size),
                    };
                    if usize::from(u16_at(rest, 0)) * size == length {
                        length += 6;
                    }
                }
                (data, rest) = rest.split_at(length.min(rest.len()));
            }
            (id & 0x3FFF, value, data)
        });
        Self(entries.collect())
    }

    fn find(&self, id: u16) -> Option<&(u16, u32, &'a [u8])> {
        self.0.iter().rev().find(|(known, _, _)| *known == id)
    }

    pub fn get(&self, id: u16) -> Option<u32> {
        self.find(id).map(|(_, value, _)| *value)
    }

    pub fn data(&self, id: u16) -> Option<&'a [u8]> {
        self.find(id).map(|(_, _, data)| *data).filter(|data| !data.is_empty())
    }

    pub fn text(&self, id: u16) -> Option<String> {
        self.data(id).map(super::record::wide_string).filter(|text| !text.is_empty())
    }

    /// The items of an array of numbers of 2 or 4 bytes, or of pairs of them.
    pub fn array(&self, id: u16) -> Option<ArtArray<'a>> {
        let data = self.data(id)?;
        let size = match u16_at(data, 4) {
            0xFFF0 => 4,
            size => usize::from(size),
        };
        Some(ArtArray {
            size: Some(size).filter(|size| *size > 0)?,
            count: u16_at(data, 0).into(),
            data: data.get(6..)?,
        })
    }

    /// One bit of a property with many: the lower half has the bits, and the upper one says which
    /// of them count.
    pub fn flag(&self, id: u16, bit: u32) -> Option<bool> {
        // Each of the tables of a shape can say some of them.
        let mut tables = self.0.iter().rev().filter(|(known, _, _)| *known == id);
        tables.find(|(_, value, _)| value >> (16 + bit) & 1 != 0).map(|(_, value, _)| value >> bit & 1 != 0)
    }

    pub fn has_any(&self, range: std::ops::RangeInclusive<u16>) -> bool {
        self.0.iter().any(|(id, _, _)| range.contains(id))
    }
}

#[derive(Clone, Copy, Debug)]
pub(super) struct ArtArray<'a> {
    pub size: usize,
    count: usize,
    data: &'a [u8],
}

impl<'a> ArtArray<'a> {
    pub fn items(self) -> impl Iterator<Item = &'a [u8]> {
        self.data.chunks_exact(self.size).take(self.count)
    }
}

/// What a shape is based on: its own properties and the ones of a shape of the master. Those that new
/// shapes of the file have are not those of a shape that says nothing.
#[derive(Clone, Copy, Debug)]
pub(super) struct Chain<'s, 'a> {
    pub own: &'s Properties<'a>,
    pub master: Option<&'s Properties<'a>>,
}

impl<'s, 'a> Chain<'s, 'a> {
    fn tables(self) -> impl Iterator<Item = &'s Properties<'a>> {
        [Some(self.own), self.master].into_iter().flatten()
    }

    pub fn get(self, id: u16) -> Option<u32> {
        self.tables().find_map(|table| table.get(id))
    }

    /// A length in EMU, or another number with a sign.
    pub fn signed(self, id: u16) -> Option<i64> {
        self.get(id).map(|value| i64::from(value as i32))
    }

    pub fn array(self, id: u16) -> Option<ArtArray<'a>> {
        self.tables().find_map(|table| table.array(id))
    }

    /// A number with 16 bits after the point.
    pub fn fixed(self, id: u16) -> Option<f64> {
        self.get(id).map(|value| f64::from(value as i32) / 65_536.0)
    }

    pub fn flag(self, id: u16, bit: u32) -> Option<bool> {
        self.tables().find_map(|table| table.flag(id, bit))
    }
}

/// A place: left, top, right and bottom, in units of the drawing or of the group it is in.
pub(super) type Anchor = [i32; 4];

#[derive(Debug)]
pub(super) struct ArtShape<'a> {
    /// The number of its form.
    pub form: u16,
    pub id: u32,
    flags: u32,
    pub properties: Properties<'a>,
    pub anchor: Option<Anchor>,
    /// The units of what is in a group.
    pub inner: Option<Anchor>,
    pub children: Vec<ArtShape<'a>>,
    /// What the presentation says about it: its placeholder, its animation and its links.
    pub client: Record<'a>,
    pub text: Option<Record<'a>>,
}

impl<'a> ArtShape<'a> {
    fn has(&self, bit: u32) -> bool {
        self.flags >> bit & 1 != 0
    }

    pub fn is_group(&self) -> bool {
        self.has(0)
    }

    fn is_deleted(&self) -> bool {
        self.has(3)
    }

    pub fn flips(&self) -> (bool, bool) {
        (self.has(6), self.has(7))
    }

    pub fn is_connector(&self) -> bool {
        self.has(8)
    }

    fn read(record: Record<'a>) -> Option<Self> {
        let atom = record.child(kind::ART_SHAPE_ATOM)?;
        let mut properties = Properties::default();
        for table in record.children() {
            if matches!(table.kind, kind::ART_PROPERTIES | kind::ART_SECOND_PROPERTIES | kind::ART_THIRD_PROPERTIES) {
                properties.0.extend(Properties::read(table).0);
            }
        }
        let four = |record: Record<'a>| [0, 4, 8, 12].map(|at| i32_at(record.data, at));
        let client_anchor = record.child(kind::ART_ANCHOR).map(|record| match record.data.len() {
            0..16 => {
                let [top, left, right, bottom] = [0, 2, 4, 6].map(|at| i32::from(i16_at(record.data, at)));
                [left, top, right, bottom]
            }
            _ => {
                let [top, left, right, bottom] = four(record);
                [left, top, right, bottom]
            }
        });
        Some(Self {
            form: atom.instance,
            id: u32_at(atom.data, 0),
            flags: u32_at(atom.data, 4),
            properties,
            anchor: record.child(kind::ART_CHILD_ANCHOR).map(four).or(client_anchor),
            inner: record.child(kind::ART_GROUP_BOUNDS).map(four),
            children: Vec::new(),
            client: record.child(kind::ART_CLIENT_DATA).unwrap_or_default(),
            text: record.child(kind::ART_TEXT),
        })
    }

    fn read_group(record: Record<'a>, depth: usize) -> Option<Self> {
        let mut children = record.children();
        let mut group = Self::read(children.next().filter(|first| first.kind == kind::ART_SHAPE)?)?;
        if depth < DEEPEST {
            let children = children.filter_map(|child| match child.kind {
                kind::ART_SHAPE => Self::read(child),
                kind::ART_SHAPES => Self::read_group(child, depth + 1),
                _ => None,
            });
            group.children = children.filter(|child| !child.is_deleted()).collect();
        }
        Some(group)
    }
}

/// A connector with the shapes it connects, and the numbers of their connection points.
#[derive(Clone, Copy, Debug)]
pub(super) struct ConnectorRule {
    pub connector: u32,
    pub ends: [(u32, u32); 2],
}

/// The drawing of a slide.
#[derive(Debug, Default)]
pub(super) struct Drawing<'a> {
    pub shapes: Vec<ArtShape<'a>>,
    pub background: Option<ArtShape<'a>>,
    pub connectors: Vec<ConnectorRule>,
}

impl<'a> Drawing<'a> {
    /// The drawing of the record of a slide.
    pub fn read(sheet: Record<'a>) -> Self {
        let Some(drawing) = sheet.child(kind::DRAWING).and_then(|record| record.child(kind::ART_DRAWING)) else {
            return Self::default();
        };
        let shapes = drawing.child(kind::ART_SHAPES).and_then(|group| ArtShape::read_group(group, 0));
        let rules = drawing.child(kind::ART_RULES).into_iter().flat_map(|rules| rules.all(kind::ART_CONNECTOR_RULE));
        let rule = |rule: Record<'_>| {
            let [_, start, end, connector, start_site, end_site] =
                [0, 4, 8, 12, 16, 20].map(|at| u32_at(rule.data, at));
            ConnectorRule { connector, ends: [(start, start_site), (end, end_site)] }
        };
        Self {
            shapes: shapes.map(|group| group.children).unwrap_or_default(),
            background: drawing.child(kind::ART_SHAPE).and_then(ArtShape::read),
            connectors: rules.map(rule).collect(),
        }
    }

    pub fn find(&self, id: u32) -> Option<&ArtShape<'a>> {
        fn search<'s, 'a>(shapes: &'s [ArtShape<'a>], id: u32) -> Option<&'s ArtShape<'a>> {
            shapes.iter().find_map(|shape| if shape.id == id { Some(shape) } else { search(&shape.children, id) })
        }
        search(&self.shapes, id)
    }
}
