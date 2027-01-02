//! What is on the ribbon: its tabs, their groups, and the commands of the editor in them.

use super::numbers::{Number, Switch};
use ferroui_controls_presentation::EditorCommand as C;
use ferroui_controls_presentation::EditorFlyout as F;

/// How large an item is when there is room for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Size {
    /// An icon above its text, as high as the group.
    Large,
    /// An icon beside its text.
    Medium,
    /// Only an icon.
    Small,
}

/// Something in a group.
#[derive(Clone, Copy, Debug)]
pub enum Item {
    Command(C, Size),
    /// A command with a box before it that is checked.
    Check(C),
    /// A button that opens a menu, a gallery or a palette.
    Flyout(F, Size),
    /// A command, and beside it what it can do otherwise.
    Split(C, F, Size),
    /// Gives the color that was chosen last, and beside it the others.
    Color(F, Size),
    /// A gallery in the ribbon itself.
    Gallery(F),
    Number(Number),
    Switch(Switch),
    Font,
    FontSize,
    /// Items in one line.
    Row(&'static [Item]),
    /// Small buttons that are joined.
    Joined(&'static [Item]),
}

pub struct Group {
    pub name: &'static str,
    /// The icon of the button that the group becomes when there is no room.
    pub icon: &'static str,
    /// How long a group keeps its size when there is less room: the lowest gets smaller first.
    pub rank: i32,
    /// Two lines of small items, in place of columns of three.
    pub has_lines: bool,
    /// What the small button in the corner opens.
    pub more: Option<C>,
    pub items: &'static [Item],
}

const fn group(name: &'static str, icon: &'static str, rank: i32, items: &'static [Item]) -> Group {
    Group { name, icon, rank, has_lines: false, more: None, items }
}

const fn lines(name: &'static str, icon: &'static str, rank: i32, items: &'static [Item]) -> Group {
    Group { name, icon, rank, has_lines: true, more: None, items }
}

impl Group {
    const fn more(self, more: C) -> Self {
        Self { more: Some(more), ..self }
    }
}

/// What must be selected for a tab to be there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Context {
    Shape,
    Picture,
    /// Pictures of slides that the show goes into.
    Zoom,
    /// Sounds and videos.
    Media,
    Table,
    Chart,
    Diagram,
    Equation,
    Master,
    /// The masters of notes and handouts.
    Paper,
}

impl Context {
    pub const ALL: [Self; 10] = [
        Self::Master,
        Self::Paper,
        Self::Diagram,
        Self::Shape,
        Self::Picture,
        Self::Zoom,
        Self::Media,
        Self::Table,
        Self::Chart,
        Self::Equation,
    ];

    pub fn id(self) -> &'static str {
        match self {
            Self::Shape => "shape",
            Self::Picture => "picture",
            Self::Zoom => "zoom",
            Self::Media => "media",
            Self::Table => "table",
            Self::Chart => "chart",
            Self::Diagram => "diagram",
            Self::Equation => "equation",
            Self::Master => "master",
            Self::Paper => "paper",
        }
    }

    pub fn title(self) -> &'static str {
        match self {
            Self::Shape => "Drawing Tools",
            Self::Picture => "Picture Tools",
            Self::Zoom => "Zoom Tools",
            Self::Media => "Media Tools",
            Self::Table => "Table Tools",
            Self::Chart => "Chart Tools",
            Self::Diagram => "SmartArt Tools",
            Self::Equation => "Equation Tools",
            Self::Master => "Slide Master",
            Self::Paper => "Page Master",
        }
    }
}

pub struct Tab {
    pub id: &'static str,
    pub name: &'static str,
    pub key_tip: &'static str,
    pub context: Option<Context>,
    pub groups: &'static [Group],
}

const fn tab(id: &'static str, name: &'static str, key_tip: &'static str, groups: &'static [Group]) -> Tab {
    Tab { id, name, key_tip, context: None, groups }
}

const fn context(
    context: Context,
    id: &'static str,
    name: &'static str,
    key_tip: &'static str,
    groups: &'static [Group],
) -> Tab {
    Tab { id, name, key_tip, context: Some(context), groups }
}

use Item::{Check, Color, Command, Flyout, Font, FontSize, Gallery, Joined, Row, Split};
use Size::{Large, Medium, Small};

