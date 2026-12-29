//! Registration of the markup types of WinUI rich text: the typography
//! enumerations, the paragraph tab stops and the input scopes
//! (`docs/porting/winui-rich-text.md`), and the text input content types with
//! their autofill kinds (#1817).

use crate::data::core::ValueTypes;
use crate::input::text_input::TextInputContentType;
use crate::input::InputScopeNameValue;
use crate::media::text_formatting::{TabAlignment, TabLeader, TextTabStops};
use crate::media::{
    FontCapitals, FontEastAsianLanguage, FontEastAsianWidths, FontFraction, FontNumeralAlignment, FontNumeralStyle,
    FontVariants,
};
use crate::metadata::{MarkupType, MarkupTyped};
use crate::{ferro_markup_enum, ferro_markup_type};

ferro_markup_enum!(
    FontEastAsianLanguage {
        Normal: 0, HojoKanji: 1, Jis04: 2, Jis78: 3, Jis83: 4, Jis90: 5, NlcKanji: 6, Simplified: 7, Traditional: 8,
        TraditionalNames: 9,
    },
    { external_styled: true, namespace: "FerroUI.Media" }
);
ferro_markup_enum!(
    FontEastAsianWidths {
        Normal: 0, Full: 1, Half: 2, Proportional: 3, Quarter: 4, Third: 5,
    },
    { external_styled: true, namespace: "FerroUI.Media" }
);
ferro_markup_enum!(
    FontCapitals {
        Normal: 0, AllSmallCaps: 1, SmallCaps: 2, AllPetiteCaps: 3, PetiteCaps: 4, Unicase: 5, Titling: 6,
    },
    { external_styled: true, namespace: "FerroUI.Media" }
);
ferro_markup_enum!(
    FontFraction { Normal: 0, Stacked: 1, Slashed: 2 },
    { external_styled: true, namespace: "FerroUI.Media" }
);
ferro_markup_enum!(
    FontNumeralStyle { Normal: 0, Lining: 1, OldStyle: 2 },
    { external_styled: true, namespace: "FerroUI.Media" }
);
ferro_markup_enum!(
    FontNumeralAlignment { Normal: 0, Proportional: 1, Tabular: 2 },
    { external_styled: true, namespace: "FerroUI.Media" }
);
ferro_markup_enum!(
    FontVariants {
        Normal: 0, Superscript: 1, Subscript: 2, Ordinal: 3, Inferior: 4, Ruby: 5,
    },
    { external_styled: true, namespace: "FerroUI.Media" }
);
ferro_markup_enum!(
    TabAlignment { Left: 0, Center: 1, Right: 2, Decimal: 3, Bar: 4 },
    { external_styled: true, namespace: "FerroUI.Media.TextFormatting" }
);
ferro_markup_enum!(
    TabLeader { Spaces: 0, Dots: 1, Dashes: 2, Lines: 3, ThickLines: 4, Equals: 5 },
    { external_styled: true, namespace: "FerroUI.Media.TextFormatting" }
);
ferro_markup_type!(struct TextTabStops {
    external_fns: true,
    namespace: "FerroUI.Media.TextFormatting",
    handles: [TextTabStops],
    constructors: [() => TextTabStops::default],
    parse: TextTabStops::parse,
});

pub(super) const TYPES: &[&MarkupType] = &[
    <FontCapitals as MarkupTyped>::MARKUP,
    <FontEastAsianLanguage as MarkupTyped>::MARKUP,
    <FontEastAsianWidths as MarkupTyped>::MARKUP,
    <FontFraction as MarkupTyped>::MARKUP,
    <FontNumeralAlignment as MarkupTyped>::MARKUP,
    <FontNumeralStyle as MarkupTyped>::MARKUP,
    <FontVariants as MarkupTyped>::MARKUP,
    <InputScopeNameValue as MarkupTyped>::MARKUP,
    <TabAlignment as MarkupTyped>::MARKUP,
    <TabLeader as MarkupTyped>::MARKUP,
    <TextTabStops as MarkupTyped>::MARKUP,
    <TextInputContentType as MarkupTyped>::MARKUP,
];

/// Registers every type of this file that registers when it is first used: what the
/// tables of types (`full-reflection`) register at start-up.
pub(super) fn register_value_type_table() {
    ValueTypes::register_used::<FontCapitals>();
    ValueTypes::register_used::<FontEastAsianLanguage>();
    ValueTypes::register_used::<FontEastAsianWidths>();
    ValueTypes::register_used::<FontFraction>();
    ValueTypes::register_used::<FontNumeralAlignment>();
    ValueTypes::register_used::<FontNumeralStyle>();
    ValueTypes::register_used::<FontVariants>();
    ValueTypes::register_used::<InputScopeNameValue>();
    ValueTypes::register_used::<TabAlignment>();
    ValueTypes::register_used::<TabLeader>();
    ValueTypes::register_used::<TextTabStops>();
    ValueTypes::register_used::<TextInputContentType>();
}

impl crate::data::core::ValueTypeRegistration for FontCapitals {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<FontCapitals>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontEastAsianLanguage {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<FontEastAsianLanguage>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontEastAsianWidths {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<FontEastAsianWidths>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontFraction {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<FontFraction>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontNumeralAlignment {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<FontNumeralAlignment>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontNumeralStyle {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<FontNumeralStyle>();
    }
}

impl crate::data::core::ValueTypeRegistration for FontVariants {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<FontVariants>();
    }
}

impl crate::data::core::ValueTypeRegistration for InputScopeNameValue {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<InputScopeNameValue>();
    }
}

impl crate::data::core::ValueTypeRegistration for TabAlignment {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<TabAlignment>();
    }
}

impl crate::data::core::ValueTypeRegistration for TabLeader {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<TabLeader>();
    }
}

impl crate::data::core::ValueTypeRegistration for TextTabStops {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<TextTabStops>();
    }
}

impl crate::data::core::ValueTypeRegistration for TextInputContentType {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<TextInputContentType>();
    }
}
