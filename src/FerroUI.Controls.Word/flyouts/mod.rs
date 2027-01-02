//! What the buttons of a ribbon or a tool bar open: galleries that show on the pages what a
//! choice would do, palettes and menus.

pub(crate) mod charts;
pub(crate) mod diagrams;
mod draw;
mod gallery;
mod mailings;
mod menus;
mod objects;
mod page;
mod sample;
mod tables;
mod text;

pub use gallery::{FlyoutChoices, FlyoutRow};
pub use sample::document_tile;
pub(crate) use sample::{Frame, Samples};

use crate::word_editor::WordEditor;
use ferroui_base::media::Color;
use ferroui_base::Ref;
use ferroui_controls::primitives::FlyoutBase;
use ferroui_controls::{Control, Flyout, MenuFlyout};
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::{SchemeColor, SchemeSlot};
use std::rc::Rc;

macro_rules! flyouts {
    ($($(#[$meta:meta])* $name:ident, $label:literal, $icon:literal;)*) => {
        /// The flyouts of a [`WordEditor`], for the buttons of an application.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum WordFlyout {
            $($(#[$meta])* $name,)*
        }

        impl WordFlyout {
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
    // The clipboard and finding
    PasteOptions, "Paste", "Paste";
    Find, "Find", "Find";
    Select, "Select", "SelectObjects";
    // Texts
    Styles, "Styles", "Styles";
    FontColor, "Font Color", "FontColor";
    Highlight, "Text Highlight Color", "Highlight";
    TextEffects, "Text Effects and Typography", "TextEffects";
    UnderlineStyles, "Underline", "Underline";
    ChangeCase, "Change Case", "ChangeCase";
    Bullets, "Bullets", "Bullets";
    Numbering, "Numbering", "Numbering";
    Multilevel, "Multilevel List", "MultilevelList";
    AsianLayout, "Asian Layout", "AsianLayout";
    LineSpacing, "Line and Paragraph Spacing", "LineSpacing";
    Shading, "Shading", "ShapeFill";
    Borders, "Borders", "Borders";
    // What can be inserted
    CoverPage, "Cover Page", "CoverPage";
    Table, "Table", "Table";
    Shapes, "Shapes", "Shapes";
    Chart, "Chart", "Chart";
    Diagram, "SmartArt", "SmartArt";
    TextBox, "Text Box", "TextBox";
    WordArt, "WordArt", "WordArt";
    DropCap, "Drop Cap", "DropCap";
    Object, "Object", "InsertObject";
    Symbols, "Symbol", "Symbol";
    Equation, "Equation", "Equation";
    Header, "Header", "Header";
    Footer, "Footer", "Footer";
    PageNumber, "Page Number", "PageNumber";
    QuickParts, "Quick Parts", "QuickParts";
    ContentControls, "Content Controls", "RichTextControl";
    Links, "Links", "InsertLink";
    // Drawing
    Pen, "Pen", "Pen";
    Highlighter, "Highlighter", "Highlight";
    InkEraser, "Eraser", "Eraser";
    // The look of the document
    Themes, "Themes", "Themes";
    ThemeColors, "Colors", "ThemeColors";
    ThemeFonts, "Fonts", "Font";
    StyleSets, "Document Formatting", "Styles";
    ParagraphSpacing, "Paragraph Spacing", "LineSpacing";
    Watermark, "Watermark", "Watermark";
    PageColor, "Page Color", "PageColor";
    // Pages
    Margins, "Margins", "PageMargins";
    Orientation, "Orientation", "PageOrientation";
    PageSize, "Size", "PageSize";
    Columns, "Columns", "TextColumns";
    Breaks, "Breaks", "PageBreak";
    LineNumbers, "Line Numbers", "LineNumbers";
    Hyphenation, "Hyphenation", "Hyphenation";
    TextDirection, "Text Direction", "TextDirection";
    // References
    Contents, "Table of Contents", "Contents";
    Notes, "Next Footnote", "Footnote";
    Citation, "Insert Citation", "Citation";
    CitationStyle, "Style", "CitationStyle";
    Bibliography, "Bibliography", "Bibliography";
    // Mailings
    StartMerge, "Start Mail Merge", "StartMerge";
    Recipients, "Select Recipients", "Recipients";
    MergeFields, "Insert Merge Field", "MergeField";
    MergeRules, "Rules", "MergeRules";
    FinishMerge, "Finish & Merge", "FinishMerge";
    // Objects
    Position, "Position", "ObjectPosition";
    WrapText, "Wrap Text", "WrapText";
    BringForward, "Bring Forward", "BringForward";
    SendBackward, "Send Backward", "SendBackward";
    AlignObjects, "Align", "AlignLeft";
    GroupObjects, "Group", "Group";
    RotateObjects, "Rotate", "RotateRight";
    ShapeStyles, "Shape Styles", "QuickStyles";
    ShapeFill, "Shape Fill", "ShapeFill";
    ShapeOutline, "Shape Outline", "ShapeOutline";
    ShapeEffects, "Shape Effects", "ShapeEffects";
    ChangeShape, "Change Shape", "EditShape";
    PictureStyles, "Picture Styles", "QuickStyles";
    PictureCorrections, "Corrections", "Corrections";
    PictureColor, "Color", "PictureColor";
    PictureTransparency, "Transparency", "Transparency";
    PictureBorder, "Picture Border", "PictureBorder";
    PictureEffects, "Picture Effects", "ShapeEffects";
    // Charts
    ChartElements, "Add Chart Element", "ChartElements";
    ChartLayouts, "Quick Layout", "ChartLayout";
    ChartStyles, "Chart Styles", "ChartStyles";
    ChartColors, "Change Colors", "ChartColors";
    ChartKinds, "Change Chart Type", "ChartType";
    ChartParts, "Chart Elements", "SelectObjects";
    // SmartArt
    AddNode, "Add Shape", "Shapes";
    DiagramBranch, "Layout", "ChartLayout";
    DiagramLayouts, "Layouts", "SmartArt";
    DiagramColors, "Change Colors", "ThemeColors";
    DiagramStyles, "SmartArt Styles", "QuickStyles";
    // Tables
    TableStyles, "Table Styles", "TableStyles";
    CellShading, "Shading", "ShapeFill";
    SelectCells, "Select", "SelectTable";
    DeleteCells, "Delete", "DeleteTable";
    FitTable, "AutoFit", "FitTable";
    // Review and view
    DeleteComments, "Delete", "DeleteComment";
    Accept, "Accept", "AcceptChange";
    Reject, "Reject", "RejectChange";
    Compare, "Compare", "Compare";
    PageFlow, "Page Arrangement", "MultiplePages";
    OutlineLevel, "Outline Level", "Styles";
    ShownLevels, "Show Level", "MultilevelList";
    // Equations
    EquationStructures, "Structures", "Equation";
    EquationSymbols, "Symbols", "Symbol";
}

impl WordFlyout {
    /// The flyout with a name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL
            .iter()
            .copied()
            .find(|flyout| flyout.name() == name)
    }

    /// Whether the flyout has colors. The button for it can have the last one at hand.
    pub fn is_palette(self) -> bool {
        use WordFlyout as F;
        matches!(
            self,
            F::FontColor
                | F::Highlight
                | F::Shading
                | F::CellShading
                | F::ShapeFill
                | F::ShapeOutline
                | F::PictureBorder
        )
    }

    /// The color at the start.
    fn first_color(self) -> PaletteColor {
        match self {
            Self::FontColor => PaletteColor::Rgb(0xFF_0000),
            Self::Highlight => PaletteColor::Rgb(0xFF_FF00),
            _ => PaletteColor::Theme(SchemeColor::Slot(SchemeSlot::Accent1), 0),
        }
    }
}

impl WordEditor {
    /// The gallery of a flyout that has one.
    fn gallery(&self, flyout: WordFlyout) -> Option<gallery::Gallery> {
        use WordFlyout as F;
        let session = self.session()?;
        match flyout {
            F::Styles => Some(text::style_gallery(&session)),
            F::Highlight => Some(text::highlight_gallery(self, &session)),
            F::TextEffects => Some(text::effect_gallery(&session)),
            F::UnderlineStyles => Some(text::underline_gallery(&session)),
            F::Bullets => Some(text::bullet_gallery(self, &session)),
            F::Numbering => Some(text::number_gallery(&session)),
            F::Multilevel => Some(text::outline_gallery(&session)),
            F::Symbols => Some(text::symbol_gallery(self)),
            F::WordArt => Some(text::word_art_gallery(&session)),
            F::TextBox => Some(page::text_box_gallery(&session)),
            F::CoverPage => Some(page::cover_gallery(&session)),
            F::Header => Some(page::edge_gallery(&session, false)),
            F::Footer => Some(page::edge_gallery(&session, true)),
            F::Themes => Some(page::theme_gallery(&session)),
            F::ThemeColors => Some(page::theme_color_gallery(&session)),
            F::ThemeFonts => Some(page::theme_font_gallery(&session)),
            F::StyleSets => Some(page::style_set_gallery(&session)),
            F::Watermark => Some(page::watermark_gallery(&session)),
            F::Margins => Some(page::margin_gallery(&session)),
            F::Columns => Some(page::column_gallery(&session)),
            F::Contents => Some(page::contents_gallery(&session)),
            F::Bibliography => Some(page::bibliography_gallery(&session)),
            F::Position => objects::position_gallery(&session),
            F::ShapeStyles => objects::style_gallery(&session),
            F::ShapeEffects | F::PictureEffects => objects::effect_gallery(&session),
            F::PictureStyles => objects::picture_style_gallery(&session),
            F::PictureCorrections => objects::correction_gallery(&session),
            F::PictureColor => objects::recolor_gallery(&session),
            F::PictureTransparency => objects::transparency_gallery(&session),
            F::TableStyles => tables::style_gallery(&session),
            F::Chart => Some(charts::insert_gallery(&session)),
            F::ChartKinds => charts::kind_gallery(&session),
            F::ChartLayouts => charts::layout_gallery(&session),
            F::ChartStyles => charts::style_gallery(&session),
            F::ChartColors => charts::color_gallery(&session),
            F::Diagram => Some(diagrams::insert_gallery(&session)),
            F::DiagramLayouts => diagrams::layout_gallery(&session),
            F::DiagramStyles => diagrams::style_gallery(&session),
            F::DiagramColors => diagrams::color_gallery(&session),
            _ => None,
        }
    }

    /// What the gallery of a flyout offers for what is selected now; `None` for a flyout without
    /// a gallery, and when there is nothing to choose.
    pub fn flyout_choices(&self, flyout: WordFlyout) -> Option<FlyoutChoices> {
        self.gallery(flyout)
            .map(|gallery| FlyoutChoices::new(gallery, self))
    }

    /// What a flyout has in it, made for what is selected now; `None` for a menu, and when there
    /// is nothing to choose. `done` is called after a choice, to close what it is in.
    pub fn flyout_content(&self, flyout: WordFlyout, done: Rc<dyn Fn()>) -> Option<Ref<Control>> {
        use WordFlyout as F;
        let session = self.session()?;
        match flyout {
            F::FontColor => Some(text::color_palette(self, &session, &done)),
            F::Shading | F::CellShading => {
                Some(tables::shading_palette(self, &session, flyout, &done))
            }
            F::PageColor => Some(page::color_palette(self, &session, &done)),
            F::ShapeFill => objects::fill_palette(self, &session, &done),
            F::ShapeOutline | F::PictureBorder => {
                objects::outline_flyout(self, &session, flyout, &done)
            }
            F::Shapes => Some(objects::shape_picker(self, false, &done)),
            F::ChangeShape => Some(objects::shape_picker(self, true, &done)),
            F::Table => Some(tables::picker(self, &done)),
            F::Pen => Some(draw::pen_flyout(self, &session, false, &done)),
            F::Highlighter => Some(draw::pen_flyout(self, &session, true, &done)),
            F::Equation => Some(text::equation_gallery(self, &session, &done)),
            F::EquationStructures | F::EquationSymbols => {
                Some(text::equation_tiles(self, &session, flyout, &done))
            }
            _ => Some(self.gallery(flyout)?.control(self, &done)),
        }
    }

    /// A flyout for a button of the application. What is in it is made each time it opens.
    pub fn flyout(&self, kind: WordFlyout) -> Ref<FlyoutBase> {
        let weak = self.to_ref().downgrade();
        if kind.is_menu() {
            let flyout = MenuFlyout::new();
            let own = flyout.downgrade();
            flyout
                .opening(move |_| {
                    let (Some(this), Some(flyout)) = (weak.upgrade(), own.upgrade()) else {
                        return;
                    };
                    flyout.items().clear();
                    let Some(format) = this.canvas().format() else {
                        return;
                    };
                    for item in this.items(this.flyout_menu(kind).unwrap_or_default(), &format) {
                        flyout.items().add(Some(Control::boxed(&item)));
                    }
                })
                .detach();
            return flyout.upcast();
        }
        let flyout = Flyout::new();
        let (own, editor) = (flyout.downgrade(), weak.clone());
        flyout
            .opening(move |_| {
                let (Some(this), Some(flyout)) = (editor.upgrade(), own.upgrade()) else {
                    return;
                };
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
                if let Some(session) = weak.upgrade().and_then(|this| this.session()) {
                    session.preview(None);
                }
                if let Some(flyout) = own.upgrade() {
                    flyout.set_content(None);
                }
            })
            .detach();
        flyout.upcast()
    }

    /// The color that was chosen last in the palette of a flyout.
    pub fn last_color(&self, flyout: WordFlyout) -> PaletteColor {
        let colors = self.last_colors().borrow();
        let known = colors.iter().find(|(kind, _)| *kind == flyout);
        known.map_or_else(|| flyout.first_color(), |(_, color)| *color)
    }

    /// [`last_color`](Self::last_color) as the theme of the document has it, for the line under
    /// the icon of a button; `None` for no color.
    pub fn last_color_shown(&self, flyout: WordFlyout) -> Option<Color> {
        let colors = crate::colors::Colors::of(&*self.session()?);
        let [r, g, b] = colors.resolve(self.last_color(flyout))?;
        Some(Color::from_rgb(r, g, b))
    }

    /// Does what the last choice in the palette of a flyout did, for the button beside it.
    pub fn apply_last_color(&self, flyout: WordFlyout) -> bool {
        use WordFlyout as F;
        let (Some(session), color) = (self.session(), self.last_color(flyout)) else {
            return false;
        };
        if self.is_read_only() {
            return false;
        }
        let colors = crate::colors::Colors::of(&session);
        session.edit(|editor| match flyout {
            F::FontColor => text::set_color(editor, &colors, color),
            F::Highlight => text::set_highlight(editor, text::highlight_of(color)),
            F::Shading | F::CellShading => tables::set_shading(editor, &colors, color),
            F::ShapeFill => objects::set_fill(editor, color),
            F::ShapeOutline | F::PictureBorder => objects::set_outline(editor, color),
            _ => {}
        });
        self.canvas().focus();
        true
    }

    pub(crate) fn remember_choice(&self, flyout: WordFlyout, color: PaletteColor) {
        {
            let mut colors = self.last_colors().borrow_mut();
            colors.retain(|(kind, _)| *kind != flyout);
            colors.push((flyout, color));
        }
        if let Some(session) = self.session() {
            session.raise(crate::SessionChange {
                options: true,
                ..crate::SessionChange::default()
            });
        }
    }
}
