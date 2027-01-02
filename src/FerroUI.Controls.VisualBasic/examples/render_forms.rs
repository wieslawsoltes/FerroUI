//! Draws a user form in some states and saves what it looks like.
//!
//! `cargo run -p ferroui-controls-visualbasic --features forms --example render_forms -- FOLDER [FORM.frm]`
//!
//! A form can be given as the description that the files of Visual Basic have.

use ferroui_base::input::{Key, MouseButton, PhysicalKey, RawInputModifiers};
use ferroui_base::media::imaging::{BitmapEncoderOptions, PngBitmapEncoderOptions};
use ferroui_base::styling::ThemeVariant;
use ferroui_base::threading::{CancellationToken, Dispatcher};
use ferroui_base::{IntoRef, Point, Ref};
use ferroui_controls::{AppBuilder, Application, Control, Window};
use ferroui_controls_visualbasic::{Desk, MacroRunner, MacroSurface};
use ferroui_platform_integration::headless::{
    FerroHeadlessPlatformExtensions, FerroHeadlessPlatformOptions, HeadlessUnitTestSession, HeadlessWindowExtensions,
};
use ferroui_platform_integration::{HarfBuzzApplicationExtensions, VelloApplicationExtensions};
use ferroui_themes_fluent::FluentTheme;
use ferroui_visualbasic_forms::{classic_library, office, standard_objects, ApplicationInfo};
use ferroui_visualbasic_host::{MacroApplication, Macros};
use ferroui_visualbasic_project::{Designer, DesignerNode, ModuleKind, ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{Environment, Library, NoEnvironment};
use std::path::{Path, PathBuf};
use std::rc::Rc;

const ORDER: &str = include_str!("../forms/order.txt");

/// A form of Visual Basic 6 with its code.
const SKETCH: &str = include_str!("../forms/sketch.frm");

const CODE: &str = "Private Sub UserForm_Initialize()
    Product.List = Array(\"Bolts\", \"Nails\", \"Nuts\", \"Screws\", \"Washers\")
    Cities.AddItem \"Berlin\": Cities.List(0, 1) = \"Germany\"
    Cities.AddItem \"Kraków\": Cities.List(1, 1) = \"Poland\"
    Cities.AddItem \"Lyon\": Cities.List(2, 1) = \"France\"
    Cities.AddItem \"Porto\": Cities.List(3, 1) = \"Portugal\"
    Cities.AddItem \"Roma\": Cities.List(4, 1) = \"Italy\"
    Cities.AddItem \"Wien\": Cities.List(5, 1) = \"Austria\"
    Cities.ListIndex = 1
    Card = True: Paid = True: Express = True
    Discount = 30: Amount = 12.5
    Notes = \"Please ring twice.\" & vbCrLf & \"The gate is open until six.\"
End Sub
";

struct Own;

impl MacroApplication for Own {
    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(NoEnvironment)
    }
}

/// A program of Visual Basic 6.
struct Program;

impl MacroApplication for Program {
    fn libraries(&self) -> Vec<Rc<Library>> {
        vec![standard_objects(), classic_library(&Rc::new(ApplicationInfo::default()))]
    }

    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(NoEnvironment)
    }
}

struct Surface;

impl MacroSurface for Surface {}

fn save(window: &Ref<Window>, folder: &Path, name: &str) {
    Dispatcher::ui_thread().run_jobs(None);
    let frame = window.capture_rendered_frame().expect("a frame");
    let mut file = std::fs::File::create(folder.join(format!("{name}.png"))).expect("the picture can be created");
    let options = BitmapEncoderOptions::Png(PngBitmapEncoderOptions::default());
    frame.save(&mut file, &options).expect("the picture can be saved");
}

fn open() -> (Ref<Desk>, Ref<Window>) {
    let desk = Desk::new();
    let window = Window::new();
    window.set_width(620.0);
    window.set_height(520.0);
    window.set_content(Some(Rc::new((&desk).into_ref() as Ref<Control>)));
    window.show();
    (desk, window)
}

