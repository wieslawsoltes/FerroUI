//! The commands of the editor that need nothing else to run, or only a dialog. Menus, the ribbon
//! and the keys all run the same ones.

use crate::canvas::{Arrangement, WordCanvas, WordTool};
use crate::characters;
use crate::charts;
use crate::clipboard::PasteOption;
use crate::diagrams;
use crate::dialogs::WrapStyle;
use crate::panes::WordPane;
use crate::session::WordView;
use crate::word_editor::ZoomMode;
use ferroui_base::input::{Key, KeyEventArgs, KeyGesture, KeyModifiers};
use ferroui_openxml_diagram::NodePlace;
use ferroui_word_layout::equations::LetterStyle;
use ferroui_word_model::chars;
use ferroui_word_model::edit::{next_size, Action, Editor, Format, Selection, Toggle};
use ferroui_word_model::merge::MergeKind;
use ferroui_word_model::{
    AbstractList, CellProps, ControlCheck, ControlDate, ControlKind, ControlList, Drawing,
    FormKind, Justification, LineRule, Measure, NumberFormat, ParagraphProps, ProtectionKind,
    RunProps, SectionStart, TableLayout, TextDirection, UnderlineKind, VerticalAlign,
    VerticalPosition,
};
use std::sync::Arc;

/// The key for commands, which is another one on a Mac.
const C: u8 = 1;
const S: u8 = 2;
const A: u8 = 4;

macro_rules! commands {
    ($($(#[$doc:meta])* $name:ident = $text:literal $(, $modifiers:expr, $key:ident)?;)*) => {
        /// What can be done with the document or its view.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum WordCommand {
            $($(#[$doc])* $name,)*
        }

        impl WordCommand {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            /// The name for menus and tips.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$name => $text,)*
                }
            }

            /// The identifier of the command, for the items of a ribbon.
            pub fn id(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name),)*
                }
            }

            fn keys(self) -> Option<(u8, Key)> {
                match self {
                    $($(Self::$name => Some(($modifiers, Key::$key)),)?)*
                    #[allow(unreachable_patterns)] // Every command would have keys.
                    _ => None,
                }
            }
        }
    };
}

