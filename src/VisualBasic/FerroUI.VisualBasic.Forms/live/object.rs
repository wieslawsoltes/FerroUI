//! Fonts and pictures as objects.

use super::{Change, FormItem};
use ferroui_visualbasic_runtime::{HostObject, Object, Value};
use std::any::Any;
use std::cell::{Ref, RefCell};
use std::rc::{Rc, Weak};

/// What a font is made of.
#[derive(Clone, Debug, PartialEq)]
pub struct FontStyle {
    pub name: String,
    /// In points.
    pub size: f64,
    /// 400 is a regular font and 700 a bold one.
    pub weight: i32,
    pub is_italic: bool,
    pub is_underlined: bool,
    pub is_struck: bool,
    pub character_set: i32,
}

impl Default for FontStyle {
    fn default() -> Self {
        Self {
            name: "Tahoma".into(),
            size: 8.25,
            weight: 400,
            is_italic: false,
            is_underlined: false,
            is_struck: false,
            character_set: 0,
        }
    }
}

impl FontStyle {
    pub fn is_bold(&self) -> bool {
        self.weight >= 600
    }
}

/// `StdFont`. What changes in it changes in the control that it belongs to.
pub struct FontObject {
    style: RefCell<FontStyle>,
    owner: RefCell<Weak<super::Body>>,
}

impl FontObject {
    /// A font for a program.
    pub fn object(style: FontStyle) -> Object {
        Object::new(Self { style: RefCell::new(style), owner: RefCell::default() })
    }

    pub fn style(&self) -> Ref<'_, FontStyle> {
        self.style.borrow()
    }

    pub fn change(&self, change: impl FnOnce(&mut FontStyle)) {
        change(&mut self.style.borrow_mut());
        if let Some(owner) = self.owner.borrow().upgrade() {
            FormItem(owner).tell(Change::Property("Font"));
        }
    }

    pub(super) fn belongs_to(&self, item: &FormItem) {
        *self.owner.borrow_mut() = Rc::downgrade(&item.0);
    }
}

impl HostObject for FontObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("stdole", "StdFont")
    }

    fn is_also(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case("IFontDisp") || class.eq_ignore_ascii_case("Font")
    }
}

/// `StdPicture`: the bytes of the file of a picture.
#[derive(Clone)]
pub struct PictureObject(pub Rc<[u8]>);

impl HostObject for PictureObject {
    fn class(&self) -> (&'static str, &'static str) {
        ("stdole", "StdPicture")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        (other as &dyn Any).downcast_ref::<Self>().is_some_and(|other| Rc::ptr_eq(&self.0, &other.0))
    }

    fn is_also(&self, class: &str) -> bool {
        class.eq_ignore_ascii_case("IPictureDisp") || class.eq_ignore_ascii_case("Picture")
    }
}

/// The bytes of a picture that a property has.
pub fn picture_of(value: &Value) -> Option<Rc<[u8]>> {
    match value {
        Value::Object(Some(object)) => object.downcast::<PictureObject>().map(|own| own.0.clone()),
        _ => None,
    }
}

impl PictureObject {
    /// `Type`: 1 is a bitmap, 2 and 4 are metafiles, and 3 is an icon.
    pub fn kind(&self) -> i32 {
        match &*self.0 {
            [0xD7, 0xCD, 0xC6, 0x9A, ..] => 2,
            [1, 0, 0, 0, ..] => 4,
            [0, 0, 1 | 2, 0, ..] => 3,
            [] => 0,
            _ => 1,
        }
    }

    /// The width and the height in hundredths of a millimeter, where the head of the file tells them.
    pub fn size(&self) -> (i32, i32) {
        let bytes = &*self.0;
        let little = |at: usize| bytes.get(at..at + 4).map_or(0, |four| i32::from_le_bytes([four[0], four[1], four[2], four[3]]));
        let big = |at: usize| bytes.get(at..at + 4).map_or(0, |four| i32::from_be_bytes([four[0], four[1], four[2], four[3]]));
        let short = |at: usize| bytes.get(at..at + 2).map_or(0, |two| i32::from(i16::from_le_bytes([two[0], two[1]])));
        let pixels = |width: i32, height: i32| {
            let units = |pixels: i32| (f64::from(pixels) * 2540.0 / 96.0).round() as i32;
            (units(width), units(height.saturating_abs()))
        };
        match bytes {
            [b'B', b'M', ..] => pixels(little(18), little(22)),
            [0x89, b'P', b'N', b'G', ..] => pixels(big(16), big(20)),
            [b'G', b'I', b'F', ..] => pixels(short(6), short(8)),
            [0xFF, 0xD8, ..] => jpeg_size(bytes).map_or((0, 0), |(width, height)| pixels(width, height)),
            [0xD7, 0xCD, 0xC6, 0x9A, ..] => {
                let units = f64::from(short(14)).max(1.0);
                let size = |one: usize, two: usize| (f64::from(short(two) - short(one)) * 2540.0 / units).abs().round() as i32;
                (size(6, 10), size(8, 12))
            }
            [1, 0, 0, 0, ..] => (little(32).saturating_sub(little(24)), little(36).saturating_sub(little(28))),
            [0, 0, 1 | 2, 0, _, _, width, height, ..] => {
                let size = |byte: u8| if byte == 0 { 256 } else { i32::from(byte) };
                pixels(size(*width), size(*height))
            }
            _ => (0, 0),
        }
    }
}

fn jpeg_size(bytes: &[u8]) -> Option<(i32, i32)> {
    let mut at = 2;
    loop {
        let head = bytes.get(at..at + 9)?;
        if head[0] != 0xFF {
            return None;
        }
        // The frame has the size, whichever way it is coded.
        if matches!(head[1], 0xC0..=0xCF) && !matches!(head[1], 0xC4 | 0xC8 | 0xCC) {
            let word = |at: usize| i32::from(u16::from_be_bytes([head[at], head[at + 1]]));
            return Some((word(7), word(5)));
        }
        at += 2 + usize::from(u16::from_be_bytes([head[2], head[3]])).max(2);
    }
}
