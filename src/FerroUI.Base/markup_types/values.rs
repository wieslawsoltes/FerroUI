//! Markup metadata of the value types of this crate and of the types that
//! convert from text: their `Parse(string)`, their public constructors and
//! their static values, as the managed original declares them.

use crate::animation::easings::Easing;
use crate::animation::{Cue, FillBehavior, IterationCount, IterationType, RepeatBehavior, SignedDuration, TimelineDuration};
use crate::data::core::ValueTypes;
use crate::data::CultureInfoIetfLanguageTagConverter;
use crate::utilities::{CultureInfo, DateTime, DateTimeKind, DateTimeOffset, DayOfWeek, Decimal, NumberStyles};
use crate::{ferro_markup_enum, ferro_markup_type};
use crate::input::{Cursor, Key, KeyGesture, KeyModifiers, StandardCursorType};
use crate::media::{
    BoxShadow, BoxShadows, Color, FontFamily, FontFeature, FontFeatureCollection, FontVariationSettings, FontWeight,
    HslColor, HsvColor, TextDecorationCollection, TextDecorations, TextLineBounds,
};
use crate::metadata::{MarkupType, MarkupTyped};
use crate::styling::ThemeVariant;
use crate::utilities::{FormatError, Uri, UriKind};
use crate::{
    CornerRadius, Matrix, PixelPoint, PixelRect, PixelSize, PixelVector, Point, Rect, RelativePoint, RelativeRect,
    RelativeScalar, RelativeUnit, RoundedRect, Size, Thickness, Vector, Vector3D,
};
use std::rc::Rc;

// FerroUI

ferro_markup_type!(struct Thickness {
    external_fns: true,
    namespace: "FerroUI",
    handles: [Thickness],
    parse: Thickness::parse,
    constructors: [
        () => Thickness::default,
        (f64) => Thickness::uniform,
        (f64, f64) => Thickness::symmetric,
        (f64, f64, f64, f64) => Thickness::new,
    ],
    properties: [
        Left: f64 { get: |t: &Thickness| t.left },
        Top: f64 { get: |t: &Thickness| t.top },
        Right: f64 { get: |t: &Thickness| t.right },
        Bottom: f64 { get: |t: &Thickness| t.bottom },
        IsUniform: bool { get: |t: &Thickness| t.is_uniform() },
    ],
});

ferro_markup_type!(struct Point {
    external_fns: true,
    namespace: "FerroUI",
    handles: [Point],
    parse: Point::parse,
    constructors: [() => Point::default, (f64, f64) => Point::new],
    properties: [
        X: f64 { get: |p: &Point| p.x },
        Y: f64 { get: |p: &Point| p.y },
    ],
});

ferro_markup_type!(struct Vector {
    external_fns: true,
    namespace: "FerroUI",
    handles: [Vector],
    parse: Vector::parse,
    constructors: [() => Vector::default, (f64, f64) => Vector::new],
    properties: [
        X: f64 { get: |v: &Vector| v.x },
        Y: f64 { get: |v: &Vector| v.y },
        Length: f64 { get: |v: &Vector| v.length() },
        SquaredLength: f64 { get: |v: &Vector| v.squared_length() },
    ],
});

ferro_markup_type!(struct Size {
    external_fns: true,
    namespace: "FerroUI",
    handles: [Size],
    parse: Size::parse,
    constructors: [() => Size::default, (f64, f64) => Size::new],
    properties: [
        Width: f64 { get: |s: &Size| s.width },
        Height: f64 { get: |s: &Size| s.height },
        AspectRatio: f64 { get: |s: &Size| s.aspect_ratio() },
    ],
});

ferro_markup_type!(struct Rect {
    external_fns: true,
    namespace: "FerroUI",
    handles: [Rect],
    parse: Rect::parse,
    constructors: [
        () => Rect::default,
        (f64, f64, f64, f64) => Rect::new,
        (Size) => Rect::from_size,
        (Point, Size) => Rect::from_position_size,
        (Point, Point) => Rect::from_points,
    ],
    properties: [
        X: f64 { get: |r: &Rect| r.x },
        Y: f64 { get: |r: &Rect| r.y },
        Width: f64 { get: |r: &Rect| r.width },
        Height: f64 { get: |r: &Rect| r.height },
        Position: Point { get: |r: &Rect| r.position() },
        Size: Size { get: |r: &Rect| r.size() },
        Right: f64 { get: |r: &Rect| r.right() },
        Bottom: f64 { get: |r: &Rect| r.bottom() },
        Left: f64 { get: |r: &Rect| r.left() },
        Top: f64 { get: |r: &Rect| r.top() },
        TopLeft: Point { get: |r: &Rect| r.top_left() },
        TopRight: Point { get: |r: &Rect| r.top_right() },
        BottomLeft: Point { get: |r: &Rect| r.bottom_left() },
        BottomRight: Point { get: |r: &Rect| r.bottom_right() },
        Center: Point { get: |r: &Rect| r.center() },
    ],
});

ferro_markup_type!(struct Matrix {
    external_fns: true,
    namespace: "FerroUI",
    handles: [Matrix],
    parse: Matrix::parse,
    constructors: [
        () => Matrix::default,
        (f64, f64, f64, f64, f64, f64) => Matrix::new,
        (f64, f64, f64, f64, f64, f64, f64, f64, f64) => Matrix::new_3x3,
    ],
    properties: [
        M11: f64 { get: |m: &Matrix| m.m11 },
        M12: f64 { get: |m: &Matrix| m.m12 },
        M13: f64 { get: |m: &Matrix| m.m13 },
        M21: f64 { get: |m: &Matrix| m.m21 },
        M22: f64 { get: |m: &Matrix| m.m22 },
        M23: f64 { get: |m: &Matrix| m.m23 },
        M31: f64 { get: |m: &Matrix| m.m31 },
        M32: f64 { get: |m: &Matrix| m.m32 },
        M33: f64 { get: |m: &Matrix| m.m33 },
        IsIdentity: bool { get: |m: &Matrix| m.is_identity() },
        HasInverse: bool { get: |m: &Matrix| m.has_inverse() },
    ],
});