const PARAGRAPH_LINES: &[Item] = &[
    Row(&[
        Split(C::Bullets, F::Bullets, Small),
        Split(C::Numbering, F::Numbering, Small),
        Joined(&[Command(C::DecreaseIndent, Small), Command(C::IncreaseIndent, Small)]),
        Flyout(F::LineSpacing, Small),
        Flyout(F::TextDirection, Small),
    ]),
    Row(&[
        Joined(&[
            Command(C::AlignTextLeft, Small),
            Command(C::AlignTextCenter, Small),
            Command(C::AlignTextRight, Small),
            Command(C::JustifyText, Small),
            Command(C::DistributeText, Small),
        ]),
        Flyout(F::TextColumns, Small),
        Flyout(F::AlignText, Small),
        Flyout(F::TextToDiagram, Small),
    ]),
];

const ARRANGE: &[Item] = &[
    Split(C::BringForward, F::BringForward, Medium),
    Split(C::SendBackward, F::SendBackward, Medium),
    Command(C::SelectionPane, Medium),
    Flyout(F::AlignShapes, Medium),
    Flyout(F::GroupShapes, Medium),
    Flyout(F::RotateShapes, Medium),
];

const ALT_TEXT: &[Item] = &[Command(C::AltText, Large)];

const SIZE: &[Item] = &[Item::Number(Number::Height), Item::Number(Number::Width), Check(C::LockAspectRatio)];

