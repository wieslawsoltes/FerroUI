// Copyright (c) Microsoft Corporation. All rights reserved.
// Licensed under the MIT License. See NOTICE.md in the crate root for license information.

use super::{ITextProvider, ITextRangeProvider, ProviderError};
use ferroui_base::reactive::IDisposable;
use std::rc::Rc;

pub use ferroui_accessibility_contracts::{TextEditChangeType, TextEditTextChangedEventArgs};

/// WinUI's TextEdit pattern, which inherits Text independently of Text2.
/// Returned ranges use the same live document and UTF-16 positions as Text.
pub trait ITextEditProvider: ITextProvider {
    /// Whether this provider's owner already sends its causes through
    /// AutomationPeer's platform event route. Backends then avoid installing a
    /// second forwarding observer. Custom providers keep the default route.
    fn raises_text_edit_events_through_peer(&self) -> bool {
        false
    }

    /// The full active IME preview, regardless of the caret within it. A live
    /// owner with no active composition returns `None`.
    fn get_active_composition(&self) -> Result<Option<Rc<dyn ITextRangeProvider>>, ProviderError>;

    /// The IME's distinct conversion target, when the input backend supplies
    /// one. A composition or selection alone does not identify a target.
    fn get_conversion_target(&self) -> Result<Option<Rc<dyn ITextRangeProvider>>, ProviderError>;

    /// Observes the model's known text-edit causes, without interpreting
    /// ordinary text/selection changes as autocorrection or composition.
    fn text_edit_text_changed(
        &self,
        handler: Rc<dyn Fn(&TextEditTextChangedEventArgs)>,
    ) -> Result<Rc<dyn IDisposable>, ProviderError>;

    #[doc(hidden)]
    fn to_accessibility_text_edit_pattern(
        &self,
        provider: Rc<dyn ITextEditProvider>,
    ) -> Rc<dyn ferroui_accessibility_contracts::ITextEditPattern> {
        crate::automation::accessibility_adapter::wrap_text_edit_provider(provider)
    }
}

impl PartialEq for dyn ITextEditProvider {
    fn eq(&self, other: &Self) -> bool {
        self.peer() == other.peer()
    }
}
