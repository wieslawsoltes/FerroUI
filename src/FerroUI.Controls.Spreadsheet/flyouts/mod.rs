//! What the buttons of a ribbon or a tool bar open: galleries that show in the cells what a choice
//! would do, palettes and menus.

mod cells;
pub(crate) mod diagrams;
mod drawings;
mod formulas;
mod gallery;
mod menus;
mod page;
mod sample;
mod slicers;
mod sparklines;
mod symbols;
#[cfg(test)]
mod tests;

pub use gallery::{FlyoutChoices, FlyoutRow};
pub use sample::workbook_tile;

use crate::colors::from_palette;
use crate::commands::EditorCommand;
use crate::editor::menus::Entry;
use crate::editor::SpreadsheetEditor;
use ferroui_base::media::Color;
use ferroui_base::{IntoRef, Ref};
use ferroui_controls::primitives::{FlyoutBase, PopupFlyoutBase};
use ferroui_controls::{Control, Flyout, MenuFlyout};
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::{SchemeColor, SchemeSlot};
use ferroui_openxml_charts::ChartFamily;
use std::rc::Rc;

macro_rules! flyouts {
    ($($(#[$meta:meta])* $name:ident, $label:literal, $icon:literal;)*) => {
        /// The flyouts of a [`SpreadsheetEditor`], for the buttons of an application.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum EditorFlyout {
            $($(#[$meta])* $name,)*
        }

        impl EditorFlyout {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            /// The name of the flyout, for the items of a ribbon.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name),)*
                }
            }

            /// What its button is called.
            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$name => $label,)*
                }
            }

            /// The icon for its button, one of [`icon_text`](ferroui_controls_office::icon_text).
            pub fn icon(self) -> &'static str {
                match self {
                    $(Self::$name => $icon,)*
                }
            }
        }
    };
}