ferro_markup_type!(struct CornerRadius {
    external_fns: true,
    namespace: "FerroUI",
    handles: [CornerRadius],
    parse: CornerRadius::parse,
    constructors: [
        () => CornerRadius::default,
        (f64) => CornerRadius::uniform,
        (f64, f64) => CornerRadius::top_bottom,
        (f64, f64, f64, f64) => CornerRadius::new,
    ],
    properties: [
        TopLeft: f64 { get: |c: &CornerRadius| c.top_left },
        TopRight: f64 { get: |c: &CornerRadius| c.top_right },
        BottomRight: f64 { get: |c: &CornerRadius| c.bottom_right },
        BottomLeft: f64 { get: |c: &CornerRadius| c.bottom_left },
        IsUniform: bool { get: |c: &CornerRadius| c.is_uniform() },
    ],
});

ferro_markup_type!(struct RelativePoint {
    external_fns: true,
    namespace: "FerroUI",
    handles: [RelativePoint],
    parse: RelativePoint::parse,
    constructors: [
        () => RelativePoint::default,
        (f64, f64, RelativeUnit) => RelativePoint::new,
        (Point, RelativeUnit) => RelativePoint::from_point,
    ],
    properties: [
        Point: Point { get: |r: &RelativePoint| r.point },
        Unit: RelativeUnit { get: |r: &RelativePoint| r.unit },
    ],
});

ferro_markup_type!(struct RelativeRect {
    external_fns: true,
    namespace: "FerroUI",
    handles: [RelativeRect],
    parse: RelativeRect::parse,
    constructors: [
        () => RelativeRect::default,
        (f64, f64, f64, f64, RelativeUnit) => RelativeRect::new,
        (Rect, RelativeUnit) => RelativeRect::from_rect,
        (Size, RelativeUnit) => RelativeRect::from_size,
        (Point, Size, RelativeUnit) => RelativeRect::from_position_size,
        (Point, Point, RelativeUnit) => RelativeRect::from_points,
    ],
    properties: [
        Unit: RelativeUnit { get: |r: &RelativeRect| r.unit },
        Rect: Rect { get: |r: &RelativeRect| r.rect },
    ],
});

ferro_markup_type!(struct RelativeScalar {
    external_fns: true,
    namespace: "FerroUI",
    handles: [RelativeScalar],
    parse: RelativeScalar::parse,
    constructors: [() => RelativeScalar::default, (f64, RelativeUnit) => RelativeScalar::new],
    properties: [
        Scalar: f64 { get: |r: &RelativeScalar| r.scalar },
        Unit: RelativeUnit { get: |r: &RelativeScalar| r.unit },
    ],
});

ferro_markup_type!(struct PixelPoint {
    external_fns: true,
    namespace: "FerroUI",
    handles: [PixelPoint],
    parse: PixelPoint::parse,
    constructors: [() => PixelPoint::default, (i32, i32) => PixelPoint::new],
    properties: [
        X: i32 { get: |p: &PixelPoint| p.x },
        Y: i32 { get: |p: &PixelPoint| p.y },
    ],
});

ferro_markup_type!(struct PixelSize {
    external_fns: true,
    namespace: "FerroUI",
    handles: [PixelSize],
    parse: PixelSize::parse,
    constructors: [() => PixelSize::default, (i32, i32) => PixelSize::new],
    properties: [
        Width: i32 { get: |p: &PixelSize| p.width },
        Height: i32 { get: |p: &PixelSize| p.height },
        AspectRatio: f64 { get: |p: &PixelSize| p.aspect_ratio() },
    ],
});

ferro_markup_type!(struct PixelRect {
    external_fns: true,
    namespace: "FerroUI",
    handles: [PixelRect],
    parse: PixelRect::parse,
    constructors: [
        () => PixelRect::default,
        (i32, i32, i32, i32) => PixelRect::new,
        (PixelSize) => PixelRect::from_size,
        (PixelPoint, PixelSize) => PixelRect::from_position_size,
        (PixelPoint, PixelPoint) => PixelRect::from_points,
    ],
    properties: [
        X: i32 { get: |p: &PixelRect| p.x },
        Y: i32 { get: |p: &PixelRect| p.y },
        Width: i32 { get: |p: &PixelRect| p.width },
        Height: i32 { get: |p: &PixelRect| p.height },
        Position: PixelPoint { get: |p: &PixelRect| p.position() },
        Size: PixelSize { get: |p: &PixelRect| p.size() },
        Right: i32 { get: |p: &PixelRect| p.right() },
        Bottom: i32 { get: |p: &PixelRect| p.bottom() },
        TopLeft: PixelPoint { get: |p: &PixelRect| p.top_left() },
        TopRight: PixelPoint { get: |p: &PixelRect| p.top_right() },
        BottomLeft: PixelPoint { get: |p: &PixelRect| p.bottom_left() },
        BottomRight: PixelPoint { get: |p: &PixelRect| p.bottom_right() },
        Center: PixelPoint { get: |p: &PixelRect| p.center() },
    ],
});

ferro_markup_type!(struct PixelVector {
    external_fns: true,
    namespace: "FerroUI",
    handles: [PixelVector],
    constructors: [() => PixelVector::default, (i32, i32) => PixelVector::new],
    properties: [
        X: i32 { get: |p: &PixelVector| p.x },
        Y: i32 { get: |p: &PixelVector| p.y },
        Length: f64 { get: |p: &PixelVector| p.length() },
    ],
});

ferro_markup_type!(struct Vector3D {
    external_fns: true,
    namespace: "FerroUI",
    handles: [Vector3D],
    parse: Vector3D::parse,
    constructors: [() => Vector3D::default, (f64, f64, f64) => Vector3D::new],
    properties: [
        X: f64 { get: |v: &Vector3D| v.x },
        Y: f64 { get: |v: &Vector3D| v.y },
        Z: f64 { get: |v: &Vector3D| v.z },
        Length: f64 { get: |v: &Vector3D| v.length() },
    ],
});

