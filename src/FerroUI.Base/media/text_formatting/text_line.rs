use std::any::Any;
use std::cell::Ref;
use std::rc::Rc;

use crate::media::text_formatting::{
    ITextDrawingSink, JustificationProperties, TextBounds, TextCollapsingProperties, TextLineBreak, TextLineMetrics, TextRun,
};
use crate::media::{CharacterHit, FlowDirection, TextHitTestResult};
use crate::Point;

/// Represents a line of text that is used for text rendering.
///
/// All character indices and lengths are UTF-16 code units in text source
/// coordinates.
pub trait TextLine: 'static {
    /// Gets the text runs that are contained within a line (visual order).
    fn text_runs(&self) -> Ref<'_, [Rc<dyn TextRun>]>;

    /// Gets the first text source index in the line.
    fn first_text_source_index(&self) -> i32;

    /// Gets the total number of text source positions of the line.
    fn length(&self) -> i32;

    /// Gets the state of the line when broken by line breaking process.
    fn text_line_break(&self) -> Option<Rc<TextLineBreak>>;

    /// Gets the distance from the top to the baseline of the current line of text.
    fn baseline(&self) -> f64;

    /// Gets the distance from the top-most to bottom-most black pixel in a line.
    fn extent(&self) -> f64;

    /// Gets a value that indicates whether the line is collapsed.
    fn has_collapsed(&self) -> bool;

    /// Gets a value that indicates whether content of the line overflows the
    /// specified paragraph width.
    fn has_overflowed(&self) -> bool;

    /// Gets the height of a line of text.
    fn height(&self) -> f64;

    /// Gets the space a minimum line height
    /// ([`TextParagraphProperties::minimum_line_height`](crate::media::text_formatting::TextParagraphProperties::minimum_line_height))
    /// added above the runs of the line, and as much below them: 0 for a line
    /// at its natural height, which is every line without the property.
    fn vertical_padding(&self) -> f64 {
        0.0
    }

    /// Gets the number of newline characters at the end of a line.
    fn new_line_length(&self) -> i32;

    /// Gets the distance that black pixels extend beyond the bottom alignment edge of a line.
    fn overhang_after(&self) -> f64;

    /// Gets the distance that black pixels extend prior to the left leading alignment edge of the line.
    fn overhang_leading(&self) -> f64;

    /// Gets the distance that black pixels extend following the right trailing alignment edge of the line.
    fn overhang_trailing(&self) -> f64;

    /// Gets the distance from the start of a paragraph to the starting point of a line.
    fn start(&self) -> f64;

    /// Gets the number of whitespace code points beyond the last non-blank
    /// character in a line.
    fn trailing_whitespace_length(&self) -> i32;

    /// Gets the width of a line of text, excluding trailing whitespace characters.
    fn width(&self) -> f64;

    /// Gets the width of a line of text, including trailing whitespace characters.
    fn width_including_trailing_whitespace(&self) -> f64;

    /// The measures of the line at once.
    fn measures(&self) -> TextLineMetrics {
        TextLineMetrics {
            has_overflowed: self.has_overflowed(),
            height: self.height(),
            newline_length: self.new_line_length(),
            start: self.start(),
            text_baseline: self.baseline(),
            trailing_whitespace_length: self.trailing_whitespace_length(),
            width: self.width(),
            width_including_trailing_whitespace: self.width_including_trailing_whitespace(),
            extent: self.extent(),
            overhang_after: self.overhang_after(),
            overhang_leading: self.overhang_leading(),
            overhang_trailing: self.overhang_trailing(),
        }
    }

    /// Draws the text line onto the drawing context at the given origin.
    fn draw(&self, drawing_context: &mut dyn ITextDrawingSink, line_origin: Point);

    /// Draws the text line using `foreground` in place of each run's foreground brush, allowing
    /// color-only theme switches to repaint without re-shaping or re-measuring text.
    #[doc(hidden)]
    fn draw_with_foreground(
        &self,
        drawing_context: &mut dyn ITextDrawingSink,
        line_origin: Point,
        foreground: (Option<&Rc<dyn crate::media::IBrush>>,),
    ) {
        let _ = foreground;
        self.draw(drawing_context, line_origin);
    }

    /// Create a collapsed line based on collapsed text properties. Returns
    /// the line itself when nothing has to be collapsed.
    fn collapse(
        self: Rc<Self>,
        collapsing_properties_list: &[Option<Rc<dyn TextCollapsingProperties>>],
    ) -> Rc<dyn TextLine>;

    /// Justifies the line by applying given justification properties.
    fn justify(&self, justification_properties: &dyn JustificationProperties);

    /// Gets the character hit corresponding to the specified distance from
    /// the beginning of the line.
    fn get_character_hit_from_distance(&self, distance: f64) -> CharacterHit;

    /// Gets the distance from the beginning of the line to the specified character hit.
    fn get_distance_from_character_hit(&self, character_hit: CharacterHit) -> f64;

    /// What a layout says of a point, which is given from the origin of the line, whose paragraph has this direction. The layout asks
    /// once, and the line reads its own measures.
    #[doc(hidden)]
    fn hit_test_point(&self, point: Point, flow_direction: FlowDirection, is_below_layout: bool) -> TextHitTestResult {
        let mut character_hit = self.get_character_hit_from_distance(point.x);

        let (x, y) = (point.x - self.start(), point.y);
        let (width, length, new_line_length) = (self.width(), self.length(), self.new_line_length());

        let is_inside = x >= 0.0 && x <= width && y >= 0.0 && y <= self.height();

        let mut last_trailing_index = 0;

        let text_end_of_line_length = self.text_line_break().and_then(|text_line_break| {
            text_line_break
                .text_end_of_line()
                .and_then(|text_end_of_line| text_end_of_line.as_text_end_of_line())
                .map(|text_end_of_line| text_end_of_line.length())
        });

        if flow_direction == FlowDirection::LeftToRight {
            last_trailing_index = self.first_text_source_index() + length;

            if x >= width && length > 0 && new_line_length > 0 {
                last_trailing_index -= new_line_length;
            }

            if let Some(text_end_of_line_length) = text_end_of_line_length {
                last_trailing_index -= text_end_of_line_length;
            }
        } else {
            if x <= self.width_including_trailing_whitespace() - width && length > 0 && new_line_length > 0 {
                last_trailing_index += new_line_length;
            }

            if let Some(text_end_of_line_length) = text_end_of_line_length {
                last_trailing_index += text_end_of_line_length;
            }
        }

        let hit_position = character_hit.first_character_index() + character_hit.trailing_length();
        let mut text_position = hit_position;

        let is_trailing = last_trailing_index == text_position && character_hit.trailing_length() > 0 || is_below_layout;

        if text_position == self.first_text_source_index() + length {
            text_position -= new_line_length;
        }

        if new_line_length > 0 && text_position + new_line_length == hit_position {
            character_hit = CharacterHit::new(character_hit.first_character_index());
        }

        TextHitTestResult::new(character_hit, text_position, is_inside, is_trailing)
    }

    /// Gets the next character hit for caret navigation.
    fn get_next_caret_character_hit(&self, character_hit: CharacterHit) -> CharacterHit;

    /// Gets the previous character hit for caret navigation.
    fn get_previous_caret_character_hit(&self, character_hit: CharacterHit) -> CharacterHit;

    /// Gets the previous character hit after backspacing.
    fn get_backspace_caret_character_hit(&self, character_hit: CharacterHit) -> CharacterHit;

    /// Get an array of bounding rectangles of a range of characters within a text line.
    ///
    /// Returns a list of bounding rectangles, or an empty list for an empty range.
    fn get_text_bounds(&self, first_text_source_character_index: i32, text_length: i32) -> Vec<TextBounds>;

    /// Releases the resources of the line.
    fn dispose(&self);

    /// Moves the line by `offset` in the text, for a line a text run cache keeps over a change of
    /// the text before it. `false`: a line of this kind is not moved (a FerroUI addition).
    #[doc(hidden)]
    fn move_by(&mut self, offset: i32) -> bool {
        let _ = offset;
        false
    }

    /// The line as [`Any`], for downcasting to the concrete line type.
    fn as_any(&self) -> &dyn Any;
}
