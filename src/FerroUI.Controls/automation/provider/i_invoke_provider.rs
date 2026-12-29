use crate::automation::peers::AutomationPeer;
use ferroui_base::Ref;
use crate::automation::ElementNotEnabledError;

/// Exposes methods and properties to support UI Automation client access to controls that
/// initiate or perform a single, unambiguous action and do not maintain state when
/// activated.
pub trait IInvokeProvider {
    /// The automation peer that provides this contract.
    fn peer(&self) -> Ref<AutomationPeer>;

    /// Sends a request to activate a control and initiate its single, unambiguous action.
    ///
    /// Windows: `IInvokeProvider.Invoke`. macOS: `NSAccessibilityProtocol.accessibilityPerformPress`.
    fn invoke(&self) -> Result<(), ElementNotEnabledError>;

    #[doc(hidden)]
    fn to_accessibility_invoke_pattern(
        &self,
        provider: std::rc::Rc<dyn IInvokeProvider>,
    ) -> std::rc::Rc<dyn ferroui_accessibility_contracts::IInvokePattern> {
        crate::automation::accessibility_adapter::wrap_invoke_provider(provider)
    }
}

impl PartialEq for dyn IInvokeProvider {
    /// Providers are equal if they are provided by the same automation peer.
    fn eq(&self, other: &Self) -> bool {
        self.peer() == other.peer()
    }
}