ferro_markup_type!(struct RoundedRect {
    external_fns: true,
    namespace: "FerroUI",
    handles: [RoundedRect],
    constructors: [
        () => RoundedRect::default,
        (Rect) => RoundedRect::from_rect,
        (Rect, f64) => RoundedRect::from_radius,
        (Rect, f64, f64) => RoundedRect::from_radius_xy,
        (Rect, Vector) => RoundedRect::from_uniform_radii,
        (Rect, CornerRadius) => RoundedRect::from_corner_radius,
    ],
});

// FerroUI.Media

ferro_markup_type!(struct Color {
    external_fns: true,
    namespace: "FerroUI.Media",
    handles: [Color],
    parse: Color::parse,
    constructors: [() => Color::default, (u8, u8, u8, u8) => Color::new],
    methods: [
        static fn FromArgb(u8, u8, u8, u8) -> Color => Color::from_argb,
        static fn FromRgb(u8, u8, u8) -> Color => Color::from_rgb,
        static fn FromUInt32(u32) -> Color => Color::from_uint32,
    ],
    properties: [
        A: u8 { get: |c: &Color| c.a },
        R: u8 { get: |c: &Color| c.r },
        G: u8 { get: |c: &Color| c.g },
        B: u8 { get: |c: &Color| c.b },
    ],
});

ferro_markup_type!(struct HslColor {
    external_fns: true,
    namespace: "FerroUI.Media",
    handles: [HslColor],
    parse: HslColor::parse,
    constructors: [
        () => HslColor::default,
        (f64, f64, f64, f64) => HslColor::new,
        (Color) => HslColor::from_color,
    ],
    methods: [
        static fn FromAhsl(f64, f64, f64, f64) -> HslColor => HslColor::from_ahsl,
        static fn FromHsl(f64, f64, f64) -> HslColor => HslColor::from_hsl,
    ],
    properties: [
        A: f64 { get: |h: &HslColor| h.a },
        H: f64 { get: |h: &HslColor| h.h },
        S: f64 { get: |h: &HslColor| h.s },
        L: f64 { get: |h: &HslColor| h.l },
    ],
});

ferro_markup_type!(struct HsvColor {
    external_fns: true,
    namespace: "FerroUI.Media",
    handles: [HsvColor],
    parse: HsvColor::parse,
    constructors: [
        () => HsvColor::default,
        (f64, f64, f64, f64) => HsvColor::new,
        (Color) => HsvColor::from_color,
    ],
    methods: [
        static fn FromAhsv(f64, f64, f64, f64) -> HsvColor => HsvColor::from_ahsv,
        static fn FromHsv(f64, f64, f64) -> HsvColor => HsvColor::from_hsv,
    ],
    properties: [
        A: f64 { get: |h: &HsvColor| h.a },
        H: f64 { get: |h: &HsvColor| h.h },
        S: f64 { get: |h: &HsvColor| h.s },
        V: f64 { get: |h: &HsvColor| h.v },
    ],
});

// An enumeration in the managed original (any weight from 1 to 999 is a
// value of it); the named weights are its members.
ferro_markup_type!(struct FontWeight {
    external_fns: true,
    namespace: "FerroUI.Media",
    handles: [FontWeight],
    parse: |s: &str| s.parse::<FontWeight>(),
    fields: [
        Thin: FontWeight => || FontWeight::Thin,
        ExtraLight: FontWeight => || FontWeight::ExtraLight,
        UltraLight: FontWeight => || FontWeight::UltraLight,
        Light: FontWeight => || FontWeight::Light,
        SemiLight: FontWeight => || FontWeight::SemiLight,
        Normal: FontWeight => || FontWeight::Normal,
        Regular: FontWeight => || FontWeight::Regular,
        Medium: FontWeight => || FontWeight::Medium,
        DemiBold: FontWeight => || FontWeight::DemiBold,
        SemiBold: FontWeight => || FontWeight::SemiBold,
        Bold: FontWeight => || FontWeight::Bold,
        ExtraBold: FontWeight => || FontWeight::ExtraBold,
        UltraBold: FontWeight => || FontWeight::UltraBold,
        Black: FontWeight => || FontWeight::Black,
        Heavy: FontWeight => || FontWeight::Heavy,
        Solid: FontWeight => || FontWeight::Solid,
        ExtraBlack: FontWeight => || FontWeight::ExtraBlack,
        UltraBlack: FontWeight => || FontWeight::UltraBlack,
    ],
    constructors: [() => FontWeight::default],
});

ferro_markup_type!(class FontFamily {
    external_fns: true,
    namespace: "FerroUI.Media",
    handles: [FontFamily, Option<FontFamily>],
    parse: FontFamily::parse,
    constructors: [
        (String) => |name: String| FontFamily::new(&name),
        // `new FontFamily(context.BaseUri, text)`: the base URI of a document is a URL (C5 of #423).
        (Option<url::Url>, String) => |base_uri: Option<url::Url>, name: String| {
            FontFamily::with_base_uri(base_uri.as_ref(), &name)
        },
    ],
    static_properties: [Default: FontFamily { get: FontFamily::default_family }],
    properties: [
        // The primary family name.
        Name: String { get: |family: &FontFamily| family.name().to_string() },
    ],
});

ferro_markup_type!(class FontFeature {
    external_fns: true,
    namespace: "FerroUI.Media",
    handles: [FontFeature, Option<FontFeature>],
    parse: |s: &str| Ok::<_, FormatError>(FontFeature::parse(s)),
});

ferro_markup_type!(class FontFeatureCollection {
    namespace: "FerroUI.Media",
    handles: [FontFeatureCollection, Option<FontFeatureCollection>],
    base: crate::collections::FerroList<FontFeature>,
    parse: FontFeatureCollection::parse,
    constructors: [() => FontFeatureCollection::new],
    methods: [fn Add(FontFeature) => |c: &FontFeatureCollection, item: FontFeature| c.add(item)],
});