commands! {
    New = "New";
    Open = "Open", C, O;
    Save = "Save", C, S;
    SaveAs = "Save As", 0, F12;
    Print = "Print", C, P;
    ExportPdf = "Export to PDF";
    Undo = "Undo", C, Z;
    Redo = "Redo", C, Y;
    Repeat = "Repeat", 0, F4;
    Cut = "Cut", C, X;
    Copy = "Copy", C, C;
    Paste = "Paste", C, V;
    PasteText = "Keep Text Only", C | S, V;
    PasteSource = "Keep Source Formatting";
    PasteMerge = "Merge Formatting";
    CopyFormat = "Copy Formatting", C | S, C;
    PasteFormat = "Paste Formatting", C | A, V;
    /// Gives the format of the selected text to the next one that is selected.
    FormatPainter = "Format Painter";
    SelectAll = "Select All", C, A;
    SelectSimilar = "Select Text with Similar Formatting";

    Bold = "Bold", C, B;
    Italic = "Italic", C, I;
    Underline = "Underline", C, U;
    DoubleUnderline = "Double Underline", C | S, D;
    WordUnderline = "Underline Words Only", C | S, W;
    Strike = "Strikethrough";
    DoubleStrike = "Double Strikethrough";
    Subscript = "Subscript", C, OemPlus;
    Superscript = "Superscript", C | S, OemPlus;
    SmallCaps = "Small Caps", C | S, K;
    AllCaps = "All Caps", C | S, A;
    Hidden = "Hidden", C | S, H;
    GrowFont = "Increase Font Size", C | S, OemPeriod;
    ShrinkFont = "Decrease Font Size", C | S, OemComma;
    GrowFontPoint = "Increase Font Size by One Point", C, OemCloseBrackets;
    ShrinkFontPoint = "Decrease Font Size by One Point", C, OemOpenBrackets;
    ChangeCase = "Change Case", S, F3;
    ClearTextFormat = "Clear Character Formatting", C, Space;
    ClearFormat = "Clear All Formatting";

    AlignLeft = "Align Left", C, L;
    AlignCenter = "Center", C, E;
    AlignRight = "Align Right", C, R;
    Justify = "Justify", C, J;
    Distribute = "Distributed", C | S, J;
    LeftToRight = "Left-to-Right Text Direction";
    RightToLeft = "Right-to-Left Text Direction";
    SingleSpacing = "Single Spacing", C, D1;
    OneAndHalfSpacing = "1.5 Lines Spacing", C, D5;
    DoubleSpacing = "Double Spacing", C, D2;
    SpaceBefore = "Space Before Paragraph", C, D0;
    Indent = "Increase Indent", C, M;
    Outdent = "Decrease Indent", C | S, M;
    HangingIndent = "Hanging Indent", C, T;
    RemoveHangingIndent = "Remove Hanging Indent", C | S, T;
    ResetParagraph = "Clear Paragraph Formatting", C, Q;
    Bullets = "Bullets", C | S, L;
    Numbering = "Numbering";
    RemoveList = "Remove List";
    RestartList = "Restart at 1";
    ContinueList = "Continue Numbering";
    MoveParagraphUp = "Move Up", A | S, Up;
    MoveParagraphDown = "Move Down", A | S, Down;
    Promote = "Promote", A | S, Left;
    Demote = "Demote", A | S, Right;
    PromoteToHeading1 = "Promote to Heading 1";
    DemoteToBody = "Demote to Body Text";
    ExpandHeading = "Expand", A | S, OemPlus;
    CollapseHeading = "Collapse", A | S, OemMinus;
    ExpandAllHeadings = "Expand All Headings", A | S, A;
    CollapseAllHeadings = "Collapse All Headings";

    NormalStyle = "Normal", C | S, N;
    Heading1 = "Heading 1", C | A, D1;
    Heading2 = "Heading 2", C | A, D2;
    Heading3 = "Heading 3", C | A, D3;

    LineBreak = "Line Break";
    PageBreak = "Page Break", C, Enter;
    BlankPage = "Blank Page";
    ColumnBreak = "Column Break", C | S, Enter;
    SectionNextPage = "Next Page";
    SectionContinuous = "Continuous";
    SectionEvenPage = "Even Page";
    SectionOddPage = "Odd Page";
    NonBreakingSpace = "Nonbreaking Space", C | S, Space;
    NonBreakingHyphen = "Nonbreaking Hyphen", C | S, OemMinus;
    OptionalHyphen = "Optional Hyphen", C, OemMinus;

    Footnote = "Insert Footnote", C | A, F;
    Endnote = "Insert Endnote", C | A, D;
    NextFootnote = "Next Footnote";
    PreviousFootnote = "Previous Footnote";

    NewComment = "New Comment", C | A, M;
    DeleteComment = "Delete Comment";
    DeleteAllComments = "Delete All Comments in Document";
    NextComment = "Next Comment";
    PreviousComment = "Previous Comment";
    TrackChanges = "Track Changes", C | S, E;
    AcceptChange = "Accept Change";
    RejectChange = "Reject Change";
    AcceptAllChanges = "Accept All Changes";
    RejectAllChanges = "Reject All Changes";
    NextChange = "Next Change";
    PreviousChange = "Previous Change";

    UpdateFields = "Update Field", 0, F9;
    UpdateAllFields = "Update All Fields";
    ToggleFieldCodes = "Field Codes", A, F9;
    UnlinkFields = "Convert Fields to Text", C | S, F9;

    InsertRowAbove = "Insert Above";
    InsertRowBelow = "Insert Below";
    InsertColumnLeft = "Insert Left";
    InsertColumnRight = "Insert Right";
    DeleteRows = "Delete Rows";
    DeleteColumns = "Delete Columns";
    DeleteTable = "Delete Table";
    MergeCells = "Merge Cells";
    SplitTable = "Split Table";
    DistributeRows = "Distribute Rows";
    DistributeColumns = "Distribute Columns";
    FitContents = "AutoFit Contents";
    FitWindow = "AutoFit Window";
    FixColumns = "Fixed Column Width";
    CellTop = "Align Top";
    CellMiddle = "Align Middle";
    CellBottom = "Align Bottom";
    TextDirection = "Text Direction";
    SelectCell = "Select Cell";
    SelectRow = "Select Row";
    SelectColumn = "Select Column";
    SelectTable = "Select Table";
    RepeatHeader = "Repeat Header Rows";
    HeaderRow = "Header Row";
    TotalRow = "Total Row";
    BandedRows = "Banded Rows";
    FirstColumn = "First Column";
    LastColumn = "Last Column";
    BandedColumns = "Banded Columns";
    TableToText = "Convert to Text";
    DrawTable = "Draw Table";
    EraseTable = "Eraser";

    DrawPen = "Pen";
    DrawHighlighter = "Highlighter";
    EraseInk = "Eraser";
    EndDrawing = "Select";
    DeleteAllInk = "Delete All Ink";

    EditHeader = "Edit Header";
    EditFooter = "Edit Footer";
    CloseHeader = "Close Header and Footer";
    DifferentFirstPage = "Different First Page";
    DifferentOddEven = "Different Odd & Even Pages";
    LinkToPrevious = "Link to Previous";

    ShowMarks = "Show All Formatting Marks", C | S, D8;
    ShowGridlines = "View Gridlines";
    SplitWindow = "Split", C | A, S;
    NextPane = "Next Pane", 0, F6;
    ShowRulers = "Ruler";
    ShowComments = "Show Comments";
    ZoomIn = "Zoom In";
    ZoomOut = "Zoom Out";
    Zoom100 = "100%";
    ZoomPageWidth = "Page Width";
    ZoomWholePage = "Whole Page";
    PrintView = "Print Layout";
    WebView = "Web Layout";
    DraftView = "Draft";
    ReadView = "Read Mode";
    OutlineView = "Outline";
    CloseOutline = "Close Outline View";
    ShowFirstLines = "Show First Line Only", A | S, L;
    ShowOutlineFormat = "Show Text Formatting";

    BringForward = "Bring Forward";
    BringToFront = "Bring to Front";
    SendBackward = "Send Backward";
    SendToBack = "Send to Back";
    Crop = "Crop";
    WrapInline = "In Line with Text";
    WrapSquare = "Square";
    WrapTight = "Tight";
    WrapThrough = "Through";
    WrapTopBottom = "Top and Bottom";
    WrapBehind = "Behind Text";
    WrapFront = "In Front of Text";
    RotateRight = "Rotate Right 90\u{B0}";
    RotateLeft = "Rotate Left 90\u{B0}";
    FlipHorizontal = "Flip Horizontal";
    FlipVertical = "Flip Vertical";
    GroupObjects = "Group";
    UngroupObjects = "Ungroup";
    AlignObjectsLeft = "Align Left";
    AlignObjectsCenter = "Align Center";
    AlignObjectsRight = "Align Right";
    AlignObjectsTop = "Align Top";
    AlignObjectsMiddle = "Align Middle";
    AlignObjectsBottom = "Align Bottom";
    DistributeHorizontally = "Distribute Horizontally";
    DistributeVertically = "Distribute Vertically";
    SelectionPane = "Selection Pane", A, F10;
    ChangePicture = "Change Picture";
    SaveAsPicture = "Save as Picture";
    InsertPicture = "Picture from File";
    /// Embeds a file of any kind.
    InsertObject = "Object";
    /// Puts the text of another document at the caret.
    InsertFile = "Text from File";
    SaveObject = "Save Object As";
    ReplaceObject = "Replace Object";
    ObjectDialog = "Size and Position";
    FormatPane = "Format";
    EditChartData = "Edit Data";
    SwitchRowColumn = "Switch Row/Column";
    AltTextDialog = "Edit Alt Text";

    AddNodeAfter = "Add Shape After";
    AddNodeBefore = "Add Shape Before";
    AddNodeAbove = "Add Shape Above";
    AddNodeBelow = "Add Shape Below";
    AddAssistant = "Add Assistant";
    PromoteNode = "Promote";
    DemoteNode = "Demote";
    MoveNodeUp = "Move Up";
    MoveNodeDown = "Move Down";
    NodePicture = "Picture of the Shape";
    ReverseDiagram = "Right to Left";
    ResetDiagram = "Reset Graphic";
    DiagramTextPane = "Text Pane";

    RichTextControl = "Rich Text Content Control";
    TextControl = "Plain Text Content Control";
    PictureControl = "Picture Content Control";
    CheckBoxControl = "Check Box Content Control";
    ComboBoxControl = "Combo Box Content Control";
    DropDownControl = "Drop-Down List Content Control";
    DateControl = "Date Picker Content Control";
    TextFormField = "Text Form Field";
    CheckBoxFormField = "Check Box Form Field";
    DropDownFormField = "Drop-Down Form Field";
    ShadeFormFields = "Form Field Shading";
    ResetFormFields = "Reset Form Fields";
    RepeatingControl = "Repeating Section Content Control";
    RepeatItem = "Insert Item After";
    RemoveItem = "Delete Item";
    MappingPane = "XML Mapping";
    OpenLink = "Open Link";
    RemoveControl = "Remove Content Control";
    ControlDialog = "Content Control Properties";

    Find = "Find", C, F;
    FindNext = "Next Result", S, F4;
    FindPrevious = "Previous Result";
    Replace = "Replace", C, H;
    GoTo = "Go To", C, G;
    FontDialog = "Font", C, D;
    ParagraphDialog = "Paragraph";
    TabsDialog = "Tabs";
    PageSetupDialog = "Page Setup";
    ColumnsDialog = "Columns";
    LineNumbersDialog = "Line Numbers";
    PageNumberDialog = "Format Page Numbers";
    PageBordersDialog = "Page Borders";
    WatermarkDialog = "Watermark";
    BordersDialog = "Borders and Shading";
    InsertTableDialog = "Insert Table";
    TableDialog = "Table Properties";
    NewTableStyleDialog = "New Table Style";
    ModifyTableStyleDialog = "Modify Table Style";
    SplitCellsDialog = "Split Cells";
    InsertCellsDialog = "Insert Cells";
    DeleteCellsDialog = "Delete Cells";
    SortDialog = "Sort";
    TextToTableDialog = "Convert Text to Table";
    LinkDialog = "Link", C, K;
    RemoveLink = "Remove Link";
    BookmarkDialog = "Bookmark", C | S, F5;
    CrossReferenceDialog = "Cross-reference";
    CaptionDialog = "Insert Caption";
    SymbolDialog = "Symbol";
    FieldDialog = "Field";
    FormFieldDialog = "Form Field Options";
    FormulaDialog = "Formula";
    DateDialog = "Date and Time";
    DropCapDialog = "Drop Cap";
    PhoneticDialog = "Phonetic Guide";
    EncloseDialog = "Enclose Characters";
    CombineCharactersDialog = "Combine Characters";
    TwoLinesDialog = "Two Lines in One";
    LevelTextDialog = "Horizontal in Vertical";
    FitTextDialog = "Fit Text";
    ContentsDialog = "Table of Contents";
    FiguresDialog = "Insert Table of Figures";
    IndexDialog = "Insert Index";
    IndexEntryDialog = "Mark Entry", A | S, X;
    SourceDialog = "Add New Source";
    PlaceholderDialog = "Add New Placeholder";
    SourcesDialog = "Manage Sources";
    CitationDialog = "Edit Citation";
    AuthorityDialog = "Mark Citation", A | S, I;
    AuthoritiesDialog = "Insert Table of Authorities";
    EnvelopeDialog = "Envelopes";
    LabelDialog = "Labels";
    /// A list of people that is typed here.
    NewRecipientsDialog = "Type a New List";
    RecipientsFromFile = "Use an Existing List";
    /// The list that the document names.
    RecipientsOfDocument = "Use the List of the Document";
    RecipientsDialog = "Edit Recipient List", A | S, E;
    HighlightMergeFields = "Highlight Merge Fields";
    AddressBlockDialog = "Address Block";
    GreetingLineDialog = "Greeting Line";
    MatchFieldsDialog = "Match Fields";
    UpdateLabels = "Update Labels";
    /// A rule: a text that depends on the record.
    IfRuleDialog = "If\u{2026}Then\u{2026}Else";
    /// What is behind it is filled from the next record.
    NextRecordRule = "Next Record";
    NextRecordIfDialog = "Next Record If";
    SkipRecordIfDialog = "Skip Record If";
    AskDialog = "Ask";
    FillInDialog = "Fill-in";
    SetBookmarkDialog = "Set Bookmark";
    MergeRecordNumber = "Merge Record #";
    MergeSequenceNumber = "Merge Sequence #";
    /// Shows what is in the list in the place of the names of its columns.
    PreviewMerge = "Preview Results";
    FirstRecord = "First Record";
    PreviousRecord = "Previous Record";
    NextRecord = "Next Record";
    LastRecord = "Last Record";
    FindRecipientDialog = "Find Recipient";
    CheckMerge = "Check for Errors", A | S, K;
    MergeToDocumentDialog = "Edit Individual Documents", A | S, N;
    MergeToPrinterDialog = "Print Documents", A | S, M;
    MergeToPdfDialog = "Export Documents to PDF";
    NotesDialog = "Footnotes and Endnotes";
    BulletDialog = "Define New Bullet";
    NumberDialog = "Define New Number Format";
    MultilevelDialog = "Define New Multilevel List";
    NumberValueDialog = "Set Numbering Value";
    NewStyleDialog = "New Style";
    PageColorDialog = "Fill Effects";
    Spelling = "Spelling", 0, F7;
    CheckSpelling = "Check Spelling as You Type";
    LanguageDialog = "Set Proofing Language";
    WordCount = "Word Count", C | S, G;
    PropertiesDialog = "Properties";
    ProtectDialog = "Restrict Editing";
    InspectDialog = "Inspect Document";
    PasswordDialog = "Encrypt with Password";
    CompareDialog = "Compare";
    CombineDialog = "Combine";
    OptionsDialog = "Options";
    InsertEquation = "Equation", A, OemPlus;
    EquationDisplay = "Display on Its Own Line";
    EquationText = "Normal Text";
    EquationProfessional = "Professional";
    EquationLinear = "Linear";
    InsertEquationRow = "Insert Row Below";
    InsertEquationColumn = "Insert Column Right";
    DeleteEquationRow = "Delete Row";
    DeleteEquationColumn = "Delete Column";
    EquationPane = "Equation Tools";
    StylesPane = "Styles", C | A | S, S;
    NavigationPane = "Navigation Pane";
    CommentsPane = "Comments";
    ReviewPane = "Reviewing Pane";
    AccessibilityPane = "Check Accessibility";
    RevealPane = "Reveal Formatting", S, F1;
}

/// Whether a command can run now, and whether what it turns on is on.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CommandState {
    pub is_enabled: bool,
    pub is_checked: bool,
}

