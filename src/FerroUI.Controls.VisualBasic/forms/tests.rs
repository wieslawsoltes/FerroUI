//! Forms that a user works with.

#[path = "classic_tests.rs"]
mod classic_tests;

use crate::tests::{controls, run, settle};
use crate::{Desk, FormControl, MacroRunner, MacroSurface};
use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::{IntoRef, Point, Ref};
use ferroui_controls::{Control, TextBlock, Window};
use ferroui_platform_integration::headless::HeadlessWindowExtensions;
use ferroui_visualbasic_forms::{office, FormItem};
use ferroui_visualbasic_host::{MacroApplication, Macros};
use ferroui_visualbasic_project::{Designer, DesignerNode, ModuleKind, ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Environment, Value};
use std::cell::RefCell;
use std::rc::Rc;

const ORDER: &str = include_str!("order.txt");

type Lines = Rc<RefCell<Vec<String>>>;

struct Host(Lines);

impl Environment for Host {
    fn print(&self, line: &str) {
        self.0.borrow_mut().push(line.to_owned());
    }
}

impl MacroApplication for Host {
    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(Self(self.0.clone()))
    }
}

struct Surface;

impl MacroSurface for Surface {}

struct Stage {
    window: Ref<Window>,
    desk: Ref<Desk>,
    runner: Rc<MacroRunner>,
    macros: Rc<Macros>,
    lines: Lines,
}

fn window() -> (Ref<Window>, Ref<Desk>) {
    let desk = Desk::new();
    let window = Window::new();
    window.set_width(800.0);
    window.set_height(600.0);
    window.set_content(Some(Rc::new((&desk).into_ref() as Ref<Control>)));
    window.show();
    settle();
    (window, desk)
}

/// Starts the macro `Main` of a project.
fn started(window: Ref<Window>, desk: Ref<Desk>, macros: Rc<Macros>, lines: Lines) -> Stage {
    macros.set_enabled(true);
    let problems: Vec<String> = macros.compilation().problems.iter().map(|own| own.message.to_string()).collect();
    assert!(problems.is_empty(), "{problems:?}");
    let runner = MacroRunner::new(&desk, Rc::new(Surface));
    let stage = Stage { window, desk, runner, macros, lines };
    stage.runner.run(&stage.macros, "Main", Vec::new());
    settle();
    stage
}

/// A project with the form of the description and its code, whose macro `Main` was started.
fn stage(form: &str, code: &str, module: &str) -> Stage {
    let (window, desk) = window();
    let lines = Lines::default();
    let macros = Macros::new(Rc::new(Host(lines.clone())));
    let mut project = VisualBasicProject::new("VBAProject");
    let root = DesignerNode::parse(form).0.unwrap();
    let mut own = ProjectModule::new("UserForm1", ModuleKind::Form, code);
    own.designer = Some(office::save(&Designer { root, ..Designer::default() }).unwrap());
    project.modules = vec![own, ProjectModule::standard("Module1", module)];
    macros.set_project(Some(project));
    started(window, desk, macros, lines)
}

impl Stage {
    fn form(&self) -> FormItem {
        self.runner.shown_forms().pop().expect("a form")
    }

    fn item(&self, name: &str) -> FormItem {
        self.form().find(name).unwrap_or_else(|| panic!("no {name}"))
    }

    fn control(&self, name: &str) -> Ref<FormControl> {
        self.runner.control_of(&self.item(name)).expect("a control")
    }

    /// A place of a control in the window.
    fn at(&self, name: &str, x: f64, y: f64) -> Point {
        let control = self.control(name);
        let size = control.bounds().size();
        control.translate_point(Point::new(size.width * x, size.height * y), &self.window).expect("a place")
    }

    fn click_at(&self, place: Point) {
        self.window.mouse_move(place, RawInputModifiers::NONE);
        self.window.mouse_down(place, MouseButton::Left, RawInputModifiers::NONE);
        self.window.mouse_up(place, MouseButton::Left, RawInputModifiers::NONE);
        settle();
    }

    fn click(&self, name: &str) {
        self.click_at(self.at(name, 0.5, 0.5));
    }

    fn key_with(&self, key: Key, modifiers: RawInputModifiers) {
        self.window.key_press(key, modifiers, PhysicalKey::None, None);
        self.window.key_release(key, modifiers, PhysicalKey::None, None);
        settle();
    }

    fn key(&self, key: Key) {
        self.key_with(key, RawInputModifiers::NONE);
    }

    fn write(&self, text: &str) {
        for character in text.chars() {
            self.window.key_text_input(&character.to_string());
            settle();
        }
    }

    fn lines(&self) -> Vec<String> {
        std::mem::take(&mut self.lines.borrow_mut())
    }