ferro_markup_type!(class FontVariationSettings {
    external_fns: true,
    namespace: "FerroUI.Media",
    handles: [FontVariationSettings, Option<FontVariationSettings>],
    parse: FontVariationSettings::parse,
});

ferro_markup_type!(class TextDecorationCollection {
    namespace: "FerroUI.Media",
    handles: [TextDecorationCollection, Option<TextDecorationCollection>],
    base: crate::collections::FerroList<crate::Ref<crate::media::TextDecoration>>,
    parse: TextDecorationCollection::parse,
    constructors: [() => TextDecorationCollection::new],
    methods: [
        fn Add(crate::Ref<crate::media::TextDecoration>) =>
            |c: &TextDecorationCollection, item: crate::Ref<crate::media::TextDecoration>| c.add(item),
    ],
});

ferro_markup_type!(static TextDecorations {
    namespace: "FerroUI.Media",
    static_properties: [
        Underline: TextDecorationCollection { get: TextDecorations::underline },
        Strikethrough: TextDecorationCollection { get: TextDecorations::strikethrough },
        Overline: TextDecorationCollection { get: TextDecorations::overline },
        Baseline: TextDecorationCollection { get: TextDecorations::baseline },
    ],
});

ferro_markup_enum!(
    TextLineBounds { Full: 0, TrimToCapHeight: 1, TrimToBaseline: 2, Tight: 3 },
    { external_styled: true, namespace: "FerroUI.Media" }
);

ferro_markup_type!(struct BoxShadow {
    external_fns: true,
    namespace: "FerroUI.Media",
    handles: [BoxShadow],
    parse: BoxShadow::parse,
    properties: [
        OffsetX: f64 { get: |b: &BoxShadow| b.offset_x },
        OffsetY: f64 { get: |b: &BoxShadow| b.offset_y },
        Blur: f64 { get: |b: &BoxShadow| b.blur },
        Spread: f64 { get: |b: &BoxShadow| b.spread },
        Color: Color { get: |b: &BoxShadow| b.color },
        IsInset: bool { get: |b: &BoxShadow| b.is_inset },
    ],
    constructors: [() => BoxShadow::default],
});

ferro_markup_type!(struct BoxShadows {
    external_fns: true,
    namespace: "FerroUI.Media",
    handles: [BoxShadows],
    parse: BoxShadows::parse,
    constructors: [() => BoxShadows::default, (BoxShadow) => BoxShadows::new],
});

// FerroUI.Input

ferro_markup_type!(class KeyGesture {
    external_fns: true,
    namespace: "FerroUI.Input",
    handles: [KeyGesture, Option<KeyGesture>],
    parse: KeyGesture::parse,
    constructors: [
        (Key) => KeyGesture::from_key,
        (Key, KeyModifiers) => KeyGesture::new,
    ],
    properties: [
        Key: Key { get: |k: &KeyGesture| k.key() },
        KeyModifiers: KeyModifiers { get: |k: &KeyGesture| k.key_modifiers() },
    ],
});

ferro_markup_type!(class Cursor {
    external_fns: true,
    this: Rc<Cursor>,
    namespace: "FerroUI.Input",
    handles: [Rc<Cursor>, Option<Rc<Cursor>>],
    parse: Cursor::parse,
    constructors: [(StandardCursorType) => Cursor::new],
    fields: [Default: Rc<Cursor> => Cursor::default_cursor],
});

// FerroUI.Animation

ferro_markup_type!(struct Cue {
    namespace: "FerroUI.Animation",
    handles: [Cue],
    parse: Cue::parse,
    properties: [
        CueValue: f64 { get: |c: &Cue| c.cue_value() },
    ],
    constructors: [() => Cue::default],
});

ferro_markup_type!(struct IterationCount {
    namespace: "FerroUI.Animation",
    handles: [IterationCount],
    parse: IterationCount::parse,
    constructors: [
        () => IterationCount::default,
        (u64) => IterationCount::new,
        (u64, IterationType) => IterationCount::with_type,
    ],
    properties: [
        Value: u64 { get: |i: &IterationCount| i.value() },
        RepeatType: IterationType { get: |i: &IterationCount| i.repeat_type() },
        IsInfinite: bool { get: |i: &IterationCount| i.is_infinite() },
    ],
});

// The timing of WinUI's timelines (#443, VSM-3): `Duration`, `RepeatBehavior` and
// `FillBehavior` of the storyboards of `ferroui-controls`.

ferro_markup_type!(struct TimelineDuration {
    namespace: "FerroUI.Animation",
    handles: [TimelineDuration],
    parse: TimelineDuration::parse,
    constructors: [() => TimelineDuration::default],
});

ferro_markup_type!(struct RepeatBehavior {
    namespace: "FerroUI.Animation",
    handles: [RepeatBehavior],
    parse: RepeatBehavior::parse,
    constructors: [() => RepeatBehavior::default],
});

ferro_markup_enum!(FillBehavior { HoldEnd, Stop }, { namespace: "FerroUI.Animation" });

// FerroUI.Animation.Easings

ferro_markup_type!(class Easing {
    external_fns: true,
    namespace: "FerroUI.Animation.Easings",
    handles: [Easing, Option<Easing>],
    parse: Easing::parse,
});

// FerroUI.Styling

ferro_markup_type!(class ThemeVariant {
    namespace: "FerroUI.Styling",
    handles: [ThemeVariant, Option<ThemeVariant>],
    parse: |s: &str| s.parse::<ThemeVariant>(),
    constructors: [
        // The key is any object in the managed original.
        try (Option<crate::BoxedValue>, Option<ThemeVariant>) =>
            |key: Option<crate::BoxedValue>, inherit_variant: Option<ThemeVariant>| {
                super::plain::resource_key(key).map(|key| ThemeVariant::new(key, inherit_variant))
            },
    ],
    properties: [
        // The key is any object in the managed original.
        Key: Option<crate::BoxedValue> { get: |variant: &ThemeVariant| super::plain::resource_key_value(variant.key()) },
        InheritVariant: Option<ThemeVariant> { get: ThemeVariant::inherit_variant },
    ],
    static_properties: [
        Default: ThemeVariant { get: ThemeVariant::default },
        Light: ThemeVariant { get: ThemeVariant::light },
        Dark: ThemeVariant { get: ThemeVariant::dark },
    ],
});

