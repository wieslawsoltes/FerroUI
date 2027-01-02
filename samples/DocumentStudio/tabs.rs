//! What is on the ribbon: its tabs, their groups, and the commands of the editor in them.

use crate::host::{Switch as S, Word};
use ferroui_controls_word::WordCommand as C;
use ferroui_controls_word::WordContext as Context;
use ferroui_controls_word::WordFlyout as F;
use ferroui_controls_word::WordNumber as N;
use studio_support::ribbon::Item::{
    Check, Color, Command, Flyout, Font, FontSize, Gallery, Joined, Number, Row, Split, Switch,
};
use studio_support::ribbon::Size::{Large, Medium, Small};
use studio_support::ribbon::{group, lines, tab, Group, Item, Tab, Table};

type Items = &'static [Item<Word>];
type Groups = &'static [Group<Word>];

const HOME: Groups = &[
    group(
        "Clipboard",
        "Paste",
        10,
        &[
            Split(C::Paste, F::PasteOptions, Large),
            Command(C::Cut, Medium),
            Command(C::Copy, Medium),
            Command(C::FormatPainter, Medium),
        ],
    ),
    lines(
        "Font",
        "Font",
        40,
        &[
            Row(&[
                Font,
                FontSize,
                Joined(&[Command(C::GrowFont, Small), Command(C::ShrinkFont, Small)]),
                Flyout(F::ChangeCase, Small),
                Command(C::ClearFormat, Small),
            ]),
            Row(&[
                Joined(&[
                    Command(C::Bold, Small),
                    Command(C::Italic, Small),
                    Split(C::Underline, F::UnderlineStyles, Small),
                    Command(C::Strike, Small),
                ]),
                Joined(&[Command(C::Subscript, Small), Command(C::Superscript, Small)]),
                Flyout(F::TextEffects, Small),
                Color(F::Highlight, Small),
                Color(F::FontColor, Small),
            ]),
        ],
    )
    .more(C::FontDialog),
    lines(
        "Paragraph",
        "Paragraph",
        30,
        &[
            Row(&[
                Split(C::Bullets, F::Bullets, Small),
                Split(C::Numbering, F::Numbering, Small),
                Flyout(F::Multilevel, Small),
                Joined(&[Command(C::Outdent, Small), Command(C::Indent, Small)]),
                Flyout(F::AsianLayout, Small),
                Command(C::SortDialog, Small),
                Command(C::ShowMarks, Small),
            ]),
            Row(&[
                Joined(&[
                    Command(C::AlignLeft, Small),
                    Command(C::AlignCenter, Small),
                    Command(C::AlignRight, Small),
                    Command(C::Justify, Small),
                ]),
                Flyout(F::LineSpacing, Small),
                Color(F::Shading, Small),
                Flyout(F::Borders, Small),
            ]),
        ],
    )
    .more(C::ParagraphDialog),
    group("Styles", "Styles", 20, &[Gallery(F::Styles)]).more(C::StylesPane),
    group(
        "Editing",
        "Find",
        5,
        &[
            Split(C::Find, F::Find, Medium),
            Command(C::Replace, Medium),
            Flyout(F::Select, Medium),
        ],
    ),
];

const INSERT: Groups = &[
    group(
        "Pages",
        "Page",
        20,
        &[
            Flyout(F::CoverPage, Medium),
            Command(C::BlankPage, Medium),
            Command(C::PageBreak, Medium),
        ],
    ),
    group("Tables", "Table", 90, &[Flyout(F::Table, Large)]),
    group(
        "Illustrations",
        "InsertPicture",
        80,
        &[
            Command(C::InsertPicture, Large),
            Flyout(F::Shapes, Large),
            Flyout(F::Chart, Large),
            Flyout(F::Diagram, Large),
        ],
    ),
    group(
        "Links",
        "InsertLink",
        30,
        &[
            Split(C::LinkDialog, F::Links, Medium),
            Command(C::BookmarkDialog, Medium),
            Command(C::CrossReferenceDialog, Medium),
        ],
    ),
    group(
        "Comments",
        "NewComment",
        40,
        &[Command(C::NewComment, Large)],
    ),
    group(
        "Header & Footer",
        "Header",
        50,
        &[
            Flyout(F::Header, Medium),
            Flyout(F::Footer, Medium),
            Flyout(F::PageNumber, Medium),
        ],
    ),
    group(
        "Text",
        "TextBox",
        60,
        &[
            Flyout(F::TextBox, Large),
            Flyout(F::QuickParts, Medium),
            Flyout(F::WordArt, Medium),
            Flyout(F::DropCap, Medium),
            Flyout(F::Object, Medium),
            Command(C::DateDialog, Medium),
            Flyout(F::ContentControls, Medium),
        ],
    ),
    group(
        "Symbols",
        "Symbol",
        70,
        &[
            Split(C::InsertEquation, F::Equation, Large),
            Flyout(F::Symbols, Large),
        ],
    ),
];

