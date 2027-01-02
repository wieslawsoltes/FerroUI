//! The charts among the drawings of a worksheet.

use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{ChartKind, ChartSpace, Defaults, Place};
use ferroui_spreadsheet_core::drawing::{Drawing, DrawingContent};
use ferroui_spreadsheet_core::Worksheet;
use ferroui_spreadsheet_xlsx::DrawingObject;
use std::sync::Arc;

/// A name that no drawing of the worksheet has, such as `Chart 2`.
pub(crate) fn free_drawing_name(sheet: &Worksheet, stem: &str) -> Arc<str> {
    let is_free = |name: &str| sheet.drawings.iter().all(|drawing| &*drawing.name != name);
    (1..).map(|number| format!("{stem} {number}")).find(|name| is_free(name)).unwrap_or_default().into()
}

/// The object of a file that a drawing shows, where it is not a picture.
pub(crate) fn object_of(drawing: &Drawing) -> Option<&DrawingObject> {
    match &drawing.content {
        DrawingContent::Other(payload) => payload.as_any().downcast_ref(),
        DrawingContent::Picture(_) | DrawingContent::Slicer(_) | DrawingContent::Control(_) => None,
    }
}

pub(crate) fn is_chart(drawing: &Drawing) -> bool {
    object_of(drawing).is_some_and(|object| object.chart().is_some())
}

/// Whether it is a SmartArt graphic.
pub(crate) fn is_diagram(drawing: &Drawing) -> bool {
    object_of(drawing).is_some_and(DrawingObject::has_diagram)
}

pub(crate) fn is_slicer(drawing: &Drawing) -> bool {
    matches!(drawing.content, DrawingContent::Slicer(_))
}

/// Whether it is a form control.
pub(crate) fn is_control(drawing: &Drawing) -> bool {
    matches!(drawing.content, DrawingContent::Control(_))
}

pub(crate) fn is_picture(drawing: &Drawing) -> bool {
    match &drawing.content {
        DrawingContent::Picture(_) => true,
        DrawingContent::Other(_) => object_of(drawing).is_some_and(|object| object.content().local == "pic"),
        DrawingContent::Slicer(_) | DrawingContent::Control(_) => false,
    }
}

/// The chart that a drawing shows.
pub(crate) fn chart_of(drawing: &Drawing) -> Option<ChartSpace> {
    let markup = object_of(drawing)?.chart()?.markup()?;
    ChartSpace::read(markup, Defaults::Later).ok()
}

/// The object with another state of its chart; `None` for one that is no chart.
pub(crate) fn with_chart_changed(object: &DrawingObject, change: impl FnOnce(&mut ChartEditor<'_>)) -> Option<DrawingObject> {
    let mut space = object.chart()?.markup()?.as_ref().clone();
    change(&mut ChartEditor::new(&mut space, Place::Worksheet).ok()?);
    Some(object.with_chart(space))
}

/// Its kind; `None` for one that is no chart or mixes several.
pub(crate) fn kind_of(drawing: &Drawing) -> Option<ChartKind> {
    let mut markup = object_of(drawing)?.chart()?.markup()?.as_ref().clone();
    ChartEditor::new(&mut markup, Place::Worksheet).ok()?.kind()
}