impl WordCommand {
    /// The command with an identifier.
    pub fn from_id(id: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|command| command.id() == id)
    }

    /// The name in a menu, which says when a dialog follows.
    pub fn menu_name(self) -> String {
        if self.asks() {
            format!("{}\u{2026}", self.name())
        } else {
            self.name().to_owned()
        }
    }

    /// The icon of the command, for [`OfficeIcon`](ferroui_controls_office::OfficeIcon) and
    /// [`icon_text`](ferroui_controls_office::icon_text). It is empty for commands that are best
    /// read.
    pub fn icon(self) -> &'static str {
        use WordCommand as Is;
        let name = match self {
            Is::SplitTable => "SplitTable",
            Is::LinkToPrevious => "LinkToPrevious",
            Is::EquationText => "EquationText",
            Is::InsertEquationRow => "InsertRowBelow",
            Is::InsertEquationColumn => "InsertColumnRight",
            Is::DeleteEquationRow => "DeleteRows",
            Is::DeleteEquationColumn => "DeleteColumns",
            Is::CopyFormat | Is::PasteFormat => "FormatPainter",
            Is::AlignLeft => "AlignTextLeft",
            Is::AlignCenter => "AlignTextCenter",
            Is::AlignRight => "AlignTextRight",
            Is::Justify => "JustifyText",
            Is::Distribute => "DistributeText",
            Is::Strike => "Strikethrough",
            Is::GrowFontPoint => "GrowFont",
            Is::ShrinkFontPoint => "ShrinkFont",
            Is::ClearFormat | Is::ClearTextFormat => "ClearFormatting",
            Is::Indent => "IncreaseIndent",
            Is::Outdent => "DecreaseIndent",
            Is::SingleSpacing | Is::OneAndHalfSpacing | Is::DoubleSpacing => "LineSpacing",
            Is::MoveParagraphUp => "MoveUp",
            Is::MoveParagraphDown => "MoveDown",
            Is::Promote => "DecreaseIndent",
            Is::Demote => "IncreaseIndent",
            Is::PromoteToHeading1 => "Styles",
            Is::DemoteToBody => "Paragraph",
            Is::ExpandHeading | Is::ExpandAllHeadings => "ZoomIn",
            Is::CollapseHeading | Is::CollapseAllHeadings => "ZoomOut",
            Is::SectionNextPage
            | Is::SectionContinuous
            | Is::SectionEvenPage
            | Is::SectionOddPage => "SectionBreak",
            Is::ColumnBreak => "TextColumns",
            Is::NextFootnote | Is::PreviousFootnote | Is::NotesDialog => "Footnote",
            Is::AcceptAllChanges => "AcceptChange",
            Is::RejectAllChanges => "RejectChange",
            Is::UpdateFields | Is::UpdateAllFields => "Update",
            Is::ToggleFieldCodes | Is::UnlinkFields | Is::FieldDialog => "Field",
            Is::CheckSpelling => "Spelling",
            Is::LanguageDialog => "Language",
            Is::FitContents | Is::FitWindow | Is::FixColumns => "FitTable",
            Is::CellTop => "TextTop",
            Is::CellMiddle => "TextMiddle",
            Is::CellBottom => "TextBottom",
            Is::SelectCell | Is::SelectRow | Is::SelectColumn => "SelectTable",
            Is::EraseTable | Is::EraseInk => "Eraser",
            Is::DrawPen => "Pen",
            Is::DrawHighlighter => "Highlight",
            Is::EndDrawing => "SelectObjects",
            Is::DeleteAllInk => "DeleteInk",
            Is::GroupObjects => "Group",
            Is::UngroupObjects => "Ungroup",
            Is::AlignObjectsLeft => "AlignLeft",
            Is::AlignObjectsCenter => "AlignCenter",
            Is::AlignObjectsRight => "AlignRight",
            Is::AlignObjectsTop => "AlignTop",
            Is::AlignObjectsMiddle => "AlignMiddle",
            Is::AlignObjectsBottom => "AlignBottom",
            Is::EditHeader => "Header",
            Is::EditFooter => "Footer",
            Is::CloseHeader => "Close",
            Is::ShowGridlines => "Gridlines",
            Is::SplitWindow => "SplitWindow",
            Is::ShowRulers => "Rulers",
            Is::ShowComments | Is::CommentsPane => "Comments",
            Is::ObjectDialog => "ObjectPosition",
            Is::FormatPane => "FormatPane",
            Is::EditChartData => "ChartData",
            Is::SwitchRowColumn => "ChartSwitch",
            Is::AltTextDialog => "Info",
            Is::SaveAsPicture | Is::SaveObject => "SaveAs",
            Is::ReplaceObject => "InsertObject",
            Is::InsertFile => "InsertText",
            Is::AddNodeAfter
            | Is::AddNodeBefore
            | Is::AddNodeAbove
            | Is::AddNodeBelow
            | Is::AddAssistant => "Shapes",
            Is::PromoteNode => "DecreaseIndent",
            Is::DemoteNode => "IncreaseIndent",
            Is::MoveNodeUp => "MoveUp",
            Is::MoveNodeDown => "MoveDown",
            Is::NodePicture => "InsertPicture",
            Is::ReverseDiagram => "RightToLeft",
            Is::ResetDiagram => "ResetSlide",
            Is::DiagramTextPane => "OutlineView",
            Is::PictureControl => "InsertPicture",
            Is::DateControl | Is::DateDialog => "InsertDate",
            Is::TextFormField => "TextControl",
            Is::CheckBoxFormField => "CheckBoxControl",
            Is::DropDownFormField => "DropDownControl",
            Is::FormulaDialog => "InsertFunction",
            Is::ShadeFormFields | Is::FormFieldDialog => "HighlightFields",
            Is::ResetFormFields => "Undo",
            Is::RemoveControl => "Delete",
            Is::ControlDialog | Is::OptionsDialog => "Settings",
            Is::OpenLink | Is::LinkDialog => "InsertLink",
            Is::ExportPdf => "Export",
            Is::BlankPage => "Page",
            Is::Zoom100 => "ZoomTo100",
            Is::ZoomPageWidth => "PageWidth",
            Is::ZoomWholePage => "OnePage",
            Is::PrintView => "PrintLayout",
            Is::WebView => "WebLayout",
            Is::ReadView => "ReadMode",
            Is::DraftView => "DraftView",
            Is::OutlineView => "OutlineView",
            Is::CloseOutline => "Close",
            Is::FindNext | Is::FindPrevious => "Find",
            Is::GoTo => "CrossReference",
            Is::FontDialog => "Font",
            Is::ParagraphDialog | Is::TabsDialog => "Paragraph",
            Is::PageSetupDialog => "PageMargins",
            Is::ColumnsDialog => "TextColumns",
            Is::LineNumbersDialog => "LineNumbers",
            Is::PageNumberDialog => "PageNumber",
            Is::PageBordersDialog => "PageBorders",
            Is::WatermarkDialog => "Watermark",
            Is::BordersDialog => "Borders",
            Is::InsertTableDialog => "Table",
            Is::TableDialog => "TableProperties",
            Is::SplitCellsDialog => "SplitCells",
            Is::SortDialog => "Sort",
            Is::TextToTableDialog => "TextToTable",
            Is::BookmarkDialog => "Bookmark",
            Is::CrossReferenceDialog => "CrossReference",
            Is::CaptionDialog | Is::FiguresDialog => "Caption",
            Is::SymbolDialog => "Symbol",
            Is::DropCapDialog => "DropCap",
            Is::PhoneticDialog => "PhoneticGuide",
            Is::EncloseDialog => "EncloseCharacters",
            Is::CombineCharactersDialog => "CombineCharacters",
            Is::TwoLinesDialog => "TwoLinesInOne",
            Is::LevelTextDialog => "TextDirection",
            Is::FitTextDialog => "CharacterSpacing",
            Is::ContentsDialog => "Contents",
            Is::IndexDialog => "Index",
            Is::IndexEntryDialog => "IndexEntry",
            Is::SourceDialog | Is::PlaceholderDialog | Is::CitationDialog => "Citation",
            Is::SourcesDialog => "Sources",
            Is::AuthorityDialog => "Authority",
            Is::AuthoritiesDialog => "Authorities",
            Is::EnvelopeDialog => "Envelope",
            Is::LabelDialog => "Labels",
            Is::NewRecipientsDialog | Is::RecipientsFromFile | Is::RecipientsOfDocument => {
                "Recipients"
            }
            Is::RecipientsDialog => "EditRecipients",
            Is::HighlightMergeFields => "HighlightFields",
            Is::AddressBlockDialog => "AddressBlock",
            Is::GreetingLineDialog => "GreetingLine",
            Is::MatchFieldsDialog => "MatchFields",
            Is::UpdateLabels => "UpdateLabels",
            Is::IfRuleDialog | Is::NextRecordIfDialog | Is::SkipRecordIfDialog => "MergeRules",
            Is::NextRecordRule | Is::AskDialog | Is::FillInDialog => "MergeRules",
            Is::SetBookmarkDialog => "Bookmark",
            Is::MergeRecordNumber | Is::MergeSequenceNumber => "MergeField",
            Is::PreviewMerge => "PreviewMerge",
            Is::FirstRecord => "FirstRecord",
            Is::PreviousRecord => "PreviousRecord",
            Is::NextRecord => "NextRecord",
            Is::LastRecord => "LastRecord",
            Is::FindRecipientDialog => "FindRecipient",
            Is::CheckMerge => "CheckMerge",
            Is::MergeToDocumentDialog | Is::MergeToPdfDialog => "FinishMerge",
            Is::MergeToPrinterDialog => "Print",
            Is::BulletDialog => "Bullets",
            Is::NumberDialog | Is::NumberValueDialog => "Numbering",
            Is::MultilevelDialog => "MultilevelList",
            Is::NewStyleDialog | Is::StylesPane => "Styles",
            Is::NewTableStyleDialog | Is::ModifyTableStyleDialog => "TableStyles",
            Is::PageColorDialog => "PageColor",
            Is::PropertiesDialog => "Info",
            Is::ProtectDialog => "LockShape",
            Is::InspectDialog => "InspectDocument",
            Is::AccessibilityPane => "Accessibility",
            Is::RevealPane => "ShowMarks",
            Is::PasswordDialog => "EncryptDocument",
            Is::CompareDialog | Is::CombineDialog => "Compare",
            Is::InsertEquation | Is::EquationPane => "Equation",
            _ => self.id(),
        };
        let mut known = ferroui_controls_office::icon_names();
        known.find(|icon| *icon == name).unwrap_or_default()
    }

    /// The keys for the command, for the tips of buttons. `command` is the modifier that the
    /// platform has for commands.
    pub fn gesture(self, command: KeyModifiers) -> Option<KeyGesture> {
        let (modifiers, key) = self.keys()?;
        let mut all = KeyModifiers::NONE;
        for (bit, modifier) in [
            (C, command),
            (S, KeyModifiers::SHIFT),
            (A, KeyModifiers::ALT),
        ] {
            if modifiers & bit != 0 {
                all |= modifier;
            }
        }
        Some(KeyGesture::new(key, all))
    }

    /// The command that keys run, as an application outside of the editor gets them.
    pub fn of_keys(keys: &KeyEventArgs) -> Option<Self> {
        let command = crate::canvas::platform_keys().command_modifiers;
        Self::of_key(keys.key, keys.key_modifiers, command)
    }

    /// The keys for the command as the platform writes them.
    pub fn keys_text(self) -> Option<String> {
        let command = crate::canvas::platform_keys().command_modifiers;
        self.gesture(command).map(|keys| keys.to_string())
    }

    /// The command opens or closes a pane, which takes the keys then.
    pub fn opens_pane(self) -> bool {
        use WordCommand::*;
        WordPane::of(self).is_some() || matches!(self, Find | Replace | GoTo | NewComment)
    }

    /// The command for a key.
    pub(crate) fn of_key(key: Key, modifiers: KeyModifiers, command: KeyModifiers) -> Option<Self> {
        let mut bits = 0;
        for (bit, modifier) in [
            (C, command),
            (S, KeyModifiers::SHIFT),
            (A, KeyModifiers::ALT),
        ] {
            if modifiers.intersects(modifier) {
                bits |= bit;
            }
        }
        let other = KeyModifiers::CONTROL | KeyModifiers::META;
        if bits & C == 0 && modifiers.intersects(other) {
            return None;
        }
        let key = match key {
            Key::Add => Key::OemPlus,
            Key::Subtract => Key::OemMinus,
            key => key,
        };
        Self::ALL
            .iter()
            .copied()
            .find(|known| known.keys() == Some((bits, key)))
    }

    /// The command only changes the view or the selection.
    fn is_harmless(self) -> bool {
        use WordCommand::*;
        matches!(
            self,
            Copy | CopyFormat
                | SelectAll
                | SelectSimilar
                | NextFootnote
                | PreviousFootnote
                | NextComment
                | PreviousComment
                | NextChange
                | PreviousChange
                | ToggleFieldCodes
                | SelectCell
                | SelectRow
                | SelectColumn
                | SelectTable
                | CloseHeader
                | ShowMarks
                | SplitWindow
                | NextPane
                | ShowGridlines
                | ShowRulers
                | ShowComments
                | CheckSpelling
                | Find
                | FindNext
                | FindPrevious
                | GoTo
                | WordCount
                | OpenLink
                | New
                | Open
                | Save
                | SaveAs
                | Print
                | ExportPdf
                | ZoomIn
                | ZoomOut
                | Zoom100
                | ZoomPageWidth
                | ZoomWholePage
                | PrintView
                | WebView
                | DraftView
                | ReadView
                | OutlineView
                | CloseOutline
                | ShowFirstLines
                | ShowOutlineFormat
                | ExpandHeading
                | CollapseHeading
                | ExpandAllHeadings
                | CollapseAllHeadings
                | OptionsDialog
                | ProtectDialog
                | PasswordDialog
                | CompareDialog
                | CombineDialog
                | StylesPane
                | SelectionPane
                | NavigationPane
                | CommentsPane
                | ReviewPane
                | AccessibilityPane
                | RevealPane
                | EquationPane
                | HighlightMergeFields
                | CheckMerge
        )
    }

    /// The command asks something or shows something, so doing it again is no use.
    fn is_question(self) -> bool {
        use WordCommand::*;
        let name = format!("{self:?}");
        name.ends_with("Dialog")
            || matches!(
                self,
                TableToText
                    | ChangePicture
                    | SaveAsPicture
                    | InsertPicture
                    | InsertObject
                    | InsertFile
                    | SaveObject
                    | ReplaceObject
                    | NodePicture
                    | Print
                    | ExportPdf
                    | RecipientsFromFile
            )
    }

    /// The command opens a dialog, so its name ends with dots in a menu.
    pub(crate) fn asks(self) -> bool {
        self.is_question()
    }

    /// The command turns something on or off, or chooses one of several.
    pub fn is_option(self) -> bool {
        use WordCommand::*;
        self.wrap().is_some()
            || self.cell_align().is_some()
            || self.toggle().is_some()
            || self.justification().is_some()
            || self.line().is_some()
            || matches!(
                self,
                LeftToRight
                    | RightToLeft
                    | Bullets
                    | Numbering
                    | TrackChanges
                    | DifferentFirstPage
                    | DifferentOddEven
                    | LinkToPrevious
                    | RepeatHeader
                    | HeaderRow
                    | TotalRow
                    | BandedRows
                    | FirstColumn
                    | LastColumn
                    | BandedColumns
                    | ToggleFieldCodes
                    | ShadeFormFields
                    | ShowMarks
                    | ShowGridlines
                    | SplitWindow
                    | AccessibilityPane
                    | RevealPane
                    | ShowRulers
                    | ShowComments
                    | CheckSpelling
                    | HighlightMergeFields
                    | PreviewMerge
                    | Spelling
                    | StylesPane
                    | SelectionPane
                    | NavigationPane
                    | CommentsPane
                    | ReviewPane
                    | EquationPane
                    | FormatPane
                    | EditChartData
                    | DiagramTextPane
                    | ReverseDiagram
                    | EquationDisplay
                    | EquationText
                    | Crop
                    | FormatPainter
                    | DrawTable
                    | EraseTable
                    | DrawPen
                    | DrawHighlighter
                    | EraseInk
                    | EndDrawing
                    | ZoomPageWidth
                    | ZoomWholePage
                    | PrintView
                    | WebView
                    | DraftView
                    | ReadView
                    | OutlineView
                    | ShowFirstLines
                    | ShowOutlineFormat
            )
    }

    /// The command changes the look of the selected text.
    pub(crate) fn formats_text(self) -> bool {
        use WordCommand::*;
        self.toggle().is_some()
            || matches!(
                self,
                GrowFont
                    | ShrinkFont
                    | GrowFontPoint
                    | ShrinkFontPoint
                    | ClearTextFormat
                    | CopyFormat
                    | PasteFormat
            )
    }

    /// The command puts something in the place of the selected text.
    pub(crate) fn inserts(self) -> bool {
        use WordCommand::*;
        self.control().is_some()
            || matches!(
                self,
                LineBreak
                    | PageBreak
                    | ColumnBreak
                    | SectionNextPage
                    | SectionContinuous
                    | SectionEvenPage
                    | SectionOddPage
                    | NonBreakingSpace
                    | NonBreakingHyphen
                    | OptionalHyphen
                    | Footnote
                    | Endnote
                    | InsertPicture
                    | InsertObject
                    | InsertFile
                    | InsertTableDialog
                    | LinkDialog
                    | BookmarkDialog
                    | CrossReferenceDialog
                    | CaptionDialog
                    | FieldDialog
                    | DateDialog
                    | TextFormField
                    | CheckBoxFormField
                    | DropDownFormField
                    | ContentsDialog
                    | FiguresDialog
                    | IndexDialog
                    | IndexEntryDialog
                    | SourceDialog
                    | PlaceholderDialog
                    | AuthorityDialog
                    | AuthoritiesDialog
                    | AddressBlockDialog
                    | GreetingLineDialog
                    | IfRuleDialog
                    | NextRecordRule
                    | NextRecordIfDialog
                    | SkipRecordIfDialog
                    | AskDialog
                    | FillInDialog
                    | SetBookmarkDialog
                    | MergeRecordNumber
                    | MergeSequenceNumber
            )
    }

    /// The command is for the equation with the caret.
    pub(crate) fn is_for_equation(self) -> bool {
        use WordCommand::*;
        matches!(
            self,
            EquationDisplay
                | EquationText
                | EquationProfessional
                | EquationLinear
                | InsertEquationRow
                | InsertEquationColumn
                | DeleteEquationRow
                | DeleteEquationColumn
        )
    }

    /// How text goes around the object after the command.
    pub(crate) fn wrap(self) -> Option<WrapStyle> {
        Some(match self {
            Self::WrapInline => WrapStyle::Inline,
            Self::WrapSquare => WrapStyle::Square,
            Self::WrapTight => WrapStyle::Tight,
            Self::WrapThrough => WrapStyle::Through,
            Self::WrapTopBottom => WrapStyle::TopBottom,
            Self::WrapBehind => WrapStyle::Behind,
            Self::WrapFront => WrapStyle::Front,
            _ => return None,
        })
    }

    /// How it lines selected objects up with each other.
    fn arrangement(self) -> Option<Arrangement> {
        Some(match self {
            Self::AlignObjectsLeft => Arrangement::Left,
            Self::AlignObjectsCenter => Arrangement::Center,
            Self::AlignObjectsRight => Arrangement::Right,
            Self::AlignObjectsTop => Arrangement::Top,
            Self::AlignObjectsMiddle => Arrangement::Middle,
            Self::AlignObjectsBottom => Arrangement::Bottom,
            Self::DistributeHorizontally => Arrangement::Across,
            Self::DistributeVertically => Arrangement::Down,
            _ => return None,
        })
    }

    fn cell_align(self) -> Option<VerticalAlign> {
        Some(match self {
            Self::CellTop => VerticalAlign::Top,
            Self::CellMiddle => VerticalAlign::Center,
            Self::CellBottom => VerticalAlign::Bottom,
            _ => return None,
        })
    }

    /// The content control that the command inserts.
    fn control(self) -> Option<ControlKind> {
        let list = || ControlList {
            items: vec![("Choose an item.".into(), "".into())],
            ..ControlList::default()
        };
        Some(match self {
            Self::RichTextControl => ControlKind::RichText,
            Self::TextControl => ControlKind::Text { multi_line: false },
            Self::PictureControl => ControlKind::Picture,
            Self::CheckBoxControl => ControlKind::CheckBox(ControlCheck::default()),
            Self::ComboBoxControl => ControlKind::ComboBox(list()),
            Self::DropDownControl => ControlKind::DropDown(list()),
            Self::DateControl => ControlKind::Date(ControlDate {
                format: Some("M/d/yyyy".into()),
                ..ControlDate::default()
            }),
            Self::RepeatingControl => ControlKind::RepeatingSection(None),
            _ => return None,
        })
    }

    fn toggle(self) -> Option<Toggle> {
        Some(match self {
            Self::Bold => Toggle::Bold,
            Self::Italic => Toggle::Italic,
            Self::Underline => Toggle::Underline(UnderlineKind::Single),
            Self::DoubleUnderline => Toggle::Underline(UnderlineKind::Double),
            Self::WordUnderline => Toggle::Underline(UnderlineKind::Words),
            Self::Strike => Toggle::Strike,
            Self::DoubleStrike => Toggle::DoubleStrike,
            Self::Subscript => Toggle::Subscript,
            Self::Superscript => Toggle::Superscript,
            Self::SmallCaps => Toggle::SmallCaps,
            Self::AllCaps => Toggle::Caps,
            Self::Hidden => Toggle::Hidden,
            _ => return None,
        })
    }

    fn justification(self) -> Option<Justification> {
        Some(match self {
            Self::AlignLeft => Justification::Start,
            Self::AlignCenter => Justification::Center,
            Self::AlignRight => Justification::End,
            Self::Justify => Justification::Both,
            Self::Distribute => Justification::Distribute,
            _ => return None,
        })
    }

    /// The height of a line in 240ths.
    fn line(self) -> Option<i32> {
        Some(match self {
            Self::SingleSpacing => 240,
            Self::OneAndHalfSpacing => 360,
            Self::DoubleSpacing => 480,
            _ => return None,
        })
    }

    fn style(self) -> Option<&'static str> {
        Some(match self {
            Self::NormalStyle => "Normal",
            Self::Heading1 => "heading 1",
            Self::Heading2 => "heading 2",
            Self::Heading3 => "heading 3",
            _ => return None,
        })
    }
}