const DRAW: Groups = &[
    group(
        "Tools",
        "Pen",
        0,
        &[
            Command(C::EndDrawing, Large),
            Split(C::EraseInk, F::InkEraser, Large),
            Split(C::DrawPen, F::Pen, Large),
            Split(C::DrawHighlighter, F::Highlighter, Large),
        ],
    ),
    group("Ink", "DeleteInk", 10, &[Command(C::DeleteAllInk, Large)]),
];

const DESIGN: Groups = &[
    group("Themes", "Themes", 50, &[Flyout(F::Themes, Large)]),
    group(
        "Document Formatting",
        "Styles",
        40,
        &[
            Gallery(F::StyleSets),
            Flyout(F::ThemeColors, Medium),
            Flyout(F::ThemeFonts, Medium),
            Flyout(F::ParagraphSpacing, Medium),
        ],
    ),
    group(
        "Page Background",
        "PageColor",
        30,
        &[
            Flyout(F::Watermark, Large),
            Flyout(F::PageColor, Large),
            Command(C::PageBordersDialog, Large),
        ],
    ),
];

const ARRANGE: Items = &[
    Flyout(F::Position, Large),
    Flyout(F::WrapText, Large),
    Split(C::BringForward, F::BringForward, Medium),
    Split(C::SendBackward, F::SendBackward, Medium),
    Check(C::SelectionPane),
    Flyout(F::AlignObjects, Medium),
    Flyout(F::GroupObjects, Medium),
    Flyout(F::RotateObjects, Medium),
];

const LAYOUT: Groups = &[
    group(
        "Page Setup",
        "PageSize",
        40,
        &[
            Flyout(F::TextDirection, Large),
            Flyout(F::Margins, Large),
            Flyout(F::Orientation, Large),
            Flyout(F::PageSize, Large),
            Flyout(F::Columns, Large),
            Flyout(F::Breaks, Medium),
            Flyout(F::LineNumbers, Medium),
            Flyout(F::Hyphenation, Medium),
        ],
    )
    .more(C::PageSetupDialog),
    group(
        "Paragraph",
        "Paragraph",
        30,
        &[
            Number(N::IndentLeft),
            Number(N::IndentRight),
            Number(N::SpaceBefore),
            Number(N::SpaceAfter),
        ],
    )
    .more(C::ParagraphDialog),
    group("Arrange", "Arrange", 20, ARRANGE),
];

const REFERENCES: Groups = &[
    group(
        "Table of Contents",
        "Contents",
        40,
        &[
            Flyout(F::Contents, Large),
            Command(C::UpdateAllFields, Medium),
            Command(C::ToggleFieldCodes, Medium),
        ],
    ),
    group(
        "Footnotes",
        "Footnote",
        30,
        &[
            Command(C::Footnote, Large),
            Command(C::Endnote, Medium),
            Split(C::NextFootnote, F::Notes, Medium),
        ],
    )
    .more(C::NotesDialog),
    group(
        "Citations & Bibliography",
        "Citation",
        25,
        &[
            Flyout(F::Citation, Large),
            Command(C::SourcesDialog, Medium),
            Flyout(F::CitationStyle, Medium),
            Flyout(F::Bibliography, Medium),
        ],
    ),
    group(
        "Captions",
        "Caption",
        20,
        &[
            Command(C::CaptionDialog, Large),
            Command(C::FiguresDialog, Medium),
            Command(C::CrossReferenceDialog, Medium),
        ],
    ),
    group(
        "Index",
        "Index",
        10,
        &[
            Command(C::IndexEntryDialog, Large),
            Command(C::IndexDialog, Medium),
        ],
    ),
    group(
        "Table of Authorities",
        "Authorities",
        5,
        &[
            Command(C::AuthorityDialog, Large),
            Command(C::AuthoritiesDialog, Medium),
        ],
    ),
];

