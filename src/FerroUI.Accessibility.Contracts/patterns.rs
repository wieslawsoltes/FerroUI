//! UI-agnostic accessibility pattern traits.

use crate::enums::{
    ExpandCollapseState, ScrollAmount, SupportedTextSelection, TextAttribute, TextAttributeRun, TextAttributeSet,
    TextAttributeValue, TextEditDelta, TextEditTextChangedEventArgs, TextPatternRangeEndpoint, TextScrollPlacement,
    TextSelectionSpans, TextStyleSpan, TextUnit, ToggleState, WindowInteractionState, WindowVisualState,
};
use crate::errors::{AutomationError, ProviderError};
use crate::node::IAccessibilityNode;
use ferroui_geometry::{PixelPoint, Point, Rect};
use ferroui_platform_core::platform::IPlatformHandle;
use ferroui_platform_core::{Disposable, IDisposable};
use std::any::Any;
use std::future::Future;
use std::ops::Range;
use std::pin::Pin;
use std::rc::Rc;

/// Local boxed future used by async accessibility operations.
pub type AccessibilityBoxFuture<T> = Pin<Box<dyn Future<Output = T>>>;

/// Supports initiating a single unambiguous action on a node (e.g. clicking a button).
pub trait IInvokePattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn invoke(&self) -> Result<(), AutomationError>;
}

/// Supports cycling through toggle states (`Off`, `On`, `Indeterminate`).
pub trait ITogglePattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn toggle_state(&self) -> ToggleState;
    fn toggle(&self) -> Result<(), AutomationError>;
}

/// Supports reading and writing a string value.
pub trait IValuePattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn is_read_only(&self) -> bool;
    fn value(&self) -> Option<String>;
    fn set_value(&self, value: Option<&str>) -> Result<(), ProviderError>;
}

/// Supports reading and writing a bounded numeric value.
pub trait IRangeValuePattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn is_read_only(&self) -> bool;
    fn minimum(&self) -> f64;
    fn maximum(&self) -> f64;
    fn value(&self) -> f64;
    fn large_change(&self) -> f64;
    fn small_change(&self) -> f64;
    fn set_value(&self, value: f64) -> Result<(), AutomationError>;
}

/// Supports inspecting the selected items of a selection container.
pub trait ISelectionPattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn can_select_multiple(&self) -> bool;
    fn is_selection_required(&self) -> bool;
    fn get_selection(&self) -> Vec<Rc<dyn IAccessibilityNode>>;
}

/// Supports selecting and deselecting an individual item in a selection container.
pub trait ISelectionItemPattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn is_selected(&self) -> bool;
    fn selection_container(&self) -> Option<Rc<dyn ISelectionPattern>>;
    fn selection_container_node(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        self.selection_container().map(|container| container.node())
    }
    fn add_to_selection(&self) -> Result<(), AutomationError>;
    fn remove_from_selection(&self) -> Result<(), AutomationError>;
    fn select(&self) -> Result<(), AutomationError>;
}

/// Supports expanding and collapsing a container node.
pub trait IExpandCollapsePattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn expand_collapse_state(&self) -> ExpandCollapseState;
    fn shows_menu(&self) -> bool;
    fn expand(&self) -> Result<(), AutomationError>;
    fn collapse(&self) -> Result<(), AutomationError>;
}

/// Supports scrolling a viewport horizontally and/or vertically.
pub trait IScrollPattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn horizontally_scrollable(&self) -> bool;
    fn horizontal_scroll_percent(&self) -> f64;
    fn horizontal_view_size(&self) -> f64;
    fn vertically_scrollable(&self) -> bool;
    fn vertical_scroll_percent(&self) -> f64;
    fn vertical_view_size(&self) -> f64;
    fn scroll(&self, horizontal_amount: ScrollAmount, vertical_amount: ScrollAmount) -> Result<(), AutomationError>;
    fn set_scroll_percent(&self, horizontal_percent: f64, vertical_percent: f64) -> Result<(), AutomationError>;
    fn horizontal_scroll_bar(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        None
    }
    fn vertical_scroll_bar(&self) -> Option<Rc<dyn IAccessibilityNode>> {
        None
    }
}

