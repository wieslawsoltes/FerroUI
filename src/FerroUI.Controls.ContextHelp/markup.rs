//! Markup metadata of the enumerations of this crate.

use crate::{HelpAnchorVisibility, HelpMode, HelpPlacementMode};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::ferro_markup_enum;
use ferroui_base::metadata::{MarkupType, MarkupTyped};

ferro_markup_enum!(HelpMode { Browse, Inspect }, { namespace: "FerroUI.Controls" });
ferro_markup_enum!(HelpPlacementMode { Auto, Top, Bottom, Left, Right, Center }, { namespace: "FerroUI.Controls" });
ferro_markup_enum!(
    HelpAnchorVisibility { Visible, PartiallyVisible, Offscreen, Missing },
    { namespace: "FerroUI.Controls" }
);

const TYPES: &[&MarkupType] = &[
    <HelpMode as MarkupTyped>::MARKUP,
    <HelpPlacementMode as MarkupTyped>::MARKUP,
    <HelpAnchorVisibility as MarkupTyped>::MARKUP,
];

pub(crate) fn register() {
    MarkupType::register_all(TYPES);
    ValueTypes::register_used::<HelpPlacementMode>();
    ValueTypes::register_used::<HelpAnchorVisibility>();
}

impl ferroui_base::data::core::ValueTypeRegistration for HelpPlacementMode {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<HelpPlacementMode>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for HelpAnchorVisibility {
    fn register_value_conversions() {
        ValueTypes::register_nullable_enum::<HelpAnchorVisibility>();
    }
}