const MAILINGS: Groups = &[
    group(
        "Create",
        "Envelope",
        30,
        &[
            Command(C::EnvelopeDialog, Large),
            Command(C::LabelDialog, Large),
        ],
    ),
    group(
        "Start Mail Merge",
        "StartMerge",
        40,
        &[
            Flyout(F::StartMerge, Large),
            Flyout(F::Recipients, Large),
            Command(C::RecipientsDialog, Large),
        ],
    ),
    group(
        "Write & Insert Fields",
        "MergeField",
        25,
        &[
            Command(C::HighlightMergeFields, Large),
            Command(C::AddressBlockDialog, Large),
            Command(C::GreetingLineDialog, Large),
            Flyout(F::MergeFields, Large),
            Flyout(F::MergeRules, Medium),
            Command(C::MatchFieldsDialog, Medium),
            Command(C::UpdateLabels, Medium),
        ],
    ),
    group(
        "Preview Results",
        "PreviewMerge",
        20,
        &[
            Command(C::PreviewMerge, Large),
            Row(&[
                Joined(&[
                    Command(C::FirstRecord, Small),
                    Command(C::PreviousRecord, Small),
                ]),
                Number(N::MergeRecord),
                Joined(&[Command(C::NextRecord, Small), Command(C::LastRecord, Small)]),
            ]),
            Command(C::FindRecipientDialog, Medium),
            Command(C::CheckMerge, Medium),
        ],
    ),
    group(
        "Finish",
        "FinishMerge",
        50,
        &[Flyout(F::FinishMerge, Large)],
    ),
];

const REVIEW: Groups = &[
    group(
        "Proofing",
        "Spelling",
        50,
        &[
            Command(C::Spelling, Large),
            Command(C::WordCount, Medium),
            Command(C::LanguageDialog, Medium),
            Check(C::CheckSpelling),
        ],
    ),
    group(
        "Comments",
        "Comments",
        40,
        &[
            Command(C::NewComment, Large),
            Split(C::DeleteComment, F::DeleteComments, Large),
            Command(C::PreviousComment, Medium),
            Command(C::NextComment, Medium),
            Command(C::CommentsPane, Medium),
        ],
    ),
    group(
        "Tracking",
        "TrackChanges",
        30,
        &[
            Command(C::TrackChanges, Large),
            Switch(S::Markup),
            Check(C::ShowComments),
            Command(C::ReviewPane, Medium),
        ],
    ),
    group(
        "Changes",
        "AcceptChange",
        20,
        &[
            Split(C::AcceptChange, F::Accept, Large),
            Split(C::RejectChange, F::Reject, Large),
            Command(C::PreviousChange, Medium),
            Command(C::NextChange, Medium),
        ],
    ),
    group("Compare", "Compare", 5, &[Flyout(F::Compare, Large)]),
    group(
        "Accessibility",
        "Accessibility",
        5,
        &[Command(C::AccessibilityPane, Large)],
    ),
    group(
        "Protect",
        "LockShape",
        5,
        &[
            Command(C::ProtectDialog, Large),
            Command(C::PasswordDialog, Large),
            Command(C::InspectDialog, Large),
        ],
    ),
];

