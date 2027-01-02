//! The commands of the presentation editor: their names, what they are called, and their keys. A
//! ribbon, a menu and the keyboard all run the same ones.

use crate::canvas::platform_keys;
use ferroui_base::input::platform::KeyGestureFormatInfo;
use ferroui_base::input::{KeyEventArgs, KeyGesture, KeyModifiers};
use std::rc::Rc;

/// Declares the commands: a name, a label, and the keys with `|` between several gestures.
macro_rules! commands {
    ($($(#[$doc:meta])* $name:ident, $label:literal, $keys:literal;)*) => {
        /// Something that the editor does when it is asked to, with what is selected.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum EditorCommand {
            $($(#[$doc])* $name,)*
        }

        impl EditorCommand {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            /// The name of the command, for markup and for the items of a ribbon.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name),)*
                }
            }

            /// What a menu calls the command.
            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$name => $label,)*
                }
            }

            fn keys(self) -> &'static str {
                match self {
                    $(Self::$name => $keys,)*
                }
            }
        }
    };
}

commands! {
    // File
    NewPresentation, "New Presentation", "Ctrl+N";
    Open, "Open…", "Ctrl+O";
    Save, "Save", "Ctrl+S";
    SaveAs, "Save As…", "Ctrl+Shift+S|F12";
    ExportPdf, "Export to PDF…", "";
    ExportPictures, "Export Slides as Pictures…", "";
    ExportGif, "Create an Animated GIF…", "";
    ExportVideo, "Create a Video…", "";
    SaveTheme, "Save Current Theme…", "";
    ExportSvg, "Export Slides as SVG…", "";
    ExportOutline, "Export Outline…", "";
    ExportSelection, "Save as Picture…", "";
    Print, "Print…", "Ctrl+P";
    EncryptWithPassword, "Encrypt with Password…", "";
    ModifyPassword, "Password to Modify…", "";
    MarkAsFinal, "Mark as Final", "";
    EditAnyway, "Edit Anyway", "";
    /// Shows the copies of presentations that were not saved when the program stopped.
    RecoverPresentations, "Recover Unsaved Presentations…", "";

    // Steps and the clipboard
    Undo, "Undo", "Ctrl+Z";
    Redo, "Redo", "Ctrl+Y|Ctrl+Shift+Z";
    Cut, "Cut", "Ctrl+X";
    Copy, "Copy", "Ctrl+C";
    Paste, "Paste", "Ctrl+V";
    PasteSource, "Keep Source Formatting", "";
    PasteText, "Keep Text Only", "Ctrl+Shift+V";
    PastePicture, "Picture", "";
    Duplicate, "Duplicate", "Ctrl+D";
    Delete, "Delete", "";
    SelectAll, "Select All", "Ctrl+A";
    SelectObjects, "Select Objects", "";
    FormatPainter, "Format Painter", "";
    /// The format painter stays until Escape.
    FormatPainterLocked, "Format Painter", "";
    CopyFormat, "Copy Formatting", "Ctrl+Shift+C";
    PasteFormat, "Paste Formatting", "Ctrl+Alt+V";
    Find, "Find…", "Ctrl+F";
    Replace, "Replace…", "Ctrl+H";

    // Slides
    NewSlide, "New Slide", "Ctrl+M";
    DuplicateSlide, "Duplicate Slide", "Ctrl+Shift+D";
    DeleteSlide, "Delete Slide", "";
    HideSlide, "Hide Slide", "";
    ResetSlide, "Reset Slide", "";
    ReuseSlides, "Reuse Slides", "";
    SlidesFromOutline, "Slides from Outline…", "";
    CopySlide, "Copy Slide", "";
    CutSlide, "Cut Slide", "";
    MoveSlideUp, "Move Slide Up", "";
    MoveSlideDown, "Move Slide Down", "";
    AddSection, "Add Section", "";
    RemoveSection, "Remove Section", "";
    RemoveSectionWithSlides, "Remove Section & Slides", "";
    RemoveAllSections, "Remove All Sections", "";
    MoveSectionUp, "Move Section Up", "";
    MoveSectionDown, "Move Section Down", "";
    CollapseSections, "Collapse All", "";
    ExpandSections, "Expand All", "";
    FirstSlide, "First Slide", "";
    PreviousSlide, "Previous Slide", "";
    NextSlide, "Next Slide", "";
    LastSlide, "Last Slide", "";

    // Characters
    Bold, "Bold", "Ctrl+B";
    Italic, "Italic", "Ctrl+I";
    Underline, "Underline", "Ctrl+U";
    Strikethrough, "Strikethrough", "";
    Superscript, "Superscript", "Ctrl+Shift+OemPlus";
    Subscript, "Subscript", "Ctrl+OemPlus";
    GrowFont, "Increase Font Size", "Ctrl+Shift+OemPeriod|Ctrl+OemCloseBrackets";
    ShrinkFont, "Decrease Font Size", "Ctrl+Shift+OemComma|Ctrl+OemOpenBrackets";
    ClearFormatting, "Clear All Formatting", "Ctrl+Space";
    SentenceCase, "Sentence case.", "";
    LowerCase, "lowercase", "";
    UpperCase, "UPPERCASE", "";
    EachWordCase, "Capitalize Each Word", "";
    ToggleCase, "tOGGLE cASE", "Shift+F3";

    // Paragraphs
    AlignTextLeft, "Align Left", "Ctrl+L";
    AlignTextCenter, "Center", "Ctrl+E";
    AlignTextRight, "Align Right", "Ctrl+R";
    JustifyText, "Justify", "Ctrl+J";
    DistributeText, "Distribute", "";
    Bullets, "Bullets", "Ctrl+Shift+L";
    Numbering, "Numbering", "";
    IncreaseIndent, "Increase List Level", "Alt+Shift+Right";
    DecreaseIndent, "Decrease List Level", "Alt+Shift+Left";
    MoveParagraphUp, "Move Up", "Alt+Shift+Up";
    MoveParagraphDown, "Move Down", "Alt+Shift+Down";
    LeftToRight, "Left-to-Right", "";
    RightToLeft, "Right-to-Left", "";
    LineSpacing10, "1.0", "";
    LineSpacing15, "1.5", "";
    LineSpacing20, "2.0", "";
    LineSpacing25, "2.5", "";
    LineSpacing30, "3.0", "";

    // The text in its shape
    TextTop, "Top", "";
    TextMiddle, "Middle", "";
    TextBottom, "Bottom", "";
    TextHorizontal, "Horizontal", "";
    TextRotated90, "Rotate all text 90°", "";
    TextRotated270, "Rotate all text 270°", "";
    TextStacked, "Stacked", "";
    OneColumn, "One Column", "";
    TwoColumns, "Two Columns", "";
    ThreeColumns, "Three Columns", "";
    AutofitNone, "Do not Autofit", "";
    AutofitText, "Shrink text on overflow", "";
    AutofitShape, "Resize shape to fit text", "";
    WrapText, "Wrap text in shape", "";

    // Insert
    InsertPicture, "Pictures…", "";
    PhotoAlbum, "Photo Album…", "";
    InsertObject, "Object…", "";
    /// Opens the file of the selected object under the slide.
    EditObject, "Edit Object", "";
    SaveObject, "Save Object As…", "";
    ReplaceObject, "Replace Object…", "";
    /// A workbook whose cells are seen in the slide.
    InsertSpreadsheet, "Spreadsheet", "";
    InsertVideo, "Video…", "";
    InsertAudio, "Audio…", "";
    /// A slide with a picture of each section that is chosen, which the show goes into.
    InsertSummaryZoom, "Summary Zoom…", "";
    InsertSectionZoom, "Section Zoom…", "";
    InsertSlideZoom, "Slide Zoom…", "";
    TextBox, "Text Box", "";
    VerticalTextBox, "Vertical Text Box", "";
    InsertLink, "Link…", "Ctrl+K";
    RemoveLink, "Remove Link", "";
    OpenLink, "Open Link", "";
    /// What a shape does when the pointer comes over it in the show.
    HoverAction, "Action on Mouse Over…", "";
    InsertSlideNumber, "Slide Number", "";
    InsertDate, "Date & Time", "";
    SlideSize, "Custom Slide Size…", "";
    ReplaceFonts, "Replace Fonts…", "";
    HeaderFooter, "Header & Footer…", "";
    Freeform, "Freeform", "";
    Curve, "Curve", "";
    Scribble, "Scribble", "";
    Line, "Line", "";
    Arrow, "Arrow", "";
    ElbowConnector, "Connector: Elbow", "";
    CurvedConnector, "Connector: Curved", "";
    Eraser, "Eraser", "";

    // Equations
    InsertEquation, "Insert New Equation", "Alt+OemPlus";
    EquationProfessional, "Professional", "";
    EquationLinear, "Linear", "";
    EquationLatex, "LaTeX", "";
    EquationText, "Normal Text", "";
    /// Gives the equation lines for itself, or puts it into the line of the text.
    EquationDisplay, "Display on Its Own Line", "";
    EquationRowAbove, "Insert Row Above", "";
    EquationRowBelow, "Insert Row Below", "";
    EquationColumnLeft, "Insert Column Before", "";
    EquationColumnRight, "Insert Column After", "";
    DeleteEquationRow, "Delete Row", "";
    DeleteEquationColumn, "Delete Column", "";

    // Charts
    /// Makes series of the rows of the data, or of its columns again.
    SwitchRowColumn, "Switch Row/Column", "";
    EditChartData, "Edit Data", "";
    EditChartTitle, "Edit Text…", "";

    // SmartArt
    AddNodeAfter, "Add Shape After", "";
    AddNodeBefore, "Add Shape Before", "";
    AddNodeAbove, "Add Shape Above", "";
    AddNodeBelow, "Add Shape Below", "";
    AddAssistant, "Add Assistant", "";
    PromoteNode, "Promote", "";
    DemoteNode, "Demote", "";
    MoveNodeUp, "Move Up", "";
    MoveNodeDown, "Move Down", "";
    ReverseDiagram, "Right to Left", "";
    ResetDiagram, "Reset Graphic", "";
    DiagramToText, "Convert to Text", "";
    DiagramToShapes, "Convert to Shapes", "";
    DiagramTextPane, "Text Pane", "";
    DiagramPicture, "Picture…", "";

    // Arrange
    BringToFront, "Bring to Front", "";
    SendToBack, "Send to Back", "";
    BringForward, "Bring Forward", "Ctrl+Shift+OemCloseBrackets";
    SendBackward, "Send Backward", "Ctrl+Shift+OemOpenBrackets";
    Group, "Group", "Ctrl+G";
    Ungroup, "Ungroup", "Ctrl+Shift+G";
    /// Makes one group again of the shapes that were one.
    Regroup, "Regroup", "";
    /// Lets connectors take the shortest way between their shapes.
    RerouteConnectors, "Reroute Connectors", "";
    /// Shows the points of the outline of a shape, to move them.
    EditPoints, "Edit Points", "";
    MergeUnion, "Union", "";
    MergeCombine, "Combine", "";
    MergeFragment, "Fragment", "";
    MergeIntersect, "Intersect", "";
    MergeSubtract, "Subtract", "";
    AlignLeft, "Align Left", "";
    AlignCenter, "Align Center", "";
    AlignRight, "Align Right", "";
    AlignTop, "Align Top", "";
    AlignMiddle, "Align Middle", "";
    AlignBottom, "Align Bottom", "";
    DistributeHorizontally, "Distribute Horizontally", "";
    DistributeVertically, "Distribute Vertically", "";
    /// Lines shapes up with the slide in place of with each other.
    AlignToSlide, "Align to Slide", "";
    RotateRight, "Rotate Right 90°", "";
    RotateLeft, "Rotate Left 90°", "";
    FlipVertical, "Flip Vertical", "";
    FlipHorizontal, "Flip Horizontal", "";
    HideShape, "Hide", "";
    LockShape, "Lock", "";
    LockAspectRatio, "Lock aspect ratio", "";
    /// New shapes look like the selected one.
    SetAsDefault, "Set as Default Shape", "";

    // Pictures
    Crop, "Crop", "";
    ChangePicture, "Change Picture…", "";
    ResetPicture, "Reset Picture", "";
    ResetPictureSize, "Reset Picture & Size", "";
    CompressPictures, "Compress Pictures…", "";
    /// Makes the color of the picture that is clicked transparent.
    SetTransparentColor, "Set Transparent Color", "";

    // Zooms
    /// Whether the show comes back to the zoom from its slide or its section.
    ReturnToZoom, "Return to Zoom", "";
    ZoomTransition, "Zoom Transition", "";
    /// Whether the picture has the background of its slide.
    ZoomBackground, "Zoom Background", "";
    ResetZoomPicture, "Reset Image", "";

    // Sounds and videos
    /// Plays what is selected over the slide, or stops it.
    PlayMedia, "Play", "";
    /// Opens the pane with what is cut off, and how the sound begins and ends.
    TrimMedia, "Trim and Fade…", "";
    /// A named place in the sound or the video, which effects can wait for: where it is while it plays,
    /// or at a time that is asked for.
    AddBookmark, "Add Bookmark…", "";
    /// A sound that starts with the slide, goes on over the slides that follow, and is not seen.
    PlayInBackground, "Play in Background", "";
    PlayAcrossSlides, "Play Across Slides", "";
    LoopMedia, "Loop until Stopped", "";
    RewindMedia, "Rewind after Playing", "";
    HideMedia, "Hide While Not Playing", "";
    PlayFullScreen, "Play Full Screen", "";
    MuteMedia, "Mute", "";

    // Tables
    InsertRowAbove, "Insert Above", "";
    InsertRowBelow, "Insert Below", "";
    InsertColumnLeft, "Insert Left", "";
    InsertColumnRight, "Insert Right", "";
    DeleteRows, "Delete Rows", "";
    DeleteColumns, "Delete Columns", "";
    DeleteTable, "Delete Table", "";
    MergeCells, "Merge Cells", "";
    SplitCells, "Split Cells", "";
    SelectTable, "Select Table", "";
    SelectRow, "Select Row", "";
    SelectColumn, "Select Column", "";
    DistributeRows, "Distribute Rows", "";
    DistributeColumns, "Distribute Columns", "";
    HeaderRow, "Header Row", "";
    TotalRow, "Total Row", "";
    BandedRows, "Banded Rows", "";
    FirstColumn, "First Column", "";
    LastColumn, "Last Column", "";
    BandedColumns, "Banded Columns", "";
    ClearTable, "Clear Table", "";

    // Review
    Spelling, "Spelling", "F7";
    CheckSpelling, "Check Spelling as You Type", "";
    /// Opens the pane with what makes the presentation hard to use for someone.
    CheckAccessibility, "Check Accessibility", "";
    Compare, "Compare", "";
    /// Looks for what the author may not want to give away, and removes it.
    InspectDocument, "Inspect Document…", "";
    /// Whether the selected text is left out when the spelling is checked.
    SkipSpelling, "Do Not Check Spelling", "";
    NewComment, "New Comment", "Ctrl+Alt+M";
    DeleteComment, "Delete Comment", "";
    DeleteAllComments, "Delete All Comments on This Slide", "";
    PreviousComment, "Previous Comment", "";
    NextComment, "Next Comment", "";

    // View
    NormalView, "Normal", "";
    OutlineView, "Outline View", "";
    SorterView, "Slide Sorter", "";
    NotesPageView, "Notes Page", "";
    ReadingView, "Reading View", "";
    MasterView, "Slide Master", "";
    NotesMasterView, "Notes Master", "";
    HandoutMasterView, "Handout Master", "";
    CloseMaster, "Close Master View", "";
    ColorView, "Color", "";
    GrayscaleView, "Grayscale", "";
    BlackAndWhiteView, "Black and White", "";
    ShowRulers, "Ruler", "Alt+Shift+F9";
    ShowGridlines, "Gridlines", "Shift+F9";
    ShowGuides, "Guides", "Alt+F9";
    AddVerticalGuide, "Add Vertical Guide", "";
    AddHorizontalGuide, "Add Horizontal Guide", "";
    ShowComments, "Show Comments", "";
    SnapToGrid, "Snap to Grid", "";
    SmartGuides, "Smart Guides", "";
    Notes, "Notes", "";
    ZoomIn, "Zoom In", "Ctrl+Add";
    ZoomOut, "Zoom Out", "Ctrl+Subtract";
    ZoomToFit, "Fit to Window", "Ctrl+Alt+O";
    ZoomTo100, "100%", "";
    FormatPane, "Format Pane", "";
    FontOptions, "Font…", "Ctrl+T";
    BulletOptions, "Bullets and Numbering…", "";
    ParagraphOptions, "Paragraph…", "";
    SizeOptions, "Size and Position…", "";
    AltText, "Alt Text…", "";
    AnimationPane, "Animation Pane", "";
    CommentsPane, "Comments", "";
    SelectionPane, "Selection Pane", "Alt+F10";

    // Masters
    InsertMaster, "Insert Slide Master", "";
    InsertLayout, "Insert Layout", "";
    DuplicateLayout, "Duplicate Layout", "";
    /// Deletes the layout, or the master with its layouts.
    DeleteLayout, "Delete", "";
    RenameLayout, "Rename…", "";
    /// Whether the master stays when no slide uses it.
    PreserveMaster, "Preserve", "";
    /// The title of the layout or the master that is edited.
    LayoutTitle, "Title", "";
    /// The text of the master that is edited.
    LayoutText, "Text", "";
    /// The date, the footer and the number of the slide on the layout or the master that is edited.
    LayoutFooters, "Footers", "";
    HideBackgroundGraphics, "Hide Background Graphics", "";

    // Transitions and animations
    PreviewTransition, "Preview", "";
    TransitionToAll, "Apply To All", "";
    /// Gives the effects of the selected shape to the one that is clicked next.
    AnimationPainter, "Animation Painter", "Alt+Shift+C";
    /// The same for all that are clicked until it is chosen again.
    AnimationPainterLocked, "Animation Painter", "";
    PreviewAnimations, "Preview", "";
    RemoveAnimations, "Remove Animation", "";
    MoveAnimationEarlier, "Move Earlier", "";
    MoveAnimationLater, "Move Later", "";

    // Slide show
    ShowFromStart, "From Beginning", "F5";
    ShowFromCurrent, "From Current Slide", "Shift+F5";
    PresenterView, "Presenter View", "Alt+F5";
    RehearseTimings, "Rehearse Timings", "";
    CustomShows, "Custom Shows…", "";
    ShowSettings, "Set Up Slide Show…", "";

    // Macros
    VisualBasic, "Visual Basic", "Alt+F11";
    ShowMacros, "Macros…", "Alt+F8";
    MacroSecurity, "Macro Security…", "";
    /// Lets the macros of the presentation run.
    EnableMacros, "Enable Content", "";
}

