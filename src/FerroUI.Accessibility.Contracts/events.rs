//! Platform accessibility event sink contract.

use crate::enums::TextEditTextChangedEventArgs;
use crate::node::IAccessibilityNode;
use std::rc::Rc;

/// UI-agnostic platform accessibility event transport.
///
/// Calls run on the UI thread. The source has already been resolved through
/// `events_source` if applicable.
pub trait IAccessibilityEventSink: 'static {
    fn raise_text_edit_text_changed(
        &self,
        source: &Rc<dyn IAccessibilityNode>,
        event: &TextEditTextChangedEventArgs,
    );
}