const VIEW: Groups = &[
    group(
        "Views",
        "PrintLayout",
        40,
        &[
            Command(C::ReadView, Large),
            Command(C::PrintView, Large),
            Command(C::WebView, Large),
            Command(C::OutlineView, Medium),
            Command(C::DraftView, Medium),
        ],
    ),
    group(
        "Show",
        "Rulers",
        30,
        &[
            Check(C::ShowRulers),
            Check(C::ShowGridlines),
            Check(C::NavigationPane),
            Check(C::ShowMarks),
            Check(C::ToggleFieldCodes),
            Switch(S::Metric),
        ],
    ),
    group(
        "Zoom",
        "ZoomIn",
        20,
        &[
            Command(C::ZoomIn, Large),
            Command(C::ZoomOut, Large),
            Command(C::Zoom100, Large),
            Command(C::ZoomWholePage, Medium),
            Command(C::ZoomPageWidth, Medium),
            Flyout(F::PageFlow, Medium),
        ],
    ),
    group(
        "Window",
        "SplitWindow",
        15,
        &[Command(C::SplitWindow, Large)],
    ),
    group(
        "Panes",
        "FormatPane",
        10,
        &[
            Command(C::StylesPane, Medium),
            Command(C::CommentsPane, Medium),
            Command(C::ReviewPane, Medium),
            Command(C::RevealPane, Medium),
            Command(C::AccessibilityPane, Medium),
        ],
    ),
    group(
        "Settings",
        "Settings",
        5,
        &[Command(C::OptionsDialog, Large)],
    ),
];

const HEADER: Groups = &[
    group(
        "Header & Footer",
        "Header",
        50,
        &[
            Flyout(F::Header, Large),
            Flyout(F::Footer, Large),
            Flyout(F::PageNumber, Large),
        ],
    ),
    group(
        "Insert",
        "QuickParts",
        40,
        &[
            Command(C::DateDialog, Medium),
            Flyout(F::QuickParts, Medium),
            Command(C::InsertPicture, Medium),
        ],
    ),
    group(
        "Navigation",
        "NavigationPane",
        30,
        &[
            Command(C::EditHeader, Medium),
            Command(C::EditFooter, Medium),
            Command(C::LinkToPrevious, Medium),
        ],
    ),
    group(
        "Options",
        "Settings",
        20,
        &[Check(C::DifferentFirstPage), Check(C::DifferentOddEven)],
    ),
    group(
        "Position",
        "ObjectPosition",
        10,
        &[Number(N::HeaderDistance), Number(N::FooterDistance)],
    ),
    group("Close", "Close", 60, &[Command(C::CloseHeader, Large)]),
];

const TABLE_DESIGN: Groups = &[
    group(
        "Table Style Options",
        "Table",
        20,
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
        30,
        &[Gallery(F::TableStyles)],
    ),
    group(
        "Borders",
        "Borders",
        40,
        &[Color(F::CellShading, Large), Flyout(F::Borders, Large)],
    )
    .more(C::BordersDialog),
];

const TABLE_LAYOUT: Groups = &[
    group(
        "Table",
        "Table",
        30,
        &[
            Flyout(F::SelectCells, Medium),
            Check(C::ShowGridlines),
            Command(C::TableDialog, Medium),
        ],
    ),
    group(
        "Draw",
        "DrawTable",
        10,
        &[Command(C::DrawTable, Large), Command(C::EraseTable, Large)],
    ),
    group(
        "Rows & Columns",
        "InsertRowBelow",
        60,
        &[
            Flyout(F::DeleteCells, Large),
            Command(C::InsertRowAbove, Medium),
            Command(C::InsertRowBelow, Medium),
            Command(C::InsertColumnLeft, Medium),
            Command(C::InsertColumnRight, Medium),
        ],
    )
    .more(C::InsertCellsDialog),
    group(
        "Merge",
        "MergeCells",
        50,
        &[
            Command(C::MergeCells, Medium),
            Command(C::SplitCellsDialog, Medium),
            Command(C::SplitTable, Medium),
        ],
    ),
    group(
        "Cell Size",
        "TableProperties",
        40,
        &[
            Number(N::RowHeight),
            Number(N::ColumnWidth),
            Flyout(F::FitTable, Medium),
            Command(C::DistributeRows, Medium),
            Command(C::DistributeColumns, Medium),
        ],
    ),
    group(
        "Alignment",
        "TextMiddle",
        20,
        &[
            Command(C::CellTop, Medium),
            Command(C::CellMiddle, Medium),
            Command(C::CellBottom, Medium),
            Command(C::TextDirection, Medium),
        ],
    ),
    group(
        "Data",
        "Sort",
        25,
        &[
            Command(C::SortDialog, Medium),
            Command(C::RepeatHeader, Medium),
            Command(C::TableToText, Medium),
            Command(C::FormulaDialog, Medium),
        ],
    ),
];

