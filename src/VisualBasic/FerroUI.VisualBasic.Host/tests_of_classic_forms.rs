//! Programs of Visual Basic 6 with forms.

use crate::{MacroApplication, Macros};
use ferroui_visualbasic_forms::{
    classic_library, standard_objects, ApplicationInfo, CloseReason, FormItem, FormRequest, Mark, Stage,
};
use ferroui_visualbasic_project::VisualBasicProject;
use ferroui_visualbasic_runtime::{Environment, Library, Object, Progress, Request};
use std::cell::RefCell;
use std::rc::Rc;

const PROJECT: &str = "Type=Exe\r\nForm=Window.frm\r\nModule=Module1; Module1.bas\r\nStartup=\"Sub Main\"\r\nName=\"Sample\"\r\n";

const FORM: &str = "VERSION 5.00
Begin VB.Form Window
   Caption         =   \"Sample\"
   ClientHeight    =   3000
   ClientLeft      =   120
   ClientTop       =   765
   ClientWidth     =   4500
   KeyPreview      =   -1  'True
   LinkTopic       =   \"Form1\"
   ScaleHeight     =   200
   ScaleMode       =   3  'Pixel
   ScaleWidth      =   300
   StartUpPosition =   3  'Windows Default
   Begin VB.Timer Clock
      Interval        =   500
      Left            =   240
      Top             =   120
   End
   Begin VB.PictureBox Board
      AutoRedraw      =   -1  'True
      Height          =   1500
      Left            =   150
      ScaleHeight     =   1435
      ScaleWidth      =   1435
      TabIndex        =   4
      Top             =   75
      Width           =   1500
   End
   Begin VB.ListBox Names
      Height          =   450
      Left            =   10
      Sorted          =   -1  'True
      TabIndex        =   3
      Top             =   120
      Width           =   80
   End
   Begin VB.TextBox Entry
      Height          =   20
      Left            =   10
      TabIndex        =   0
      Text            =   \"one\"
      Top             =   10
      Width           =   80
   End
   Begin VB.CommandButton Key
      Caption         =   \"&Two\"
      Height          =   25
      Index           =   2
      Left            =   100
      TabIndex        =   2
      Top             =   40
      Width           =   60
   End
   Begin VB.CommandButton Key
      Caption         =   \"&One\"
      Height          =   25
      Index           =   1
      Left            =   100
      TabIndex        =   1
      Top             =   10
      Width           =   60
   End
   Begin VB.Menu mnuFile
      Caption         =   \"&File\"
      Begin VB.Menu mnuExit
         Caption         =   \"E&xit\"
         Shortcut        =   ^X
      End
   End
End
Attribute VB_Name = \"Window\"
Attribute VB_GlobalNameSpace = False
Attribute VB_Creatable = False
Attribute VB_PredeclaredId = True
Attribute VB_Exposed = False
Option Explicit
";

type Lines = Rc<RefCell<Vec<String>>>;

struct Host(Lines);

impl Environment for Host {
    fn print(&self, line: &str) {
        self.0.borrow_mut().push(line.to_owned());
    }
}

impl MacroApplication for Host {
    fn libraries(&self) -> Vec<Rc<Library>> {
        vec![standard_objects(), classic_library(&Rc::new(ApplicationInfo::default()))]
    }

    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(Self(self.0.clone()))
    }
}

/// The program with this code behind its form, and with this module.
fn program(code: &str, module: &str) -> (Lines, Rc<Macros>) {
    let lines = Lines::default();
    let macros = Macros::new(Rc::new(Host(lines.clone())));
    let mut read = |path: &str| {
        let text = match path {
            "Window.frm" => format!("{FORM}{code}"),
            "Module1.bas" => format!("Attribute VB_Name = \"Module1\"\n{module}"),
            _ => return None,
        };
        Some(text.replace('\n', "\r\n").into_bytes())
    };
    let project = VisualBasicProject::open(PROJECT.as_bytes(), &mut read).expect("the project can be read");
    macros.set_project(Some(project));
    macros.set_enabled(true);
    let problems: Vec<String> = macros.compilation().problems.iter().map(|own| own.message.to_string()).collect();
    assert!(problems.is_empty(), "{problems:?}");
    (lines, macros)
}

