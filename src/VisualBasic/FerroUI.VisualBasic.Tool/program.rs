//! Runs programs in a terminal.

use crate::Terminal;
use ferroui_platform_core::utilities::TimeZoneInfo;
use ferroui_visualbasic_project::{add_app, App, Executable};
use ferroui_visualbasic_runtime::{
    settings_folder, standard_library, Environment, FileSystem, FrameInfo, HostObject, Library, Machine, NativeEnvironment,
    Object, Outcome, Program, Progress, Request, Value,
};
use std::io::{Read, Seek, SeekFrom};
use std::path::Path;
use std::rc::Rc;

/// What a program in a terminal has for the objects of Visual Basic 6.
struct Global(Object);

impl HostObject for Global {
    fn class(&self) -> (&'static str, &'static str) {
        ("VB", "Global")
    }
}

/// The world of a program: the computer, and the object `App`.
struct World {
    computer: NativeEnvironment,
    global: Object,
}

impl Environment for World {
    fn now(&self) -> f64 {
        self.computer.now()
    }
    fn print(&self, line: &str) {
        self.computer.print(line);
    }
    fn files(&self) -> Option<Rc<dyn FileSystem>> {
        self.computer.files()
    }
    fn global_object(&self, library: &str, _class: &str) -> Option<Object> {
        (library == "VB").then(|| self.global.clone())
    }
    fn call_declared(&self, library: &str, function: &str, arguments: &mut [Value]) -> Outcome {
        self.computer.call_declared(library, function, arguments)
    }
    fn start_program(&self, command: &str, style: i32) -> Outcome<f64> {
        self.computer.start_program(command, style)
    }
    fn variable(&self, name: &str) -> Option<String> {
        self.computer.variable(name)
    }
    fn setting(&self, application: &str, section: &str, key: &str) -> Option<String> {
        self.computer.setting(application, section, key)
    }
    fn settings(&self, application: &str, section: &str) -> Vec<(String, String)> {
        self.computer.settings(application, section)
    }
    fn change_setting(&self, application: &str, section: Option<&str>, key: Option<&str>, value: Option<&str>) -> Outcome<()> {
        self.computer.change_setting(application, section, key, value)
    }
    fn beep(&self) {
        self.computer.beep();
    }
    fn command_line(&self) -> String {
        self.computer.command_line()
    }
}

/// The library `VB` of a program without windows.
pub(crate) fn console_library() -> Rc<Library> {
    let mut library = Library::new("VB", "Visual Basic objects and procedures");
    add_app(&mut library);
    library.class::<Global>("Global", |class| {
        class.is_global();
        class.get("App As App", |_, own| Ok(Value::Object(Some(own.0.clone()))));
    });
    Rc::new(library)
}

/// The libraries of a program, in the order that the compiler has them in as well.
pub(crate) fn libraries() -> Vec<Rc<Library>> {
    let mut libraries = standard_library();
    let at = libraries.iter().position(|own| &*own.name == "Scripting").unwrap_or(libraries.len());
    libraries.insert(at, console_library());
    libraries
}

/// Why a program did not come to its end.
pub(crate) struct Failure {
    pub number: i32,
    pub text: String,
    pub calls: Vec<FrameInfo>,
}

/// The buttons of a message, by their names.
fn buttons(style: i32) -> &'static [(i32, &'static str)] {
    match style & 7 {
        1 => &[(1, "OK"), (2, "Cancel")],
        2 => &[(3, "Abort"), (4, "Retry"), (5, "Ignore")],
        3 => &[(6, "Yes"), (7, "No"), (2, "Cancel")],
        4 => &[(6, "Yes"), (7, "No")],
        5 => &[(4, "Retry"), (2, "Cancel")],
        _ => &[(1, "OK")],
    }
}

/// Shows a message, and asks for one of its buttons if there are several.
fn message(terminal: &dyn Terminal, text: &str, style: i32, title: &str) -> i32 {
    let buttons = buttons(style);
    let usual = buttons[(style >> 8 & 3) as usize % buttons.len()].0;
    terminal.line(&if title.is_empty() { text.to_owned() } else { format!("{title}: {text}") });
    if buttons.len() == 1 {
        return usual;
    }
    let names: Vec<&str> = buttons.iter().map(|(_, name)| *name).collect();
    loop {
        let Some(answer) = terminal.ask(&format!("{}? ", names.join(" / "))) else { return usual };
        let answer = answer.trim().to_lowercase();
        if answer.is_empty() {
            return usual;
        }
        if let Some((number, _)) = buttons.iter().find(|(_, name)| name.to_lowercase().starts_with(&answer)) {
            return *number;
        }
    }
}

/// How to run a program.
pub(crate) struct Start<'a> {
    pub executable: &'a Executable,
    pub program: Rc<Program>,
    /// The folder of the program.
    pub folder: &'a str,
    pub arguments: &'a [String],
    /// The procedure to begin with.
    pub procedure: Option<&'a str>,
}

/// Arguments as `Command` gives them.
fn command_line(arguments: &[String]) -> String {
    let quoted = |own: &String| if own.is_empty() || own.contains([' ', '\t']) { format!("\"{own}\"") } else { own.clone() };
    arguments.iter().map(quoted).collect::<Vec<_>>().join(" ")
}