const SIZE: Items = &[
    Number(N::ObjectHeight),
    Number(N::ObjectWidth),
    Command(C::AltTextDialog, Medium),
];

const PICTURE: Groups = &[
    group(
        "Adjust",
        "Corrections",
        20,
        &[
            Flyout(F::PictureCorrections, Medium),
            Flyout(F::PictureColor, Medium),
            Flyout(F::PictureTransparency, Medium),
            Command(C::ChangePicture, Medium),
        ],
    ),
    group(
        "Picture Styles",
        "QuickStyles",
        30,
        &[
            Gallery(F::PictureStyles),
            Color(F::PictureBorder, Medium),
            Flyout(F::PictureEffects, Medium),
        ],
    )
    .more(C::FormatPane),
    group("Arrange", "Arrange", 10, ARRANGE),
    group(
        "Size",
        "Crop",
        40,
        &[
            Command(C::Crop, Large),
            Number(N::ObjectHeight),
            Number(N::ObjectWidth),
            Command(C::AltTextDialog, Medium),
        ],
    )
    .more(C::ObjectDialog),
];

const SHAPE: Groups = &[
    group(
        "Insert Shapes",
        "Shapes",
        20,
        &[
            Flyout(F::Shapes, Large),
            Flyout(F::ChangeShape, Medium),
            Flyout(F::TextBox, Medium),
        ],
    ),
    group(
        "Shape Styles",
        "QuickStyles",
        30,
        &[
            Gallery(F::ShapeStyles),
            Color(F::ShapeFill, Medium),
            Color(F::ShapeOutline, Medium),
            Flyout(F::ShapeEffects, Medium),
        ],
    )
    .more(C::FormatPane),
    group("Arrange", "Arrange", 10, ARRANGE),
    group("Size", "TableProperties", 40, SIZE).more(C::ObjectDialog),
];

const CHART_DESIGN: Groups = &[
    group(
        "Chart Layouts",
        "ChartLayout",
        40,
        &[
            Flyout(F::ChartElements, Large),
            Flyout(F::ChartLayouts, Large),
        ],
    ),
    group(
        "Chart Styles",
        "ChartStyles",
        30,
        &[Flyout(F::ChartColors, Large), Gallery(F::ChartStyles)],
    ),
    group(
        "Data",
        "ChartData",
        50,
        &[
            Command(C::SwitchRowColumn, Large),
            Command(C::EditChartData, Large),
        ],
    ),
    group("Type", "ChartType", 20, &[Flyout(F::ChartKinds, Large)]),
];

const CHART_FORMAT: Groups = &[
    group(
        "Current Selection",
        "SelectObjects",
        30,
        &[Flyout(F::ChartParts, Large), Command(C::FormatPane, Medium)],
    ),
    group(
        "Shape Styles",
        "QuickStyles",
        20,
        &[
            Color(F::ShapeFill, Medium),
            Color(F::ShapeOutline, Medium),
            Flyout(F::ShapeEffects, Medium),
        ],
    )
    .more(C::FormatPane),
    group("Arrange", "Arrange", 10, ARRANGE),
    group("Size", "TableProperties", 40, SIZE).more(C::ObjectDialog),
];

const DIAGRAM_DESIGN: Groups = &[
    group(
        "Create Graphic",
        "Shapes",
        40,
        &[
            Split(C::AddNodeAfter, F::AddNode, Large),
            Command(C::DiagramTextPane, Medium),
            Command(C::NodePicture, Medium),
            Flyout(F::DiagramBranch, Medium),
            Command(C::PromoteNode, Medium),
            Command(C::DemoteNode, Medium),
            Command(C::ReverseDiagram, Medium),
            Command(C::MoveNodeUp, Medium),
            Command(C::MoveNodeDown, Medium),
        ],
    ),
    group("Layouts", "SmartArt", 30, &[Gallery(F::DiagramLayouts)]),
    group(
        "SmartArt Styles",
        "QuickStyles",
        20,
        &[Flyout(F::DiagramColors, Large), Gallery(F::DiagramStyles)],
    ),
    group(
        "Reset",
        "ResetSlide",
        10,
        &[Command(C::ResetDiagram, Large)],
    ),
];

