//! What the buttons of a ribbon or a tool bar open: galleries that show on the slide what a choice
//! would do, palettes and menus.

mod charts;
mod diagrams;
mod equations;
mod gallery;
mod menus;
mod motion;
mod sample;
mod shapes;
mod slides;
#[cfg(test)]
mod tests;
mod text;

pub(crate) use charts::chart_menu;
pub(crate) use diagrams::diagram_menu;
pub use gallery::{FlyoutChoices, FlyoutRow};
pub(crate) use menus::media_starts;
pub use slides::slide_tile;

use crate::commands::EditorCommand;
use crate::editor::menus::Entry;
use crate::editor::PresentationEditor;
use ferroui_base::media::Color;
use ferroui_base::Ref;
use ferroui_controls::primitives::FlyoutBase;
use ferroui_controls::{Control, Flyout, FlyoutPresenter, MenuFlyout};
use ferroui_controls_office::PaletteColor;
use ferroui_drawingml::color::{SchemeColor, SchemeSlot};
use std::rc::Rc;

macro_rules! flyouts {
    ($($(#[$meta:meta])* $name:ident, $label:literal, $icon:literal;)*) => {
        /// The flyouts of a [`PresentationEditor`], for the buttons of an application.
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
    // Slides
    NewSlide, "New Slide", "NewSlide";
    Layouts, "Layout", "Layout";
    Sections, "Section", "AddSection";
    Themes, "Themes", "Themes";
    ThemeColors, "Colors", "ThemeColors";
    ThemeFonts, "Fonts", "Font";
    Backgrounds, "Background Styles", "Background";
    SlideSize, "Slide Size", "SlideSize";
    /// Places on a layout, which are drawn there.
    InsertPlaceholder, "Insert Placeholder", "Layout";
    // The clipboard and finding
    PasteOptions, "Paste", "Paste";
    Replace, "Replace", "Replace";
    SelectObjects, "Select", "SelectObjects";
    // Texts
    FontColor, "Font Color", "FontColor";
    Highlight, "Text Highlight Color", "Highlight";
    TextOutline, "Text Outline", "ShapeOutline";
    TextStyles, "WordArt Styles", "WordArt";
    TextEffects, "Text Effects", "TextEffects";
    /// The forms that a text is bent into.
    TextTransform, "Transform", "TextTransform";
    CharacterSpacing, "Character Spacing", "CharacterSpacing";
    ChangeCase, "Change Case", "ChangeCase";
    Bullets, "Bullets", "Bullets";
    Numbering, "Numbering", "Numbering";
    LineSpacing, "Line Spacing", "LineSpacing";
    TextDirection, "Text Direction", "TextDirection";
    AlignText, "Align Text", "TextMiddle";
    TextColumns, "Columns", "TextColumns";
    // What can be inserted
    Table, "Table", "Table";
    Shapes, "Shapes", "Shapes";
    WordArt, "WordArt", "WordArt";
    Symbols, "Symbol", "Symbol";
    // Charts
    InsertChart, "Chart", "Chart";
    ChartKinds, "Change Chart Type", "ChartType";
    ChartElements, "Add Chart Element", "ChartElements";
    ChartLayouts, "Quick Layout", "ChartLayout";
    ChartColors, "Change Colors", "ChartColors";
    ChartStyles, "Chart Styles", "ChartStyles";
    /// The parts of the chart, to select one of them.
    ChartParts, "Current Selection", "SelectObjects";
    // SmartArt
    InsertDiagram, "SmartArt", "SmartArt";
    DiagramLayouts, "Change Layout", "Layout";
    DiagramStyles, "SmartArt Styles", "QuickStyles";
    DiagramColors, "Change Colors", "ChartColors";
    AddNode, "Add Shape", "Shapes";
    /// How the nodes under one of an organization chart are placed.
    DiagramBranch, "Organization Chart Layout", "Arrange";
    ConvertDiagram, "Convert", "Ungroup";
    TextToDiagram, "Convert to SmartArt", "SmartArt";
    // Equations
    Equations, "Equation", "Equation";
    EquationSymbols, "Symbols", "Symbol";
    EquationFractions, "Fraction", "EquationFraction";
    EquationScripts, "Script", "EquationScript";
    EquationRadicals, "Radical", "EquationRadical";
    EquationIntegrals, "Integral", "EquationIntegral";
    EquationOperators, "Large Operator", "EquationOperator";
    EquationBrackets, "Bracket", "EquationBracket";
    EquationFunctions, "Function", "EquationFunction";
    EquationAccents, "Accent", "EquationAccent";
    EquationLimits, "Limit and Log", "EquationLimit";
    EquationArrows, "Operator", "EquationArrow";
    EquationMatrices, "Matrix", "EquationMatrix";
    EquationAlphabets, "Alphabet", "Font";
    // Shapes
    ShapeStyles, "Quick Styles", "QuickStyles";
    ShapeFill, "Shape Fill", "ShapeFill";
    ShapeOutline, "Shape Outline", "ShapeOutline";
    ShapeEffects, "Shape Effects", "ShapeEffects";
    ChangeShape, "Change Shape", "EditShape";
    Arrange, "Arrange", "Arrange";
    AlignShapes, "Align", "AlignLeft";
    GroupShapes, "Group", "Group";
    MergeShapes, "Merge Shapes", "MergeShapes";
    RotateShapes, "Rotate", "RotateRight";
    BringForward, "Bring Forward", "BringForward";
    SendBackward, "Send Backward", "SendBackward";
    // Pictures
    PictureStyles, "Picture Styles", "QuickStyles";
    PictureCorrections, "Corrections", "Corrections";
    PictureColor, "Color", "PictureColor";
    PictureTransparency, "Transparency", "Transparency";
    ResetPicture, "Reset Picture", "ResetPicture";
    /// How the selected shapes look where there are no colors.
    ShapeTones, "Shape in Grayscale", "GrayscaleView";
    // Zooms
    InsertZoom, "Zoom", "InsertSlideZoom";
    // Sounds and videos
    /// What starts the sound or the video.
    MediaStart, "Start", "Clock";
    MediaVolume, "Volume", "InsertAudio";
    RemoveBookmark, "Remove Bookmark", "RemoveBookmark";
    // Tables
    TableStyles, "Table Styles", "TableStyles";
    CellShading, "Shading", "ShapeFill";
    Borders, "Borders", "Borders";
    SelectCells, "Select", "SelectTable";
    DeleteCells, "Delete", "DeleteTable";
    // Transitions and animations
    Transitions, "Transitions", "Transition";
    /// The variants of the transition of the slide.
    TransitionOptions, "Effect Options", "EffectOptions";
    TransitionSound, "Sound", "InsertAudio";
    /// Effects in the place of those the selected shapes have.
    Animations, "Animation", "AddAnimation";
    /// Effects beside those the selected shapes have.
    AddAnimation, "Add Animation", "AddAnimation";
    AnimationOptions, "Effect Options", "EffectOptions";
    AnimationStart, "Start", "Clock";
    AnimationTrigger, "Trigger", "Trigger";
    // Comments and the view
    DeleteComments, "Delete", "DeleteComment";
    /// The language of the selected text, for the spelling.
    Languages, "Language", "Language";
    Guides, "Guides", "Guides";
}

impl EditorFlyout {
    /// The flyout with a name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|flyout| flyout.name() == name)
    }

    /// Whether the flyout has colors. The button for it can have the last one at hand.
    pub fn is_palette(self) -> bool {
        use EditorFlyout as F;
        matches!(self, F::FontColor | F::Highlight | F::TextOutline | F::ShapeFill | F::ShapeOutline | F::CellShading)
    }

    /// The color at the start.
    fn first_color(self) -> PaletteColor {
        match self {
            EditorFlyout::FontColor => PaletteColor::Rgb(0xFF_0000),
            EditorFlyout::Highlight => PaletteColor::Rgb(0xFF_FF00),
            _ => PaletteColor::Theme(SchemeColor::Slot(SchemeSlot::Accent1), 0),
        }
    }
}

impl PresentationEditor {
    /// The gallery of a flyout that has one.
    fn gallery(&self, flyout: EditorFlyout) -> Option<gallery::Gallery> {
        use EditorFlyout as F;
        let this = self;
        self.session()?;
        match flyout {
            F::NewSlide => slides::new_slide_gallery(this),
            F::Layouts => slides::layout_gallery(this),
            F::Themes => slides::theme_gallery(this),
            F::ThemeColors => slides::color_gallery(this),
            F::ThemeFonts => slides::font_gallery(this),
            F::Backgrounds => slides::background_gallery(this),
            F::Transitions => slides::transition_gallery(this),
            F::TransitionOptions => slides::transition_options(this),
            F::TextStyles => text::style_gallery(this),
            F::TextEffects => text::effect_gallery(this),
            F::TextTransform => text::transform_gallery(this),
            F::WordArt => text::insert_gallery(this),
            F::Symbols => text::symbol_gallery(this),
            F::Languages => text::language_gallery(this),
            F::Bullets => text::list_gallery(this, false),
            F::Numbering => text::list_gallery(this, true),
            F::ShapeStyles => shapes::style_gallery(this),
            F::ShapeEffects => shapes::effect_gallery(this),
            F::TableStyles => shapes::table_style_gallery(this),
            F::PictureStyles => shapes::picture_style_gallery(this),
            F::PictureCorrections => shapes::correction_gallery(this),
            F::PictureColor => shapes::recolor_gallery(this),
            F::PictureTransparency => shapes::transparency_gallery(this),
            F::Animations => motion::effect_gallery(this, false),
            F::AddAnimation => motion::effect_gallery(this, true),
            F::AnimationOptions => motion::effect_options(this),
            F::InsertChart => charts::insert_gallery(this),
            F::ChartKinds => charts::kind_gallery(this),
            F::ChartLayouts => charts::layout_gallery(this),
            F::ChartColors => charts::color_gallery(this),
            F::ChartStyles => charts::style_gallery(this),
            F::InsertDiagram => diagrams::insert_gallery(this),
            F::DiagramLayouts => diagrams::layout_gallery(this),
            F::DiagramStyles => diagrams::style_gallery(this),
            F::DiagramColors => diagrams::color_gallery(this),
            F::TextToDiagram => diagrams::text_gallery(this),
            _ => equations::gallery(this, flyout),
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
                    Entry::Other(..) | Entry::Line => {}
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
        self.session()?;
        match flyout {
            F::FontColor => text::color_palette(self, &done),
            F::TextOutline => text::outline_palette(self, &done),
            F::Highlight => text::highlight_palette(self, &done),
            F::ShapeFill => shapes::fill_palette(self, &done),
            F::ShapeOutline => shapes::outline_flyout(self, &done),
            F::CellShading => shapes::cell_palette(self, &done),
            F::Shapes => Some(shapes::shape_picker(self, false, &done)),
            F::ChangeShape => Some(shapes::shape_picker(self, true, &done)),
            F::Table => Some(shapes::table_picker(self, &done)),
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
                if let Some(content) = &content {
                    let weak = content.downgrade();
                    content
                        .attached_to_visual_tree(move |_| {
                            // Themes have flyouts for text in mind. A gallery is as wide as it is made.
                            let content = weak.upgrade();
                            let presenter =
                                content.and_then(|content| content.find_ancestor_of_type::<FlyoutPresenter>(false));
                            if let Some(presenter) = presenter {
                                presenter.set_max_width(f64::INFINITY);
                            }
                        })
                        .detach();
                }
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
    pub fn last_color(&self, flyout: EditorFlyout) -> PaletteColor {
        let known = self.last_colors().borrow().iter().find(|(kind, _)| *kind == flyout).map(|(_, color)| *color);
        known.unwrap_or_else(|| flyout.first_color())
    }

    /// [`last_color`](Self::last_color) as the theme of the slide has it, for the line under the icon of
    /// a button; `None` for no color.
    pub fn last_color_shown(&self, flyout: EditorFlyout) -> Option<Color> {
        let color = self.last_color(flyout);
        self.session()?.read(|editor| color.resolve(&editor.laid().context.theme_context().colors(None)))
    }

    /// Does what the last choice in the palette of a flyout did, for the button beside it.
    pub fn apply_last_color(&self, flyout: EditorFlyout) -> bool {
        use EditorFlyout as F;
        let (Some(session), color) = (self.session(), self.last_color(flyout)) else { return false };
        let set = match flyout {
            F::FontColor => text::set_text_color,
            F::Highlight => text::set_highlight,
            F::TextOutline => text::set_text_outline,
            F::ShapeFill => shapes::set_fill_color,
            F::ShapeOutline => shapes::set_line_color,
            F::CellShading => shapes::set_cell_color,
            _ => return false,
        };
        session.edit(|editor| set(editor, color));
        self.focus_slide();
        true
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