flyouts! {
    // The clipboard
    PasteOptions, "Paste", "Paste";
    CopyOptions, "Copy", "Copy";
    // Characters and cells
    Underline, "Underline", "Underline";
    Borders, "Borders", "Borders";
    BorderColor, "Line Color", "ShapeOutline";
    FillColor, "Fill Color", "ShapeFill";
    FontColor, "Font Color", "FontColor";
    Orientation, "Orientation", "RotateText";
    MergeCells, "Merge & Center", "MergeCells";
    NumberFormats, "Number Format", "FormatCells";
    AccountingFormats, "Accounting Number Format", "FormatCurrency";
    // Styles
    ConditionalFormats, "Conditional Formatting", "ConditionalFormats";
    HighlightRules, "Highlight Cells Rules", "ConditionalFormats";
    TopBottomRules, "Top/Bottom Rules", "ConditionalFormats";
    IconSets, "Icon Sets", "ConditionalFormats";
    TableStyles, "Format as Table", "TableStyles";
    CellStyles, "Cell Styles", "CellStyles";
    // Rows, columns and worksheets
    InsertCells, "Insert", "InsertCells";
    DeleteCells, "Delete", "DeleteCells";
    FormatCells, "Format", "FormatCells";
    TabColor, "Tab Color", "ThemeColors";
    // Editing
    AutoSum, "AutoSum", "AutoSum";
    Fill, "Fill", "Fill";
    Clear, "Clear", "ClearFormatting";
    SortAndFilter, "Sort & Filter", "Filter";
    FindAndSelect, "Find & Select", "Find";
    // What can be inserted
    Shapes, "Shapes", "Shapes";
    FormControls, "Insert Controls", "FormControls";
    Symbols, "Symbol", "Symbol";
    Links, "Link", "InsertLink";
    InsertChart, "Charts", "Chart";
    InsertColumnChart, "Insert Column or Bar Chart", "ChartColumn";
    InsertLineChart, "Insert Line or Area Chart", "ChartLine";
    InsertPieChart, "Insert Pie or Doughnut Chart", "ChartPie";
    InsertScatterChart, "Insert Scatter or Bubble Chart", "ChartScatter";
    InsertHierarchyChart, "Insert Hierarchy Chart", "ChartTreemap";
    InsertStatisticalChart, "Insert Statistical Chart", "ChartHistogram";
    InsertOtherChart, "Insert Waterfall, Funnel, Stock, Surface or Radar Chart", "ChartWaterfall";
    // Pages
    Themes, "Themes", "Themes";
    ThemeColors, "Colors", "ThemeColors";
    ThemeFonts, "Fonts", "Font";
    Margins, "Margins", "Margins";
    PageOrientation, "Orientation", "PageOrientation";
    PaperSize, "Size", "PaperSize";
    PrintArea, "Print Area", "PrintArea";
    Breaks, "Breaks", "PageBreak";
    FitWidth, "Width", "ColumnWidth";
    FitHeight, "Height", "RowHeight";
    // Formulas
    RecentFunctions, "Recently Used", "InsertFunction";
    FinancialFunctions, "Financial", "FunctionFinancial";
    LogicalFunctions, "Logical", "FunctionLogical";
    TextFunctions, "Text", "FunctionText";
    DateFunctions, "Date & Time", "FunctionDate";
    LookupFunctions, "Lookup & Reference", "FunctionLookup";
    MathFunctions, "Math & Trig", "FunctionMath";
    MoreFunctions, "More Functions", "FunctionMore";
    DefineName, "Define Name", "DefineName";
    UseInFormula, "Use in Formula", "NameManager";
    RemoveArrows, "Remove Arrows", "RemoveArrows";
    ErrorChecking, "Error Checking", "ErrorCheck";
    CalculationOptions, "Calculation Options", "Calculate";
    // Data and the view
    DataValidation, "Data Validation", "DataValidation";
    WhatIf, "What-If Analysis", "WhatIf";
    GroupCells, "Group", "GroupCells";
    UngroupCells, "Ungroup", "UngroupCells";
    FreezePanes, "Freeze Panes", "FreezePanes";
    SwitchWindows, "Switch Windows", "SwitchWindows";
    Macros, "Macros", "Macros";
    // Charts
    ChartKinds, "Change Chart Type", "ChartType";
    ChartElements, "Add Chart Element", "ChartElements";
    ChartLayouts, "Quick Layout", "ChartLayout";
    ChartParts, "Current Selection", "SelectObjects";
    ChartColors, "Change Colors", "ChartColors";
    ChartStyles, "Chart Styles", "ChartStyles";
    // SmartArt
    InsertDiagram, "SmartArt", "SmartArt";
    DiagramLayouts, "Layouts", "SmartArt";
    DiagramStyles, "SmartArt Styles", "QuickStyles";
    DiagramColors, "Change Colors", "ChartColors";
    AddNode, "Add Shape", "Shapes";
    DiagramBranch, "Layout", "Layout";
    // Pivot tables
    PivotStyles, "PivotTable Styles", "TableStyles";
    PivotSubtotals, "Subtotals", "Subtotal";
    PivotGrandTotals, "Grand Totals", "AutoSum";
    PivotLayouts, "Report Layout", "Layout";
    PivotBlankRows, "Blank Rows", "InsertRowBelow";
    PivotSummaries, "Summarize Values By", "AutoSum";
    PivotShowAs, "Show Values As", "FormatPercentage";
    // Slicers
    SlicerStyles, "Slicer Styles", "QuickStyles";
    // Shapes and pictures
    ShapeStyles, "Shape Styles", "QuickStyles";
    ShapeFill, "Shape Fill", "ShapeFill";
    ShapeOutline, "Shape Outline", "ShapeOutline";
    ShapeEffects, "Shape Effects", "ShapeEffects";
    ChangeShape, "Change Shape", "EditShape";
    BringForward, "Bring Forward", "BringForward";
    SendBackward, "Send Backward", "SendBackward";
    AlignDrawings, "Align", "AlignLeft";
    GroupDrawings, "Group", "Group";
    RotateDrawings, "Rotate", "RotateRight";
    DrawingPlacement, "Properties", "Settings";
    PictureStyles, "Picture Styles", "QuickStyles";
    PictureCorrections, "Corrections", "Corrections";
    PictureColor, "Color", "PictureColor";
    PictureTransparency, "Transparency", "Transparency";
    // Sparklines
    SparklineStyles, "Style", "QuickStyles";
    SparklineColor, "Sparkline Color", "ShapeOutline";
    /// The kind of the small charts, and the points that are marked.
    SparklineMarkers, "Markers", "InsertSparklines";
    SparklineAxis, "Axis", "ChartElements";
}