/// A graphic is arranged as other objects are.
const DIAGRAM_FORMAT: Groups = &[
    group("Arrange", "Arrange", 10, ARRANGE),
    group("Size", "TableProperties", 40, SIZE).more(C::ObjectDialog),
];

const EQUATION: Groups = &[
    group(
        "Tools",
        "Equation",
        40,
        &[
            Flyout(F::Equation, Large),
            Command(C::EquationPane, Medium),
            Command(C::EquationText, Medium),
            Command(C::EquationDisplay, Medium),
        ],
    ),
    group(
        "Conversions",
        "EquationProfessional",
        20,
        &[
            Command(C::EquationProfessional, Medium),
            Command(C::EquationLinear, Medium),
        ],
    ),
    group(
        "Symbols and Structures",
        "Symbol",
        50,
        &[
            Flyout(F::EquationStructures, Large),
            Flyout(F::EquationSymbols, Large),
        ],
    ),
    group(
        "Matrix",
        "Table",
        10,
        &[
            Command(C::InsertEquationRow, Medium),
            Command(C::InsertEquationColumn, Medium),
            Command(C::DeleteEquationRow, Medium),
            Command(C::DeleteEquationColumn, Medium),
        ],
    ),
];

const OUTLINING: Groups = &[
    group(
        "Outline Tools",
        "OutlineView",
        40,
        &[
            Flyout(F::OutlineLevel, Large),
            Command(C::PromoteToHeading1, Medium),
            Command(C::Promote, Medium),
            Command(C::Demote, Medium),
            Command(C::DemoteToBody, Medium),
            Command(C::MoveParagraphUp, Medium),
            Command(C::MoveParagraphDown, Medium),
            Command(C::ExpandHeading, Medium),
            Command(C::CollapseHeading, Medium),
        ],
    ),
    group(
        "Show",
        "MultilevelList",
        30,
        &[
            Flyout(F::ShownLevels, Large),
            Check(C::ShowOutlineFormat),
            Check(C::ShowFirstLines),
        ],
    ),
    group("Close", "Close", 50, &[Command(C::CloseOutline, Large)]),
];

const TABS: &[Tab<Word>] = &[
    tab("home", "Home", "H", HOME),
    tab("insert", "Insert", "N", INSERT),
    tab("draw", "Draw", "JI", DRAW),
    tab("design", "Design", "G", DESIGN),
    tab("layout", "Layout", "P", LAYOUT),
    tab("references", "References", "S", REFERENCES),
    tab("mailings", "Mailings", "M", MAILINGS),
    tab("review", "Review", "R", REVIEW),
    tab("view", "View", "W", VIEW),
    tab("outline", "Outlining", "JU", OUTLINING).of(Context::Outline),
    tab("header", "Header & Footer", "JH", HEADER).of(Context::Header),
    tab("table-design", "Table Design", "JT", TABLE_DESIGN).of(Context::Table),
    tab("table-layout", "Table Layout", "JL", TABLE_LAYOUT).of(Context::Table),
    tab("picture", "Picture Format", "JP", PICTURE).of(Context::Picture),
    tab("shape", "Shape Format", "JD", SHAPE).of(Context::Shape),
    tab("chart-design", "Chart Design", "JC", CHART_DESIGN).of(Context::Chart),
    tab("chart", "Chart Format", "JA", CHART_FORMAT).of(Context::Chart),
    tab("diagram-design", "SmartArt Design", "JS", DIAGRAM_DESIGN).of(Context::Diagram),
    tab("diagram", "SmartArt Format", "JO", DIAGRAM_FORMAT).of(Context::Diagram),
    tab("equation", "Equation", "JE", EQUATION).of(Context::Equation),
];

/// The ribbon of the application.
pub const RIBBON: Table<Word> = Table {
    contexts: &[
        Context::Outline,
        Context::Header,
        Context::Table,
        Context::Picture,
        Context::Shape,
        Context::Chart,
        Context::Diagram,
        Context::Equation,
    ],
    tabs: TABS,
    quick: &[C::Save, C::Undo, C::Redo],
};