/// A gesture of the table for this platform: where commands have another key, it is in the place of
/// Control.
fn gesture(keys: &str, command: KeyModifiers) -> Option<KeyGesture> {
    let gesture = KeyGesture::parse(keys).ok()?;
    let modifiers = gesture.key_modifiers();
    if !modifiers.contains(KeyModifiers::CONTROL) || command.contains(KeyModifiers::CONTROL) {
        return Some(gesture);
    }
    Some(KeyGesture::new(gesture.key(), (modifiers & !KeyModifiers::CONTROL) | command))
}

impl EditorCommand {
    /// The command with a name.
    pub fn from_name(name: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|command| command.name() == name)
    }

    /// The icon of the command, for [`OfficeIcon`](ferroui_controls_office::OfficeIcon) and
    /// [`icon_text`](ferroui_controls_office::icon_text). Commands that are best read have none.
    pub fn icon(self) -> Option<&'static str> {
        use EditorCommand as C;
        let name = match self {
            C::NewPresentation => "New",
            C::ExportPdf => "Export",
            C::ExportSelection | C::ExportSvg | C::ExportGif => "ExportPictures",
            C::ExportVideo => "InsertVideo",
            C::SaveTheme | C::SaveObject => "SaveAs",
            C::ReplaceObject | C::EditObject => "InsertObject",
            C::InsertSpreadsheet => "EditChartData",
            C::SlidesFromOutline | C::ExportOutline => "OutlineView",
            C::FormatPainterLocked | C::CopyFormat => "FormatPainter",
            C::AnimationPainterLocked => "AnimationPainter",
            C::Regroup => "Group",
            C::RerouteConnectors => "ElbowConnector",
            C::CopySlide => "Copy",
            C::CutSlide => "Cut",
            C::MoveSlideUp | C::MoveSectionUp | C::MoveParagraphUp | C::MoveAnimationEarlier => "MoveUp",
            C::MoveSlideDown | C::MoveSectionDown | C::MoveParagraphDown | C::MoveAnimationLater => "MoveDown",
            C::ResetPictureSize => "ResetPicture",
            C::NotesPageView => "NotesPage",
            C::NotesMasterView => "Notes",
            C::CheckAccessibility => "Accessibility",
            C::CloseMaster => "Close",
            C::ColorView => "ColorView",
            C::ShowRulers => "Rulers",
            C::ShowGridlines => "Gridlines",
            C::ShowGuides => "Guides",
            C::ShowComments | C::CommentsPane => "Comments",
            C::ReplaceFonts | C::FontOptions => "Font",
            C::BulletOptions => "Bullets",
            C::ParagraphOptions => "LineSpacing",
            C::SizeOptions => "SlideSize",
            C::AltText => "Accessibility",
            C::DeleteAllComments => "DeleteComment",
            C::DeleteLayout => "DeleteSlide",
            C::DuplicateLayout => "DuplicateSlide",
            C::InsertMaster => "MasterView",
            C::InsertLayout => "NewSlide",
            C::LayoutTitle => "TextTop",
            C::LayoutText => "TextBox",
            C::LayoutFooters => "HeaderFooter",
            C::PreserveMaster => "LockShape",
            C::TextRotated90 | C::TextRotated270 | C::TextStacked => "TextDirection",
            C::OpenLink | C::HoverAction => "InsertLink",
            C::InsertEquation => "Equation",
            C::EquationRowAbove => "InsertRowAbove",
            C::EquationRowBelow => "InsertRowBelow",
            C::EquationColumnLeft => "InsertColumnLeft",
            C::EquationColumnRight => "InsertColumnRight",
            C::DeleteEquationRow => "DeleteRows",
            C::DeleteEquationColumn => "DeleteColumns",
            C::SwitchRowColumn => "ChartSwitch",
            C::EditChartData => "ChartData",
            C::AddNodeAfter | C::AddNodeBefore | C::AddNodeAbove | C::AddNodeBelow | C::AddAssistant => "Shapes",
            C::PromoteNode => "DecreaseIndent",
            C::DemoteNode => "IncreaseIndent",
            C::MoveNodeUp => "MoveUp",
            C::MoveNodeDown => "MoveDown",
            C::ReverseDiagram => "RightToLeft",
            C::ResetDiagram => "ResetSlide",
            C::DiagramToText => "TextBox",
            C::DiagramToShapes => "Shapes",
            C::DiagramTextPane => "OutlineView",
            C::DiagramPicture => "InsertPicture",
            C::ZoomBackground => "Background",
            C::ResetZoomPicture => "ResetPicture",
            C::CheckSpelling => "Spelling",
            C::EncryptWithPassword | C::ModifyPassword | C::EditAnyway => "LockShape",
            C::MarkAsFinal => "Info",
            C::RecoverPresentations => "Open",
            C::ShowMacros | C::EnableMacros => "Macros",
            _ => self.name(),
        };
        ferroui_controls_office::icon_names().find(|icon| *icon == name)
    }

    /// The keys that run the command on this platform.
    pub fn gestures(self) -> Vec<KeyGesture> {
        let command = platform_keys().command_modifiers;
        self.keys().split('|').filter(|keys| !keys.is_empty()).filter_map(|keys| gesture(keys, command)).collect()
    }

    /// The keys as they are written in a menu and a tool tip.
    pub fn shortcut(self) -> Option<String> {
        let gesture = self.gestures().into_iter().next()?;
        Some(gesture.to_platform_string(None::<Rc<KeyGestureFormatInfo>>))
    }

    /// The command for keys that are pressed.
    pub fn for_keys(e: &KeyEventArgs) -> Option<Self> {
        let command = platform_keys().command_modifiers;
        let runs = |keys: &str| gesture(keys, command).is_some_and(|gesture| gesture.matches(Some(e)));
        Self::ALL.iter().copied().find(|command| {
            let keys = command.keys();
            !keys.is_empty() && keys.split('|').any(runs)
        })
    }

    /// Whether the keys of the command work while something other than the slide has the focus,
    /// such as the notes, where the keys for characters are for their own text.
    pub fn is_global(self) -> bool {
        use EditorCommand as C;
        matches!(
            self,
            C::NewPresentation
                | C::Open
                | C::Save
                | C::SaveAs
                | C::Print
                | C::Find
                | C::Replace
                | C::NewSlide
                | C::NewComment
                | C::Spelling
                | C::ShowRulers
                | C::ShowGridlines
                | C::ShowGuides
                | C::ZoomIn
                | C::ZoomOut
                | C::ZoomToFit
                | C::SelectionPane
                | C::ShowFromStart
                | C::ShowFromCurrent
                | C::PresenterView
                | C::ShowMacros
                | C::VisualBasic
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_gesture_is_known_and_is_for_one_command() {
        let mut known: Vec<(KeyGesture, EditorCommand)> = Vec::new();
        for command in EditorCommand::ALL {
            assert_eq!(EditorCommand::from_name(command.name()), Some(*command));
            for keys in command.keys().split('|').filter(|keys| !keys.is_empty()) {
                let gesture = gesture(keys, KeyModifiers::CONTROL).unwrap_or_else(|| panic!("{keys} is not a gesture"));
                let other = known.iter().find(|(other, _)| *other == gesture);
                assert!(other.is_none(), "{keys} is for {command:?} and {other:?}");
                known.push((gesture, *command));
            }
        }
        let gesture = gesture("Ctrl+Shift+G", KeyModifiers::META).unwrap();
        assert_eq!(gesture.key_modifiers(), KeyModifiers::META | KeyModifiers::SHIFT);
    }
}