impl EditorFlyout {
    /// The flyout with a name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|flyout| flyout.name() == name)
    }

    /// Whether the flyout has colors. The button for it can have the last one at hand.
    pub fn is_palette(self) -> bool {
        use EditorFlyout as F;
        matches!(self, F::FontColor | F::FillColor | F::ShapeFill | F::ShapeOutline)
    }

    /// The color at the start.
    fn first_color(self) -> PaletteColor {
        match self {
            EditorFlyout::FontColor => PaletteColor::Rgb(0xFF_0000),
            EditorFlyout::FillColor => PaletteColor::Rgb(0xFF_FF00),
            _ => PaletteColor::Theme(SchemeColor::Slot(SchemeSlot::Accent1), 0),
        }
    }
}

impl SpreadsheetEditor {
    /// The gallery of a flyout that has one.
    fn gallery(&self, flyout: EditorFlyout) -> Option<gallery::Gallery> {
        use ChartFamily as K;
        use EditorFlyout as F;
        match flyout {
            F::NumberFormats => cells::number_gallery(self),
            F::CellStyles => cells::style_gallery(self),
            F::TableStyles => cells::table_gallery(self),
            F::PivotStyles => cells::pivot_gallery(self),
            F::ConditionalFormats => cells::rule_gallery(self),
            F::IconSets => cells::icon_gallery(self),
            F::Symbols => symbols::gallery(self),
            F::InsertChart => drawings::insert_gallery(self, &[]),
            F::InsertColumnChart => drawings::insert_gallery(self, &[K::Column, K::Bar]),
            F::InsertLineChart => drawings::insert_gallery(self, &[K::Line, K::Area]),
            F::InsertPieChart => drawings::insert_gallery(self, &[K::Pie]),
            F::InsertScatterChart => drawings::insert_gallery(self, &[K::Scatter]),
            F::InsertHierarchyChart => drawings::insert_gallery(self, &[K::Hierarchy]),
            F::InsertStatisticalChart => drawings::insert_gallery(self, &[K::Statistical]),
            F::InsertOtherChart => drawings::insert_gallery(self, &[K::Waterfall, K::Funnel, K::Stock, K::Surface, K::Radar]),
            F::Themes => page::theme_gallery(self),
            F::ThemeColors => page::color_gallery(self),
            F::ThemeFonts => page::font_gallery(self),
            F::Margins => page::margin_gallery(self),
            F::ChartKinds => drawings::kind_gallery(self),
            F::ChartLayouts => drawings::layout_gallery(self),
            F::ChartColors => drawings::chart_color_gallery(self),
            F::ChartStyles => drawings::chart_style_gallery(self),
            F::InsertDiagram => diagrams::insert_gallery(self),
            F::DiagramLayouts => diagrams::layout_gallery(self),
            F::DiagramStyles => diagrams::style_gallery(self),
            F::DiagramColors => diagrams::color_gallery(self),
            F::ShapeStyles => drawings::style_gallery(self),
            F::ShapeEffects => drawings::effect_gallery(self),
            F::PictureStyles => drawings::picture_style_gallery(self),
            F::PictureCorrections => drawings::correction_gallery(self),
            F::PictureColor => drawings::recolor_gallery(self),
            F::PictureTransparency => drawings::transparency_gallery(self),
            F::SlicerStyles => slicers::style_gallery(self),
            F::SparklineStyles => sparklines::style_gallery(self),
            _ => None,
        }
    }

    /// What the gallery of a flyout offers for what is selected now; `None` for a flyout without a
    /// gallery, and when there is nothing to choose.
    pub fn flyout_choices(&self, flyout: EditorFlyout) -> Option<FlyoutChoices> {
        self.gallery(flyout).map(|gallery| FlyoutChoices::new(gallery, self))
    }

    /// The commands that a flyout offers beside its choices.
    pub fn flyout_commands(&self, flyout: EditorFlyout) -> Vec<EditorCommand> {
        fn collect(entries: &[Entry], found: &mut Vec<EditorCommand>) {
            for entry in entries {
                match entry {
                    Entry::Command(command) => found.push(*command),
                    Entry::Menu(_, entries) => collect(entries, found),
                    Entry::Heading(_) | Entry::Other(..) | Entry::Line => {}
                }
            }
        }
        let mut found = self.gallery(flyout).map(|gallery| gallery.commands()).unwrap_or_default();
        collect(&self.flyout_menu(flyout).unwrap_or_default(), &mut found);
        found
    }

