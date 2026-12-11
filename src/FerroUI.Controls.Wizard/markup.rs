//! Markup metadata of the enumerations of this crate.

use crate::WizardStatus;
use ferroui_base::ferro_markup_enum;
use ferroui_base::metadata::{MarkupType, MarkupTyped};

ferro_markup_enum!(WizardStatus { Active, Completed, Cancelled }, { namespace: "FerroUI.Controls" });

const TYPES: &[&MarkupType] = &[<WizardStatus as MarkupTyped>::MARKUP];

pub(crate) fn register() {
    MarkupType::register_all(TYPES);
}
