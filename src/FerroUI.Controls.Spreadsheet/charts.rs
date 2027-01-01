//! The charts among the drawings of a worksheet.

use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{ChartKind, ChartSpace, Defaults, Place};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_xlsx::DrawingObject;

/// The object of a file that a drawing shows, where it is not a picture.
pub(crate) fn object_of(drawing: &Drawing) -> Option<&DrawingObject> {
    match &drawing.content {
        DrawingContent::Other(payload) => payload.as_any().downcast_ref(),
        DrawingContent::Picture(_) => None,
    }
}

pub(crate) fn is_chart(drawing: &Drawing) -> bool {
    object_of(drawing).is_some_and(|object| object.chart().is_some())
}

/// The chart that a drawing shows.
pub(crate) fn chart_of(drawing: &Drawing) -> Option<ChartSpace> {
    let markup = object_of(drawing)?.chart()?.markup()?;
    ChartSpace::read(markup, Defaults::Later).ok()
}

/// Its kind; `None` for one that is no chart or mixes several.
pub(crate) fn kind_of(drawing: &Drawing) -> Option<ChartKind> {
    let mut markup = object_of(drawing)?.chart()?.markup()?.as_ref().clone();
    ChartEditor::new(&mut markup, Place::Worksheet).ok()?.kind()
}