fn start(macros: &Macros, name: &str) -> Progress {
    macros.start(name, Vec::new()).unwrap();
    macros.step(1_000_000)
}

/// The form that a program shows.
fn shown(progress: &Progress) -> FormItem {
    let form: Object = match progress {
        Progress::Waiting(Request::Form(form)) => form.clone(),
        Progress::Waiting(Request::Host(request)) => match request.downcast_ref::<FormRequest>() {
            Some(FormRequest::Show(form)) => return form.clone(),
            _ => panic!("another question"),
        },
        other => panic!("{other:?}"),
    };
    form.downcast::<FormItem>().expect("a form").clone()
}

fn taken(lines: &Lines) -> Vec<String> {
    lines.take()
}

/// What the user does, with the program that answers.
fn act(
    macros: &Macros,
    action: impl FnOnce(&mut ferroui_visualbasic_runtime::Machine) -> ferroui_visualbasic_runtime::Outcome + 'static,
) {
    macros.start_action(action).unwrap();
    macros.step(1_000_000);
}

#[test]
fn a_form_is_loaded_shown_and_unloaded() {
    let code = "Private count As Integer
Private Sub Form_Load()
Debug.Print \"Load\"; count; Caption; ScaleWidth; Entry.Left
count = count + 1
Names.AddItem \"pear\"
Names.AddItem \"apple\"
Names.ItemData(Names.NewIndex) = 7
End Sub
Private Sub Form_QueryUnload(Cancel As Integer, UnloadMode As Integer)
Debug.Print \"Query\"; UnloadMode
If Entry = \"stay\" Then Cancel = True
End Sub
Private Sub Form_Unload(Cancel As Integer)
Debug.Print \"Unload\"
End Sub
Private Sub mnuExit_Click()
Unload Me
End Sub
Private Sub Key_Click(Index As Integer)
Debug.Print \"Key\"; Index; Key(Index).Caption
End Sub
Private Sub Names_Click()
Debug.Print Names.ListIndex; Names.Text; Names.ItemData(Names.ListIndex); Names
End Sub
Private Sub Entry_Change()
Debug.Print \"Entry \" & Entry
End Sub
";
    let module = "Sub Main()
Window.Entry = \"two\"
Window.Show vbModal
Debug.Print \"over\"; Window.count; Forms.Count
End Sub";
    let (lines, macros) = program(&code.replace("Private count", "Public count"), module);
    let form = shown(&start(&macros, "Main"));
    assert_eq!(taken(&lines), ["Load 0 Sample 300  10 ", "Entry two"]);
    assert_eq!(form.name().as_ref(), "Window");
    let keys: Vec<FormItem> = form.controls().into_iter().filter(|own| &*own.name() == "Key").collect();
    assert_eq!(keys.iter().map(|own| own.index()).collect::<Vec<_>>(), [Some(1), Some(2)]);
    assert_eq!(keys[1].text("Caption"), "Two");
    assert_eq!(keys[1].text("Accelerator"), "T");
    let key = keys[1].clone();
    act(&macros, move |machine| key.click(machine));
    let names = form.find("Names").unwrap();
    act(&macros, move |machine| names.use_row(machine, Some(0), true));
    assert_eq!(taken(&lines), ["Key 2 &Two", " 0 apple 7 apple"]);

    // The program can refuse.
    let entry = form.find("Entry").unwrap();
    let field = entry.clone();
    act(&macros, move |machine| field.use_text(machine, "stay"));
    let closing = form.clone();
    act(&macros, move |machine| closing.close(machine, CloseReason::User));
    assert_eq!(form.stage(), Stage::Hidden);
    assert_eq!(taken(&lines), ["Entry stay", "Query 0 "]);
    act(&macros, move |machine| entry.use_text(machine, "go"));
    let menu = form.find("mnuExit").unwrap();
    act(&macros, move |machine| menu.click(machine));
    // What waited for the form goes on.
    assert!(matches!(macros.step(1_000_000), Progress::Finished(_)));
    assert!(!form.is_loaded());
    // Its variables are still there, and the use of one does not load it.
    assert_eq!(taken(&lines), ["Entry go", "Query 1 ", "Unload", "over 1  0 "]);
    assert_eq!(form.find("Entry").unwrap().text("Text"), "one");
    assert!(form.find("Names").unwrap().rows().is_empty());
}

