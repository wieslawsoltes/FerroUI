//! The rows of panes and dialogs for a presentation, and what those for shapes and charts need of it.

use crate::session::PresentationSession;
use ferroui_base::media::Color;
pub(crate) use ferroui_controls_office::format::{button, label, Number};
use ferroui_controls_office::format::{FormatChart, FormatLook, FormatSession};
use ferroui_controls_office::ColorPalette;
use ferroui_drawingml::color::{DrawingColor, Rgba};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::{Appearance, ShapeProperties};
use ferroui_drawingml::three_d::{Scene3D, Shape3D};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{ChartKind, ChartSpace, Part};
use ferroui_presentation::edit::Editor;
use ferroui_presentation::render::LaidShape;
use std::rc::Rc;
use std::sync::Arc;

/// A column of rows, which read their values from the editor and change them there.
pub(crate) type Form = ferroui_controls_office::format::Form<PresentationSession>;

/// The first of the selected shapes, whose values are shown.
pub(super) fn first(editor: &Editor) -> Option<Rc<LaidShape>> {
    let laid = editor.laid();
    editor.selection().shapes.first().and_then(|id| laid.shape(*id)).cloned()
}

impl FormatSession for PresentationSession {
    type Editor = Editor;
    const HAS_EYEDROPPER: bool = true;

    fn read<T>(&self, read: impl FnOnce(&Editor) -> T) -> T {
        Self::read(self, read)
    }

    fn edit<T>(&self, edit: impl FnOnce(&mut Editor) -> T) -> T {
        Self::edit(self, edit)
    }

    fn preview(&self, edit: Option<&dyn Fn(&mut Editor)>) {
        Self::preview(self, edit);
    }

    fn pick_color(&self, taken: Rc<dyn Fn(Option<Color>)>) {
        Self::pick_color(self, taken);
    }

    fn set_scheme(editor: &Editor, palette: &ColorPalette) {
        let context = editor.laid().context.clone();
        palette.set_scheme(&context.theme.colors, &context.colors);
    }

    fn resolve(editor: &Editor, color: &DrawingColor, style: Option<Rgba>) -> Color {
        let context = editor.document().context(&editor.sheet());
        color.resolve(&context.theme_context().colors(style)).to_color()
    }
}

impl FormatLook for PresentationSession {
    fn look(editor: &Editor) -> Option<Rc<Appearance>> {
        editor.look()
    }

    /// A table and a connector have no outline that can be filled.
    fn has_area(editor: &Editor) -> bool {
        if editor.is_chart_line() {
            return false;
        }
        first(editor).is_some_and(|laid| {
            let content = &laid.shape.content;
            laid.table.is_none() && *content != ferroui_presentation::model::ShapeContent::Connector
        })
    }

    fn has_line(editor: &Editor) -> bool {
        first(editor).is_some_and(|laid| laid.table.is_none())
    }

    /// A chart has a depth of its own.
    fn can_be_solid(editor: &Editor) -> bool {
        Self::has_area(editor) && editor.laid_chart().is_none()
    }

    fn set_fill(editor: &mut Editor, fill: &Fill) {
        editor.set_fill(fill);
    }

    fn has_automatic_look(editor: &Editor) -> bool {
        editor.chart_part_properties().is_some()
    }

    fn clear_fill(editor: &mut Editor) {
        editor.clear_chart_fill();
    }

    fn clear_line(editor: &mut Editor) {
        editor.clear_chart_line();
    }

    fn change_line(editor: &mut Editor, change: &dyn Fn(&mut Line)) {
        editor.change_line(change);
    }

    fn change_effects(editor: &mut Editor, change: &dyn Fn(&mut Effects)) {
        editor.change_effects(change);
    }

    fn change_solid(editor: &mut Editor, change: &dyn Fn(&mut Shape3D)) {
        editor.change_shapes("3-D Format", |shape, laid| {
            let mut solid = laid.appearance.shape.as_deref().cloned().unwrap_or_default();
            change(&mut solid);
            let properties: &mut ShapeProperties = shape.properties_mut();
            properties.shape = Some(Arc::new(solid));
            if properties.scene.is_none() {
                properties.scene = laid.appearance.scene.clone().or_else(|| Some(Arc::new(Scene3D::default())));
            }
        });
    }

    fn change_scene(editor: &mut Editor, change: &dyn Fn(&mut Scene3D)) {
        editor.change_shapes("3-D Rotation", |shape, laid| {
            let mut scene = laid.appearance.scene.as_deref().cloned().unwrap_or_default();
            change(&mut scene);
            shape.properties_mut().scene = Some(Arc::new(scene));
        });
    }
}

impl FormatChart for PresentationSession {
    fn read_chart<T>(editor: &Editor, read: impl FnOnce(&ChartSpace) -> T) -> Option<T> {
        editor.laid_chart().map(|chart| read(&chart.space))
    }

    fn chart_part(editor: &Editor) -> Option<Part> {
        editor.chart_part()
    }

    fn change_chart(
        editor: &mut Editor,
        name: &'static str,
        change: impl FnOnce(&mut ChartEditor<'_>) -> bool,
    ) -> bool {
        editor.change_selected_chart(name, change)
    }

    fn series_kind(editor: &Editor) -> Option<(usize, ChartKind, bool)> {
        editor.chart_series_kind()
    }

    fn set_series_kind(editor: &mut Editor, index: usize, kind: ChartKind, is_secondary: bool) -> bool {
        editor.set_chart_series_kind(index, kind, is_secondary)
    }
}
