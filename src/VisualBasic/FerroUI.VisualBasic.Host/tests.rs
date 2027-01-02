use crate::{
    office_library, parse_macro_name, CommandBars, DocumentProperties, FileRequest, MacroApplication, MacroError, Macros,
    PropertyStore,
};
use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{
    Connections, Environment, HostObject, Library, Object, Outcome, Progress, Request, Text, Value,
};
use std::cell::RefCell;
use std::rc::{Rc, Weak};

/// An application with one document that has a name, an event and a list of lines.
#[derive(Default)]
struct World {
    lines: RefCell<Vec<String>>,
    connections: Connections,
    bars: CommandBars,
    macros: RefCell<Weak<Macros>>,
    title: RefCell<String>,
}

struct Application(Rc<World>);
struct Document(Rc<World>);

impl HostObject for Application {
    fn class(&self) -> (&'static str, &'static str) {
        ("Test", "Application")
    }
}

impl HostObject for Document {
    fn class(&self) -> (&'static str, &'static str) {
        ("Test", "Document")
    }
    fn connections(&self) -> Option<&Connections> {
        Some(&self.0.connections)
    }
}

struct Names(Rc<World>);

impl PropertyStore for Names {
    fn names(&self) -> Vec<String> {
        vec!["Title".into()]
    }
    fn get(&self, _: &str) -> Value {
        Value::text(self.0.title.borrow().as_str())
    }
    fn set(&self, _: &str, value: &Value) -> Outcome<()> {
        *self.0.title.borrow_mut() = value.to_str()?;
        Ok(())
    }
}

struct Host(Rc<World>);

impl Environment for Host {
    fn print(&self, line: &str) {
        self.0.lines.borrow_mut().push(line.to_owned());
    }
    fn global_object(&self, _: &str, _: &str) -> Option<Object> {
        Some(Object::new(Application(self.0.clone())))
    }
    fn object_of_module(&self, module: &str) -> Option<Object> {
        (module == "ThisDocument").then(|| Object::new(Document(self.0.clone())))
    }
}

impl MacroApplication for Host {
    fn libraries(&self) -> Vec<Rc<Library>> {
        let mut library = Library::new("Test", "An application");
        library.class::<Application>("Application", |class| {
            class
                .is_global()
                .get("CommandBars As CommandBars", |_, this| Ok(Object::new(this.0.bars.clone()).into()))
                .function("FileDialog(Kind As Long) As FileDialog", |call, _| {
                    Ok(crate::office::FileDialog::object(call.long(0)?)?.into())
                })
                .get("Properties As DocumentProperties", |_, this| {
                    Ok(Object::new(DocumentProperties::new(Rc::new(Names(this.0.clone())))).into())
                })
                .function("Evaluate(Name As String) As Variant", |call, this| {
                    let name = call.string(0)?;
                    let macros = this.0.macros.borrow().upgrade().unwrap();
                    macros.clone().lend(call.machine, || macros.call_function(&name, vec![Value::Long(20)]))
                });
        });
        library.class::<Document>("Document", |class| {
            class.event("Open(Name As String)").get("Name As String", |_, _| Ok(Value::text("Doc")));
        });
        vec![Rc::new(library), office_library()]
    }

    fn environment(&self) -> Rc<dyn Environment> {
        Rc::new(Host(self.0.clone()))
    }

    fn class_of(&self, module: &ProjectModule) -> Option<(&'static str, &'static str)> {
        (module.name == "ThisDocument").then_some(("Test", "Document"))
    }
}

fn world(modules: Vec<ProjectModule>) -> (Rc<World>, Rc<Macros>) {
    let world = Rc::new(World { bars: CommandBars::new(&["Cell"]), ..World::default() });
    let macros = Macros::new(Rc::new(Host(world.clone())));
    *world.macros.borrow_mut() = Rc::downgrade(&macros);
    let mut project = VisualBasicProject::new("VBAProject");
    project.modules = modules;
    macros.set_project(Some(project));
    macros.set_enabled(true);
    (world, macros)
}

fn run(macros: &Macros, name: &str) -> Progress {
    macros.start(name, Vec::new()).unwrap();
    macros.step(1_000_000)
}

#[test]
fn files_are_asked_for() {
    let code = "Sub Main()\nDim file\nWith Application.FileDialog(msoFileDialogFilePicker)\n.Filters.Clear\n\
        .Filters.Add \"Texts\", \"*.txt, *.csv\"\n.AllowMultiSelect = True\nIf .Show = -1 Then\n\
        For Each file In .SelectedItems\nDebug.Print file\nNext\nEnd If\nEnd With\nEnd Sub\n";
    let code = code.replace("Application.", "");
    let (world, macros) = world(vec![ProjectModule::standard("Module1", &code)]);
    let Progress::Waiting(Request::Host(request)) = run(&macros, "Main") else { panic!("no question") };
    let request = request.downcast::<FileRequest>().unwrap();
    assert_eq!((request.filters.len(), request.filters[0].patterns.as_str()), (1, "*.txt;*.csv"));
    macros.answer(request.finish(Some(vec!["/a.txt".into(), "/b.txt".into()])));
    assert!(matches!(macros.step(1000), Progress::Finished(_)));
    assert_eq!(world.lines.take(), ["/a.txt", "/b.txt"]);
}