/// The setting that takes the gray ground of form fields away.
pub(crate) const NO_FORM_SHADING: &str = "doNotShadeFormData";

fn paragraph(over: ParagraphProps) -> impl FnOnce(&mut Editor) -> bool {
    move |editor| editor.format_paragraphs(&over)
}

/// The properties of the first selected cell.
pub(crate) fn cell_props(editor: &Editor) -> Option<Arc<CellProps>> {
    let cells = editor.selected_cells()?;
    let table = editor.document().story(cells.story)?.table(&cells.table)?;
    let (row, cell) = *cells.cells(table).first()?;
    Some(table.rows[row].cells[cell].props.clone())
}

/// The part of a table style that a command turns on or off. The last two are stored as what is
/// left out.
fn look_part(
    look: &mut ferroui_word_model::TableLook,
    command: WordCommand,
) -> Option<(&mut bool, bool)> {
    Some(match command {
        WordCommand::HeaderRow => (&mut look.first_row, true),
        WordCommand::TotalRow => (&mut look.last_row, true),
        WordCommand::FirstColumn => (&mut look.first_column, true),
        WordCommand::LastColumn => (&mut look.last_column, true),
        WordCommand::BandedRows => (&mut look.no_row_bands, false),
        WordCommand::BandedColumns => (&mut look.no_column_bands, false),
        _ => return None,
    })
}