// System

ferro_markup_type!(struct SignedDuration as "TimeSpan" {
    external_fns: true,
    namespace: "System",
    handles: [SignedDuration],
    parse: SignedDuration::parse,
    constructors: [() => SignedDuration::default, (i64) => SignedDuration::from_ticks],
    methods: [
        static fn FromTicks(i64) -> SignedDuration => SignedDuration::from_ticks,
        static fn FromSeconds(f64) -> SignedDuration => SignedDuration::from_seconds,
        static fn FromMilliseconds(f64) -> SignedDuration => SignedDuration::from_milliseconds,
        static fn FromMinutes(f64) -> SignedDuration => SignedDuration::from_minutes,
    ],
    properties: [
        Ticks: i64 { get: |t: &SignedDuration| t.ticks() },
        TotalSeconds: f64 { get: |t: &SignedDuration| t.total_seconds() },
        TotalMilliseconds: f64 { get: |t: &SignedDuration| t.total_milliseconds() },
    ],
});

// The dates of the runtime library, written in the invariant culture.
ferro_markup_type!(struct DateTime {
    external_fns: true,
    namespace: "System",
    handles: [DateTime],
    parse: |s: &str| DateTime::parse(s, &CultureInfo::invariant_culture()),
    constructors: [() => DateTime::default],
    // `static DateTime Now { get; }` and the like are static properties of the managed
    // original; `MinValue` and `MaxValue` are its static read-only fields.
    fields: [
        MinValue: DateTime => || DateTime::MIN_VALUE,
        MaxValue: DateTime => || DateTime::MAX_VALUE,
    ],
    static_properties: [
        Now: DateTime { get: DateTime::now },
        UtcNow: DateTime { get: DateTime::utc_now },
        Today: DateTime { get: DateTime::today },
    ],
    // The components of a date, read by bindings (`{Binding Source={x:Static sys:DateTime.Today},
    // Path=Day}` in the control theme of the calendar date picker).
    properties: [
        Date: DateTime { get: |d: &DateTime| d.date() },
        Day: i32 { get: |d: &DateTime| d.day() },
        DayOfWeek: DayOfWeek { get: |d: &DateTime| d.day_of_week() },
        DayOfYear: i32 { get: |d: &DateTime| d.day_of_year() },
        Hour: i32 { get: |d: &DateTime| d.hour() },
        Kind: DateTimeKind { get: |d: &DateTime| d.kind() },
        Millisecond: i32 { get: |d: &DateTime| d.millisecond() },
        Minute: i32 { get: |d: &DateTime| d.minute() },
        Month: i32 { get: |d: &DateTime| d.month() },
        Second: i32 { get: |d: &DateTime| d.second() },
        Ticks: i64 { get: |d: &DateTime| d.ticks() },
        TimeOfDay: SignedDuration { get: |d: &DateTime| d.time_of_day() },
        Year: i32 { get: |d: &DateTime| d.year() },
    ],
});

ferro_markup_type!(struct DateTimeOffset {
    external_fns: true,
    namespace: "System",
    handles: [DateTimeOffset],
    parse: |s: &str| DateTimeOffset::parse(s, &CultureInfo::invariant_culture()),
    constructors: [() => DateTimeOffset::default],
});

// The culture of the runtime library. Its conversion from text is the one of the converter
// of the `ConverterCulture` property of the bindings: an IETF language tag.
ferro_markup_type!(class CultureInfo {
    external_fns: true,
    namespace: "System.Globalization",
    handles: [CultureInfo, Option<CultureInfo>],
    parse: CultureInfoIetfLanguageTagConverter::convert_from,
    static_properties: [
        InvariantCulture: CultureInfo { get: CultureInfo::invariant_culture },
        CurrentCulture: CultureInfo { get: CultureInfo::current_formatting },
    ],
    properties: [
        Name: String { get: |culture: &CultureInfo| culture.name().to_string() },
    ],
});

ferro_markup_type!(class Uri {
    external_fns: true,
    namespace: "System",
    handles: [Uri, Option<Uri>],
    parse: |s: &str| Uri::new(s, UriKind::RelativeOrAbsolute),
    constructors: [
        try (String) => |uri: String| Uri::new(&uri, UriKind::Absolute),
        try (String, UriKind) => |uri: String, kind: UriKind| Uri::new(&uri, kind),
    ],
});


ferro_markup_type!(struct Decimal {
    external_fns: true,
    namespace: "System",
    handles: [Decimal],
    parse: Decimal::parse,
    constructors: [() => Decimal::default],
});

pub(crate) fn register_decimal_value_type() {
    use crate::data::core::ValueTypes;
    ValueTypes::register_display::<Decimal>();
    ValueTypes::register_nullable::<Decimal>();
    ValueTypes::register_parse::<Decimal>(|s| Decimal::parse(s).ok());
    ValueTypes::register_conversion::<String, Option<Decimal>>(|s| Decimal::parse(s).ok().map(Some));
    ValueTypes::register_conversion::<&'static str, Decimal>(|s| Decimal::parse(s).ok());
    ValueTypes::register_conversion::<&'static str, Option<Decimal>>(|s| Decimal::parse(s).ok().map(Some));

    macro_rules! integers {
        ($($ty:ty),*) => {
            $(
                ValueTypes::register_conversion::<$ty, Decimal>(|v| Some(Decimal::from(*v)));
                ValueTypes::register_conversion::<$ty, Option<Decimal>>(|v| Some(Some(Decimal::from(*v))));
            )*
        };
    }
    integers!(i8, i16, i32, i64, u8, u16, u32, u64, isize, usize);

    ValueTypes::register_conversion::<f64, Decimal>(|v| Decimal::try_from_f64(*v));
    ValueTypes::register_conversion::<f64, Option<Decimal>>(|v| Decimal::try_from_f64(*v).map(Some));
    ValueTypes::register_conversion::<f32, Decimal>(|v| Decimal::try_from_f32(*v));
    ValueTypes::register_conversion::<f32, Option<Decimal>>(|v| Decimal::try_from_f32(*v).map(Some));
    ValueTypes::register_conversion::<Decimal, f64>(|v| Some(v.to_f64()));
    ValueTypes::register_conversion::<Decimal, Option<f64>>(|v| Some(Some(v.to_f64())));
    ValueTypes::register_conversion::<Decimal, f32>(|v| Some(v.to_f32()));
    ValueTypes::register_conversion::<Decimal, Option<f32>>(|v| Some(Some(v.to_f32())));

    macro_rules! to_integers {
        ($($ty:ty),*) => {
            $(
                ValueTypes::register_conversion::<Decimal, $ty>(|v| <$ty>::try_from(v.round_to_integer()).ok());
                ValueTypes::register_conversion::<Decimal, Option<$ty>>(|v| {
                    <$ty>::try_from(v.round_to_integer()).ok().map(Some)
                });
            )*
        };
    }
    to_integers!(i8, i16, i32, i64, u8, u16, u32, u64, isize, usize);
}

