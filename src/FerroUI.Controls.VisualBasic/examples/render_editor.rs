//! Draws the editor for Visual Basic in some states and saves what it looks like.
//!
//! `cargo run -p ferroui-controls-visualbasic --features editor --example render_editor -- FOLDER`

use ferroui_base::input::{Key, PhysicalKey, RawInputModifiers};
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{IntoRef, Ref};
use ferroui_controls::{AppBuilder, Application, Control, Panel, Window};
use ferroui_controls_visualbasic::{
    Desk, EditorDocument, EditorHost, MacroRunner, MacroSurface, RunnerEnvironment, VisualBasicCommand as C, VisualBasicEditor,
};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_themes_fluent::FluentTheme;
use ferroui_visualbasic_forms::office;
use ferroui_visualbasic_host::{MacroApplication, Macros};
use ferroui_visualbasic_project::{Designer, DesignerNode, ModuleKind, ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Environment, Library, NoEnvironment};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const ORDERS: &str = "Option Explicit

' What an order has.
Public Type Order
    Customer As String
    Amount As Currency
    IsPaid As Boolean
End Type

Private orders(1 To 3) As Order
Private stock As New Collection

Public Sub Main()
    Dim number As Integer, total As Currency
    Fill
    For number = LBound(orders) To UBound(orders)
        If Not orders(number).IsPaid Then
            total = total + Discount(orders(number).Amount, number)
        End If
    Next number
    Debug.Print \"Open:\"; Format(total, \"#,##0.00\")
End Sub

Private Sub Fill()
    orders(1).Customer = \"Müller\": orders(1).Amount = 1250.5
    orders(2).Customer = \"Rossi\": orders(2).Amount = 99.95: orders(2).IsPaid = True
    orders(3).Customer = \"Garcia\": orders(3).Amount = 480
    stock.Add 12, \"Screws\"
    stock.Add 7, \"Nails\"
End Sub

' Three percent for each place in the list.
Private Function Discount(ByVal amount As Currency, ByVal place As Integer) As Currency
    Const RATE = 0.03
    Discount = amount * (1 - RATE * place)
End Function
";

const PERSON: &str = "Option Explicit

Public Event Renamed(ByVal before As String)

Private own As String

Public Property Get Name() As String
    Name = own
End Property

Public Property Let Name(ByVal value As String)
    Dim before As String
    before = own
    own = value
    RaiseEvent Renamed(before)
End Property
";

struct Own(Rc<RunnerEnvironment>);

impl MacroApplication for Own {
    fn libraries(&self) -> Vec<Rc<Library>> {
        Vec::new()
    }

    fn environment(&self) -> Rc<dyn Environment> {
        self.0.clone()
    }
}

struct Host(Rc<Macros>);

impl EditorHost for Host {
    fn title(&self) -> String {
        "Example".to_owned()
    }

    fn documents(&self) -> Vec<EditorDocument> {
        vec![EditorDocument { title: "Orders.xlsm".to_owned(), macros: self.0.clone() }]
    }
}

struct Surface;

impl MacroSurface for Surface {
    fn title(&self) -> String {
        "Example".to_owned()
    }
}

struct Stage {
    window: Ref<Window>,
    editor: Rc<VisualBasicEditor>,
    macros: Rc<Macros>,
    folder: PathBuf,
}

impl Stage {
    fn save(&self, name: &str) {
        Dispatcher::ui_thread().run_jobs(None);
        let frame = self.window.capture_rendered_frame().expect("a frame");
        let mut file = std::fs::File::create(self.folder.join(format!("{name}.png"))).expect("the picture can be created");
        let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
        frame.save(&mut file, &options).expect("the picture can be saved");
    }

    fn key(&self, key: Key, modifiers: RawInputModifiers) {
        self.window.key_press(key, modifiers, PhysicalKey::None, None);
        self.window.key_release(key, modifiers, PhysicalKey::None, None);
        Dispatcher::ui_thread().run_jobs(None);
    }

    fn write(&self, text: &str) {
        for character in text.chars() {
            match character {
                '\n' => self.key(Key::Enter, RawInputModifiers::NONE),
                _ => self.window.key_text_input(&character.to_string()),
            }
            Dispatcher::ui_thread().run_jobs(None);
        }
    }

    fn run(&self, command: C) {
        self.editor.execute(command);
        Dispatcher::ui_thread().run_jobs(None);
    }
}

/// A project of an Office document.
fn orders() -> VisualBasicProject {
    let mut project = VisualBasicProject::new("VBAProject");
    project.modules.push(ProjectModule::standard("Orders", ORDERS));
    project.modules.push(ProjectModule::standard("Helpers", "Option Explicit\n"));
    project.modules.push(ProjectModule::class("Person", PERSON));
    let root = DesignerNode::parse(FORM).0.expect("a form");
    let mut form = ProjectModule::new(&root.name.clone(), ModuleKind::Form, "Option Explicit\n");
    form.designer = Some(office::save(&Designer { root, ..Designer::default() }).expect("a form that can be saved"));
    project.modules.push(form);
    project
}

