//! Accessibility provider error types.

use std::fmt;

/// The error of an operation on an automation element that is not enabled.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ElementNotEnabledError {
    message: String,
}

impl ElementNotEnabledError {
    /// Creates the error with the default message.
    pub fn new() -> Self {
        Self::with_message("Element not enabled.")
    }

    /// Creates the error with a message.
    pub fn with_message(message: impl Into<String>) -> Self {
        Self { message: message.into() }
    }

    /// The message of the error.
    pub fn message(&self) -> &str {
        &self.message
    }
}

impl Default for ElementNotEnabledError {
    fn default() -> Self {
        Self::new()
    }
}

impl fmt::Display for ElementNotEnabledError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for ElementNotEnabledError {}

/// The error of a provider member that the state of its element refuses.
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum AutomationError {
    /// The element is not enabled (`ElementNotEnabledException`).
    ElementNotEnabled(ElementNotEnabledError),

    /// The state of the element does not allow the operation
    /// (`InvalidOperationException`); the message.
    InvalidOperation(String),

    /// An argument is out of the range of its valid values
    /// (`ArgumentOutOfRangeException`); the name of the parameter.
    ArgumentOutOfRange(String),

    /// The element does not support the operation
    /// (`NotSupportedException`); the message.
    NotSupported(String),
}

impl AutomationError {
    /// The error of an element that is not enabled, with the default message.
    pub fn element_not_enabled() -> Self {
        Self::ElementNotEnabled(ElementNotEnabledError::new())
    }

    /// An operation the state of the element does not allow, with the default message.
    pub fn invalid_operation() -> Self {
        Self::InvalidOperation("Operation is not valid due to the current state of the object.".to_owned())
    }

    /// An operation the state of the element does not allow, with a message.
    pub fn invalid_operation_with(message: impl Into<String>) -> Self {
        Self::InvalidOperation(message.into())
    }

    /// An argument out of the range of its valid values; `param_name` is the name of the parameter.
    pub fn argument_out_of_range(param_name: impl Into<String>) -> Self {
        Self::ArgumentOutOfRange(param_name.into())
    }

    /// An operation the element does not support, with the default message.
    pub fn not_supported() -> Self {
        Self::NotSupported("Specified method is not supported.".to_owned())
    }
}

impl From<ElementNotEnabledError> for AutomationError {
    fn from(error: ElementNotEnabledError) -> Self {
        Self::ElementNotEnabled(error)
    }
}

impl fmt::Display for AutomationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::ElementNotEnabled(error) => fmt::Display::fmt(error, f),
            Self::InvalidOperation(message) | Self::NotSupported(message) => f.write_str(message),
            Self::ArgumentOutOfRange(param_name) => {
                write!(f, "Specified argument was out of the range of valid values. (Parameter '{param_name}')")
            }
        }
    }
}

impl std::error::Error for AutomationError {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        match self {
            Self::ElementNotEnabled(error) => Some(error),
            _ => None,
        }
    }
}

/// Boxed error returned by value and text providers.
pub type ProviderError = Box<dyn std::error::Error + Send + Sync>;

/// Failures that a platform bridge can translate without parsing error strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextProviderError {
    ElementNotAvailable,
    IncompatibleRange,
    InvalidArgument,
    UnsupportedAttribute,
    SelectionNotSupported,
    MultipleSelectionNotSupported,
    GeometryUnavailable,
}

impl fmt::Display for TextProviderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::ElementNotAvailable => "The text owner or the range's document is no longer available.",
            Self::IncompatibleRange => "Text ranges must belong to the same text provider and document.",
            Self::InvalidArgument => "The text-pattern argument is invalid.",
            Self::UnsupportedAttribute => "The text provider does not support this attribute.",
            Self::SelectionNotSupported => "Text selection is disabled for this control.",
            Self::MultipleSelectionNotSupported => "The control supports one contiguous text selection.",
            Self::GeometryUnavailable => "The text control has no usable layout in a visual root.",
        })
    }
}

impl std::error::Error for TextProviderError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_messages_are_the_ones_of_the_exceptions() {
        assert_eq!("Element not enabled.", AutomationError::element_not_enabled().to_string());
        assert_eq!(
            "Operation is not valid due to the current state of the object.",
            AutomationError::invalid_operation().to_string()
        );
        assert_eq!(
            "Specified argument was out of the range of valid values. (Parameter 'verticalPercent')",
            AutomationError::argument_out_of_range("verticalPercent").to_string()
        );
        assert_eq!("Specified method is not supported.", AutomationError::not_supported().to_string());
    }

    #[test]
    fn an_element_that_is_not_enabled_converts() {
        let error: AutomationError = ElementNotEnabledError::with_message("Disabled.").into();
        assert_eq!(AutomationError::ElementNotEnabled(ElementNotEnabledError::with_message("Disabled.")), error);
    }
}