/// Lets the columns of a table follow their text or the page, or stay as they are.
fn fit_table(editor: &mut Editor, command: WordCommand) -> bool {
    let fixed = command == WordCommand::FixColumns;
    editor.change(Action::Table, |editor| {
        let is_done = editor.change_table(|table| {
            table.layout = Some(if fixed {
                TableLayout::Fixed
            } else {
                TableLayout::Autofit
            });
            match command {
                WordCommand::FitContents => table.width = Some(Measure::Auto),
                WordCommand::FitWindow => table.width = Some(Measure::Percent(5000)),
                _ => {}
            }
        });
        if command == WordCommand::FitContents {
            let selection = editor.selection().clone();
            let all = editor.selected_cells().and_then(|cells| {
                Selection::of_table(editor.document(), cells.story, &cells.table)
            });
            if let Some(all) = all {
                editor.select(all);
                editor.change_cells(|cell| cell.width = Some(Measure::Auto));
                editor.select(selection);
            }
        }
        is_done
    })
}

impl WordCanvas {
    /// Runs a command. Returns whether it did something; one that needs a dialog asks the
    /// application for it.
    pub fn run(&self, command: WordCommand) -> bool {
        use WordCommand as Is;
        if self.is_read_only() && !command.is_harmless() {
            return false;
        }
        let is_done = self.execute(command);
        let is_repeat = matches!(command, Is::Undo | Is::Redo | Is::Repeat | Is::Cut);
        if is_done && !is_repeat && !command.is_harmless() && !command.is_question() {
            self.remember(command);
        }
        is_done
    }

