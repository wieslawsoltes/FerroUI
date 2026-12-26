//! Hidden inherent shims called by compiled XAML (`__markup_new_*`, `__markup_parse`,
//! `__markup_get_*`, `__markup_field_*`, `__markup_static_get_*`, `__markup_flags`)
//! so `ferroui-windowing-contracts` types stay 100% compatible with pre-compiled XAML
//! while keeping zero `ferroui-base` dependencies.

#![allow(non_snake_case, clippy::all)]

use std::rc::Rc;

use crate::input::{
    Cursor, DragDropEffects, Key, KeyGesture, KeyModifiers, KeyStates, ParseCursorError, ParseKeyModifiersError,
    RawInputModifiers, StandardCursorType,
};
use crate::platform::{
    AcrylicPlatformCompensationLevels, WindowTransparencyLevel, WindowTransparencyLevelCollection,
};
use crate::popup_positioning::{PopupAnchor, PopupGravity, PopupPositionerConstraintAdjustment};

impl DragDropEffects {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as i32)
    }
}

impl KeyModifiers {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as i32)
    }
}

impl KeyStates {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as i32)
    }
}

impl RawInputModifiers {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as i32)
    }
}

impl PopupAnchor {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as i32)
    }
}

impl PopupGravity {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as i32)
    }
}

impl PopupPositionerConstraintAdjustment {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_flags(value: i64) -> Self {
        Self::from_bits_retain(value as i32)
    }
}

impl KeyGesture {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, ParseKeyModifiersError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0(a0: Key) -> Self {
        Self::from_key(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: Key, a1: KeyModifiers) -> Self {
        Self::new(a0, a1)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_Key(this: &Self) -> Key {
        this.key()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_get_KeyModifiers(this: &Self) -> KeyModifiers {
        this.key_modifiers()
    }
}

impl Cursor {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Rc<Self>, ParseCursorError> {
        Self::parse(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0(a0: StandardCursorType) -> Rc<Self> {
        Self::new(a0)
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_field_Default() -> Rc<Self> {
        Self::default_cursor()
    }
}

fn parse_transparency_level(s: &str) -> Result<WindowTransparencyLevel, String> {
    match s.trim() {
        "None" => Ok(WindowTransparencyLevel::none()),
        "Transparent" => Ok(WindowTransparencyLevel::transparent()),
        "Blur" => Ok(WindowTransparencyLevel::blur()),
        "AcrylicBlur" => Ok(WindowTransparencyLevel::acrylic_blur()),
        "Mica" => Ok(WindowTransparencyLevel::mica()),
        other => Err(format!("Unable to parse \"{other}\" as a window transparency level.")),
    }
}

fn parse_transparency_levels(s: &str) -> Result<WindowTransparencyLevelCollection, String> {
    let levels: Result<Vec<_>, _> = s
        .split(',')
        .filter(|part| !part.trim().is_empty())
        .map(parse_transparency_level)
        .collect();
    levels.map(WindowTransparencyLevelCollection::new)
}

impl WindowTransparencyLevel {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, String> {
        parse_transparency_level(text.as_str())
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::none()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_None() -> Self {
        Self::none()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Transparent() -> Self {
        Self::transparent()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Blur() -> Self {
        Self::blur()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_AcrylicBlur() -> Self {
        Self::acrylic_blur()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_static_get_Mica() -> Self {
        Self::mica()
    }
}

impl WindowTransparencyLevelCollection {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_parse(text: String) -> Result<Self, String> {
        parse_transparency_levels(text.as_str())
    }
}

impl AcrylicPlatformCompensationLevels {
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_0() -> Self {
        Self::default()
    }
    #[doc(hidden)]
    #[inline]
    pub fn __markup_new_1(a0: f64, a1: f64, a2: f64) -> Self {
        Self::new(a0, a1, a2)
    }
}
