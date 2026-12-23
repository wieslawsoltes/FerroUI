//! The conversions that keep setters short: what a setter of a property
//! takes besides the value of the property itself (see
//! [`IntoValue`](crate::builder::IntoValue)).
//!
//! | given                         | property value                     |
//! |-------------------------------|------------------------------------|
//! | `T`                           | `Option<T>`                        |
//! | `&str`, `&String`             | `String`, `Option<String>`         |
//! | an integer, `f64`             | `Option<String>` (its text)        |
//! | an integer, `f32`             | `f64`                              |
//! | `f64`, `(f64, f64)`, `(f64, f64, f64, f64)` | `Thickness`          |
//! | `f64`, `(f64, f64)`, `(f64, f64, f64, f64)` | `CornerRadius`       |
//! | `Color`, a color name or `#rgb` text | `Option<Rc<dyn IBrush>>`    |
//! | a `TransformOperations` handle or transform text | `Option<Rc<dyn ITransform>>` |
//! | `&str`                        | `Option<BoxedValue>` (text content)|
//!
//! The short typed values (`rgb`, `ctrl`, `translate`, `shadow`, `blur`, `linear_gradient`, and
//! the lengths of a grid) add their conversions beside their types.
//!
//! Malformed color and transform literals panic with the source text.
//!
//! The brush of a color is one object for every element that names the
//! color ([`brush_of`]): a list of a thousand rows written with `"#1E293B"`
//! holds one brush, not a thousand.

use crate::builder::{FromValue, IntoValue};
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Brush, Color, IBrush, ITransform, transformation::TransformOperations};
use ferroui_base::{BoxedValue, CornerRadius, PropertyValue, Thickness};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

/// The colors whose brush is kept. A value that runs through colors (an
/// animated one, a color computed from data) gets a brush of its own for
/// each color past this many.
const KEPT_BRUSHES: usize = 1024;

const STR_BRUSH_CACHE_MASK: usize = 63;

#[derive(Default)]
struct StrBrushEntry {
    hash: u64,
    text: String,
    brush: Option<Rc<dyn IBrush>>,
}

#[inline]
fn str_brush_hash(s: &str) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in s.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    h | 1
}

ferroui_base::ferro_thread_local! {
    static BRUSHES: RefCell<HashMap<u32, Rc<dyn IBrush>>> = RefCell::new(HashMap::new());
    static STR_BRUSHES: RefCell<Vec<StrBrushEntry>> = const { RefCell::new(Vec::new()) };
}

/// The brush of `color`: the same object for the same color, on one thread,
/// for the first [`KEPT_BRUSHES`] colors. The brush cannot change, so what
/// shares it cannot tell.
pub(crate) fn brush_of(color: Color) -> Rc<dyn IBrush> {
    let make = || -> Rc<dyn IBrush> { Rc::new(ImmutableSolidColorBrush::new(color)) };
    BRUSHES
        .try_with(|brushes| {
            let mut brushes = brushes.borrow_mut();
            if let Some(brush) = brushes.get(&color.to_uint32()) {
                return brush.clone();
            }
            let brush = make();
            if brushes.len() < KEPT_BRUSHES {
                brushes.insert(color.to_uint32(), brush.clone());
            }
            brush
        })
        .unwrap_or_else(|_| make())
}

impl<T: PropertyValue> IntoValue<Option<T>> for T {
    fn into_value(self) -> Option<T> {
        Some(self)
    }
}

impl<T: Clone> FromValue<Option<T>> for T {
    fn from_value(value: &Option<T>) -> Option<Self> {
        value.clone()
    }
}

impl IntoValue<String> for &str {
    fn into_value(self) -> String {
        self.to_string()
    }
}

impl IntoValue<Option<String>> for &str {
    fn into_value(self) -> Option<String> {
        Some(self.to_string())
    }
}

impl IntoValue<Option<String>> for &String {
    fn into_value(self) -> Option<String> {
        Some(self.clone())
    }
}

impl IntoValue<Option<BoxedValue>> for &str {
    fn into_value(self) -> Option<BoxedValue> {
        Some(Rc::new(self.to_string()))
    }
}

impl IntoValue<Option<BoxedValue>> for String {
    fn into_value(self) -> Option<BoxedValue> {
        Some(Rc::new(self))
    }
}