ferro_markup_enum!(flags NumberStyles {
    None = NumberStyles::NONE => 0x0000,
    AllowLeadingWhite = NumberStyles::ALLOW_LEADING_WHITE => 0x0001,
    AllowTrailingWhite = NumberStyles::ALLOW_TRAILING_WHITE => 0x0002,
    AllowLeadingSign = NumberStyles::ALLOW_LEADING_SIGN => 0x0004,
    AllowTrailingSign = NumberStyles::ALLOW_TRAILING_SIGN => 0x0008,
    AllowParentheses = NumberStyles::ALLOW_PARENTHESES => 0x0010,
    AllowDecimalPoint = NumberStyles::ALLOW_DECIMAL_POINT => 0x0020,
    AllowThousands = NumberStyles::ALLOW_THOUSANDS => 0x0040,
    AllowExponent = NumberStyles::ALLOW_EXPONENT => 0x0080,
    AllowCurrencySymbol = NumberStyles::ALLOW_CURRENCY_SYMBOL => 0x0100,
    AllowHexSpecifier = NumberStyles::ALLOW_HEX_SPECIFIER => 0x0200,
    AllowBinarySpecifier = NumberStyles::ALLOW_BINARY_SPECIFIER => 0x0400,
    Integer = NumberStyles::INTEGER => 0x0007,
    HexNumber = NumberStyles::HEX_NUMBER => 0x0203,
    BinaryNumber = NumberStyles::BINARY_NUMBER => 0x0403,
    Number = NumberStyles::NUMBER => 0x006F,
    Float = NumberStyles::FLOAT => 0x00A7,
    Currency = NumberStyles::CURRENCY => 0x017F,
    Any = NumberStyles::ANY => 0x01FF,
}, { external_styled: true, namespace: "System.Globalization" });

/// The types declared in this file.
pub(super) const TYPES: &[&MarkupType] = &[
    <Thickness as MarkupTyped>::MARKUP,
    <Point as MarkupTyped>::MARKUP,
    <Vector as MarkupTyped>::MARKUP,
    <Size as MarkupTyped>::MARKUP,
    <Rect as MarkupTyped>::MARKUP,
    <Matrix as MarkupTyped>::MARKUP,
    <CornerRadius as MarkupTyped>::MARKUP,
    <RelativePoint as MarkupTyped>::MARKUP,
    <RelativeRect as MarkupTyped>::MARKUP,
    <RelativeScalar as MarkupTyped>::MARKUP,
    <PixelPoint as MarkupTyped>::MARKUP,
    <PixelSize as MarkupTyped>::MARKUP,
    <PixelRect as MarkupTyped>::MARKUP,
    <PixelVector as MarkupTyped>::MARKUP,
    <Vector3D as MarkupTyped>::MARKUP,
    <RoundedRect as MarkupTyped>::MARKUP,
    <Color as MarkupTyped>::MARKUP,
    <HslColor as MarkupTyped>::MARKUP,
    <HsvColor as MarkupTyped>::MARKUP,
    <FontWeight as MarkupTyped>::MARKUP,
    <FontFamily as MarkupTyped>::MARKUP,
    <FontFeature as MarkupTyped>::MARKUP,
    <FontFeatureCollection as MarkupTyped>::MARKUP,
    <FontVariationSettings as MarkupTyped>::MARKUP,
    <TextDecorationCollection as MarkupTyped>::MARKUP,
    <TextDecorations as MarkupTyped>::MARKUP,
    <BoxShadow as MarkupTyped>::MARKUP,
    <BoxShadows as MarkupTyped>::MARKUP,
    <KeyGesture as MarkupTyped>::MARKUP,
    <Cursor as MarkupTyped>::MARKUP,
    <Cue as MarkupTyped>::MARKUP,
    <IterationCount as MarkupTyped>::MARKUP,
    <TimelineDuration as MarkupTyped>::MARKUP,
    <RepeatBehavior as MarkupTyped>::MARKUP,
    <FillBehavior as MarkupTyped>::MARKUP,
    <Easing as MarkupTyped>::MARKUP,
    <ThemeVariant as MarkupTyped>::MARKUP,
    <SignedDuration as MarkupTyped>::MARKUP,
    <DateTime as MarkupTyped>::MARKUP,
    <DateTimeOffset as MarkupTyped>::MARKUP,
    <CultureInfo as MarkupTyped>::MARKUP,
    // Declared next to the types.
    <Decimal as MarkupTyped>::MARKUP,
    <NumberStyles as MarkupTyped>::MARKUP,
    <Uri as MarkupTyped>::MARKUP,
    <TextLineBounds as MarkupTyped>::MARKUP,
    <crate::rendering::composition::system_backdrops::SystemBackdropTheme as MarkupTyped>::MARKUP,
    <crate::rendering::composition::system_backdrops::MicaKind as MarkupTyped>::MARKUP,
    <crate::rendering::composition::system_backdrops::DesktopAcrylicKind as MarkupTyped>::MARKUP,
    <crate::media::AcrylicBrushBackgroundSource as MarkupTyped>::MARKUP,
    <crate::input::ScrollPhysicsKind as MarkupTyped>::MARKUP,
    <crate::input::OverscrollEffect as MarkupTyped>::MARKUP,
    <crate::media::imaging::DecodePixelType as MarkupTyped>::MARKUP,
    <crate::media::imaging::BitmapCreateOptions as MarkupTyped>::MARKUP,
];

