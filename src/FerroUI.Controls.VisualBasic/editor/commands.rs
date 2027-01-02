//! The commands of the editor, with their names, keys and menus.

use ferroui_base::input::{Key, KeyModifiers};

/// A combination of keys.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Keys {
    pub key: Key,
    pub modifiers: KeyModifiers,
}

const NONE: KeyModifiers = KeyModifiers::NONE;
const CONTROL: KeyModifiers = KeyModifiers::CONTROL;
const SHIFT: KeyModifiers = KeyModifiers::SHIFT;
const ALT: KeyModifiers = KeyModifiers::ALT;
const BOTH: KeyModifiers = KeyModifiers::CONTROL.union(KeyModifiers::SHIFT);

macro_rules! commands {
    ($($name:ident, $label:literal $(, $modifiers:ident $key:ident)?;)*) => {
        /// What the editor for Visual Basic can do. The names are those of the menus of Office.
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum VisualBasicCommand {
            $($name,)*
        }

        impl VisualBasicCommand {
            pub const ALL: &'static [Self] = &[$(Self::$name,)*];

            /// The text in a menu.
            pub fn label(self) -> &'static str {
                match self {
                    $(Self::$name => $label,)*
                }
            }

            /// The keys that run the command.
            pub fn keys(self) -> Option<Keys> {
                match self {
                    $($(Self::$name => Some(Keys { key: Key::$key, modifiers: $modifiers }),)?)*
                    #[allow(unreachable_patterns)]
                    _ => None,
                }
            }

            /// The name, as `StepInto`.
            pub fn name(self) -> &'static str {
                match self {
                    $(Self::$name => stringify!($name),)*
                }
            }
        }
    };
}

commands! {
    Save, "Save", CONTROL S;
    NewProject, "New Project…", CONTROL N;
    OpenProject, "Open Project…", CONTROL O;
    SaveProjectAs, "Save Project As…";
    ImportFile, "Import File…", CONTROL M;
    ExportFile, "Export File…", CONTROL E;
    RemoveModule, "Remove…";
    MakeProgram, "Make Program…";
    ReturnToApplication, "Close and Return to the Application", ALT Q;
    Undo, "Undo", CONTROL Z;
    Redo, "Redo", CONTROL Y;
    Cut, "Cut", CONTROL X;
    Copy, "Copy", CONTROL C;
    Paste, "Paste", CONTROL V;
    Delete, "Clear";
    SelectAll, "Select All", CONTROL A;
    Find, "Find…", CONTROL F;
    FindNext, "Find Next", NONE F3;
    FindPrevious, "Find Previous", SHIFT F3;
    Replace, "Replace…", CONTROL H;
    Indent, "Indent";
    Outdent, "Outdent";
    CommentBlock, "Comment Block";
    UncommentBlock, "Uncomment Block";
    ListMembers, "List Properties/Methods", CONTROL J;
    ListConstants, "List Constants", BOTH J;
    QuickInfo, "Quick Info", CONTROL I;
    ParameterInfo, "Parameter Info", BOTH I;
    CompleteWord, "Complete Word", CONTROL Space;
    ToggleBookmark, "Toggle Bookmark";
    NextBookmark, "Next Bookmark";
    PreviousBookmark, "Previous Bookmark";
    ClearBookmarks, "Clear All Bookmarks";
    ViewCode, "Code", NONE F7;
    ViewObject, "Object", SHIFT F7;
    Definition, "Definition", SHIFT F2;
    LastPosition, "Last Position", BOTH F2;
    ObjectBrowser, "Object Browser", NONE F2;
    ImmediateWindow, "Immediate Window", CONTROL G;
    LocalsWindow, "Locals Window";
    WatchWindow, "Watch Window";
    ErrorList, "Error List";
    CallStack, "Call Stack…", CONTROL L;
    ProjectExplorer, "Project Explorer", CONTROL R;
    PropertiesWindow, "Properties Window", NONE F4;
    Toolbox, "Toolbox";
    TabOrder, "Tab Order";
    MenuEditor, "Menu Editor…";
    ShowApplication, "Application", ALT F11;
    InsertProcedure, "Procedure…";
    InsertForm, "UserForm";
    InsertModule, "Module";
    InsertClass, "Class Module";
    InsertFile, "File…";
    Compile, "Compile Project";
    StepInto, "Step Into", NONE F8;
    StepOver, "Step Over", SHIFT F8;
    StepOut, "Step Out", BOTH F8;
    RunToCursor, "Run To Cursor", CONTROL F8;
    AddWatch, "Add Watch…";
    EditWatch, "Edit Watch…", CONTROL W;
    QuickWatch, "Quick Watch…", SHIFT F9;
    ToggleBreakpoint, "Toggle Breakpoint", NONE F9;
    ClearBreakpoints, "Clear All Breakpoints", BOTH F9;
    SetNextStatement, "Set Next Statement", CONTROL F9;
    ShowNextStatement, "Show Next Statement";
    Run, "Run Sub/UserForm", NONE F5;
    Break, "Break", CONTROL Cancel;
    Reset, "Reset";
    Macros, "Macros…";
    References, "References…";
    Options, "Options…";
    ProjectProperties, "Project Properties…";
    CloseWindow, "Close", CONTROL F4;
    NextWindow, "Next Window", CONTROL Tab;
    BringToFront, "Bring to Front";
    SendToBack, "Send to Back";
    AlignLefts, "Lefts";
    AlignCenters, "Centers";
    AlignRights, "Rights";
    AlignTops, "Tops";
    AlignMiddles, "Middles";
    AlignBottoms, "Bottoms";
    AlignToGrid, "to Grid";
    SameWidth, "Width";
    SameHeight, "Height";
    SameSize, "Both";
    CenterHorizontally, "Horizontally";
    CenterVertically, "Vertically";
    SpaceHorizontally, "Make Horizontal Spacing Equal";
    SpaceVertically, "Make Vertical Spacing Equal";
    SizeToFit, "Size to Fit";
    BringForward, "Bring Forward";
    SendBackward, "Send Backward";
    NewPage, "New Page";
    DeletePage, "Delete Page";
    RenamePage, "Rename…";
    MovePage, "Move…";
    About, "About Visual Basic";
}