    /// What a flyout has in it, made for what is selected now; `None` for a menu, and when there is
    /// nothing to choose. `done` is called after a choice, to close what it is in.
    pub fn flyout_content(&self, flyout: EditorFlyout, done: Rc<dyn Fn()>) -> Option<Ref<Control>> {
        use EditorFlyout as F;
        match flyout {
            F::FontColor => cells::font_palette(self, &done),
            F::FillColor => cells::fill_palette(self, &done),
            F::TabColor => cells::tab_palette(self, &done),
            F::BorderColor => cells::line_palette(self, &done),
            F::SparklineColor => sparklines::color_palette(self, &done),
            F::ShapeFill => drawings::fill_palette(self, &done),
            F::ShapeOutline => drawings::outline_flyout(self, &done),
            F::Shapes => drawings::shape_picker(self, false, &done),
            F::ChangeShape => drawings::shape_picker(self, true, &done),
            _ => Some(self.gallery(flyout)?.control(self, &done)),
        }
    }

    /// A flyout for a button of the application. What is in it is made each time it opens.
    pub fn flyout(&self, kind: EditorFlyout) -> Ref<FlyoutBase> {
        let weak = self.to_ref().downgrade();
        if self.flyout_menu(kind).is_some() {
            let flyout = MenuFlyout::new();
            let own = flyout.downgrade();
            flyout
                .opening(move |_| {
                    let (Some(this), Some(flyout)) = (weak.upgrade(), own.upgrade()) else { return };
                    flyout.items().clear();
                    for item in this.items(this.flyout_menu(kind).unwrap_or_default()) {
                        flyout.items().add(Some(item));
                    }
                })
                .detach();
            return flyout.upcast();
        }
        let flyout = Flyout::new();
        let (own, editor) = (flyout.downgrade(), weak.clone());
        flyout
            .opening(move |_| {
                let (Some(this), Some(flyout)) = (editor.upgrade(), own.upgrade()) else { return };
                let close = own.clone();
                let done: Rc<dyn Fn()> = Rc::new(move || {
                    if let Some(flyout) = close.upgrade() {
                        flyout.hide();
                    }
                });
                let content = this.flyout_content(kind, done);
                flyout.set_content(content.map(|content| Rc::new(content) as _));
            })
            .detach();
        let own = flyout.downgrade();
        flyout
            .closed(move || {
                if let Some(editor) = weak.upgrade() {
                    editor.preview_with(None);
                }
                if let Some(flyout) = own.upgrade() {
                    flyout.set_content(None);
                }
            })
            .detach();
        flyout.upcast()
    }

    /// Opens a flyout at the pointer.
    pub(crate) fn show_flyout(&self, kind: EditorFlyout) {
        if let Some(flyout) = self.flyout(kind).cast::<PopupFlyoutBase>() {
            flyout.show_at_with(&self.grid().clone().into_ref(), true);
        }
    }

    /// The color that was chosen last in the palette of a flyout.
    pub fn last_color(&self, flyout: EditorFlyout) -> PaletteColor {
        let known = self.last_colors().borrow().iter().find(|(kind, _)| *kind == flyout).map(|(_, color)| *color);
        known.unwrap_or_else(|| flyout.first_color())
    }

    /// [`last_color`](Self::last_color) as the theme of the workbook has it, for the line under the
    /// icon of a button; `None` for no color.
    pub fn last_color_shown(&self, flyout: EditorFlyout) -> Option<Color> {
        let color = from_palette(self.last_color(flyout))?;
        let shown = self.session()?.read_workbook(|workbook| workbook.palette.resolve(color));
        Some(shown.map_or(Color::from_rgb(0, 0, 0), |color| Color::from_uint32(0xFF00_0000 | color)))
    }

    /// Does what the last choice in the palette of a flyout did, for the button beside it.
    pub fn apply_last_color(&self, flyout: EditorFlyout) -> bool {
        use EditorFlyout as F;
        let color = self.last_color(flyout);
        let is_done = match flyout {
            F::FontColor => self.set_font_color(from_palette(color).unwrap_or(ferroui_spreadsheet_core::Color::Automatic)),
            F::FillColor => self.set_fill_color(from_palette(color)),
            F::ShapeFill | F::ShapeOutline => drawings::apply_color(self, flyout, color),
            _ => return false,
        };
        self.focus_cells();
        is_done
    }

    /// Takes away what was done to the selected pictures.
    pub fn reset_pictures(&self) -> bool {
        drawings::reset_pictures(self)
    }

    fn remember_choice(&self, flyout: EditorFlyout, color: PaletteColor) {
        {
            let mut colors = self.last_colors().borrow_mut();
            colors.retain(|(kind, _)| *kind != flyout);
            colors.push((flyout, color));
        }
        self.post_status();
    }
}