/// Supports inspecting and controlling a window or dialog node.
pub trait IWindowPattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn close(&self) -> Result<(), AutomationError>;
    fn set_visual_state(&self, _state: WindowVisualState) -> Result<bool, AutomationError> {
        Ok(false)
    }
    fn wait_for_input_idle(&self, _timeout_milliseconds: i32) -> bool {
        true
    }
    fn maximizable(&self) -> bool {
        false
    }
    fn minimizable(&self) -> bool {
        false
    }
    fn is_modal(&self) -> Result<bool, AutomationError>;
    fn is_topmost(&self) -> Result<bool, AutomationError>;
    fn visual_state(&self) -> WindowVisualState {
        WindowVisualState::Normal
    }
    fn interaction_state(&self) -> Result<WindowInteractionState, AutomationError>;
}

/// A live range of text exposed to assistive technology.
pub trait ITextRangePattern {
    fn as_any(&self) -> &dyn Any;
    fn node(&self) -> Result<Rc<dyn IAccessibilityNode>, ProviderError>;
    fn clone_range(&self) -> Result<Rc<dyn ITextRangePattern>, ProviderError>;
    fn compare(&self, range: &dyn ITextRangePattern) -> Result<bool, ProviderError>;
    fn compare_endpoints(
        &self,
        endpoint: TextPatternRangeEndpoint,
        range: &dyn ITextRangePattern,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<i32, ProviderError>;
    fn expand_to_enclosing_unit(&self, unit: TextUnit) -> Result<(), ProviderError>;
    fn find_attribute(
        &self,
        attribute: TextAttribute,
        value: &TextAttributeValue,
        backwards: bool,
    ) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError>;
    fn find_text(
        &self,
        text: &str,
        backwards: bool,
        ignore_case: bool,
    ) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError>;
    fn get_attribute_value(&self, attribute: TextAttribute) -> Result<TextAttributeValue, ProviderError>;
    fn get_bounding_rectangles(&self) -> Result<Vec<Rect>, ProviderError>;
    fn text_offsets(&self) -> Result<Option<Range<usize>>, ProviderError> {
        Ok(None)
    }
    fn get_enclosing_element(&self) -> Result<Rc<dyn IAccessibilityNode>, ProviderError>;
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
        range: &dyn ITextRangePattern,
        target_endpoint: TextPatternRangeEndpoint,
    ) -> Result<(), ProviderError>;
    fn select(&self) -> Result<(), ProviderError>;
    fn add_to_selection(&self) -> Result<(), ProviderError>;
    fn remove_from_selection(&self) -> Result<(), ProviderError>;
    fn replace_in_selection(&self, _replacement: &dyn ITextRangePattern) -> Result<bool, ProviderError> {
        Ok(false)
    }
    fn scroll_into_view(&self, align_to_top: bool) -> Result<(), ProviderError>;
    fn scroll_to(&self, _placement: TextScrollPlacement) -> Result<bool, ProviderError> {
        Ok(false)
    }
    fn get_children(&self) -> Result<Vec<Rc<dyn IAccessibilityNode>>, ProviderError>;
}

/// Offset-based text-span operations exposed by a text pattern when supported.
pub trait IAccessibilityTextSpanOps {
    fn supports_spans(&self, text: &dyn ITextPattern) -> bool;
    fn can_select(&self, text: &dyn ITextPattern) -> bool;
    fn document_span(&self, text: &dyn ITextPattern) -> Option<Range<usize>>;
    fn selection(&self, text: &dyn ITextPattern, caret: Option<Range<usize>>) -> Option<TextSelectionSpans>;
    fn visible_span(&self, text: &dyn ITextPattern) -> Option<Range<usize>>;
    fn string(&self, text: &dyn ITextPattern, span: Range<usize>) -> Option<String>;
    fn bounds(&self, text: &dyn ITextPattern, span: Range<usize>) -> Option<Rect>;
    fn unit_span(&self, text: &dyn ITextPattern, offset: usize, unit: TextUnit) -> Option<Range<usize>>;
    fn span_from_point(&self, text: &dyn ITextPattern, point: Point) -> Option<Range<usize>>;
    fn select(&self, text: &dyn ITextPattern, span: Range<usize>);
    fn has_logical_lines(&self, text: &dyn ITextPattern) -> bool;
    fn line_for_index(&self, text: &dyn ITextPattern, offset: usize) -> Option<usize>;
    fn range_for_line(&self, text: &dyn ITextPattern, index: usize) -> Option<Range<usize>>;
    fn has_styles(&self, text: &dyn ITextPattern) -> bool;
    fn styled_text(&self, text: &dyn ITextPattern, span: Range<usize>) -> Option<(String, Vec<TextStyleSpan>)>;
}