macro_rules! number_to_text {
    ($($t:ty),*) => {$(
        impl IntoValue<Option<String>> for $t {
            fn into_value(self) -> Option<String> {
                Some(self.to_string())
            }
        }
        impl IntoValue<Option<BoxedValue>> for $t {
            fn into_value(self) -> Option<BoxedValue> {
                Some(Rc::new(self.to_string()))
            }
        }
    )*};
}

number_to_text!(i8, i16, i32, i64, isize, u8, u16, u32, u64, usize, f32, f64);

macro_rules! number_to_f64 {
    ($($t:ty),*) => {$(
        impl IntoValue<f64> for $t {
            fn into_value(self) -> f64 {
                f64::from(self)
            }
        }
    )*};
}

number_to_f64!(i8, i16, i32, u8, u16, u32, f32);

impl IntoValue<Thickness> for f64 {
    fn into_value(self) -> Thickness {
        Thickness::uniform(self)
    }
}

impl IntoValue<Thickness> for i32 {
    fn into_value(self) -> Thickness {
        Thickness::uniform(f64::from(self))
    }
}

impl IntoValue<Thickness> for (f64, f64) {
    fn into_value(self) -> Thickness {
        Thickness::symmetric(self.0, self.1)
    }
}

impl IntoValue<Thickness> for (f64, f64, f64, f64) {
    fn into_value(self) -> Thickness {
        Thickness::new(self.0, self.1, self.2, self.3)
    }
}

impl IntoValue<CornerRadius> for f64 {
    fn into_value(self) -> CornerRadius {
        CornerRadius::uniform(self)
    }
}

impl IntoValue<CornerRadius> for i32 {
    fn into_value(self) -> CornerRadius {
        CornerRadius::uniform(f64::from(self))
    }
}

impl IntoValue<CornerRadius> for (f64, f64) {
    fn into_value(self) -> CornerRadius {
        CornerRadius::top_bottom(self.0, self.1)
    }
}

impl IntoValue<CornerRadius> for (f64, f64, f64, f64) {
    fn into_value(self) -> CornerRadius {
        CornerRadius::new(self.0, self.1, self.2, self.3)
    }
}

impl IntoValue<Option<Rc<dyn IBrush>>> for Color {
    fn into_value(self) -> Option<Rc<dyn IBrush>> {
        Some(brush_of(self))
    }
}

impl IntoValue<Option<Rc<dyn IBrush>>> for &str {
    fn into_value(self) -> Option<Rc<dyn IBrush>> {
        if self.len() <= 32 {
            let hash = str_brush_hash(self);
            let slot = (hash as usize) & STR_BRUSH_CACHE_MASK;
            let cached = STR_BRUSHES
                .try_with(|cache| {
                    let cache = cache.borrow();
                    cache
                        .get(slot)
                        .filter(|e| e.hash == hash && e.text.as_str() == self)
                        .and_then(|e| e.brush.clone())
                })
                .ok()
                .flatten();
            if let Some(brush) = cached {
                return Some(brush);
            }
            let brush = match Color::try_parse(self) {
                Some(color) => brush_of(color),
                None => Brush::parse(self).unwrap_or_else(|_| panic!("`{self}` is not a color")),
            };
            let _ = STR_BRUSHES.try_with(|cache| {
                let mut cache = cache.borrow_mut();
                if cache.is_empty() {
                    cache.resize_with(STR_BRUSH_CACHE_MASK + 1, StrBrushEntry::default);
                }
                let entry = &mut cache[slot];
                entry.hash = hash;
                entry.text.clear();
                entry.text.push_str(self);
                entry.brush = Some(brush.clone());
            });
            return Some(brush);
        }
        Some(match Color::try_parse(self) {
            Some(color) => brush_of(color),
            None => Brush::parse(self).unwrap_or_else(|_| panic!("`{self}` is not a color")),
        })
    }
}

impl IntoValue<Option<Rc<dyn ITransform>>> for Rc<TransformOperations> {
    fn into_value(self) -> Option<Rc<dyn ITransform>> {
        Some(self)
    }
}

impl IntoValue<Option<Rc<dyn ITransform>>> for &str {
    fn into_value(self) -> Option<Rc<dyn ITransform>> {
        TransformOperations::parse(self)
            .unwrap_or_else(|error| panic!("{error}"))
            .into_value()
    }
}
