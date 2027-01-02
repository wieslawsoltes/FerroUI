//! ferroui-controls-office
//!
//! The controls that the editors of Word, Excel and PowerPoint documents have in common. They know
//! the colors and the shapes of DrawingML, and nothing of a document:
//!
//! - [`TileGallery`]: many small pictures to choose one from, in groups with titles. It draws them
//!   itself, so hundreds of them cost one control.
//! - [`ColorPalette`] and [`ColorButton`]: the colors of a theme with their lighter and darker ones,
//!   the standard colors, the ones that were used last, and all others.
//! - [`FontBox`] and [`FontSizeBox`].
//! - [`ShapeGallery`]: the preset shapes.
//! - [`TableSizePicker`]: the rows and columns of a new table.
//! - [`TileView`]: one such picture by itself, for the galleries of a ribbon.
//! - [`equation_structures`], [`equation_symbols`] and [`known_equations`]: what the galleries for
//!   equations offer.
//! - [`chart_families`], [`extended_chart_families`], [`chart_elements`], [`chart_layouts`], [`chart_colors`] and
//!   [`chart_styles`]: what there is to choose for a chart, with [`chart_tile`] for its pictures.
//! - [`diagram_layouts`] and [`diagram_colors`]: what there is to choose for SmartArt, with
//!   [`diagram_tile`] for its pictures, and [`DiagramOutline`], the text pane.
//! - [`format`]: the pane that formats the selected shapes and the parts of charts.
//! - [`LANGUAGES`]: the languages that text can be in, for the spelling.
//! - [`OfficeIcon`]: the icons of commands. A ribbon takes them as text from [`icon_text`].
//! - [`PartsAutomationPeer`]: what screen readers find in a control that draws its parts itself.
//! - [`SceneTarget`]: what draws a scene of DrawingML into a control.
//! - [`RecoveryCopy`] and [`recovered_copies`]: copies of documents that are not saved, for when the
//!   program or the computer stops.
//!
//! The controls have no themes of their own. They take the text color from around them, and are
//! made of the standard controls, which have the look of the application.

extern crate self as ferroui_controls_office;

mod automation;
mod automation_text;
mod charts;
mod diagram_outline;
mod diagrams;
mod equations;
mod fonts;
pub mod format;
mod icons;
mod languages;
mod palette;
mod palette_color;
mod recorder;
mod recovery;
mod register_types;
mod rust_paths;
mod scene_target;
mod shapes;
mod sheet_icons;
mod svg;
mod table_size;
#[cfg(test)]
mod tests;
mod tiles;
mod word_icons;

pub use automation::{AutomationParts, PartAutomationPeer, PartChoice, PartState, PartsAutomationPeer};
pub use automation_text::AutomationText;
pub use charts::{
    chart_colors, chart_elements, chart_families, chart_labels, chart_layouts, chart_part_name, chart_styles,
    chart_tile, colors_tile, extended_chart_families, label_position_name, sample_chart, ChartChoice, ChartElement,
    ChartFamilyKinds,
};
pub use diagram_outline::{DiagramOutline, DiagramSource};
pub use diagrams::{change_node_text, diagram_colors, diagram_layouts, diagram_nodes, diagram_tile, sample_diagram};
pub use equations::{
    equation_structures, equation_symbols, known_equations, EquationContent, EquationGroup, EquationItem,
};
pub use fonts::{FontBox, FontSizeBox, FONT_SIZES};
pub use format::{GradientBar, StopChange};
pub use icons::{draw_icon, icon_names, icon_text, OfficeIcon};
pub use languages::{language_name, LANGUAGES};
pub use palette::{flyout_row, recent_colors, remember_color, ColorButton, ColorPalette};
pub use palette_color::{PaletteColor, STANDARD_COLORS, THEME_COLORS};
pub use recovery::{recovered_copies, RecoveredCopy, RecoveryCopy};
pub use register_types::{register_types, ASSEMBLY};
pub use scene_target::SceneTarget;
pub use shapes::{shape_icon, ShapeGallery};
pub use svg::svg_reader;
pub use table_size::TableSizePicker;
pub use tiles::{DrawTile, Tile, TileGallery, TileGroup, TileLabels, TileView};
