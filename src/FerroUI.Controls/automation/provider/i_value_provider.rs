use crate::automation::peers::AutomationPeer;
use ferroui_base::Ref;

pub use ferroui_accessibility_contracts::ProviderError;

/// Exposes methods and properties to support access by a UI Automation client to controls
/// that have an intrinsic value not spanning a range and that can be represented as a string.
pub trait IValueProvider {
    /// The automation peer that provides this contract.
    fn peer(&self) -> Ref<AutomationPeer>;

    /// Gets a value that indicates whether the value of a control is read-only.
    ///
    /// Windows: `IValueProvider.IsReadOnly`. macOS: no mapping.
    fn is_read_only(&self) -> bool;

    /// Gets the value of the control.
    ///
    /// Windows: `IValueProvider.Value`. macOS: `NSAccessibilityProtocol.accessibilityValue`.
    fn value(&self) -> Option<String>;

    /// Sets the value of a control.
    ///
    /// Windows: `IValueProvider.SetValue`. macOS: `NSAccessibilityProtocol.setAccessibilityValue`.
    fn set_value(&self, value: Option<&str>) -> Result<(), ProviderError>;

    #[doc(hidden)]
    fn to_accessibility_value_pattern(
        &self,
        provider: std::rc::Rc<dyn IValueProvider>,
    ) -> std::rc::Rc<dyn ferroui_accessibility_contracts::IValuePattern> {
        crate::automation::accessibility_adapter::wrap_value_provider(provider)
    }
}

impl PartialEq for dyn IValueProvider {
    /// Providers are equal if they are provided by the same automation peer.
    fn eq(&self, other: &Self) -> bool {
        self.peer() == other.peer()
    }
}
