//! Markup metadata of the enumerations of this crate.

use crate::{PrintPreviewLayout, PrintPreviewZoomMode};
use ferroui_base::data::core::ValueTypes;
use ferroui_base::ferro_markup_enum;
use ferroui_base::metadata::{MarkupType, MarkupTyped};

ferro_markup_enum!(PrintPreviewLayout { SinglePage, TwoPages, Grid }, { namespace: "FerroUI.Printing" });
ferro_markup_enum!(PrintPreviewZoomMode { FitPage, FitWidth, Percent }, { namespace: "FerroUI.Printing" });

const TYPES: &[&MarkupType] = &[<PrintPreviewLayout as MarkupTyped>::MARKUP, <PrintPreviewZoomMode as MarkupTyped>::MARKUP];

pub(crate) fn register() {
    MarkupType::register_all(TYPES);
    ValueTypes::register_used::<PrintPreviewLayout>();
    ValueTypes::register_used::<PrintPreviewZoomMode>();
}

impl ferroui_base::data::core::ValueTypeRegistration for PrintPreviewLayout {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<PrintPreviewLayout>();
    }
}

impl ferroui_base::data::core::ValueTypeRegistration for PrintPreviewZoomMode {
    fn register_value_conversions() {
        ValueTypes::register_nullable::<PrintPreviewZoomMode>();
    }
}
