//! The pane that formats what is selected, as the editors of Word, Excel and PowerPoint documents
//! have it: rows that show a value of the document and change it, and sections of them for the look
//! of shapes and for the parts of charts.
//!
//! An editor says with [`FormatSession`] how its document is read and changed, with [`FormatLook`]
//! what the selected shapes look like, and with [`FormatChart`] which chart is selected. It makes a
//! [`Form`], adds the sections that it has something for, such as [`add_line`] and [`add_chart`], and
//! calls [`Form::update`] after each change of the document.

mod chart;
mod chart_form;
mod fill;
mod form;
mod gradient_bar;
mod look;

pub use chart::add_chart;
pub use fill::{
    add_fill, add_solid, opacity, palette_color, recolored, with_opacity, AutomaticFill, FillPlace, SeenFill, ACCENT,
};
pub use form::{button, label, Form, Number};
pub use gradient_bar::{GradientBar, StopChange};
pub use look::{add_bevel, add_glow, add_line, add_rotation, add_shadow, add_shape_fill, choose};

use crate::ColorPalette;
use ferroui_base::media::immutable::ImmutableSolidColorBrush;
use ferroui_base::media::{Color, IBrush};
use ferroui_drawingml::color::{DrawingColor, Rgba};
use ferroui_drawingml::effect::Effects;
use ferroui_drawingml::fill::Fill;
use ferroui_drawingml::line::Line;
use ferroui_drawingml::properties::Appearance;
use ferroui_drawingml::three_d::{Scene3D, Shape3D};
use ferroui_openxml_charts::edit::ChartEditor;
use ferroui_openxml_charts::{ChartKind, ChartSpace, Part};
use std::rc::Rc;

/// What a preview does to an editor.
pub type Change<'a, E> = &'a dyn Fn(&mut E);

/// An open document for a [`Form`].
///
/// What is about the selection are functions of the session that get the editor, because the editor
/// is mostly a type of another crate.
pub trait FormatSession: 'static {
    /// What the rows read and change.
    type Editor: 'static;

    /// Whether the user can take a color from the document; see [`FormatSession::pick_color`].
    const HAS_EYEDROPPER: bool = false;

    fn read<T>(&self, read: impl FnOnce(&Self::Editor) -> T) -> T;

    /// Changes something as one step that can be undone.
    fn edit<T>(&self, edit: impl FnOnce(&mut Self::Editor) -> T) -> T;

    /// Shows what a change would do, until the next one or `None`.
    fn preview(&self, edit: Option<Change<'_, Self::Editor>>);

    /// Lets the user take a color from the document, and gives it to `taken`, or `None` when the
    /// user does not want one any more.
    fn pick_color(&self, taken: Rc<dyn Fn(Option<Color>)>) {
        taken(None);
    }

    /// Gives a palette the theme colors of what is selected.
    fn set_scheme(editor: &Self::Editor, palette: &ColorPalette);

    /// What a color is in the document, with the color that a style puts in place of its own.
    fn resolve(editor: &Self::Editor, color: &DrawingColor, style: Option<Rgba>) -> Color;
}

/// The look of the selected shapes, or of the selected part of a chart.
pub trait FormatLook: FormatSession {
    /// The look of what was selected first.
    fn look(editor: &Self::Editor) -> Option<Rc<Appearance>>;

    /// Whether there is an area that can be filled.
    fn has_area(editor: &Self::Editor) -> bool;

    /// Whether there is a line, and whether there are effects.
    fn has_line(editor: &Self::Editor) -> bool;

    /// Whether it can have depth.
    fn can_be_solid(editor: &Self::Editor) -> bool;

    fn set_fill(editor: &mut Self::Editor, fill: &Fill);

    /// Whether it has a look when it says none itself, as the parts of a chart have.
    fn has_automatic_look(_editor: &Self::Editor) -> bool {
        false
    }

    /// Takes the fill away that it says itself.
    fn clear_fill(_editor: &mut Self::Editor) {}

    /// Takes the line away that it says itself.
    fn clear_line(_editor: &mut Self::Editor) {}

    /// Changes the lines, each from the one that is seen.
    fn change_line(editor: &mut Self::Editor, change: &dyn Fn(&mut Line));

    fn change_effects(editor: &mut Self::Editor, change: &dyn Fn(&mut Effects));

    /// Changes the depth and the edges. What had no scene gets the usual one, because without a
    /// light there is nothing to see of a bevel.
    fn change_solid(editor: &mut Self::Editor, change: &dyn Fn(&mut Shape3D));

    /// Changes from where a shape is seen, and its light.
    fn change_scene(editor: &mut Self::Editor, change: &dyn Fn(&mut Scene3D));
}

/// The selected chart.
pub trait FormatChart: FormatSession {
    /// Reads the selected chart; `None` when none is selected.
    fn read_chart<T>(editor: &Self::Editor, read: impl FnOnce(&ChartSpace) -> T) -> Option<T>;

    /// The selected part; `None` while the chart is selected as a whole.
    fn chart_part(editor: &Self::Editor) -> Option<Part>;

    /// Changes the selected chart. The name is that of the step that can be undone.
    fn change_chart(
        editor: &mut Self::Editor,
        name: &'static str,
        change: impl FnOnce(&mut ChartEditor<'_>) -> bool,
    ) -> bool;

    /// The number of the series that is selected, or that the selected part belongs to, what kind it
    /// has, and whether it is on the second axes.
    fn series_kind(editor: &Self::Editor) -> Option<(usize, ChartKind, bool)>;

    fn set_series_kind(editor: &mut Self::Editor, index: usize, kind: ChartKind, is_secondary: bool) -> bool;
}

fn solid(color: Color) -> Rc<dyn IBrush> {
    Rc::new(ImmutableSolidColorBrush::new(color))
}

/// `LightDownwardDiagonal` as “Light downward diagonal”.
fn words(name: &str) -> String {
    let mut words = String::new();
    for (index, letter) in name.chars().enumerate() {
        if index > 0
            && (letter.is_uppercase() || letter.is_ascii_digit())
            && !words.ends_with(|c: char| c.is_ascii_digit())
        {
            words.push(' ');
        }
        if index > 0 {
            words.extend(letter.to_lowercase())
        } else {
            words.push(letter)
        }
    }
    words
}