    fn execute(&self, command: WordCommand) -> bool {
        use WordCommand as Is;
        if command.is_for_equation() && !self.is_in_equation() && !self.open_selected_equation() {
            return false;
        }
        if let Some(is_done) = self.run_in_equation(command) {
            return is_done;
        }
        let edit = |change: &mut dyn FnMut(&mut Editor) -> bool| self.edit(change).unwrap_or(false);
        let add_node = |place: NodePlace| edit(&mut |editor| diagrams::add_node(editor, place));
        if let Some(toggle) = command.toggle() {
            return edit(&mut |editor| characters::toggle(editor, toggle));
        }
        if let Some(justification) = command.justification() {
            return edit(&mut |editor| {
                let is_known = editor.format().paragraph.justification == Some(justification);
                let back = is_known && justification != Justification::Start;
                let next = if back {
                    Justification::Start
                } else {
                    justification
                };
                paragraph(ParagraphProps {
                    justification: Some(next),
                    ..Default::default()
                })(editor)
            });
        }
        if let Some(line) = command.line() {
            return edit(&mut |editor| {
                paragraph(ParagraphProps {
                    line: Some(line),
                    line_rule: Some(LineRule::Auto),
                    ..Default::default()
                })(editor)
            });
        }
        if let Some(style) = command.style() {
            return edit(&mut |editor| editor.set_style_by_name(style));
        }
        let section = |start: SectionStart| edit(&mut |editor| editor.insert_section_break(start));
        match command {
            Is::Undo => edit(&mut |editor| editor.undo()),
            Is::Redo => edit(&mut |editor| editor.redo()),
            Is::Repeat => self.repeat(),
            Is::Cut => self.cut(),
            Is::Copy => self.copy(),
            Is::Paste => self.paste(PasteOption::Destination),
            Is::PasteText => self.paste(PasteOption::Text),
            Is::PasteSource => self.paste(PasteOption::Source),
            Is::PasteMerge => self.paste(PasteOption::Merge),
            Is::CopyFormat => self.copy_format(),
            Is::PasteFormat => self.paste_format(),
            Is::SelectAll => {
                self.select_all();
                true
            }
            Is::SelectSimilar => edit(&mut |editor| editor.select_similar()),
            Is::GrowFont => self.resize_text(true, false),
            Is::ShrinkFont => self.resize_text(false, false),
            Is::GrowFontPoint => self.resize_text(true, true),
            Is::ShrinkFontPoint => self.resize_text(false, true),
            Is::ChangeCase => edit(&mut |editor| editor.change_case(editor.next_case())),
            Is::ClearTextFormat => edit(&mut characters::clear),
            Is::ClearFormat => edit(&mut |editor| editor.clear_format()),
            Is::LeftToRight | Is::RightToLeft => edit(&mut |editor| {
                paragraph(ParagraphProps {
                    right_to_left: Some(command == Is::RightToLeft),
                    ..Default::default()
                })(editor)
            }),
            Is::SpaceBefore => edit(&mut |editor| {
                let has_space = editor.format().paragraph.before.unwrap_or(0) > 0;
                let before = Some(if has_space { 0 } else { 240 });
                paragraph(ParagraphProps {
                    before,
                    ..Default::default()
                })(editor)
            }),
            Is::Indent => edit(&mut |editor| editor.change_indent(true)),
            Is::Outdent => edit(&mut |editor| editor.change_indent(false)),
            Is::HangingIndent | Is::RemoveHangingIndent => edit(&mut |editor| {
                let step = if command == Is::HangingIndent {
                    720
                } else {
                    -720
                };
                let known = editor.format().paragraph;
                let (start, first) = (
                    known.indent_start.unwrap_or(0),
                    known.first_line.unwrap_or(0),
                );
                let start = start + step;
                if start < 0 {
                    return false;
                }
                paragraph(ParagraphProps {
                    indent_start: Some(start),
                    first_line: Some((first - step).min(0)),
                    ..Default::default()
                })(editor)
            }),
            Is::ResetParagraph => edit(&mut |editor| editor.reset_paragraphs()),
            Is::Bullets => edit(&mut |editor| editor.toggle_list(&AbstractList::usual_bullets())),
            Is::Numbering => edit(&mut |editor| {
                editor.toggle_list(&AbstractList::numbers(NumberFormat::Decimal, "%1."))
            }),
            Is::RemoveList => edit(&mut |editor| editor.remove_list()),
            Is::RestartList => edit(&mut |editor| editor.restart_list(1)),
            Is::ContinueList => edit(&mut |editor| editor.continue_list()),
            Is::MoveParagraphUp => self.move_paragraphs(false),
            Is::MoveParagraphDown => self.move_paragraphs(true),
            Is::Promote => self.change_outline(false),
            Is::Demote => self.change_outline(true),
            Is::PromoteToHeading1 => edit(&mut |editor| editor.set_outline(Some(1))),
            Is::DemoteToBody => edit(&mut |editor| editor.set_outline(None)),
            Is::ExpandHeading => self.fold(false),
            Is::CollapseHeading => self.fold(true),
            Is::ExpandAllHeadings => self.fold_all(false),
            Is::CollapseAllHeadings => self.fold_all(true),
            Is::LineBreak => edit(&mut |editor| editor.insert_break(chars::LINE_BREAK)),
            Is::PageBreak => edit(&mut |editor| editor.insert_break(chars::PAGE_BREAK)),
            Is::ColumnBreak => edit(&mut |editor| editor.insert_break(chars::COLUMN_BREAK)),
            Is::BlankPage => edit(&mut |editor| {
                editor.change(Action::Break, |editor| {
                    editor.insert_break(chars::PAGE_BREAK) && editor.insert_break(chars::PAGE_BREAK)
                })
            }),
            Is::FormatPainter => match self.tool() {
                WordTool::FormatPainter { .. } => {
                    self.set_tool(WordTool::Select);
                    true
                }
                _ if self.copy_format() => {
                    self.set_tool(WordTool::FormatPainter { keeps: false });
                    true
                }
                _ => false,
            },
            Is::DrawTable | Is::EraseTable => {
                let tool = match command {
                    Is::DrawTable => WordTool::Table,
                    _ => WordTool::Eraser,
                };
                let is_on = self.tool() == tool;
                self.set_tool(if is_on { WordTool::Select } else { tool });
                true
            }
            Is::DrawPen | Is::DrawHighlighter | Is::EraseInk | Is::EndDrawing => {
                let tool = match command {
                    Is::EndDrawing => WordTool::Select,
                    Is::EraseInk => WordTool::InkEraser(self.ink_eraser()),
                    _ => WordTool::Pen(self.pen(command == Is::DrawHighlighter)),
                };
                let is_on = self.tool() == tool;
                self.set_tool(if is_on { WordTool::Select } else { tool });
                true
            }
            Is::DeleteAllInk => edit(&mut |editor| editor.delete_ink() > 0),
            Is::SectionNextPage => section(SectionStart::NextPage),
            Is::SectionContinuous => section(SectionStart::Continuous),
            Is::SectionEvenPage => section(SectionStart::EvenPage),
            Is::SectionOddPage => section(SectionStart::OddPage),
            Is::NonBreakingSpace => edit(&mut |editor| editor.insert_text("\u{A0}")),
            Is::NonBreakingHyphen => edit(&mut |editor| editor.insert_text("\u{1E}")),
            Is::OptionalHyphen => edit(&mut |editor| editor.insert_text("\u{1F}")),
            Is::Footnote => edit(&mut |editor| editor.insert_note(false, None).is_some()),
            Is::Endnote => edit(&mut |editor| editor.insert_note(true, None).is_some()),
            Is::NextFootnote => edit(&mut |editor| editor.go_to_note(false, true)),
            Is::PreviousFootnote => edit(&mut |editor| editor.go_to_note(false, false)),
            Is::DeleteComment => edit(&mut |editor| match editor.comment_here() {
                Some(comment) => editor.delete_comment(comment),
                None => false,
            }),
            Is::DeleteAllComments => edit(&mut |editor| editor.delete_all_comments()),
            Is::FindNext | Is::FindPrevious => {
                match self.session().and_then(|session| session.search()) {
                    Some(search) => edit(&mut |editor| {
                        let found = editor.find(&search, command == Is::FindNext);
                        matches!(found, Ok(Some(_)))
                    }),
                    None => self.request(Is::Find),
                }
            }
            Is::NextComment => edit(&mut |editor| editor.go_to_comment(true).is_some()),
            Is::PreviousComment => edit(&mut |editor| editor.go_to_comment(false).is_some()),
            Is::TrackChanges => edit(&mut |editor| {
                let is_on = editor.document().settings.track_revisions();
                editor.set_tracking(!is_on)
            }),
            Is::AcceptChange | Is::RejectChange => edit(&mut |editor| {
                let is_settled = editor.settle_selected(command == Is::AcceptChange);
                editor.go_to_change(true);
                is_settled
            }),
            Is::AcceptAllChanges | Is::RejectAllChanges => edit(&mut |editor| {
                editor.settle_all(command == Is::AcceptAllChanges, &Default::default())
            }),
            Is::NextChange => edit(&mut |editor| editor.go_to_change(true).is_some()),
            Is::PreviousChange => edit(&mut |editor| editor.go_to_change(false).is_some()),
            Is::UpdateFields => {
                let Some(session) = self.session() else {
                    return false;
                };
                let range = session.read(|editor| editor.selection().range());
                session.update_fields(Some(&range))
            }
            Is::UpdateAllFields => self
                .session()
                .is_some_and(|session| session.update_fields(None)),
            Is::UnlinkFields => edit(&mut |editor| editor.unlink_fields()),
            Is::InsertRowAbove => edit(&mut |editor| editor.insert_rows(false)),
            Is::InsertRowBelow => edit(&mut |editor| editor.insert_rows(true)),
            Is::InsertColumnLeft => edit(&mut |editor| editor.insert_columns(false)),
            Is::InsertColumnRight => edit(&mut |editor| editor.insert_columns(true)),
            Is::DeleteRows => edit(&mut |editor| editor.delete_rows()),
            Is::DeleteColumns => edit(&mut |editor| editor.delete_columns()),
            Is::DeleteTable => edit(&mut |editor| editor.delete_table()),
            Is::MergeCells => edit(&mut |editor| editor.merge_cells()),
            Is::SplitTable => edit(&mut |editor| editor.split_table()),
            Is::DistributeColumns => edit(&mut |editor| editor.distribute_columns()),
            Is::DistributeRows => self.distribute_rows(),
            Is::FitContents | Is::FitWindow | Is::FixColumns => {
                edit(&mut |editor| fit_table(editor, command))
            }
            Is::CellTop | Is::CellMiddle | Is::CellBottom => edit(&mut |editor| {
                editor.change_cells(|cell| cell.vertical_align = command.cell_align())
            }),
            Is::TextDirection => edit(&mut |editor| {
                let next = match cell_props(editor).and_then(|cell| cell.text_direction) {
                    None | Some(TextDirection::LrTb) => TextDirection::TbRl,
                    Some(TextDirection::TbRl) => TextDirection::BtLr,
                    Some(_) => TextDirection::LrTb,
                };
                editor.change_cells(|cell| cell.text_direction = Some(next))
            }),
            Is::SelectCell | Is::SelectRow | Is::SelectColumn | Is::SelectTable => {
                self.select_table_part(command)
            }
            Is::RepeatHeader => edit(&mut |editor| {
                let is_on = editor.repeats_header();
                editor.change_rows(|row| row.header = Some(!is_on))
            }),
            Is::HeaderRow
            | Is::TotalRow
            | Is::BandedRows
            | Is::FirstColumn
            | Is::LastColumn
            | Is::BandedColumns => edit(&mut |editor| {
                editor.change_table(|table| {
                    let look = table.look.get_or_insert_with(Default::default);
                    if let Some((part, _)) = look_part(look, command) {
                        *part = !*part;
                    }
                })
            }),
            Is::EditHeader => self.open_edge(self.current_page(), false),
            Is::EditFooter => self.open_edge(self.current_page(), true),
            Is::CloseHeader => self.leave_edge(),
            Is::PrintView => self.set_view(WordView::Print),
            Is::WebView => self.set_view(WordView::Web),
            Is::DraftView => self.set_view(WordView::Draft),
            Is::ReadView => self.set_view(WordView::Read),
            Is::OutlineView => self.set_view(WordView::Outline),
            Is::CloseOutline => self.set_view(WordView::Print),
            Is::ShowFirstLines => {
                self.change_outlining(|outline| outline.first_lines = !outline.first_lines)
            }
            Is::ShowOutlineFormat => {
                self.change_outlining(|outline| outline.plain = !outline.plain)
            }
            Is::DifferentFirstPage => edit(&mut |editor| {
                let is_on = editor.section_format().title_page == Some(true);
                editor.set_title_page(!is_on)
            }),
            Is::DifferentOddEven => edit(&mut |editor| {
                let is_on = editor.document().settings.flag("evenAndOddHeaders");
                editor.set_even_headers(!is_on)
            }),
            Is::LinkToPrevious => self.link_edge(),
            Is::ToggleFieldCodes
            | Is::ShowMarks
            | Is::ShowGridlines
            | Is::ShowRulers
            | Is::ShowComments
            | Is::CheckSpelling => self.toggle_view(command),
            Is::BringForward | Is::BringToFront | Is::SendBackward | Is::SendToBack => {
                self.order_object(command)
            }
            Is::Crop => self.toggle_crop(),
            Is::SwitchRowColumn => edit(&mut charts::switch_chart_rows),
            Is::AddNodeAfter => add_node(NodePlace::After),
            Is::AddNodeBefore => add_node(NodePlace::Before),
            Is::AddNodeAbove => add_node(NodePlace::Above),
            Is::AddNodeBelow => add_node(NodePlace::Below),
            Is::AddAssistant => add_node(NodePlace::Assistant),
            Is::PromoteNode => edit(&mut diagrams::promote_node),
            Is::DemoteNode => edit(&mut diagrams::demote_node),
            Is::MoveNodeUp => edit(&mut |editor| diagrams::move_node(editor, false)),
            Is::MoveNodeDown => edit(&mut |editor| diagrams::move_node(editor, true)),
            Is::ReverseDiagram => edit(&mut diagrams::reverse),
            Is::ResetDiagram => edit(&mut diagrams::reset),
            Is::RemoveLink => edit(&mut |editor| editor.remove_link()),
            Is::OpenLink => self.open_link_here(),
            Is::RemoveControl => edit(&mut |editor| match editor.control() {
                Some(placed) => editor.remove_control(&placed),
                None => false,
            }),
            Is::RepeatItem => edit(&mut |editor| editor.repeat_item()),
            Is::RemoveItem => edit(&mut |editor| editor.remove_item()),
            Is::InsertEquation => self.insert_equation(None),
            Is::TextFormField => {
                edit(&mut |editor| editor.insert_form(FormKind::Text(Default::default())))
            }
            Is::CheckBoxFormField => {
                edit(&mut |editor| editor.insert_form(FormKind::Check(Default::default())))
            }
            Is::DropDownFormField => {
                edit(&mut |editor| editor.insert_form(FormKind::List(Default::default())))
            }
            Is::ShadeFormFields => edit(&mut |editor| {
                let is_off = editor.document().settings.flag(NO_FORM_SHADING);
                editor.change_settings(|settings| settings.set_flag(NO_FORM_SHADING, !is_off))
            }),
            Is::ResetFormFields => edit(&mut |editor| editor.reset_forms()),
            _ if command.control().is_some() => edit(&mut |editor| match command.control() {
                Some(kind) => editor.insert_control(kind),
                None => false,
            }),
            _ if command.wrap().is_some() => self.wrap_object(command),
            Is::GroupObjects => self.group_objects(),
            Is::UngroupObjects => self.ungroup_objects(),
            _ if command.arrangement().is_some() => command
                .arrangement()
                .is_some_and(|arrangement| self.arrange_objects(arrangement)),
            Is::RotateRight | Is::RotateLeft | Is::FlipHorizontal | Is::FlipVertical => {
                self.turn_object(command)
            }
            Is::HighlightMergeFields
            | Is::PreviewMerge
            | Is::FirstRecord
            | Is::PreviousRecord
            | Is::NextRecord
            | Is::LastRecord
            | Is::NextRecordRule
            | Is::MergeRecordNumber
            | Is::MergeSequenceNumber
            | Is::UpdateLabels => self.run_mailing(command),
            // The rest asks something first, or is shown beside the text.
            _ => self.request(command),
        }
    }