/// A program of Visual Basic 6.
fn sketching() -> VisualBasicProject {
    let mut read = |_: &str| Some(include_str!("../forms/sketch.frm").replace('\n', "\r\n").into_bytes());
    let project = "Type=Exe\r\nForm=Sketch.frm\r\nStartup=\"Sketch\"\r\nName=\"Sketching\"\r\n";
    VisualBasicProject::open(project.as_bytes(), &mut read).expect("a project")
}

fn stage(folder: &Path, project: VisualBasicProject) -> Stage {
    let environment = RunnerEnvironment::new(Rc::new(NoEnvironment));
    let macros = Macros::new(Rc::new(Own(environment.clone())));
    macros.set_project(Some(project));
    macros.set_enabled(true);
    let desk = Desk::new();
    let runner = MacroRunner::new(&desk, Rc::new(Surface));
    environment.follow(&runner);
    let editor = VisualBasicEditor::new(&runner, Rc::new(Host(macros.clone())));
    let root = Panel::new();
    root.children().add(editor.control());
    root.children().add(desk);
    let window = Window::new();
    window.set_width(1180.0);
    window.set_height(780.0);
    window.set_content(Some(Rc::new(root.into_ref() as Ref<Control>)));
    window.show();
    runner.add_desk(editor.desk());
    Dispatcher::ui_thread().run_jobs(None);
    Stage { window, editor, macros, folder: folder.to_owned() }
}

/// The form for the designer.
const FORM: &str = include_str!("../forms/order.txt");

fn design(stage: &Stage) {
    stage.editor.show_form(&stage.macros, "UserForm1");
    Dispatcher::ui_thread().run_jobs(None);
    stage.save("designer");
    stage.key(Key::Tab, RawInputModifiers::NONE);
    stage.key(Key::Tab, RawInputModifiers::NONE);
    stage.save("control");
    stage.run(C::SelectAll);
    stage.run(C::AlignLefts);
    stage.save("aligned");
    stage.run(C::Undo);
    stage.run(C::TabOrder);
    stage.save("taborder");
    stage.key(Key::Escape, RawInputModifiers::NONE);
}

fn design_program(folder: &Path) {
    let stage = stage(folder, sketching());
    stage.editor.show_form(&stage.macros, "Sketch");
    stage.save("program");
    stage.key(Key::Tab, RawInputModifiers::NONE);
    stage.save("program-control");
    stage.run(C::MenuEditor);
    stage.save("menu-editor");
    stage.window.close();
}

fn draw(folder: &Path) {
    let stage = stage(folder, orders());
    stage.save("empty");
    stage.editor.show_macro(&stage.macros, "Orders.Discount");
    stage.key(Key::Down, RawInputModifiers::NONE);
    stage.key(Key::F9, RawInputModifiers::NONE);
    stage.editor.show_macro(&stage.macros, "Orders.Main");
    stage.save("code");
    stage.key(Key::End, RawInputModifiers::NONE);
    stage.write("\nnumber = Le");
    stage.run(C::ListMembers);
    stage.save("names");
    stage.key(Key::Tab, RawInputModifiers::NONE);
    stage.write("(\"abc\", ");
    stage.save("arguments");
    stage.key(Key::Escape, RawInputModifiers::NONE);
    stage.write("2\n");
    stage.run(C::ErrorList);
    stage.save("errors");
    for _ in 0..3 {
        stage.run(C::Undo);
    }
    stage.editor.show_macro(&stage.macros, "Orders.Main");
    while stage.editor.is_enabled(C::Undo) {
        stage.run(C::Undo);
    }
    stage.editor.start(&stage.macros, "Main", false);
    Dispatcher::ui_thread().run_jobs(None);
    stage.run(C::LocalsWindow);
    stage.save("debugger");
    stage.run(C::ImmediateWindow);
    stage.write("?amount * 2, Now > 0\n");
    stage.save("immediate");
    stage.run(C::CallStack);
    stage.save("calls");
    stage.key(Key::Escape, RawInputModifiers::NONE);
    stage.run(C::Reset);
    stage.run(C::ObjectBrowser);
    stage.save("browser");
    for (command, name) in [(C::Options, "options"), (C::References, "references"), (C::ProjectProperties, "project")] {
        stage.run(command);
        stage.save(name);
        stage.key(Key::Escape, RawInputModifiers::NONE);
    }
    stage.editor.show_macro(&stage.macros, "Orders.Main");
    for (command, name) in [(C::Replace, "replace"), (C::InsertProcedure, "procedure"), (C::AddWatch, "watch")] {
        stage.run(command);
        stage.save(name);
        stage.key(Key::Escape, RawInputModifiers::NONE);
    }
    design(&stage);
    Application::current().expect("an application").set_requested_theme_variant(Some(ThemeVariant::dark()));
    stage.save("dark");
    stage.window.close();
}

fn draw_all(folder: &Path) {
    design_program(folder);
    draw(folder);
}

fn main() {
    let folder = PathBuf::from(std::env::args_os().nth(1).expect("a folder for the pictures"));
    std::fs::create_dir_all(&folder).expect("the folder can be made");
    let session = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
            .after_setup(|_| Application::current().expect("an application").styles().add(FluentTheme::new().as_style()))
    });
    session.dispatch(move || draw_all(&folder), CancellationToken::none()).wait().expect("all pictures are drawn");
}