/// An entry of a menu.
pub(super) enum Entry {
    Command(VisualBasicCommand),
    Menu(&'static str, &'static [Entry]),
    Line,
    /// The windows that are open.
    Windows,
}

use Entry::{Command as C, Line, Menu as M, Windows};
use VisualBasicCommand as V;

/// The commands for what covers what on a form.
const ORDER: &[Entry] = &[C(V::BringToFront), C(V::SendToBack), C(V::BringForward), C(V::SendBackward)];

/// The menu of a form that is designed.
pub(super) const FORM_MENU: &[Entry] = &[
    C(V::ViewCode),
    Line,
    C(V::Cut),
    C(V::Copy),
    C(V::Paste),
    C(V::Delete),
    Line,
    C(V::NewPage),
    C(V::DeletePage),
    C(V::RenamePage),
    C(V::MovePage),
    Line,
    M("Align", ALIGN),
    M("Make Same Size", &[C(V::SameWidth), C(V::SameHeight), C(V::SameSize)]),
    M("Order", ORDER),
    Line,
    C(V::TabOrder),
    C(V::MenuEditor),
    C(V::Toolbox),
    C(V::PropertiesWindow),
];

/// The commands that put controls beside each other.
const ALIGN: &[Entry] = &[
    C(V::AlignLefts),
    C(V::AlignCenters),
    C(V::AlignRights),
    Line,
    C(V::AlignTops),
    C(V::AlignMiddles),
    C(V::AlignBottoms),
    Line,
    C(V::AlignToGrid),
];