#[test]
fn controls_are_made_and_removed_by_their_numbers() {
    let module = "Sub Main()
Dim one As Object
Load Window.Key(5)
With Window.Key(5)
.Top = 80: .Caption = \"Five\": Debug.Print .Visible; .Left; .Index; .Top
.Visible = True
End With
Debug.Print Window.Key.Count; Window.Key.LBound; Window.Key.UBound
For Each one In Window.Key
Debug.Print one.Caption;
Next
Debug.Print
On Error Resume Next
Debug.Print Window.Key(3).Caption
Debug.Print Err.Number: Err.Clear
Unload Window.Key(1)
Debug.Print Err.Number: Err.Clear
Unload Window.Key(5)
Debug.Print Err.Number; Window.Key.Count
Window.ControlBox = False
Debug.Print Err.Number: Err.Clear
Dim other As New Window
other.Entry = \"other\"
Debug.Print Window.Entry; Forms.Count; other.Entry
End Sub";
    let (lines, macros) = program("", module);
    let progress = start(&macros, "Main");
    assert!(matches!(progress, Progress::Finished(_)), "{progress:?} {:?}", lines.borrow());
    let expected = ["False 100  5  80 ", " 3  1  5 ", "&One&TwoFive", " 340 ", " 362 ", " 0  2 ", " 382 ", "one 2 other"];
    assert_eq!(taken(&lines), expected);
}

#[test]
fn a_program_draws() {
    let module = "Sub Main()
With Window
.DrawWidth = 2
.Line (10, 20)-Step(30, 40), vbRed, B
Window.Line -(0, 0)
Debug.Print .CurrentX; .CurrentY
.Circle (50, 50), 10, , , , 0.5
.PSet (5, 5), vbBlue
Debug.Print .Point(5, 5) = vbBlue; .Point(100, 100) = &HF0F0F0; .Point(-1, 0)
.Scale (0, 100)-(100, 0)
.CurrentX = 50: .CurrentY = 50
Window.Print \"Hi\"; 5;
Debug.Print .ScaleMode; .ScaleWidth; .ScaleHeight; .CurrentY
.Scale
Debug.Print .ScaleMode; .ScaleWidth; .CurrentY
Debug.Print .ScaleX(1, vbInches, vbPixels); .ScaleY(20, vbTwips, vbPoints)
Board.Line (0, 0)-(100, 100)
End With
End Sub"
        .replace("Board.Line", ".Board.Line");
    let (lines, macros) = program("", &module);
    let progress = start(&macros, "Main");
    assert!(matches!(progress, Progress::Finished(_)), "{progress:?} {:?}", lines.borrow());
    let expected = [" 0  0 ", "TrueTrue-1 ", " 0  100 -100  50 ", " 1  4500  1500 ", " 96  1 "];
    assert_eq!(taken(&lines), expected);
    let form = macros.with_machine(|machine| machine.object_of_module("Window").unwrap()).unwrap();
    let form = form.downcast::<FormItem>().unwrap();
    let marks = form.canvas().unwrap().marks();
    let Mark::Box { place, stroke: Some(stroke), filling: None } = &marks[0] else { panic!() };
    assert_eq!((*place, stroke.color, stroke.width), ([7.5, 15.0, 22.5, 30.0], 255, 2));
    let Mark::Line { from, to, .. } = &marks[1] else { panic!() };
    assert_eq!((*from, *to), ([30.0, 45.0], [0.0, 0.0]));
    let Mark::Arc { center, radii, angles: None, .. } = &marks[2] else { panic!() };
    assert_eq!((*center, *radii), ([37.5, 37.5], [7.5, 3.75]));
    let Mark::Text { text, .. } = marks.last().unwrap() else { panic!() };
    assert_eq!(&**text, "Hi 5 ");
    assert_eq!(form.find("Board").unwrap().canvas().unwrap().marks().len(), 1);
}
