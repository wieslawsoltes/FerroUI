//! Programs with forms.

use crate::{MacroApplication, Macros};
use ferroui_visualbasic_forms::{office, ClipboardRequest, CloseReason, FormData, FormItem, FormRequest, Schema, Stage};
use ferroui_visualbasic_project::{Designer, ModuleKind, ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Environment, Fault, Machine, Outcome, Progress, Request, Value};
use std::cell::RefCell;
use std::rc::Rc;

type Lines = Rc<RefCell<Vec<String>>>;

struct Host(Lines);

impl Environment for Host {
    fn print(&self, line: &str) {
        self.0.borrow_mut().push(line.to_owned());
    }
}

/// A sheet with one column, A1 to A3.
struct Cells(Lines);

impl FormData for Cells {
    fn read(&self, source: &str) -> Option<Vec<Vec<Value>>> {
        let texts: &[&str] = if source == "A1:A3" { &["Red", "Green", "Blue"] } else { &["Green"] };
        Some(texts.iter().map(|text| vec![Value::text(*text)]).collect())
    }

    fn write(&self, _machine: &mut Machine, source: &str, value: Value) -> Result<(), Fault> {
        self.0.borrow_mut().push(format!("{source} := {}", value.to_str()?));
        Ok(())
    }
}

impl MacroApplication for Host {
    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(Self(self.0.clone()))
    }

    fn form_data(&self) -> Option<Rc<dyn FormData>> {
        Some(Rc::new(Cells(self.0.clone())))
    }
}

/// A form with these controls, each of a class with its name.
fn form(controls: &[(&str, &str)]) -> FormItem {
    let class = |name: &str| Schema::office().class(name).unwrap();
    let form = FormItem::new(class("UserForm"), "UserForm1");
    for (of, name) in controls {
        // `Frame1/Text` is a control in another one.
        let (parent, name) = match name.rsplit_once('/') {
            Some((parent, name)) => (form.find(parent).unwrap(), name),
            None => (form.clone(), *name),
        };
        parent.add(&FormItem::new(class(of), name));
    }
    form
}