    fn texts(&self) -> Vec<String> {
        controls::<TextBlock>(&self.desk).iter().filter_map(|text| text.text()).map(|text| text.to_string()).collect()
    }
}

#[test]
fn the_user_fills_in_a_form() {
    run(|| {
        let code = "Private Sub UserForm_Initialize()\n\
            Product.List = Array(\"Bolts\", \"Nails\", \"Nuts\", \"Screws\")\n\
            Cities.AddItem \"Berlin\": Cities.List(0, 1) = \"DE\"\nCities.AddItem \"Roma\": Cities.List(1, 1) = \"IT\"\nEnd Sub\n\
            Private Sub UserForm_Activate()\nDebug.Print \"activate\"\nEnd Sub\n\
            Private Sub Customer_Enter()\nDebug.Print \"enter\"\nEnd Sub\n\
            Private Sub Customer_Change()\nDebug.Print \"change \"; Customer.Text\nEnd Sub\n\
            Private Sub Customer_Exit(ByVal Cancel As MSForms.ReturnBoolean)\nCancel = Customer = \"\": Debug.Print \"exit\"\nEnd Sub\n\
            Private Sub Count_SpinUp()\nAmount = Count * 2.5\nEnd Sub\n\
            Private Sub Discount_Change()\nDebug.Print \"discount\"; Discount\nEnd Sub\n\
            Private Sub Cities_Click()\nDebug.Print Cities; Cities.Column(1)\nEnd Sub\n\
            Private Sub Pages_Change()\nDebug.Print \"page\"; Pages.Value\nEnd Sub\n\
            Private Sub Ok_Click()\nMe.Hide\nEnd Sub\n\
            Private Sub Cancel_Click()\nUnload Me\nEnd Sub\n";
        let module = "Sub Main()\nUserForm1.Show\nWith UserForm1\n\
            Debug.Print .Customer; \"|\"; .Product; \"|\"; .Card; .Bill; .Paid; .Express; \"|\"; .Amount; \"|\"; .Gift\nEnd With\n\
            Unload UserForm1\nEnd Sub\n";
        let stage = stage(ORDER, code, module);
        assert!(stage.texts().contains(&"New order".to_owned()));
        assert_eq!(stage.lines(), ["activate", "enter"]);

        // An empty name keeps the focus.
        stage.key(Key::Tab);
        assert_eq!((stage.lines(), stage.form().active()), (vec!["exit".to_owned()], Some(stage.item("Customer"))));
        stage.click("Paid");
        assert_eq!((stage.lines(), stage.item("Paid").get("Value")), (vec!["exit".to_owned()], Value::FALSE));
        stage.write("Jo");
        assert_eq!(stage.lines(), ["change J", "change Jo"]);

        // The list is completed with what was typed.
        stage.key(Key::Tab);
        assert_eq!(stage.form().active(), Some(stage.item("Product")));
        stage.write("nu");
        assert_eq!(stage.item("Product").shown_text(), "Nuts");
        stage.key(Key::Up);
        assert_eq!(stage.item("Product").shown_text(), "Nails");
        stage.click_at(stage.at("Product", 0.95, 0.5));
        stage.key(Key::End);
        stage.key(Key::Enter);
        assert_eq!(stage.item("Product").shown_text(), "Screws");

        stage.click_at(stage.at("Cities", 0.3, 0.3));
        assert_eq!(stage.lines(), ["exit", "RomaIT"]);
        stage.key(Key::Up);
        assert_eq!(stage.lines(), ["BerlinDE"]);

        // One option button of a group is chosen, by a click and by the arrows.
        stage.click("Bill");
        assert_eq!(stage.item("Bill").get("Value"), Value::TRUE);
        stage.key(Key::Up);
        assert_eq!((stage.item("Card").get("Value"), stage.item("Bill").get("Value")), (Value::TRUE, Value::FALSE));
        stage.click("Paid");
        stage.click("Express");
        stage.click_at(stage.at("Count", 0.5, 0.25));
        stage.click_at(stage.at("Count", 0.5, 0.25));
        assert_eq!(stage.item("Amount").shown_text(), "5");

        // The button and the track of a scroll bar.
        stage.click_at(stage.at("Discount", 0.98, 0.5));
        stage.click_at(stage.at("Discount", 0.5, 0.5));
        assert_eq!(stage.lines(), ["discount 1 ", "discount 11 "]);

        stage.key_with(Key::Tab, RawInputModifiers::SHIFT);
        assert_eq!(stage.form().active(), Some(stage.item("Express")));
        let tab = stage.at("Pages", 0.0, 0.0);
        stage.click_at(Point::new(tab.x + 70.0, tab.y + 10.0));
        assert_eq!(stage.lines(), ["page 1 "]);
        stage.click_at(stage.at("Gift", 0.1, 0.5));

        // Enter presses the default button, and the macro goes on.
        stage.key(Key::Enter);
        assert_eq!(stage.lines(), ["Jo|Screws|TrueFalseTrueTrue|5|True"]);
        assert!(!stage.runner.is_running() && stage.desk.windows().is_empty());
        stage.window.close();
    });
}