/// Runs a program to its end.
pub(crate) fn start(start: &Start<'_>, terminal: &Rc<dyn Terminal>) -> Result<(), Failure> {
    let app = Object::new(App::new(start.executable, start.folder));
    let lines = terminal.clone();
    let mut computer = NativeEnvironment::new(move |line| lines.line(line))
        .with_offset(minutes_from_utc())
        .with_command_line(&command_line(start.arguments));
    if let Some(folder) = settings_folder() {
        computer = computer.with_settings(folder);
    }
    let world = Rc::new(World { computer, global: Object::new(Global(app.clone())) });
    let libraries = libraries();
    let mut machine = Machine::new(start.program.clone(), libraries, world.clone());
    let none = |text: String| Failure { number: 0, text, calls: Vec::new() };
    let first = match start.procedure {
        Some(name) => machine.plan_named(name, Vec::new()).ok_or_else(|| none(format!("there is no procedure {name}"))),
        None if start.executable.form.is_some() => {
            Err(none("the program begins with a form, and a terminal has none".to_owned()))
        }
        None => machine.plan_named("Main", Vec::new()).ok_or_else(|| none("there is no procedure Main".to_owned())),
    }?;
    if let Err(fault) = machine.start_call(first) {
        let text = fault.as_error().map(|error| error.description.to_str()).unwrap_or_default();
        return Err(Failure { number: fault.number(), text, calls: Vec::new() });
    }
    loop {
        match machine.run(1_000_000) {
            Progress::Yielded => {}
            Progress::Waiting(request) => {
                let title = |own: Option<ferroui_visualbasic_runtime::Text>| {
                    own.map_or_else(|| app.downcast::<App>().map(App::title).unwrap_or_default(), |own| own.to_str())
                };
                let answer = match request {
                    Request::Message { text, buttons, title: own } => {
                        Ok(Value::Long(message(&**terminal, &text.to_str(), buttons, &title(own))))
                    }
                    Request::Input { text, usual, .. } => {
                        let usual = usual.to_str();
                        let prompt = if usual.is_empty() { format!("{text} ") } else { format!("{text} [{usual}] ") };
                        let answer = terminal.ask(&prompt);
                        Ok(Value::text(answer.as_deref().map_or("", |answer| if answer.is_empty() { &usual } else { answer })))
                    }
                    Request::Wait(until) => {
                        terminal.sleep((until - world.now()) * 86_400.0);
                        Ok(Value::Empty)
                    }
                    Request::Events => Ok(Value::Empty),
                    Request::Form(_) | Request::Host(_) => Err(ferroui_visualbasic_runtime::Fault::error(398)),
                };
                machine.answer(answer);
            }
            Progress::Paused => machine.set_step(ferroui_visualbasic_runtime::DebugStep::Run),
            Progress::Failed(error) => {
                return Err(Failure { number: error.number, text: error.description.to_str(), calls: machine.calls() });
            }
            Progress::Finished(_) | Progress::Ended | Progress::Idle => return Ok(()),
        }
    }
}

/// How far the local time is from UTC, in minutes.
fn minutes_from_utc() -> i32 {
    let now = ferroui_platform_core::utilities::DateTime::utc_now();
    (TimeZoneInfo::get_local_utc_offset(now).total_seconds() / 60.0) as i32
}

/// The program behind this one, and its folder.
pub fn built_in() -> Option<(Executable, String)> {
    let path = std::env::current_exe().ok()?;
    let mut file = std::fs::File::open(&path).ok()?;
    let tail = Executable::TAIL as i64;
    let end = file.seek(SeekFrom::End(-tail)).ok()?;
    let mut bytes = Vec::new();
    file.read_to_end(&mut bytes).ok()?;
    let length = Executable::length_by_tail(&bytes)?;
    file.seek(SeekFrom::Start(end.checked_sub(length)?)).ok()?;
    bytes.clear();
    file.take(length).read_to_end(&mut bytes).ok()?;
    let folder = path.parent().unwrap_or(Path::new("")).to_string_lossy().into_owned();
    Some((Executable::from_bytes(&bytes).ok()?, folder))
}

/// Runs a program that was built, and gives its exit code.
pub fn run_executable(executable: &Executable, folder: &str, arguments: &[String], terminal: Rc<dyn Terminal>) -> u8 {
    let Some(program) = Program::from_bytes(&executable.program) else {
        terminal.note("The program is of another version of the runtime.");
        return 1;
    };
    let program = Rc::new(program);
    let begun = Start { executable, program: program.clone(), folder, arguments, procedure: None };
    match start(&begun, &terminal) {
        Ok(()) => 0,
        Err(failure) => {
            terminal.note(&failure.message());
            if let Some(last) = failure.calls.first() {
                let module = program.modules.get(usize::from(last.module)).map_or("", |module| &*module.name);
                terminal.note(&format!("    in {module}.{}", last.name));
            }
            1
        }
    }
}

impl Failure {
    pub fn message(&self) -> String {
        if self.number == 0 {
            return self.text.clone();
        }
        format!("Run-time error '{}': {}", self.number, self.text)
    }
}
