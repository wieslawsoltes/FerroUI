use super::ProviderError;
use crate::automation::peers::AutomationPeer;
use ferroui_base::{Rect, Ref};
use std::any::Any;
use std::ops::Range;
use std::rc::Rc;

pub use ferroui_accessibility_contracts::{
    TextAttribute, TextAttributeRun, TextAttributeSet, TextAttributeValue, TextPatternRangeEndpoint, TextProviderError,
    TextScrollPlacement, TextUnit,
};

/// A live range of text exposed to accessibility. Range operations change the
/// range object; only selection methods change the control's selection. Ranges
/// follow edits and become unavailable when their host displays another document.
pub trait ITextRangeProvider {
    fn as_any(&self) -> &dyn Any;
    /// The text-pattern owner, also used by platform bridges for screen transforms.
    fn peer(&self) -> Result<Ref<AutomationPeer>, ProviderError>;
    fn clone_range(&self) -> Result<Rc<dyn ITextRangeProvider>, ProviderError>;
    fn compare(&self, range: &dyn ITextRangeProvider) -> Result<bool, ProviderError>;
    fn compare_endpoints(
        &self,
        endpoint: TextPatternRangeEndpoint,
        range: &dyn ITextRangeProvider,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<i32, ProviderError>;
    fn expand_to_enclosing_unit(&self, unit: TextUnit) -> Result<(), ProviderError>;
    fn find_attribute(
        &self,
        attribute: TextAttribute,
        value: &TextAttributeValue,
        backwards: bool,
    ) -> Result<Option<Rc<dyn ITextRangeProvider>>, ProviderError>;
    fn find_text(
        &self,
        text: &str,
        backwards: bool,
        ignore_case: bool,
    ) -> Result<Option<Rc<dyn ITextRangeProvider>>, ProviderError>;
    fn get_attribute_value(
        &self,
        attribute: TextAttribute,
    ) -> Result<TextAttributeValue, ProviderError>;
    fn get_bounding_rectangles(&self) -> Result<Vec<Rect>, ProviderError>;
    /// Returns the live half-open UTF-16 offsets when the provider supports them.
    fn text_offsets(&self) -> Result<Option<Range<usize>>, ProviderError> {
        Ok(None)
    }
    fn get_enclosing_element(&self) -> Result<Ref<AutomationPeer>, ProviderError>;
    /// `None` retrieves all text. A finite limit never splits a surrogate pair.
    fn get_text(&self, max_length: Option<usize>) -> Result<String, ProviderError>;
    fn move_by(&self, unit: TextUnit, count: i32) -> Result<i32, ProviderError>;
    fn move_endpoint_by_unit(
        &self,
        endpoint: TextPatternRangeEndpoint,
        unit: TextUnit,
        count: i32,
    ) -> Result<i32, ProviderError>;
    fn move_endpoint_by_range(
        &self,
        endpoint: TextPatternRangeEndpoint,
        range: &dyn ITextRangeProvider,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<(), ProviderError>;
    fn select(&self) -> Result<(), ProviderError>;
    fn add_to_selection(&self) -> Result<(), ProviderError>;
    fn remove_from_selection(&self) -> Result<(), ProviderError>;
    /// Replaces this selected range atomically and preserves the other selections.
    fn replace_in_selection(&self, _replacement: &dyn ITextRangeProvider) -> Result<bool, ProviderError> {
        Ok(false)
    }
    fn scroll_into_view(&self, align_to_top: bool) -> Result<(), ProviderError>;
    /// Scrolls without changing the caret or selection. Returns `false` if
    /// the provider cannot make the requested text visible.
    fn scroll_to(&self, _placement: TextScrollPlacement) -> Result<bool, ProviderError> {
        Ok(false)
    }
    fn get_children(&self) -> Result<Vec<Ref<AutomationPeer>>, ProviderError>;
}