/// Runs the program of a form of Visual Basic 6.
fn draw_classic(folder: &Path, form: &str) {
    let (desk, window) = open();
    let runner = MacroRunner::new(&desk, Rc::new(Surface));
    let macros = Macros::new(Rc::new(Program));
    let name = form.lines().find_map(|line| line.strip_prefix("Attribute VB_Name = ")).expect("a name").trim_matches('"');
    let mut read = |path: &str| {
        let text = match path {
            // The timers would change the pictures.
            "Form.frm" => form.replace("\r\n", "\n").replace("Interval  ", "Tag       "),
            "Start.bas" => format!("Attribute VB_Name = \"Start\"\nSub Main()\n{name}.Show\nEnd Sub\n"),
            _ => return None,
        };
        Some(text.replace('\n', "\r\n").into_bytes())
    };
    let project = "Type=Exe\r\nForm=Form.frm\r\nModule=Start; Start.bas\r\nStartup=\"Sub Main\"\r\nName=\"Program\"\r\n";
    macros.set_project(Some(VisualBasicProject::open(project.as_bytes(), &mut read).expect("a project")));
    macros.set_enabled(true);
    runner.run(&macros, "Main", Vec::new());
    save(&window, folder, "classic");
    if form != SKETCH {
        return;
    }
    let to = |x: f64, y: f64, keys: RawInputModifiers| window.mouse_move(Point::new(x, y), keys);
    let press = |x: f64, y: f64, button: MouseButton| {
        to(x, y, RawInputModifiers::NONE);
        window.mouse_down(Point::new(x, y), button, RawInputModifiers::NONE);
        Dispatcher::ui_thread().run_jobs(None);
    };
    press(150.0, 260.0, MouseButton::Left);
    for step in 0..60 {
        let along = f64::from(step);
        to(150.0 + along * 4.0, 260.0 + (along / 6.0).sin() * 60.0, RawInputModifiers::LEFT_MOUSE_BUTTON);
        Dispatcher::ui_thread().run_jobs(None);
    }
    window.mouse_up(Point::new(386.0, 260.0), MouseButton::Left, RawInputModifiers::NONE);
    press(300.0, 200.0, MouseButton::Right);
    window.mouse_up(Point::new(300.0, 200.0), MouseButton::Right, RawInputModifiers::NONE);
    save(&window, folder, "classic-menu");
    window.close();
}

fn draw(folder: &Path, form: &str, code: &str) {
    let (desk, window) = open();
    let runner = MacroRunner::new(&desk, Rc::new(Surface));
    let macros = Macros::new(Rc::new(Own));
    let mut project = VisualBasicProject::new("VBAProject");
    let root = DesignerNode::parse(form).0.expect("a form");
    let (name, size) = (root.name.clone(), ["Width", "Height"].map(|own| root.property(own).and_then(|own| own.number())));
    let mut own = ProjectModule::new(&name, ModuleKind::Form, code);
    own.designer = Some(office::save(&Designer { root, ..Designer::default() }).expect("a form that can be saved"));
    project.modules = vec![own, ProjectModule::standard("Module1", &format!("Sub Main()\n{name}.Show\nEnd Sub\n"))];
    macros.set_project(Some(project));
    macros.set_enabled(true);
    runner.run(&macros, "Main", Vec::new());
    save(&window, folder, "form");
    if form != ORDER {
        return println!("{name} {size:?}");
    }
    let key = |key: Key, modifiers: RawInputModifiers| {
        window.key_press(key, modifiers, PhysicalKey::None, None);
        window.key_release(key, modifiers, PhysicalKey::None, None);
        Dispatcher::ui_thread().run_jobs(None);
    };
    "Ada Lovelace".chars().for_each(|letter| window.key_text_input(&letter.to_string()));
    key(Key::Tab, RawInputModifiers::NONE);
    key(Key::N, RawInputModifiers::NONE);
    window.key_text_input("n");
    key(Key::Down, RawInputModifiers::ALT);
    save(&window, folder, "list");
    key(Key::Escape, RawInputModifiers::NONE);
    for _ in 0..3 {
        key(Key::Tab, RawInputModifiers::NONE);
    }
    window.mouse_move(Point::new(450.0, 440.0), RawInputModifiers::NONE);
    save(&window, folder, "focus");
    window.mouse_down(Point::new(164.0, 318.0), MouseButton::Left, RawInputModifiers::NONE);
    window.mouse_up(Point::new(164.0, 318.0), MouseButton::Left, RawInputModifiers::NONE);
    save(&window, folder, "page");
    window.close();
}

fn main() {
    let mut arguments = std::env::args().skip(1);
    let folder = PathBuf::from(arguments.next().unwrap_or_else(|| "target/forms".to_owned()));
    std::fs::create_dir_all(&folder).expect("the folder can be created");
    let form = arguments.next().map(|path| std::fs::read_to_string(path).expect("the form can be read"));
    let session = HeadlessUnitTestSession::start_new(|| {
        AppBuilder::configure::<Application>()
            .use_vello()
            .use_harfbuzz()
            .use_headless(FerroHeadlessPlatformOptions { use_headless_drawing: false, ..Default::default() })
            .after_setup(|_| {
                let application = Application::current().expect("an application");
                application.set_requested_theme_variant(Some(ThemeVariant::light()));
                application.styles().add(FluentTheme::new().as_style());
            })
    });
    let work = move || match &form {
        Some(form) if form.contains("Begin VB.") => draw_classic(&folder, form),
        Some(form) => draw(&folder, form, ""),
        None => {
            draw(&folder, ORDER, CODE);
            draw_classic(&folder, SKETCH);
        }
    };
    session.dispatch(work, CancellationToken::none()).wait().expect("the pictures are drawn");
}