pub const TABS: &[Tab] = &[
    tab(
        "home",
        "Home",
        "H",
        &[
            group(
                "Clipboard",
                "Paste",
                60,
                &[
                    Split(C::Paste, F::PasteOptions, Large),
                    Command(C::Cut, Medium),
                    Command(C::Copy, Medium),
                    Command(C::FormatPainter, Medium),
                ],
            ),
            group(
                "Slides",
                "NewSlide",
                50,
                &[
                    Split(C::NewSlide, F::NewSlide, Large),
                    Flyout(F::Layouts, Medium),
                    Command(C::ResetSlide, Medium),
                    Flyout(F::Sections, Medium),
                ],
            ),
            lines(
                "Font",
                "Font",
                90,
                &[
                    Row(&[
                        Font,
                        FontSize,
                        Joined(&[Command(C::GrowFont, Small), Command(C::ShrinkFont, Small)]),
                        Command(C::ClearFormatting, Small),
                    ]),
                    Row(&[
                        Joined(&[
                            Command(C::Bold, Small),
                            Command(C::Italic, Small),
                            Command(C::Underline, Small),
                            Command(C::Strikethrough, Small),
                        ]),
                        Joined(&[Command(C::Superscript, Small), Command(C::Subscript, Small)]),
                        Flyout(F::CharacterSpacing, Small),
                        Flyout(F::ChangeCase, Small),
                        Color(F::Highlight, Small),
                        Color(F::FontColor, Small),
                    ]),
                ],
            )
            .more(C::FontOptions),
            lines("Paragraph", "AlignTextLeft", 80, PARAGRAPH_LINES).more(C::ParagraphOptions),
            group(
                "Drawing",
                "Shapes",
                40,
                &[
                    Flyout(F::Shapes, Large),
                    Flyout(F::Arrange, Large),
                    Flyout(F::ShapeStyles, Large),
                    Color(F::ShapeFill, Medium),
                    Color(F::ShapeOutline, Medium),
                    Flyout(F::ShapeEffects, Medium),
                ],
            )
            .more(C::FormatPane),
            group(
                "Editing",
                "Find",
                10,
                &[Command(C::Find, Medium), Split(C::Replace, F::Replace, Medium), Flyout(F::SelectObjects, Medium)],
            ),
        ],
    ),
    tab(
        "insert",
        "Insert",
        "N",
        &[
            group("Slides", "NewSlide", 30, &[Split(C::NewSlide, F::NewSlide, Large), Command(C::ReuseSlides, Large)]),
            group("Tables", "Table", 90, &[Flyout(F::Table, Large)]),
            group("Images", "InsertPicture", 90, &[Command(C::InsertPicture, Large), Command(C::PhotoAlbum, Large)]),
            group(
                "Illustrations",
                "Shapes",
                90,
                &[Flyout(F::Shapes, Large), Flyout(F::InsertDiagram, Large), Flyout(F::InsertChart, Large)],
            ),
            group(
                "Links",
                "InsertLink",
                50,
                &[Flyout(F::InsertZoom, Large), Command(C::InsertLink, Large), Command(C::HoverAction, Large)],
            ),
            group("Comments", "NewComment", 40, &[Command(C::NewComment, Large)]),
            group(
                "Text",
                "TextBox",
                70,
                &[
                    Command(C::TextBox, Large),
                    Command(C::HeaderFooter, Large),
                    Flyout(F::WordArt, Large),
                    Command(C::VerticalTextBox, Medium),
                    Command(C::InsertDate, Medium),
                    Command(C::InsertSlideNumber, Medium),
                    Command(C::InsertObject, Medium),
                ],
            ),
            group("Symbols", "Symbol", 30, &[Split(C::InsertEquation, F::Equations, Large), Flyout(F::Symbols, Large)]),
            group("Media", "InsertVideo", 60, &[Command(C::InsertVideo, Large), Command(C::InsertAudio, Large)]),
        ],
    ),
    tab(
        "draw",
        "Draw",
        "JI",
        &[
            group(
                "Drawing Tools",
                "Scribble",
                90,
                &[
                    Command(C::Scribble, Large),
                    Command(C::Freeform, Large),
                    Command(C::Curve, Large),
                    Command(C::Eraser, Large),
                ],
            ),
            group(
                "Lines",
                "Line",
                60,
                &[
                    Command(C::Line, Medium),
                    Command(C::Arrow, Medium),
                    Command(C::ElbowConnector, Medium),
                    Command(C::CurvedConnector, Medium),
                ],
            ),
            group("Shapes", "Shapes", 50, &[Flyout(F::Shapes, Large), Command(C::TextBox, Large)]),
            group("Line Color", "ShapeOutline", 40, &[Color(F::ShapeOutline, Large)]),
        ],
    ),
    tab(
        "design",
        "Design",
        "G",
        &[
            group("Themes", "Themes", 10, &[Gallery(F::Themes)]),
            group(
                "Variants",
                "ThemeColors",
                60,
                &[Flyout(F::ThemeColors, Large), Flyout(F::ThemeFonts, Large), Flyout(F::Backgrounds, Large)],
            ),
            group(
                "Customize",
                "SlideSize",
                50,
                &[Flyout(F::SlideSize, Large), Command(C::FormatPane, Large), Check(C::HideBackgroundGraphics)],
            ),
        ],
    ),
    tab(
        "transitions",
        "Transitions",
        "K",
        &[
            group("Preview", "PreviewTransition", 90, &[Command(C::PreviewTransition, Large)]),
            group(
                "Transition to This Slide",
                "Transitions",
                10,
                &[Gallery(F::Transitions), Flyout(F::TransitionOptions, Large)],
            ),
            group(
                "Timing",
                "Clock",
                70,
                &[
                    Flyout(F::TransitionSound, Medium),
                    Item::Number(Number::TransitionDuration),
                    Command(C::TransitionToAll, Medium),
                    Item::Switch(Switch::AdvanceOnClick),
                    Item::Switch(Switch::AdvanceAfter),
                    Item::Number(Number::AdvanceAfter),
                ],
            ),
        ],
    ),
    tab(
        "animations",
        "Animations",
        "A",
        &[
            group("Preview", "PreviewAnimations", 90, &[Command(C::PreviewAnimations, Large)]),
            group("Animation", "Animations", 10, &[Gallery(F::Animations), Flyout(F::AnimationOptions, Large)]),
            group(
                "Advanced Animation",
                "AddAnimation",
                60,
                &[
                    Flyout(F::AddAnimation, Large),
                    Command(C::AnimationPane, Medium),
                    Flyout(F::AnimationTrigger, Medium),
                    Command(C::AnimationPainter, Medium),
                    Command(C::RemoveAnimations, Medium),
                ],
            ),
            group(
                "Timing",
                "Clock",
                70,
                &[
                    Flyout(F::AnimationStart, Medium),
                    Item::Number(Number::EffectDuration),
                    Item::Number(Number::EffectDelay),
                    Command(C::MoveAnimationEarlier, Medium),
                    Command(C::MoveAnimationLater, Medium),
                ],
            ),
        ],
    ),
    tab(
        "show",
        "Slide Show",
        "S",
        &[
            group(
                "Start Slide Show",
                "ShowFromStart",
                90,
                &[
                    Command(C::ShowFromStart, Large),
                    Command(C::ShowFromCurrent, Large),
                    Command(C::PresenterView, Large),
                    Command(C::CustomShows, Large),
                ],
            ),
            group(
                "Set Up",
                "ShowSettings",
                60,
                &[Command(C::ShowSettings, Large), Command(C::HideSlide, Large), Command(C::RehearseTimings, Large)],
            ),
        ],
    ),
    tab(
        "review",
        "Review",
        "R",
        &[
            group(
                "Proofing",
                "Spelling",
                70,
                &[Command(C::Spelling, Large), Flyout(F::Languages, Large), Check(C::CheckSpelling)],
            ),
            group("Accessibility", "Accessibility", 50, &[Command(C::CheckAccessibility, Large)]),
            group("Compare", "Compare", 45, &[Command(C::Compare, Large)]),
            group(
                "Comments",
                "NewComment",
                90,
                &[
                    Command(C::NewComment, Large),
                    Split(C::DeleteComment, F::DeleteComments, Large),
                    Command(C::PreviousComment, Large),
                    Command(C::NextComment, Large),
                    Command(C::CommentsPane, Large),
                    Check(C::ShowComments),
                ],
            ),
            group("Words", "ReplaceFonts", 60, &[Command(C::Find, Large), Command(C::ReplaceFonts, Large)]),
        ],
    ),
    tab(
        "view",
        "View",
        "W",
        &[
            group(
                "Presentation Views",
                "NormalView",
                90,
                &[
                    Command(C::NormalView, Large),
                    Command(C::OutlineView, Large),
                    Command(C::SorterView, Large),
                    Command(C::NotesPageView, Large),
                    Command(C::ReadingView, Large),
                ],
            ),
            group(
                "Master Views",
                "MasterView",
                60,
                &[
                    Command(C::MasterView, Large),
                    Command(C::HandoutMasterView, Large),
                    Command(C::NotesMasterView, Large),
                ],
            ),
            group(
                "Show",
                "ShowGridlines",
                80,
                &[
                    Check(C::ShowRulers),
                    Check(C::ShowGridlines),
                    Check(C::ShowGuides),
                    Check(C::SnapToGrid),
                    Check(C::SmartGuides),
                    Flyout(F::Guides, Medium),
                    Command(C::Notes, Large),
                ],
            ),
            group("Zoom", "ZoomIn", 70, &[Command(C::ZoomTo100, Large), Command(C::ZoomToFit, Large)]),
            group(
                "Color/Grayscale",
                "ColorView",
                55,
                &[
                    Command(C::ColorView, Medium),
                    Command(C::GrayscaleView, Medium),
                    Command(C::BlackAndWhiteView, Medium),
                    Flyout(F::ShapeTones, Medium),
                ],
            ),
            group(
                "Panes",
                "FormatPane",
                50,
                &[Command(C::FormatPane, Medium), Command(C::SelectionPane, Medium), Command(C::AnimationPane, Medium)],
            ),
            group("Macros", "Macros", 40, &[Command(C::ShowMacros, Large)]),
        ],
    ),
    tab(
        "developer",
        "Developer",
        "L",
        &[
            group(
                "Code",
                "Macros",
                90,
                &[
                    Command(C::VisualBasic, Large),
                    Command(C::ShowMacros, Large),
                    Command(C::MacroSecurity, Medium),
                    Command(C::EnableMacros, Medium),
                ],
            ),
            group("Shapes", "Action", 60, &[Command(C::InsertLink, Large), Command(C::HoverAction, Large)]),
        ],
    ),
    context(
        Context::Master,
        "master",
        "Slide Master",
        "M",
        &[
            group(
                "Edit Master",
                "MasterView",
                80,
                &[
                    Command(C::InsertMaster, Large),
                    Command(C::InsertLayout, Large),
                    Command(C::DuplicateLayout, Medium),
                    Command(C::DeleteLayout, Medium),
                    Command(C::RenameLayout, Medium),
                    Command(C::PreserveMaster, Medium),
                ],
            ),
            group(
                "Master Layout",
                "Layout",
                75,
                &[
                    Flyout(F::InsertPlaceholder, Large),
                    Check(C::LayoutTitle),
                    Check(C::LayoutText),
                    Check(C::LayoutFooters),
                ],
            ),
            group(
                "Edit Theme",
                "Themes",
                70,
                &[
                    Flyout(F::Themes, Large),
                    Flyout(F::ThemeColors, Medium),
                    Flyout(F::ThemeFonts, Medium),
                    Flyout(F::Backgrounds, Medium),
                ],
            ),
            group("Size", "SlideSize", 50, &[Flyout(F::SlideSize, Large)]),
            group("Close", "CloseMaster", 90, &[Command(C::CloseMaster, Large)]),
        ],
    ),
    context(
        Context::Paper,
        "paper",
        "Page Master",
        "M",
        &[
            group(
                "Master Views",
                "MasterView",
                60,
                &[
                    Command(C::MasterView, Large),
                    Command(C::HandoutMasterView, Large),
                    Command(C::NotesMasterView, Large),
                ],
            ),
            group("Placeholders", "HeaderFooter", 80, &[Command(C::HeaderFooter, Large)]),
            group("Close", "CloseMaster", 90, &[Command(C::CloseMaster, Large)]),
        ],
    ),
    context(
        Context::Shape,
        "shape",
        "Shape Format",
        "JD",
        &[
            group(
                "Insert Shapes",
                "Shapes",
                20,
                &[
                    Flyout(F::Shapes, Large),
                    Flyout(F::ChangeShape, Medium),
                    Command(C::EditPoints, Medium),
                    Command(C::RerouteConnectors, Medium),
                    Flyout(F::MergeShapes, Medium),
                    Command(C::TextBox, Medium),
                ],
            ),
            group(
                "Shape Styles",
                "ShapeStyles",
                30,
                &[
                    Gallery(F::ShapeStyles),
                    Color(F::ShapeFill, Medium),
                    Color(F::ShapeOutline, Medium),
                    Flyout(F::ShapeEffects, Medium),
                ],
            )
            .more(C::FormatPane),
            group(
                "WordArt Styles",
                "WordArt",
                10,
                &[
                    Gallery(F::TextStyles),
                    Color(F::FontColor, Medium),
                    Color(F::TextOutline, Medium),
                    Flyout(F::TextEffects, Medium),
                    Flyout(F::TextTransform, Medium),
                ],
            ),
            group("Accessibility", "Accessibility", 5, ALT_TEXT),
            group("Arrange", "Arrange", 60, ARRANGE),
            group("Size", "SlideSize", 80, SIZE).more(C::SizeOptions),
        ],
    ),
    context(
        Context::Picture,
        "picture",
        "Picture Format",
        "JP",
        &[
            group(
                "Adjust",
                "PictureCorrections",
                60,
                &[
                    Flyout(F::PictureCorrections, Large),
                    Flyout(F::PictureColor, Large),
                    Flyout(F::PictureTransparency, Large),
                    Command(C::SetTransparentColor, Medium),
                    Command(C::CompressPictures, Medium),
                    Command(C::ChangePicture, Medium),
                    Split(C::ResetPicture, F::ResetPicture, Medium),
                ],
            ),
            group(
                "Picture Styles",
                "PictureStyles",
                10,
                &[Gallery(F::PictureStyles), Color(F::ShapeOutline, Medium), Flyout(F::ShapeEffects, Medium)],
            )
            .more(C::FormatPane),
            group("Accessibility", "Accessibility", 5, ALT_TEXT),
            group("Arrange", "Arrange", 50, ARRANGE),
            group(
                "Size",
                "Crop",
                80,
                &[
                    Command(C::Crop, Large),
                    Item::Number(Number::Height),
                    Item::Number(Number::Width),
                    Check(C::LockAspectRatio),
                ],
            )
            .more(C::SizeOptions),
        ],
    ),
    context(
        Context::Zoom,
        "zoomFormat",
        "Zoom",
        "JQ",
        &[
            group(
                "Zoom Options",
                "ReturnToZoom",
                70,
                &[
                    Command(C::ReturnToZoom, Large),
                    Command(C::ZoomTransition, Large),
                    Item::Number(Number::ZoomDuration),
                ],
            ),
            group(
                "Image",
                "ChangePicture",
                60,
                &[
                    Command(C::ChangePicture, Large),
                    Command(C::ResetZoomPicture, Large),
                    Command(C::ZoomBackground, Large),
                ],
            )
            .more(C::FormatPane),
            group("Arrange", "Arrange", 40, &[Flyout(F::Arrange, Large), Flyout(F::AlignShapes, Large)]),
        ],
    ),
    context(
        Context::Media,
        "playback",
        "Playback",
        "JB",
        &[
            group("Preview", "PlayMedia", 70, &[Command(C::PlayMedia, Large)]),
            group("Bookmarks", "AddBookmark", 40, &[Command(C::AddBookmark, Large), Flyout(F::RemoveBookmark, Large)]),
            group(
                "Editing",
                "TrimMedia",
                50,
                &[Command(C::TrimMedia, Large), Item::Number(Number::FadeIn), Item::Number(Number::FadeOut)],
            ),
            group(
                "Options",
                "Clock",
                80,
                &[
                    Flyout(F::MediaVolume, Large),
                    Flyout(F::MediaStart, Large),
                    Check(C::PlayAcrossSlides),
                    Check(C::LoopMedia),
                    Check(C::RewindMedia),
                    Check(C::HideMedia),
                    Check(C::PlayFullScreen),
                ],
            )
            .more(C::TrimMedia),
            group("Audio Styles", "PlayInBackground", 60, &[Command(C::PlayInBackground, Large)]),
        ],
    ),
    context(
        Context::Table,
        "tableDesign",
        "Table Design",
        "JT",
        &[
            group(
                "Table Style Options",
                "HeaderRow",
                70,
                &[
                    Check(C::HeaderRow),
                    Check(C::TotalRow),
                    Check(C::BandedRows),
                    Check(C::FirstColumn),
                    Check(C::LastColumn),
                    Check(C::BandedColumns),
                ],
            ),
            group(
                "Table Styles",
                "TableStyles",
                10,
                &[
                    Gallery(F::TableStyles),
                    Color(F::CellShading, Medium),
                    Flyout(F::Borders, Medium),
                    Command(C::ClearTable, Medium),
                ],
            ),
            group(
                "WordArt Styles",
                "WordArt",
                40,
                &[
                    Flyout(F::TextStyles, Large),
                    Color(F::FontColor, Medium),
                    Color(F::TextOutline, Medium),
                    Flyout(F::TextEffects, Medium),
                    Flyout(F::TextTransform, Medium),
                ],
            ),
        ],
    ),
    context(
        Context::Table,
        "tableLayout",
        "Layout",
        "JL",
        &[
            group("Table", "SelectTable", 30, &[Flyout(F::SelectCells, Large), Command(C::ShowGridlines, Large)]),
            group(
                "Rows & Columns",
                "InsertRowBelow",
                70,
                &[
                    Flyout(F::DeleteCells, Large),
                    Command(C::InsertRowAbove, Large),
                    Command(C::InsertRowBelow, Large),
                    Command(C::InsertColumnLeft, Large),
                    Command(C::InsertColumnRight, Large),
                ],
            ),
            group("Merge", "MergeCells", 60, &[Command(C::MergeCells, Large), Command(C::SplitCells, Large)]),
            group(
                "Cell Size",
                "DistributeRows",
                40,
                &[Command(C::DistributeRows, Medium), Command(C::DistributeColumns, Medium)],
            ),
            lines(
                "Alignment",
                "TextMiddle",
                50,
                &[
                    Row(&[
                        Joined(&[
                            Command(C::AlignTextLeft, Small),
                            Command(C::AlignTextCenter, Small),
                            Command(C::AlignTextRight, Small),
                        ]),
                        Flyout(F::TextDirection, Small),
                    ]),
                    Row(&[Joined(&[
                        Command(C::TextTop, Small),
                        Command(C::TextMiddle, Small),
                        Command(C::TextBottom, Small),
                    ])]),
                ],
            ),
            group("Arrange", "Arrange", 20, ARRANGE),
            group("Table Size", "SlideSize", 30, SIZE),
        ],
    ),
    context(
        Context::Chart,
        "chartDesign",
        "Chart Design",
        "JC",
        &[
            group(
                "Chart Layouts",
                "ChartLayout",
                70,
                &[Flyout(F::ChartElements, Large), Flyout(F::ChartLayouts, Large)],
            ),
            group("Chart Styles", "ChartStyles", 10, &[Flyout(F::ChartColors, Large), Gallery(F::ChartStyles)]),
            group("Data", "ChartData", 60, &[Command(C::SwitchRowColumn, Large), Command(C::EditChartData, Large)]),
            group("Type", "ChartType", 50, &[Flyout(F::ChartKinds, Large)]),
        ],
    ),
    context(
        Context::Chart,
        "chartFormat",
        "Format",
        "JA",
        &[
            group(
                "Current Selection",
                "SelectObjects",
                60,
                &[Flyout(F::ChartParts, Large), Command(C::EditChartTitle, Medium), Command(C::FormatPane, Medium)],
            ),
            group(
                "Shape Styles",
                "ShapeFill",
                70,
                &[Color(F::ShapeFill, Medium), Color(F::ShapeOutline, Medium), Flyout(F::ShapeEffects, Medium)],
            )
            .more(C::FormatPane),
            group(
                "WordArt Styles",
                "WordArt",
                40,
                &[
                    Flyout(F::TextStyles, Large),
                    Color(F::FontColor, Medium),
                    Color(F::TextOutline, Medium),
                    Flyout(F::TextEffects, Medium),
                    Flyout(F::TextTransform, Medium),
                ],
            ),
            group("Arrange", "Arrange", 50, ARRANGE),
            group("Size", "SlideSize", 80, SIZE),
        ],
    ),
    context(
        Context::Diagram,
        "diagramDesign",
        "SmartArt Design",
        "JS",
        &[
            group(
                "Create Graphic",
                "SmartArt",
                80,
                &[
                    Split(C::AddNodeAfter, F::AddNode, Large),
                    Command(C::DiagramTextPane, Large),
                    Command(C::PromoteNode, Medium),
                    Command(C::DemoteNode, Medium),
                    Command(C::ReverseDiagram, Medium),
                    Command(C::MoveNodeUp, Medium),
                    Command(C::MoveNodeDown, Medium),
                    Command(C::DiagramPicture, Medium),
                    Flyout(F::DiagramBranch, Medium),
                ],
            ),
            group("Layouts", "Layout", 20, &[Gallery(F::DiagramLayouts)]),
            group("SmartArt Styles", "QuickStyles", 10, &[Flyout(F::DiagramColors, Large), Gallery(F::DiagramStyles)]),
            group("Reset", "ResetSlide", 50, &[Command(C::ResetDiagram, Large), Flyout(F::ConvertDiagram, Large)]),
        ],
    ),
    context(
        Context::Equation,
        "equation",
        "Equation",
        "JE",
        &[
            group("Tools", "Equation", 50, &[Flyout(F::Equations, Large)]),
            group(
                "Conversions",
                "EquationProfessional",
                60,
                &[
                    Command(C::EquationProfessional, Medium),
                    Command(C::EquationLinear, Medium),
                    Command(C::EquationLatex, Medium),
                    Command(C::EquationText, Medium),
                    Command(C::EquationDisplay, Medium),
                    Flyout(F::EquationAlphabets, Medium),
                ],
            ),
            group("Symbols", "Symbol", 10, &[Gallery(F::EquationSymbols)]),
            group(
                "Structures",
                "EquationFraction",
                80,
                &[
                    Flyout(F::EquationFractions, Large),
                    Flyout(F::EquationScripts, Large),
                    Flyout(F::EquationRadicals, Large),
                    Flyout(F::EquationIntegrals, Large),
                    Flyout(F::EquationOperators, Large),
                    Flyout(F::EquationBrackets, Large),
                    Flyout(F::EquationFunctions, Large),
                    Flyout(F::EquationAccents, Large),
                    Flyout(F::EquationLimits, Large),
                    Flyout(F::EquationArrows, Large),
                    Flyout(F::EquationMatrices, Large),
                ],
            ),
        ],
    ),
];

/// What is in the title bar, before anything is added to it.
pub const QUICK: &[C] = &[C::Save, C::Undo, C::Redo, C::ShowFromStart];