/// UI-agnostic Text pattern contract (UTF-16 offsets, visual-root coordinates).
pub trait ITextPattern {
    fn as_any(&self) -> &dyn Any;
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn text_span_ops(&self) -> Option<&'static dyn IAccessibilityTextSpanOps> {
        None
    }
    fn is_multiline(&self) -> bool {
        false
    }
    fn document_range(&self) -> Result<Rc<dyn ITextRangePattern>, ProviderError>;
    fn get_selection(&self) -> Result<Vec<Rc<dyn ITextRangePattern>>, ProviderError>;
    fn get_visible_ranges(&self) -> Result<Vec<Rc<dyn ITextRangePattern>>, ProviderError>;
    fn range_from_child(&self, child: &Rc<dyn IAccessibilityNode>) -> Result<Rc<dyn ITextRangePattern>, ProviderError>;
    fn range_from_point(&self, point: Point) -> Result<Rc<dyn ITextRangePattern>, ProviderError>;
    fn embedded_range_from_point(&self, _point: Point) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError> {
        Ok(None)
    }
    fn range_from_offsets(&self, _offsets: Range<usize>) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError> {
        Ok(None)
    }
    fn logical_line_index(&self, _offset: usize) -> Result<Option<usize>, ProviderError> {
        Ok(None)
    }
    fn logical_line_range(&self, _index: usize) -> Result<Option<Range<usize>>, ProviderError> {
        Ok(None)
    }
    fn utf16_offset_from_character(&self, _offset: usize) -> Result<Option<usize>, ProviderError> {
        Ok(None)
    }
    fn character_offset_from_utf16(&self, _offset: usize) -> Result<Option<usize>, ProviderError> {
        Ok(None)
    }
    fn text_character_count(&self) -> Result<Option<usize>, ProviderError> {
        Ok(None)
    }
    fn replace_text(&self, _offsets: Range<usize>, _text: &str) -> Result<bool, ProviderError> {
        Ok(false)
    }
    fn copy_text_to_clipboard(&self, _offsets: Range<usize>, _cut: bool) -> AccessibilityBoxFuture<Result<bool, ProviderError>> {
        Box::pin(std::future::ready(Ok(false)))
    }
    fn paste_text_from_clipboard(&self, _offset: usize) -> AccessibilityBoxFuture<Result<bool, ProviderError>> {
        Box::pin(std::future::ready(Ok(false)))
    }
    fn default_text_attributes(&self) -> Result<TextAttributeSet, ProviderError> {
        Ok(Vec::new())
    }
    fn text_attribute_run(&self, _offset: usize) -> Result<Option<TextAttributeRun>, ProviderError> {
        Ok(None)
    }
    fn text_style_runs(&self, _span: Range<usize>) -> Result<Option<Vec<TextAttributeRun>>, ProviderError> {
        Ok(None)
    }
    fn supported_text_selection(&self) -> Result<SupportedTextSelection, ProviderError>;
    fn text_changed(&self, handler: Rc<dyn Fn()>) -> Result<Rc<dyn IDisposable>, ProviderError>;
    fn text_attributes_changed(&self, _handler: Rc<dyn Fn()>) -> Result<Option<Rc<dyn IDisposable>>, ProviderError> {
        Ok(None)
    }
    fn text_edited(&self, _handler: Rc<dyn Fn(&TextEditDelta)>) -> Result<Option<Rc<dyn IDisposable>>, ProviderError> {
        Ok(None)
    }
    fn text_selection_changed(&self, handler: Rc<dyn Fn()>) -> Result<Rc<dyn IDisposable>, ProviderError>;
}