    fn toggle_view(&self, command: WordCommand) -> bool {
        let Some(session) = self.session() else {
            return false;
        };
        let mut view = session.view_options();
        let option = match command {
            WordCommand::ToggleFieldCodes => &mut view.layout.field_codes,
            WordCommand::ShowMarks => &mut view.shows_marks,
            WordCommand::ShowGridlines => &mut view.shows_gridlines,
            WordCommand::ShowRulers => &mut view.shows_rulers,
            WordCommand::CheckSpelling => &mut view.checks_spelling,
            _ => &mut view.shows_comments,
        };
        *option = !*option;
        if command == WordCommand::ShowMarks {
            // Hidden text is one of the things that the marks show.
            view.layout.hidden_text = view.shows_marks;
        }
        session.set_view_options(view);
        true
    }

    /// What buttons show for a command. `format` is the one of the selection
    /// ([`WordCanvas::format`]), which one look at is enough for all of them.
    pub fn state(&self, command: WordCommand, format: &Format) -> CommandState {
        use WordCommand as Is;
        let Some(session) = self.session() else {
            return CommandState::default();
        };
        let (run, paragraph) = (&format.run, &format.paragraph);
        let underline = run.underline.map(|underline| underline.kind);
        let view = session.view_options();
        let equation = self.equation();
        let letters = equation.as_ref().map(|_| self.letter_style());
        let is_checked = match command {
            Is::Bold | Is::Italic if letters.is_some() => letters.is_some_and(|style| {
                let is_bold = matches!(style, LetterStyle::Bold | LetterStyle::BoldItalic);
                let is_italic = matches!(style, LetterStyle::Italic | LetterStyle::BoldItalic);
                if command == Is::Bold {
                    is_bold
                } else {
                    is_italic
                }
            }),
            Is::EquationDisplay => equation.as_ref().is_some_and(|(math, _)| math.is_display),
            Is::EquationText => self.is_equation_text(),
            Is::Bold => run.bold == Some(true),
            Is::Italic => run.italic == Some(true),
            Is::Underline => underline.is_some_and(|kind| kind != UnderlineKind::None),
            Is::DoubleUnderline => underline == Some(UnderlineKind::Double),
            Is::WordUnderline => underline == Some(UnderlineKind::Words),
            Is::Strike => run.strike == Some(true),
            Is::DoubleStrike => run.double_strike == Some(true),
            Is::Subscript => run.vertical == Some(VerticalPosition::Subscript),
            Is::Superscript => run.vertical == Some(VerticalPosition::Superscript),
            Is::SmallCaps => run.small_caps == Some(true),
            Is::AllCaps => run.caps == Some(true),
            Is::Hidden => run.vanish == Some(true),
            Is::AlignLeft | Is::AlignCenter | Is::AlignRight | Is::Justify | Is::Distribute => {
                paragraph.justification == command.justification()
            }
            Is::SingleSpacing | Is::OneAndHalfSpacing | Is::DoubleSpacing => {
                paragraph.line == command.line() && paragraph.line_rule == Some(LineRule::Auto)
            }
            Is::RightToLeft => paragraph.right_to_left == Some(true),
            Is::LeftToRight => paragraph.right_to_left == Some(false),
            Is::Bullets => self.list_format(format) == Some(NumberFormat::Bullet),
            Is::Numbering => self
                .list_format(format)
                .is_some_and(|format| format != NumberFormat::Bullet),
            Is::TrackChanges => session.read(Editor::tracks_changes),
            Is::DifferentFirstPage => {
                session.read(|editor| editor.section_format().title_page == Some(true))
            }
            Is::DifferentOddEven => {
                session.read(|editor| editor.document().settings.flag("evenAndOddHeaders"))
            }
            Is::LinkToPrevious => self.is_edge_linked(),
            Is::RepeatHeader => session.read(Editor::repeats_header),
            Is::HeaderRow
            | Is::TotalRow
            | Is::BandedRows
            | Is::FirstColumn
            | Is::LastColumn
            | Is::BandedColumns => session.read(|editor| {
                let look = editor.table_props().map(|props| props.look);
                let mut look = look.map(Option::unwrap_or_default);
                let part = look.as_mut().and_then(|look| look_part(look, command));
                part.is_some_and(|(part, on)| *part == on)
            }),
            Is::ToggleFieldCodes => view.layout.field_codes,
            Is::ShadeFormFields => {
                session.read(|editor| !editor.document().settings.flag(NO_FORM_SHADING))
            }
            Is::ShowMarks => view.shows_marks,
            Is::PrintView => view.view == WordView::Print,
            Is::WebView => view.view == WordView::Web,
            Is::DraftView => view.view == WordView::Draft,
            Is::ReadView => view.view == WordView::Read,
            Is::OutlineView => view.view == WordView::Outline,
            Is::ShowFirstLines => view.outlining.first_lines,
            Is::ShowOutlineFormat => !view.outlining.plain,
            Is::ShowGridlines => view.shows_gridlines,
            Is::SplitWindow => self.is_split(),
            Is::ShowRulers => view.shows_rulers,
            Is::ShowComments => view.shows_comments,
            Is::CheckSpelling => view.checks_spelling,
            Is::HighlightMergeFields => session.highlights_merge_fields(),
            Is::PreviewMerge => session.is_letter_shown(),
            _ if WordPane::of(command).is_some() => {
                WordPane::of(command).is_some_and(|pane| view.is_pane_open(pane))
            }
            Is::CellTop | Is::CellMiddle | Is::CellBottom => session.read(|editor| {
                let align = cell_props(editor).map(|cell| cell.vertical_align);
                let align = align.map(|align| align.unwrap_or(VerticalAlign::Top));
                align.is_some() && align == command.cell_align()
            }),
            Is::ReverseDiagram => session.diagram_look().is_some_and(|look| look.is_reversed),
            Is::Crop => self.is_cropping(),
            Is::FormatPainter => matches!(self.tool(), WordTool::FormatPainter { .. }),
            Is::DrawTable => self.tool() == WordTool::Table,
            Is::EraseTable => self.tool() == WordTool::Eraser,
            Is::DrawPen | Is::DrawHighlighter => {
                let is_highlighter = command == Is::DrawHighlighter;
                matches!(self.tool(), WordTool::Pen(pen) if pen.is_highlighter == is_highlighter)
            }
            Is::EraseInk => matches!(self.tool(), WordTool::InkEraser(_)),
            Is::EndDrawing => self.tool() == WordTool::Select,
            Is::ZoomPageWidth => self.zoom_mode() == Some(ZoomMode::PageWidth),
            Is::ZoomWholePage => self.zoom_mode() == Some(ZoomMode::WholePage),
            Is::PasteFormat => session.copied_format().is_some(),
            _ => command.wrap().is_some() && self.object_wrap() == command.wrap(),
        };
        let has_selection = || session.read(|editor| !editor.selection().is_caret());
        let in_table = || session.read(|editor| editor.selected_cells().is_some());
        let is_enabled = match command {
            _ if self.is_read_only() && !command.is_harmless() => false,
            // Only paper has a width and a height that the window can be filled with.
            Is::ZoomPageWidth | Is::ZoomWholePage => view.view == WordView::Print,
            Is::CloseOutline | Is::ShowFirstLines | Is::ShowOutlineFormat => {
                view.view == WordView::Outline
            }
            Is::ExpandHeading | Is::CollapseHeading => self.can_fold(),
            Is::SplitWindow => self.can_split(),
            Is::Undo => session.read(|editor| editor.undo_actions().next().is_some()),
            Is::Redo => session.read(|editor| editor.redo_actions().next().is_some()),
            Is::Cut | Is::Copy => match &equation {
                Some((_, part)) => !part.is_empty(),
                None => has_selection(),
            },
            _ if command.is_for_equation() => match &equation {
                Some(_) => self.can_edit_equation(command),
                None => self.has_selected_equation(),
            },
            Is::InsertRowAbove
            | Is::InsertRowBelow
            | Is::InsertColumnLeft
            | Is::InsertColumnRight
            | Is::DeleteRows
            | Is::DeleteColumns
            | Is::DeleteTable
            | Is::SplitTable
            | Is::DistributeRows
            | Is::DistributeColumns
            | Is::FitContents
            | Is::FitWindow
            | Is::FixColumns
            | Is::CellTop
            | Is::CellMiddle
            | Is::CellBottom
            | Is::TextDirection
            | Is::SelectCell
            | Is::SelectRow
            | Is::SelectColumn
            | Is::SelectTable
            | Is::RepeatHeader
            | Is::HeaderRow
            | Is::TotalRow
            | Is::BandedRows
            | Is::FirstColumn
            | Is::LastColumn
            | Is::BandedColumns
            | Is::TableDialog
            | Is::NewTableStyleDialog
            | Is::ModifyTableStyleDialog
            | Is::SplitCellsDialog
            | Is::InsertCellsDialog
            | Is::DeleteCellsDialog
            | Is::TableToText => in_table(),
            Is::MergeCells => session.read(|editor| {
                editor
                    .selection()
                    .cell_range(editor.document())
                    .is_some_and(|cells| {
                        cells.rows.0 != cells.rows.1 || cells.columns.1 - cells.columns.0 > 1
                    })
            }),
            Is::CloseHeader | Is::LinkToPrevious => self.is_in_edge(),
            Is::BringForward | Is::BringToFront | Is::SendBackward | Is::SendToBack => {
                self.selected_object().is_some_and(|place| place.floating)
            }
            Is::GroupObjects => session.read(Editor::can_group_objects),
            Is::UngroupObjects => session.read(|editor| {
                let all = editor.selected_objects();
                let drawings = all.iter().map(|at| editor.document().drawing_at(at));
                drawings.flatten().any(Drawing::is_group)
            }),
            _ if command.arrangement().is_some() => {
                let least = match command {
                    Is::DistributeHorizontally | Is::DistributeVertically => 3,
                    _ => 2,
                };
                let all = self.selected_objects();
                all.len() >= least && all.iter().all(|object| object.floating)
            }
            Is::Crop => self.can_crop(),
            Is::ChangePicture => self.can_crop(),
            Is::SwitchRowColumn => session.has_chart(),
            Is::EditChartData => session.has_chart(),
            Is::AddNodeAfter
            | Is::AddNodeBefore
            | Is::AddNodeAbove
            | Is::AddNodeBelow
            | Is::ResetDiagram => session.has_diagram(),
            Is::AddAssistant => session
                .diagram_look()
                .is_some_and(|look| look.is_organization_chart),
            Is::PromoteNode | Is::DemoteNode | Is::MoveNodeUp | Is::MoveNodeDown => {
                session.diagram_node().is_some()
            }
            Is::NodePicture => session.read(diagrams::can_have_picture),
            Is::ReverseDiagram => session
                .diagram_look()
                .is_some_and(|look| look.can_be_reversed),
            Is::DiagramTextPane => session.has_diagram(),
            Is::RotateRight
            | Is::RotateLeft
            | Is::FlipHorizontal
            | Is::FlipVertical
            | Is::ObjectDialog
            | Is::SaveAsPicture
            | Is::AltTextDialog => self.selected_object().is_some(),
            Is::SaveObject | Is::ReplaceObject => {
                let object = session.read(|editor| editor.selected_embedding());
                object.is_some_and(|object| command == Is::ReplaceObject || object.link.is_none())
            }
            _ if command.wrap().is_some() => self.selected_object().is_some(),
            Is::OpenLink | Is::RemoveLink => session.read(|editor| editor.link_here().is_some()),
            Is::CitationDialog => session.read(|editor| {
                let place = editor.selection().range().start;
                editor.document().citation_at(&place).is_some()
            }),
            Is::RemoveControl | Is::ControlDialog => {
                session.read(|editor| editor.control().is_some())
            }
            Is::FormFieldDialog => session.read(|editor| {
                editor.form().is_some() && editor.protection() != ProtectionKind::Forms
            }),
            Is::TextFormField | Is::CheckBoxFormField | Is::DropDownFormField => {
                session.read(|editor| editor.protection() != ProtectionKind::Forms)
            }
            Is::FormulaDialog => session
                .read(|editor| editor.formula().is_some() || editor.selected_cells().is_some()),
            Is::RecipientsOfDocument => session.recipients_path().is_some(),
            Is::RecipientsDialog | Is::MatchFieldsDialog => session.recipients().is_some(),
            Is::PreviewMerge
            | Is::FindRecipientDialog
            | Is::CheckMerge
            | Is::MergeToDocumentDialog
            | Is::MergeToPrinterDialog
            | Is::MergeToPdfDialog => session.letter().1 > 0,
            Is::FirstRecord | Is::PreviousRecord => {
                session.is_letter_shown() && session.letter().0 > 0
            }
            Is::NextRecord | Is::LastRecord => {
                let (letter, count) = session.letter();
                session.is_letter_shown() && letter + 1 < count
            }
            Is::UpdateLabels => session.merge_kind() == Some(MergeKind::Labels),
            Is::RepeatItem => session.read(Editor::is_in_item),
            Is::RemoveItem => session.read(Editor::can_remove_item),
            Is::RestartList | Is::ContinueList | Is::NumberValueDialog | Is::RemoveList => {
                matches!(format.list, Some(Some(_)))
            }
            Is::DeleteComment => session.read(|editor| editor.comment_here().is_some()),
            Is::NextComment | Is::PreviousComment | Is::DeleteAllComments => {
                session.read(|editor| !editor.document().comments.is_empty())
            }
            Is::AcceptChange | Is::RejectChange => {
                session.read(|editor| editor.protection() != ProtectionKind::TrackedChanges)
            }
            _ => true,
        };
        CommandState {
            is_enabled,
            is_checked,
        }
    }

    /// The formatting of the selection, for [`WordCanvas::state`] and for the boxes with fonts.
    pub fn format(&self) -> Option<Format> {
        let session = self.session()?;
        let mut format = session.ask(characters::format);
        if format.run.size.is_none() {
            // The text of a graphic is as large as there is room for it.
            if let Some(size) = session.diagram_text_size() {
                format.run.set_size(size);
            }
        }
        Some(format)
    }

    fn resize_text(&self, larger: bool, fine: bool) -> bool {
        let fitted = self.session().and_then(|session| {
            let has_size = session.ask(characters::format).run.size.is_some();
            session.diagram_text_size().filter(|_| !has_size)
        });
        let resize = |editor: &mut Editor| match fitted {
            Some(size) => {
                let mut over = RunProps::default();
                over.set_size(next_size(size, larger, fine));
                characters::format_text(editor, &over)
            }
            None => characters::grow(editor, larger, fine),
        };
        self.edit(resize) == Some(true)
    }
}