/// The macros of a project with this form, its code and a standard module.
fn macros(form: &FormItem, code: &str, module: &str) -> (Lines, Rc<Macros>) {
    let lines = Lines::default();
    let macros = Macros::new(Rc::new(Host(lines.clone())));
    let mut project = VisualBasicProject::new("VBAProject");
    let mut own = ProjectModule::new("UserForm1", ModuleKind::Form, code);
    own.designer = Some(office::save(&form.to_designer(&Designer::default())).unwrap());
    project.modules = vec![own, ProjectModule::standard("Module1", module)];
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

/// The form that a program waits for.
fn shown(progress: Progress) -> FormItem {
    let Progress::Waiting(Request::Form(form)) = progress else { panic!("no form: {progress:?}") };
    let form = form.downcast::<FormItem>().unwrap().clone();
    form.set_stage(Stage::Shown);
    form
}

/// Something that the user does.
fn act(macros: &Macros, work: impl FnOnce(&mut Machine) -> Outcome + 'static) -> Progress {
    macros.start_action(work).unwrap();
    macros.step(1_000_000)
}

fn taken(lines: &Lines) -> Vec<String> {
    std::mem::take(&mut lines.borrow_mut())
}

#[test]
fn a_form_is_shown_and_closed() {
    let form = form(&[("TextBox", "Amount"), ("CommandButton", "Ok"), ("Frame", "Box"), ("CheckBox", "Box/Paid")]);
    let code = "Public Answer As String\n\
        Private Sub UserForm_Initialize()\nAmount = 12.5: Me.Caption = \"Order\": Debug.Print \"init\"; Controls.Count\nEnd Sub\n\
        Private Sub Ok_Click()\nAnswer = Amount.Value & Paid\nMe.Hide\nEnd Sub\n\
        Private Sub Paid_Click()\nDebug.Print \"paid\"; Paid.Value; Paid.Parent.Name\nEnd Sub\n\
        Private Sub Amount_Change()\nDebug.Print \"change \"; Amount.Text\nEnd Sub\n\
        Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)\nDebug.Print \"close\"; CloseMode\n\
        If CloseMode = vbFormControlMenu And Not Paid Then Cancel = True\nEnd Sub\n\
        Private Sub UserForm_Terminate()\nDebug.Print \"end\"\nEnd Sub\n";
    let module = "Sub Main()\nUserForm1.Show\nDebug.Print UserForm1.Answer; UserForm1.Visible\nUnload UserForm1\n\
        Debug.Print UserForms.Count; UserForm1.Caption; UserForms.Count\nEnd Sub\n";
    let (lines, macros) = macros(&form, code, module);
    let form = shown(start(&macros, "Main"));
    assert_eq!(taken(&lines), ["change 12.5", "init 4 "]);
    assert_eq!(form.get("Caption"), Value::text("Order"));
    assert_eq!((form.controls().len(), form.number("Width")), (4, 240.0));

    // The user cannot close the form before the box is checked.
    let closing = form.clone();
    let progress = act(&macros, move |machine| closing.close(machine, CloseReason::User));
    assert!(matches!(progress, Progress::Finished(Value::Boolean(false))), "{progress:?}");
    assert!(matches!(macros.step(1000), Progress::Waiting(Request::Form(_))));
    assert_eq!((form.stage(), taken(&lines)), (Stage::Shown, vec!["close 0 ".to_owned()]));
    let paid = form.find("Paid").unwrap();
    act(&macros, move |machine| paid.click(machine));
    assert_eq!(taken(&lines), ["paidTrueBox"]);

    // Its button hides it, and the procedure that showed it goes on.
    let ok = form.find("OK").unwrap();
    assert!(matches!(act(&macros, move |machine| ok.click(machine)), Progress::Finished(_)));
    assert_eq!(form.stage(), Stage::Hidden);
    assert!(matches!(macros.step(1000), Progress::Finished(_)));
    assert!(matches!(macros.step(1000), Progress::Idle));
    assert_eq!(form.stage(), Stage::Unloaded);
    assert_eq!(taken(&lines), ["12.5TrueFalse", "close 1 ", "end", "change 12.5", "init 4 ", " 0 Order 0 "]);
}

#[test]
fn lists_have_rows() {
    let form = form(&[("ListBox", "List"), ("ComboBox", "Kind"), ("TextBox", "Out")]);
    let code = "Private Sub List_Change()\nDebug.Print \"change\"; List.ListIndex\nEnd Sub\n\
        Private Sub List_Click()\nDebug.Print \"click \"; List.Value\nEnd Sub\n\
        Private Sub Kind_Change()\nDebug.Print \"kind \"; Kind.Value; Kind.MatchFound\nEnd Sub\n";
    let module = "Sub Main()\nDim data(1 To 2, 1 To 3), one\nWith UserForm1.List\n\
        .AddItem \"b\": .AddItem \"a\", 0: .List(1, 1) = \"second\"\n\
        Debug.Print .ListCount; .List(0); .List(1, 1); .ListIndex; IsNull(.Value)\n\
        .ListIndex = 1\nDebug.Print .Column(1); .Column(1, 1); .Selected(1); .Text\n.RemoveItem 0\n\
        Debug.Print .ListIndex\n.Value = \"b\"\n\
        data(1, 1) = 1: data(1, 2) = \"x\": data(2, 1) = 2: data(2, 3) = \"y\"\n.ColumnCount = 3: .BoundColumn = 2: .List = data\n\
        Debug.Print .ListCount; UBound(.List, 2); .List(1, 2)\n.Selected(0) = True\nDebug.Print .Value\n\
        On Error Resume Next\n.ListIndex = 7\nDebug.Print Err.Number; Err.Description\nEnd With\n\
        With UserForm1.Kind\nFor Each one In Array(\"one\", \"two\")\n.AddItem one\nNext\n\
        .Text = \"two\": .Value = \"other\": Debug.Print .ListIndex; .Value\n.RowSource = \"A1:A3\"\nErr.Clear\n.AddItem \"x\"\n\
        Debug.Print .ListCount; .List(2); Err.Number\nEnd With\nEnd Sub\n";
    let (lines, macros) = macros(&form, code, module);
    let progress = start(&macros, "Main");
    assert!(matches!(progress, Progress::Finished(_)), "{progress:?} {:?}", taken(&lines));
    let expected = [
        " 2 asecond-1 True",
        "change 1 ",
        "click b",
        "secondsecondTrueb",
        " 0 ",
        " 2  2 y",
        "change 0 ",
        "click x",
        "x",
        " 380 Could not set the ListIndex property. Invalid property value.",
        "kind twoTrue",
        "kind otherFalse",
        "-1 other",
        " 3 Blue 70 ",
    ];
    assert_eq!(taken(&lines), expected);
}

#[test]
fn the_focus_goes_from_control_to_control() {
    let form = form(&[("TextBox", "One"), ("Frame", "Box"), ("TextBox", "Box/Two"), ("ComboBox", "Kind")]);
    form.find("One").unwrap();
    let mut code = "Private Sub One_Exit(ByVal Cancel As MSForms.ReturnBoolean)\nCancel = (One.Text = \"no\")\n\
        Debug.Print \"One.Exit\"; Cancel\nEnd Sub\n\
        Private Sub One_BeforeUpdate(ByVal Cancel As MSForms.ReturnBoolean)\nDebug.Print \"One.BeforeUpdate\"\nEnd Sub\n\
        Private Sub One_KeyPress(ByVal KeyAscii As MSForms.ReturnInteger)\nIf KeyAscii = 97 Then KeyAscii = 65\n\
        If Chr(KeyAscii) = \"x\" Then KeyAscii = 0\nEnd Sub\n"
        .to_owned();
    for (name, event) in
        [("One", "AfterUpdate"), ("One", "Enter"), ("Box", "Enter"), ("Two", "Enter"), ("Box", "Exit"), ("Two", "Exit")]
    {
        let arguments = if event == "Exit" { "ByVal Cancel As MSForms.ReturnBoolean" } else { "" };
        code += &format!("Private Sub {name}_{event}({arguments})\nDebug.Print \"{name}.{event}\"\nEnd Sub\n");
    }
    let module = "Sub Main()\nUserForm1.One.ControlSource = \"B1\"\nUserForm1.Show vbModeless\nEnd Sub\n\
        Sub Leave()\nUserForm1.Two.SetFocus\nDebug.Print UserForm1.ActiveControl.Name\nEnd Sub\n";
    let (lines, macros) = macros(&form, &code, module);
    let Progress::Waiting(Request::Host(request)) = start(&macros, "Main") else { panic!("{:?}", taken(&lines)) };
    let request = request.downcast::<FormRequest>().unwrap();
    let FormRequest::Show(form) = &*request else { panic!("not the form") };
    macros.answer(Ok(Value::Empty));
    macros.step(1000);
    form.set_stage(Stage::Shown);
    let (one, two) = (form.find("One").unwrap(), form.find("Two").unwrap());
    assert_eq!(one.get("Value"), Value::text("Green"));
    let own = one.clone();
    act(&macros, move |machine| own.take_focus(machine));
    assert_eq!(taken(&lines), ["One.Enter"]);
    let key = |code: i32| {
        let own = one.clone();
        match act(&macros, move |machine| own.key(machine, "KeyPress", code, None)) {
            Progress::Finished(code) => code.to_i32().unwrap(),
            other => panic!("{other:?}"),
        }
    };
    assert_eq!((key(97), key(98), key(120)), (65, 98, 0));
    let own = one.clone();
    act(&macros, move |machine| own.use_text(machine, "no"));
    let own = two.clone();
    act(&macros, move |machine| own.take_focus(machine));
    assert_eq!(taken(&lines), ["One.BeforeUpdate", "B1 := no", "One.AfterUpdate", "One.ExitTrue"]);
    assert_eq!(form.active(), Some(one.clone()));
    let own = one.clone();
    act(&macros, move |machine| own.use_text(machine, "yes"));
    start(&macros, "Leave");
    assert_eq!(taken(&lines)[3..], ["One.ExitFalse", "Box.Enter", "Two.Enter", "Two"]);
    act(&macros, move |machine| one.take_focus(machine));
    assert_eq!(taken(&lines), ["Two.Exit", "Box.Exit", "One.Enter"]);

    // The end of the program takes its forms away.
    macros.reset();
    assert_eq!(form.stage(), Stage::Unloaded);
}

#[test]
fn controls_are_made_and_changed() {
    let form =
        form(&[("OptionButton", "A"), ("OptionButton", "B"), ("ScrollBar", "Level"), ("MultiPage", "Pages"), ("Label", "Title")]);
    let code = "Private WithEvents Made As MSForms.CommandButton\n\
        Private Sub Made_Click()\nDebug.Print \"made\"\nEnd Sub\n\
        Private Sub A_Change()\nDebug.Print \"A\"; A\nEnd Sub\nPrivate Sub B_Click()\nDebug.Print \"B\"; B\nEnd Sub\n\
        Private Sub Level_Change()\nDebug.Print \"level\"; Level\nEnd Sub\n\
        Public Sub Test()\nDim one As Control, text As MSForms.TextBox, count As Long\nA = True: B = True\n\
        Level.Max = 10: Level.Value = 7: Level.Max = 5\n\
        Set Made = Me.Controls.Add(\"Forms.CommandButton.1\", \"Go\")\nMade.Value = True\n\
        Set text = Controls.Add(\"Forms.TextBox.1\")\ntext.Move 6, 12, 90\n\
        Debug.Print text.Name; text.Left; text.Top; text.Width; text.Height; TypeName(text)\n\
        For Each one In Controls\nIf TypeOf one Is MSForms.TextBox Then count = count + 1: one.Value = \"late\"\nNext\n\
        Debug.Print count; Me!TextBox1.Text; Me.Controls(\"textbox1\").SelStart\n\
        Title.Font.Bold = True: Title.Font.Size = 12: Title.BackColor = vbRed: Title.FontName = \"Arial\"\n\
        Set text.Font = Title.Font: Title.Font.Italic = True\n\
        Debug.Print text.Font.Name; text.Font.Size; text.Font.Bold; text.Font.Italic; Hex(Title.BackColor)\n\
        Debug.Print Pages.Pages.Count; Pages.Pages.Add(\"Third\", \"The third\").Caption; Pages.SelectedItem.Name\n\
        Pages.Value = 2: Pages.Pages.Remove 0\nDebug.Print Pages.Value; Pages.Pages(1).Name; Pages.Pages(1).Index\n\
        Controls.Remove \"Go\"\nDebug.Print Controls.Count\n\
        On Error Resume Next\nDebug.Print Controls(\"Go\").Name\nDebug.Print Err.Number; Err.Description\nEnd Sub\n";
    let module = "Sub Main()\nUserForm1.Test\nEnd Sub\n\
        Sub Clip()\nDim data As New MSForms.DataObject\ndata.SetText \"copied\": data.PutInClipboard\n\
        data.Clear: data.GetFromClipboard\nDebug.Print data.GetText; data.GetFormat(1)\nEnd Sub\n";
    let (lines, macros) = macros(&form, code, module);
    let progress = start(&macros, "Main");
    assert!(matches!(progress, Progress::Finished(_)), "{progress:?} {:?}", taken(&lines));
    let expected = [
        "ATrue",
        "AFalse",
        "BTrue",
        "level 7 ",
        "level 5 ",
        "made",
        "TextBox1 6  12  90  18 TextBox",
        " 1 late 0 ",
        "Arial 12 TrueFalseFF",
        " 2 The thirdPage1",
        " 1 Third 1 ",
        " 6 ",
        "-2147024809 Could not find the specified object.",
    ];
    assert_eq!(taken(&lines), expected);

    let Progress::Waiting(Request::Host(request)) = start(&macros, "Clip") else { panic!() };
    let ClipboardRequest::Write(data) = &*request.downcast::<ClipboardRequest>().unwrap() else { panic!() };
    assert_eq!(data.text().as_deref(), Some("copied"));
    macros.answer(Ok(Value::Empty));
    let Progress::Waiting(Request::Host(request)) = macros.step(1000) else { panic!() };
    let ClipboardRequest::Read(data) = &*request.downcast::<ClipboardRequest>().unwrap() else { panic!() };
    data.set_text(Some("other"));
    macros.answer(Ok(Value::Empty));
    macros.step(1000);
    assert_eq!(taken(&lines), ["otherTrue"]);
}