/// The menu bar.
pub(super) const MENUS: &[(&str, &[Entry])] = &[
    (
        "_File",
        &[
            C(V::NewProject),
            C(V::OpenProject),
            C(V::Save),
            C(V::SaveProjectAs),
            Line,
            C(V::ImportFile),
            C(V::ExportFile),
            C(V::RemoveModule),
            Line,
            C(V::MakeProgram),
            C(V::ReturnToApplication),
        ],
    ),
    (
        "_Edit",
        &[
            C(V::Undo),
            C(V::Redo),
            Line,
            C(V::Cut),
            C(V::Copy),
            C(V::Paste),
            C(V::Delete),
            C(V::SelectAll),
            Line,
            C(V::Find),
            C(V::FindNext),
            C(V::FindPrevious),
            C(V::Replace),
            Line,
            C(V::Indent),
            C(V::Outdent),
            C(V::CommentBlock),
            C(V::UncommentBlock),
            Line,
            C(V::ListMembers),
            C(V::ListConstants),
            C(V::QuickInfo),
            C(V::ParameterInfo),
            C(V::CompleteWord),
            Line,
            M("Bookmarks", &[C(V::ToggleBookmark), C(V::NextBookmark), C(V::PreviousBookmark), C(V::ClearBookmarks)]),
        ],
    ),
    (
        "_View",
        &[
            C(V::ViewCode),
            C(V::ViewObject),
            Line,
            C(V::Definition),
            C(V::LastPosition),
            Line,
            C(V::ObjectBrowser),
            Line,
            C(V::ImmediateWindow),
            C(V::LocalsWindow),
            C(V::WatchWindow),
            C(V::ErrorList),
            C(V::CallStack),
            Line,
            C(V::ProjectExplorer),
            C(V::PropertiesWindow),
            C(V::Toolbox),
            C(V::TabOrder),
            Line,
            C(V::ShowApplication),
        ],
    ),
    ("_Insert", &[C(V::InsertProcedure), Line, C(V::InsertForm), C(V::InsertModule), C(V::InsertClass), Line, C(V::InsertFile)]),
    (
        "F_ormat",
        &[
            M("Align", ALIGN),
            M("Make Same Size", &[C(V::SameWidth), C(V::SameHeight), C(V::SameSize)]),
            C(V::SizeToFit),
            Line,
            C(V::SpaceHorizontally),
            C(V::SpaceVertically),
            M("Center in Form", &[C(V::CenterHorizontally), C(V::CenterVertically)]),
            Line,
            M("Order", ORDER),
        ],
    ),
    (
        "_Debug",
        &[
            C(V::Compile),
            Line,
            C(V::StepInto),
            C(V::StepOver),
            C(V::StepOut),
            C(V::RunToCursor),
            Line,
            C(V::AddWatch),
            C(V::EditWatch),
            C(V::QuickWatch),
            Line,
            C(V::ToggleBreakpoint),
            C(V::ClearBreakpoints),
            Line,
            C(V::SetNextStatement),
            C(V::ShowNextStatement),
        ],
    ),
    ("_Run", &[C(V::Run), C(V::Break), C(V::Reset)]),
    ("_Tools", &[C(V::References), C(V::MenuEditor), C(V::Macros), C(V::Options), C(V::ProjectProperties)]),
    ("_Window", &[C(V::CloseWindow), C(V::NextWindow), Line, Windows]),
    ("_Help", &[C(V::About)]),
];

/// The buttons below the menu bar.
pub(super) const BUTTONS: &[Entry] = &[
    C(V::ShowApplication),
    C(V::Save),
    Line,
    C(V::InsertForm),
    C(V::InsertModule),
    C(V::InsertClass),
    Line,
    C(V::Cut),
    C(V::Copy),
    C(V::Paste),
    C(V::Find),
    Line,
    C(V::Undo),
    C(V::Redo),
    Line,
    C(V::Run),
    C(V::Break),
    C(V::Reset),
    Line,
    C(V::ToggleBreakpoint),
    C(V::StepInto),
    C(V::StepOver),
    C(V::StepOut),
    Line,
    C(V::ImmediateWindow),
    C(V::LocalsWindow),
    C(V::WatchWindow),
    C(V::CallStack),
    Line,
    C(V::Indent),
    C(V::Outdent),
    C(V::CommentBlock),
    C(V::UncommentBlock),
    C(V::ToggleBookmark),
    Line,
    C(V::ProjectExplorer),
    C(V::PropertiesWindow),
    C(V::ObjectBrowser),
    C(V::Toolbox),
];

/// The menu of the code.
pub(super) const CODE_MENU: &[Entry] = &[
    C(V::Cut),
    C(V::Copy),
    C(V::Paste),
    Line,
    C(V::ListMembers),
    C(V::ListConstants),
    C(V::QuickInfo),
    C(V::ParameterInfo),
    C(V::CompleteWord),
    Line,
    M("Toggle", &[C(V::ToggleBreakpoint), C(V::ToggleBookmark)]),
    C(V::ObjectBrowser),
    Line,
    C(V::AddWatch),
    C(V::QuickWatch),
    C(V::RunToCursor),
    C(V::SetNextStatement),
    Line,
    C(V::Definition),
    C(V::LastPosition),
];

/// The menu of the project explorer.
pub(super) const PROJECT_MENU: &[Entry] = &[
    C(V::ViewCode),
    C(V::ViewObject),
    Line,
    C(V::ProjectProperties),
    M("Insert", &[C(V::InsertForm), C(V::InsertModule), C(V::InsertClass)]),
    Line,
    C(V::ImportFile),
    C(V::ExportFile),
    C(V::RemoveModule),
];