/// Registers what the untyped value conversions need of the types of this file that
/// no first use shows: the nullable forms and the casts of the types that members of
/// markup types hold (compiled markup converts a value for such a member before it
/// sets it, and setting it registers nothing). Every other type registers when it is
/// first used ([`ValueTypeRegistration`](crate::data::core::ValueTypeRegistration)).
pub(super) fn register_value_types() {
    ValueTypes::register_nullable::<Thickness>();
    ValueTypes::register_nullable::<Rect>();
    ValueTypes::register_nullable::<FontFeatureCollection>();
    ValueTypes::register_nullable::<FontVariationSettings>();
    ValueTypes::register_nullable::<TextDecorationCollection>();
    ValueTypes::register_nullable::<KeyGesture>();
    ValueTypes::register_nullable::<Easing>();
    ValueTypes::register_nullable::<ThemeVariant>();
    ValueTypes::register_nullable::<CultureInfo>();
}

/// Registers every type of this file that registers when it is first used: what the
/// tables of types (`full-reflection`) register at start-up.
pub(super) fn register_value_type_table() {
    ValueTypes::register_used::<Point>();
    ValueTypes::register_used::<Vector>();
    ValueTypes::register_used::<Size>();
    ValueTypes::register_used::<Matrix>();
    ValueTypes::register_used::<CornerRadius>();
    ValueTypes::register_used::<RelativePoint>();
    ValueTypes::register_used::<RelativeRect>();
    ValueTypes::register_used::<RelativeScalar>();
    ValueTypes::register_used::<PixelPoint>();
    ValueTypes::register_used::<PixelSize>();
    ValueTypes::register_used::<PixelRect>();
    ValueTypes::register_used::<PixelVector>();
    ValueTypes::register_used::<Vector3D>();
    ValueTypes::register_used::<RoundedRect>();
    ValueTypes::register_used::<Color>();
    ValueTypes::register_used::<HslColor>();
    ValueTypes::register_used::<HsvColor>();
    ValueTypes::register_used::<FontWeight>();
    ValueTypes::register_used::<FontFamily>();
    ValueTypes::register_used::<FontFeature>();
    ValueTypes::register_used::<FontVariationSettings>();
    ValueTypes::register_used::<BoxShadow>();
    ValueTypes::register_used::<BoxShadows>();
    ValueTypes::register_used::<Cue>();
    ValueTypes::register_used::<IterationCount>();
    ValueTypes::register_used::<TimelineDuration>();
    ValueTypes::register_used::<RepeatBehavior>();
    ValueTypes::register_used::<FillBehavior>();
    ValueTypes::register_used::<SignedDuration>();
    ValueTypes::register_used::<Uri>();
    ValueTypes::register_used::<Cursor>();
    ValueTypes::register_used::<TextLineBounds>();
    ValueTypes::register_used::<crate::rendering::composition::system_backdrops::SystemBackdropTheme>();
    ValueTypes::register_used::<crate::rendering::composition::system_backdrops::MicaKind>();
    ValueTypes::register_used::<crate::rendering::composition::system_backdrops::DesktopAcrylicKind>();
    ValueTypes::register_used::<crate::media::AcrylicBrushBackgroundSource>();
    ValueTypes::register_used::<crate::input::ScrollPhysicsKind>();
    ValueTypes::register_used::<crate::input::OverscrollEffect>();
    ValueTypes::register_used::<crate::media::imaging::DecodePixelType>();
    ValueTypes::register_used::<crate::media::imaging::BitmapCreateOptions>();
    crate::media::imaging::BitmapImage::register_value_conversions();
    ValueTypes::register_used::<Thickness>();
    ValueTypes::register_used::<Rect>();
    ValueTypes::register_used::<KeyGesture>();
    ValueTypes::register_used::<ThemeVariant>();
    ValueTypes::register_used::<DateTime>();
    ValueTypes::register_used::<DateTimeOffset>();
    ValueTypes::register_used::<Decimal>();
    ValueTypes::register_used::<NumberStyles>();
    ValueTypes::register_used::<CultureInfo>();
}

impl crate::data::core::ValueTypeRegistration for Point {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Point>();
        ValueTypes::register_display::<Point>();
    }
}

impl crate::data::core::ValueTypeRegistration for Vector {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Vector>();
        ValueTypes::register_display::<Vector>();
    }
}

impl crate::data::core::ValueTypeRegistration for Size {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Size>();
        ValueTypes::register_display::<Size>();
    }
}

impl crate::data::core::ValueTypeRegistration for Matrix {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Matrix>();
        ValueTypes::register_display::<Matrix>();
    }
}

impl crate::data::core::ValueTypeRegistration for CornerRadius {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<CornerRadius>();
        ValueTypes::register_display::<CornerRadius>();
    }
}

impl crate::data::core::ValueTypeRegistration for RelativePoint {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<RelativePoint>();
        ValueTypes::register_display::<RelativePoint>();
    }
}

impl crate::data::core::ValueTypeRegistration for RelativeRect {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<RelativeRect>();
    }
}

impl crate::data::core::ValueTypeRegistration for RelativeScalar {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<RelativeScalar>();
        ValueTypes::register_display::<RelativeScalar>();
    }
}

impl crate::data::core::ValueTypeRegistration for PixelPoint {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<PixelPoint>();
        ValueTypes::register_display::<PixelPoint>();
    }
}

impl crate::data::core::ValueTypeRegistration for PixelSize {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<PixelSize>();
        ValueTypes::register_display::<PixelSize>();
    }
}