/// Caret insertion-point range and focus state for [`ITextPattern2`].
pub struct AccessibilityTextCaretRange {
    pub is_active: bool,
    pub range: Option<Rc<dyn ITextRangePattern>>,
}

/// UI-agnostic Text2 pattern contract.
pub trait ITextPattern2: ITextPattern {
    fn range_from_annotation(
        &self,
        annotation: &Rc<dyn IAccessibilityNode>,
    ) -> Result<Rc<dyn ITextRangePattern>, ProviderError>;
    fn get_caret_range(&self) -> Result<AccessibilityTextCaretRange, ProviderError>;
}

/// UI-agnostic TextEdit pattern contract.
pub trait ITextEditPattern: ITextPattern {
    fn raises_text_edit_events_through_node(&self) -> bool {
        false
    }
    fn get_active_composition(&self) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError>;
    fn get_conversion_target(&self) -> Result<Option<Rc<dyn ITextRangePattern>>, ProviderError>;
    fn text_edit_text_changed(
        &self,
        handler: Rc<dyn Fn(&TextEditTextChangedEventArgs)>,
    ) -> Result<Rc<dyn IDisposable>, ProviderError>;
}

/// A child embedded inside a text document.
pub trait ITextChildPattern {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn text_container(&self) -> Result<Rc<dyn IAccessibilityNode>, ProviderError>;
    fn text_range(&self) -> Result<Rc<dyn ITextRangePattern>, ProviderError>;
}

/// Root of a top-level accessibility tree (window / top-level host).
pub trait IRootAccessibilityNode {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    /// Native platform handle of the hosting top-level window, if any.
    fn platform_handle(&self) -> Option<Rc<dyn IPlatformHandle>> {
        None
    }
    /// Opaque identity key of the hosting top-level implementation, if any.
    fn top_level_key(&self) -> Option<usize> {
        None
    }
    /// Gets the currently focused node within this root.
    fn get_focus(&self) -> Option<Rc<dyn IAccessibilityNode>>;
    /// Returns `(focus_root, focused_node)` if focus currently lies in an open popup owned by this root.
    fn get_focus_with_root(&self) -> Option<(Rc<dyn IAccessibilityNode>, Rc<dyn IAccessibilityNode>)> {
        self.get_focus().map(|focused| (self.node(), focused))
    }
    /// Open popup root nodes owned by this top-level, if any.
    fn open_popup_roots(&self) -> Vec<Rc<dyn IAccessibilityNode>> {
        Vec::new()
    }
    /// Hit-tests the accessibility tree at `point` in top-level client coordinates.
    fn get_node_from_point(&self, point: Point) -> Option<Rc<dyn IAccessibilityNode>>;
    /// Subscribes to focus changes within this root.
    fn on_focus_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable>;
    /// Converts a client-space point to physical screen pixels, if backed by a window.
    fn point_to_screen(&self, _point: Point) -> Option<PixelPoint> {
        None
    }
    /// Converts a physical screen pixel point to client-space coordinates, if backed by a window.
    fn point_to_client(&self, _point: PixelPoint) -> Option<Point> {
        None
    }
    /// Moves the hosting top-level window to `point` in screen coordinates, if supported.
    fn move_window(&self, _point: PixelPoint) -> bool {
        false
    }
    /// Subscribes to top-level window activation/deactivation changes (`true` = active).
    fn on_activation_changed(&self, _handler: Rc<dyn Fn(bool)>) -> Rc<dyn IDisposable> {
        Disposable::empty()
    }
}

/// Root of an embedded accessibility tree hosted inside another UI framework.
pub trait IEmbeddedRootAccessibilityNode {
    fn node(&self) -> Rc<dyn IAccessibilityNode>;
    fn get_focus(&self) -> Option<Rc<dyn IAccessibilityNode>>;
    fn get_node_from_point(&self, point: Point) -> Option<Rc<dyn IAccessibilityNode>>;
    fn on_focus_changed(&self, handler: Rc<dyn Fn()>) -> Rc<dyn IDisposable>;
}