#[test]
fn bars_and_properties_are_shared() {
    let code = "Sub Main()\nDim own As CommandBarControl, button As CommandBarButton\n\
        Set own = CommandBars(\"Cell\").Controls.Add(Type:=msoControlPopup)\nown.Caption = \"My &tools\"\n\
        Set button = own.Controls.Add(msoControlButton)\nbutton.Caption = \"Go\": button.OnAction = \"Module1.Go\"\n\
        button.BeginGroup = True: button.State = msoButtonDown\n\
        Debug.Print CommandBars(\"Cell\").Controls(\"My tools\").Controls(1).Caption, TypeName(own)\n\
        Properties(\"Title\") = \"New\"\nDebug.Print Properties(1).Name & \"=\" & Properties(\"title\")\n\
        Dim late As Object\nSet late = Properties\nlate(\"Title\") = \"Later\"\nlate.Item(1) = late(1) & \"!\"\n\
        Debug.Print Properties(1)\nEnd Sub\n";
    let (world, macros) = world(vec![ProjectModule::standard("Module1", code)]);
    let progress = run(&macros, "Main");
    assert!(matches!(progress, Progress::Finished(_)), "{progress:?} {:?}", macros.compilation().problems);
    assert_eq!(world.lines.take(), ["Go            CommandBarPopup", "Title=New", "Later!"]);
    let commands = world.bars.bar("cell").unwrap().commands();
    let menu = commands[0].menu.as_ref().unwrap().commands();
    assert_eq!((menu[0].macro_name(), menu[0].is_down(), menu[0].begins_group()), ("Module1.Go".into(), true, true));
}

#[test]
fn events_functions_and_security() {
    let document = "Private Sub Document_Open(ByVal Name As String)\nDebug.Print Me.Name, Name\nEnd Sub\n";
    let module = "Public count As Long\nFunction Twice(x)\ncount = count + 1\nTwice = x * 2\nEnd Function\n\
        Sub Main()\nDebug.Print Evaluate(\"Twice\"), count\nEnd Sub\n\
        Private Function Hidden()\nEnd Function\nSub WithArguments(a)\nEnd Sub\n";
    let modules = vec![ProjectModule::document("ThisDocument", "{0}", document), ProjectModule::standard("Module1", module)];
    let (world, macros) = world(modules);
    macros.set_enabled(false);
    assert_eq!(macros.start("Main", Vec::new()), Err(MacroError::Disabled));
    assert!(!macros.raise(&world.connections, "Open", &[Value::text("x")]));
    macros.set_enabled(true);
    assert!(macros.raise(&world.connections, "Open", &[Value::text("x")]), "{:?}", macros.compilation().problems);
    assert!(!macros.raise(&world.connections, "Close", &[]));
    macros.step(1000);
    assert_eq!(world.lines.take(), ["Doc           x"]);
    // The function of a formula runs in the same program as the macro that calculates it.
    assert!(matches!(run(&macros, "Module1.Main"), Progress::Finished(_)));
    assert_eq!(world.lines.take(), [" 40            1 "]);
    assert_eq!(macros.call_function("twice", vec![Value::Long(4)]).unwrap(), Value::Long(8));
    assert!(!macros.is_running());
    let mut names: Vec<_> = macros.functions().values().map(|name| name.to_string()).collect();
    names.sort();
    assert_eq!(names, ["Twice"]);
    let names: Vec<_> = macros.list().into_iter().map(|own| own.name).collect();
    assert_eq!(names, ["Main"]);
}

#[test]
fn a_module_with_a_mistake_does_not_run() {
    let modules = vec![
        ProjectModule::standard("Module1", "Sub Main()\nx = = 1\nEnd Sub\nSub Other()\nEnd Sub\n"),
        ProjectModule::standard("Module2", "Sub Good()\nDebug.Print 1\nEnd Sub\n"),
    ];
    let (_, macros) = world(modules);
    assert!(matches!(macros.start("Other", Vec::new()), Err(MacroError::Problem(_))));
    assert!(matches!(run(&macros, "Good"), Progress::Finished(_)));
    macros.change_project(|project| project.modules[0].code = "Sub Main()\nEnd Sub\n".into());
    assert!(matches!(run(&macros, "Main"), Progress::Finished(_)));
}

#[test]
fn names_of_buttons() {
    let name = |text: &str| {
        let own = parse_macro_name(text);
        (own.document.unwrap_or_default(), own.name, own.arguments.len())
    };
    assert_eq!(name("Main"), (String::new(), "Main".into(), 0));
    assert_eq!(name("[0]!Main"), (String::new(), "Main".into(), 0));
    assert_eq!(name("Book1.xlsm!Module1.Main"), ("Book1.xlsm".into(), "Module1.Main".into(), 0));
    assert_eq!(name("'It''s 1.xlsm'!Main"), ("It's 1.xlsm".into(), "Main".into(), 0));
    assert_eq!(name("'Main \"a, b\", 2'"), (String::new(), "Main".into(), 2));
    assert_eq!(name("'Book1.xlsm!Main 1, True, 2.5'"), ("Book1.xlsm".into(), "Main".into(), 3));
    assert_eq!(parse_macro_name("'Main \"a\"\"b\"'").arguments, [Value::String(Text::from("a\"b"))]);
}