impl crate::data::core::ValueTypeRegistration for PixelRect {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<PixelRect>();
        ValueTypes::register_display::<PixelRect>();
    }
}

impl crate::data::core::ValueTypeRegistration for PixelVector {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<PixelVector>();
        ValueTypes::register_display::<PixelVector>();
    }
}

impl crate::data::core::ValueTypeRegistration for Vector3D {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Vector3D>();
        ValueTypes::register_display::<Vector3D>();
    }
}

impl crate::data::core::ValueTypeRegistration for RoundedRect {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<RoundedRect>();
    }
}

impl crate::data::core::ValueTypeRegistration for Color {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Color>();
        ValueTypes::register_display::<Color>();
    }
}

impl crate::data::core::ValueTypeRegistration for HslColor {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<HslColor>();
        ValueTypes::register_display::<HslColor>();
    }
}

impl crate::data::core::ValueTypeRegistration for HsvColor {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<HsvColor>();
        ValueTypes::register_display::<HsvColor>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontWeight {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<FontWeight>();
        ValueTypes::register_display::<FontWeight>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontFamily {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<FontFamily>();
        ValueTypes::register_display::<FontFamily>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontFeature {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<FontFeature>();
        ValueTypes::register_display::<FontFeature>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontVariationSettings {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<FontVariationSettings>();
        ValueTypes::register_display::<FontVariationSettings>();
    }
}

impl crate::data::core::ValueTypeRegistration for BoxShadow {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<BoxShadow>();
        ValueTypes::register_display::<BoxShadow>();
    }
}

impl crate::data::core::ValueTypeRegistration for BoxShadows {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<BoxShadows>();
        ValueTypes::register_display::<BoxShadows>();
    }
}

impl crate::data::core::ValueTypeRegistration for Cue {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Cue>();
    }
}

impl crate::data::core::ValueTypeRegistration for IterationCount {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<IterationCount>();
        ValueTypes::register_display::<IterationCount>();
    }
}

impl crate::data::core::ValueTypeRegistration for SignedDuration {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<SignedDuration>();
        ValueTypes::register_display::<SignedDuration>();
    }
}

impl crate::data::core::ValueTypeRegistration for Uri {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Uri>();
        ValueTypes::register_display::<Uri>();
    }
}

impl crate::data::core::ValueTypeRegistration for Cursor {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<Rc<Cursor>>();
        ValueTypes::register_display::<Rc<Cursor>>();
    }
}

impl crate::data::core::ValueTypeRegistration for crate::input::ScrollPhysicsKind {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<crate::input::ScrollPhysicsKind>();
    }
}

impl crate::data::core::ValueTypeRegistration for crate::input::OverscrollEffect {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<crate::input::OverscrollEffect>();
    }
}

impl crate::data::core::ValueTypeRegistration for TextLineBounds {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<TextLineBounds>();
    }
}

impl crate::data::core::ValueTypeRegistration for crate::rendering::composition::system_backdrops::SystemBackdropTheme {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<crate::rendering::composition::system_backdrops::SystemBackdropTheme>();
    }
}

impl crate::data::core::ValueTypeRegistration for crate::rendering::composition::system_backdrops::MicaKind {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<crate::rendering::composition::system_backdrops::MicaKind>();
    }
}

impl crate::data::core::ValueTypeRegistration for crate::rendering::composition::system_backdrops::DesktopAcrylicKind {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<crate::rendering::composition::system_backdrops::DesktopAcrylicKind>();
    }
}

impl crate::data::core::ValueTypeRegistration for crate::media::AcrylicBrushBackgroundSource {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<crate::media::AcrylicBrushBackgroundSource>();
    }
}

impl crate::data::core::ValueTypeRegistration for crate::media::imaging::DecodePixelType {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<crate::media::imaging::DecodePixelType>();
    }
}

impl crate::data::core::ValueTypeRegistration for crate::media::imaging::BitmapCreateOptions {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<crate::media::imaging::BitmapCreateOptions>();
    }
}

impl crate::data::core::ValueTypeRegistration for Thickness {
    fn register_value_conversions() {
        // The text of a value (its `ToString()` in the managed original, what a string format
        // or a binding to text shows): the value types that define one.
        ValueTypes::register_display::<Thickness>();
    }
}

impl crate::data::core::ValueTypeRegistration for Rect {
    fn register_value_conversions() {
        ValueTypes::register_display::<Rect>();
    }
}

impl crate::data::core::ValueTypeRegistration for KeyGesture {
    fn register_value_conversions() {
        ValueTypes::register_display::<KeyGesture>();
    }
}

impl crate::data::core::ValueTypeRegistration for ThemeVariant {
    fn register_value_conversions() {
        ValueTypes::register_display::<ThemeVariant>();
    }
}

impl crate::data::core::ValueTypeRegistration for DateTime {
    fn register_value_conversions() {
        ValueTypes::register_display::<DateTime>();
        ValueTypes::register_nullable::<DateTime>();
    }
}

impl crate::data::core::ValueTypeRegistration for DateTimeOffset {
    fn register_value_conversions() {
        ValueTypes::register_display::<DateTimeOffset>();
        ValueTypes::register_nullable::<DateTimeOffset>();
    }
}

impl crate::data::core::ValueTypeRegistration for Decimal {
    fn register_value_conversions() {
        ValueTypes::register_display::<Decimal>();
        ValueTypes::register_nullable::<Decimal>();
    }
}

impl crate::data::core::ValueTypeRegistration for NumberStyles {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<NumberStyles>();
    }
}

impl crate::data::core::ValueTypeRegistration for CultureInfo {
    fn register_value_conversions() {
        ValueTypes::register_display::<CultureInfo>();
    }
}

impl crate::data::core::ValueTypeRegistration for TimelineDuration {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<TimelineDuration>();
    }
}

impl crate::data::core::ValueTypeRegistration for RepeatBehavior {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<RepeatBehavior>();
    }
}

impl crate::data::core::ValueTypeRegistration for FillBehavior {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<FillBehavior>();
    }
}
