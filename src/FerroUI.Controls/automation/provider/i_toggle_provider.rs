use crate::automation::peers::AutomationPeer;
use ferroui_base::Ref;
use crate::automation::AutomationError;

pub use ferroui_accessibility_contracts::ToggleState;

/// Exposes methods and properties to support UI Automation client access to controls that can
/// cycle through a set of states and maintain a particular state.
pub trait IToggleProvider {
    /// The automation peer that provides this contract.
    fn peer(&self) -> Ref<AutomationPeer>;

    /// Gets the toggle state of the control.
    ///
    /// Windows: `IToggleProvider.ToggleState`. macOS: `NSAccessibilityProtocol.accessibilityValue`.
    fn toggle_state(&self) -> ToggleState;

    /// Cycles through the toggle states of a control.
    ///
    /// Windows: `IToggleProvider.Toggle`. macOS: `NSAccessibilityProtocol.accessibilityPerformPress`.
    ///
    /// # Errors
    ///
    /// An [`AutomationError`] when the state of the element refuses the call
    /// (the exception the member throws in the original).
    fn toggle(&self) -> Result<(), AutomationError>;

    #[doc(hidden)]
    fn to_accessibility_toggle_pattern(
        &self,
        provider: std::rc::Rc<dyn IToggleProvider>,
    ) -> std::rc::Rc<dyn ferroui_accessibility_contracts::ITogglePattern> {
        crate::automation::accessibility_adapter::wrap_toggle_provider(provider)
    }
}

impl PartialEq for dyn IToggleProvider {
    /// Providers are equal if they are provided by the same automation peer.
    fn eq(&self, other: &Self) -> bool {
        self.peer() == other.peer()
    }
}