#[test]
fn a_procedure_changes_what_is_typed_and_can_ask() {
    run(|| {
        let code = "Private Sub Customer_KeyPress(ByVal KeyAscii As MSForms.ReturnInteger)\n\
            If KeyAscii = 45 Then KeyAscii = 0 Else KeyAscii = Asc(UCase(Chr(KeyAscii)))\nEnd Sub\n\
            Private Sub Customer_KeyDown(ByVal KeyCode As MSForms.ReturnInteger, ByVal Shift As Integer)\n\
            If KeyCode = vbKeyReturn Then KeyCode = vbKeyTab\nEnd Sub\n\
            Private Sub Product_MouseDown(ByVal Button As Integer, ByVal Shift As Integer, ByVal X As Single, ByVal Y As Single)\n\
            Debug.Print Button; Shift; Int(X); Int(Y)\nEnd Sub\n\
            Private Sub Cancel_Click()\nIf MsgBox(\"Sure?\", vbYesNo) = vbYes Then Unload Me\nEnd Sub\n\
            Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)\nDebug.Print \"close\"; CloseMode\nEnd Sub\n\
            Private Sub UserForm_Terminate()\nDebug.Print \"gone\"\nEnd Sub\n";
        let stage = stage(ORDER, code, "Sub Main()\nUserForm1.Show\nDebug.Print \"done\"\nEnd Sub\n");
        stage.write("a-b");
        assert_eq!(stage.item("Customer").shown_text(), "AB");
        stage.key(Key::Enter);
        assert_eq!(stage.form().active(), Some(stage.item("Product")));
        stage.click("Product");
        assert_eq!(stage.lines(), [" 1  0  66  9 "]);

        // While the question is there the form waits below it.
        stage.key(Key::Escape);
        assert!(stage.texts().contains(&"Sure?".to_owned()), "{:?}", stage.texts());
        stage.click("Paid");
        assert_eq!(stage.item("Paid").get("Value"), Value::FALSE);
        stage.key(Key::N);
        assert!(!stage.texts().contains(&"Sure?".to_owned()) && stage.runner.is_running());
        stage.key(Key::Escape);
        stage.key(Key::Enter);
        assert_eq!(stage.lines(), ["close 1 ", "gone", "done"]);
        assert!(stage.desk.windows().is_empty() && !stage.runner.is_running());
        stage.window.close();
    });
}

#[test]
fn a_form_without_a_program_that_waits() {
    run(|| {
        let code = "Private Sub UserForm_Click()\nDebug.Print \"click\"\nEnd Sub\n\
            Private Sub Ok_Click()\nDebug.Print \"ok\": Caption = Customer: Ok.Left = Ok.Left - 30: Paid.Visible = False\nEnd Sub\n\
            Private Sub UserForm_QueryClose(Cancel As Integer, CloseMode As Integer)\nDebug.Print \"close\"; CloseMode\nEnd Sub\n";
        let stage = stage(ORDER, code, "Sub Main()\nUserForm1.Show vbModeless\nDebug.Print \"done\"\nEnd Sub\n\
            Sub Busy()\nDim at As Long\nDo Until UserForm1.Customer = \"stop\"\nat = at + 1: DoEvents\nLoop\nDebug.Print \"stopped\"\nEnd Sub\n");
        assert_eq!(stage.lines(), ["done"]);
        assert!(!stage.runner.is_running() && !stage.desk.is_blocked());
        stage.write("Ann");
        let before = stage.at("Ok", 0.0, 0.0);
        stage.click("Ok");
        assert_eq!(stage.lines(), ["ok"]);
        assert!(stage.texts().contains(&"Ann".to_owned()));
        assert_eq!(before.x - stage.at("Ok", 0.0, 0.0).x, 40.0);
        assert!(!stage.control("Paid").is_effectively_visible());

        // A macro that lets others work sees what the user does.
        stage.key_with(Key::Tab, RawInputModifiers::SHIFT);
        stage.click("Customer");
        stage.item("Customer");
        stage.runner.run(&stage.macros, "Busy", Vec::new());
        stage.key_with(Key::A, RawInputModifiers::CONTROL);
        stage.write("stop");
        for _ in 0..200 {
            if !stage.runner.is_running() {
                break;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
            settle();
        }
        assert_eq!(stage.lines(), ["stopped"]);

        stage.desk.front().unwrap().request_close();
        settle();
        assert_eq!(stage.lines(), ["close 0 "]);
        assert!(stage.desk.windows().is_empty());
        stage.window.close();
    });
}
