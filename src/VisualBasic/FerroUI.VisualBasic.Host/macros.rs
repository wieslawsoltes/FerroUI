//! The macros of a document.

use ferroui_visualbasic_compiler::{compile, macros_of, Compilation, Problem, Scope};
use ferroui_visualbasic_project::{ModuleKind, ProjectModule, VisualBasicProject};
use ferroui_visualbasic_runtime::{
    standard_library, Connections, Continuation, Environment, ErrorInfo, Fault, Finished, Library, Machine, NoEnvironment,
    Outcome, Planned, Procedure, Program, Progress, Value,
};
use ferroui_visualbasic_syntax::{fold, Access, Item, Literal, ProcedureKind};
use rustc_hash::FxHashMap;
use std::cell::{Cell, Ref, RefCell};
use std::fmt;
use std::rc::Rc;

/// What an application gives the macros of its documents.
pub trait MacroApplication {
    /// The libraries of the application beside the standard ones, such as its object model.
    fn libraries(&self) -> Vec<Rc<Library>> {
        Vec::new()
    }

    /// What the macros can use of the world. Its objects are those of the document.
    fn environment(&self) -> Rc<dyn Environment>;

    /// The library and the class of the object that a module of a document or of a form belongs to.
    fn class_of(&self, _module: &ProjectModule) -> Option<(&'static str, &'static str)> {
        None
    }

    /// The controls of a form, with the library and the class of each.
    fn parts_of(&self, _module: &ProjectModule) -> Vec<(String, &'static str, &'static str)> {
        Vec::new()
    }

    /// What the controls of forms can be bound to, such as the cells of the document.
    #[cfg(feature = "forms")]
    fn form_data(&self) -> Option<Rc<dyn ferroui_visualbasic_forms::FormData>> {
        None
    }

    /// The project has another program than before. Functions of formulas can be other ones.
    fn changed(&self) {}
}

/// Why a macro did not start.
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum MacroError {
    /// The user has not let the macros of the document run.
    Disabled,
    /// There is no procedure with this name.
    NotFound(String),
    /// The procedure has a mistake.
    Problem(Problem),
    /// The arguments do not fit.
    Failed(ErrorInfo),
}

impl fmt::Display for MacroError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Disabled => f.write_str(
                "Cannot run the macro. The macro may not be available in this document or all macros may be disabled.",
            ),
            Self::NotFound(name) => write!(f, "Cannot run the macro '{name}'. There is no macro with this name."),
            Self::Problem(problem) => write!(f, "Compile error: {}", problem.message),
            Self::Failed(error) => write!(f, "Run-time error '{}': {}", error.number, error.description),
        }
    }
}

impl std::error::Error for MacroError {}

/// A macro that the user can run.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct MacroInfo {
    pub module: String,
    pub name: String,
    pub description: String,
    /// The letter that runs it with Ctrl, or with Ctrl and Shift where it is a capital one.
    pub key: Option<char>,
}

impl MacroInfo {
    /// The name with that of its module.
    pub fn full_name(&self) -> String {
        format!("{}.{}", self.module, self.name)
    }
}

/// The parts of the name of a macro as a button has it: `'Book 1.xlsm'!Module1.Main`.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MacroName {
    /// The document, where it is another one.
    pub document: Option<String>,
    pub name: String,
    pub arguments: Vec<Value>,
}

/// Reads the name of a macro. It can have arguments, which a button has like `'Main "a", 2'`.
pub fn parse_macro_name(text: &str) -> MacroName {
    let text = text.trim();
    let (document, rest) = match text.rfind('!').filter(|at| !text[*at..].contains('"')) {
        Some(at) => (Some(&text[..at]), &text[at + 1..]),
        None => (None, text),
    };
    // The quotes can be around the document, or around all of it.
    let (document, rest) = match document {
        Some(document) if document.starts_with('\'') && rest.ends_with('\'') && !document.ends_with('\'') => {
            (Some(&document[1..]), &rest[..rest.len() - 1])
        }
        other => (other, rest.strip_prefix('\'').and_then(|rest| rest.strip_suffix('\'')).unwrap_or(rest)),
    };
    let document = document.map(|own| own.trim_matches('\'').replace("''", "'"));
    let document = document.filter(|own| !own.is_empty() && !(own.starts_with('[') && own.ends_with(']')));
    let (name, list) = rest.trim().split_once([' ', '(']).unwrap_or((rest.trim(), ""));
    MacroName { document, name: name.to_owned(), arguments: arguments_of(list.trim_end_matches(')')) }
}

/// The constants of a list of arguments.
fn arguments_of(text: &str) -> Vec<Value> {
    let mut values = Vec::new();
    let mut rest = text.trim();
    while !rest.is_empty() {
        let mut is_quoted = false;
        let end = rest.find(|sign| {
            is_quoted ^= sign == '"';
            sign == ',' && !is_quoted
        });
        let (one, after) = end.map_or((rest, ""), |end| (&rest[..end], &rest[end + 1..]));
        let one = one.trim();
        values.push(match one.strip_prefix('"').and_then(|one| one.strip_suffix('"')) {
            Some(text) => Value::text(text.replace("\"\"", "\"")),
            None if one.eq_ignore_ascii_case("True") => Value::TRUE,
            None if one.eq_ignore_ascii_case("False") => Value::FALSE,
            None => match (one.parse::<i32>(), one.parse::<f64>()) {
                (Ok(number), _) => Value::Long(number),
                (_, Ok(number)) => Value::Double(number),
                _ => Value::text(one),
            },
        });
        rest = after.trim();
    }
    values
}

/// How many compiled expressions are kept.
const MOST_EXPRESSIONS: usize = 200;

/// A library and a class in it.
type Class = (&'static str, &'static str);

/// The functions of a project that formulas can call, by their folded names.
type Functions = FxHashMap<String, Rc<str>>;

/// The macros of one document: its project, and the machine that runs it.
pub struct Macros {
    application: Rc<dyn MacroApplication>,
    libraries: Vec<Rc<Library>>,
    project: Rc<RefCell<Option<VisualBasicProject>>>,
    /// Another number after each change of the project.
    revision: Cell<u64>,
    is_enabled: Cell<bool>,
    compilation: RefCell<Option<Rc<Compilation>>>,
    functions: RefCell<Option<Rc<Functions>>>,
    /// The machine; `None` while it runs.
    machine: RefCell<Option<Machine>>,
    /// Whether the machine is the one of the program.
    is_ready: Cell<bool>,
    /// The expressions that were compiled last, with their scopes.
    expressions: RefCell<Vec<(Scope, String, Rc<Procedure>)>>,
    /// Whether something uses the machine.
    is_running: Cell<bool>,
    /// Takes the place of the machine while a function of the host lends it.
    spare: RefCell<Option<Machine>>,
}

fn idle_machine() -> Machine {
    Machine::new(Rc::new(Program::default()), Vec::new(), Rc::new(NoEnvironment))
}

impl Macros {
    /// The macros of a document that has none yet.
    pub fn new(application: Rc<dyn MacroApplication>) -> Rc<Self> {
        #[cfg_attr(not(feature = "forms"), expect(unused_mut))]
        let mut libraries = application.libraries();
        #[cfg(feature = "forms")]
        libraries.extend([ferroui_visualbasic_forms::forms_library(), ferroui_visualbasic_forms::standard_objects()]);
        Rc::new(Self {
            application,
            libraries,
            project: Rc::default(),
            revision: Cell::new(0),
            is_enabled: Cell::new(false),
            compilation: RefCell::default(),
            functions: RefCell::default(),
            machine: RefCell::default(),
            is_ready: Cell::new(false),
            expressions: RefCell::default(),
            is_running: Cell::new(false),
            spare: RefCell::default(),
        })
    }

    /// Takes the project of a document. What ran is over.
    pub fn set_project(&self, project: Option<VisualBasicProject>) {
        *self.project.borrow_mut() = project;
        self.forget();
    }

    /// The project, where the document has one.
    pub fn project(&self) -> Ref<'_, Option<VisualBasicProject>> {
        self.project.borrow()
    }

    /// Changes the project, and makes one if there is none. What ran is over, as with an editor of
    /// Office after such a change.
    pub fn change_project<T>(&self, change: impl FnOnce(&mut VisualBasicProject) -> T) -> T {
        let result = change(self.project.borrow_mut().get_or_insert_with(|| VisualBasicProject::new("VBAProject")));
        self.forget();
        result
    }

    /// A number that is another one after each change of the project, for who saves it.
    pub fn revision(&self) -> u64 {
        self.revision.get()
    }

    /// Changes what does not belong to the program, such as where its windows are. What runs goes on.
    pub fn change_settings<T>(&self, change: impl FnOnce(&mut VisualBasicProject) -> T) -> Option<T> {
        self.revision.set(self.revision.get() + 1);
        self.project.borrow_mut().as_mut().map(change)
    }

    /// Whether there is a macro, or any other code.
    pub fn has_code(&self) -> bool {
        self.project.borrow().as_ref().is_some_and(VisualBasicProject::has_code)
    }

    /// Whether the user lets the macros run.
    pub fn is_enabled(&self) -> bool {
        self.is_enabled.get()
    }

    /// Lets the macros run, or not any more.
    pub fn set_enabled(&self, is_enabled: bool) {
        if self.is_enabled.replace(is_enabled) != is_enabled {
            if !is_enabled {
                self.stop();
                self.is_ready.set(false);
            }
            self.application.changed();
        }
    }

    fn forget(&self) {
        self.revision.set(self.revision.get() + 1);
        self.compilation.take();
        self.functions.take();
        self.expressions.take();
        self.reset();
        self.application.changed();
    }

    /// The libraries that the macros are compiled with, in their order of names.
    pub fn libraries(&self) -> Vec<Rc<Library>> {
        let mut all = standard_library();
        let at = all.iter().position(|own| &*own.name == "Scripting").unwrap_or(all.len());
        all.splice(at..at, self.libraries.iter().cloned());
        all
    }

    /// The compiled project. It is compiled when it is asked for the first time after a change.
    pub fn compilation(&self) -> Rc<Compilation> {
        if let Some(own) = &*self.compilation.borrow() {
            return own.clone();
        }
        let empty = VisualBasicProject::new("VBAProject");
        let project = self.project.borrow();
        let compilation = Rc::new(self.compile(project.as_ref().unwrap_or(&empty)));
        *self.compilation.borrow_mut() = Some(compilation.clone());
        compilation
    }

    /// The compiled project with newer texts of some modules, which the project does not have yet.
    /// An editor uses it for its help while the user writes.
    pub fn compile_with(&self, newer: &[(&str, &str)]) -> Rc<Compilation> {
        let mut project = self.project.borrow().clone().unwrap_or_else(|| VisualBasicProject::new("VBAProject"));
        for (name, code) in newer {
            if let Some(module) = project.module_mut(name) {
                (*code).clone_into(&mut module.code);
            }
        }
        Rc::new(self.compile(&project))
    }

    fn compile(&self, project: &VisualBasicProject) -> Compilation {
        let mut source = project.to_compiler(&self.libraries);
        for (module, own) in source.modules.iter_mut().zip(&project.modules) {
            let (host, parts) = self.objects_of(own);
            if host.is_none() && parts.is_empty() {
                continue;
            }
            let mut changed = (**module).clone();
            if let Some((library, class)) = host {
                changed = changed.with_host(library, class);
            }
            for (name, library, class) in parts {
                changed = changed.with_part(&name, library, class);
            }
            *module = Rc::new(changed);
        }
        compile(&source)
    }

    /// The class of the object that a module belongs to, and the objects in it by their names.
    fn objects_of(&self, module: &ProjectModule) -> (Option<Class>, Vec<(String, &'static str, &'static str)>) {
        #[cfg(feature = "forms")]
        if let Some(parts) = crate::forms::parts_of(module) {
            return (Some(("MSForms", "UserForm")), parts);
        }
        (self.application.class_of(module), self.application.parts_of(module))
    }

    /// What the macros can use of the world.
    fn environment(&self) -> Rc<dyn Environment> {
        let own = self.application.environment();
        #[cfg(feature = "forms")]
        let own =
            Rc::new(crate::forms::FormsEnvironment { own, application: self.application.clone(), project: self.project.clone() });
        own
    }

    /// Uses the machine, with the program of the project as it is now. `None` while it is in use.
    pub fn with_machine<T>(&self, work: impl FnOnce(&mut Machine) -> T) -> Option<T> {
        if self.is_running.get() && self.machine.borrow().is_none() {
            return None;
        }
        let known = self.machine.take().filter(|_| self.is_ready.get());
        let mut machine = match known {
            Some(machine) => machine,
            None => {
                let program = self.compilation().program.clone();
                self.is_ready.set(true);
                Machine::new(program, self.libraries(), self.environment())
            }
        };
        let was_running = self.is_running.replace(true);
        let result = work(&mut machine);
        self.is_running.set(was_running);
        *self.machine.borrow_mut() = Some(machine);
        Some(result)
    }

    /// Lends the machine of a running macro back while a function of the host does something that
    /// needs it, such as a calculation whose formulas call functions of the project.
    pub fn lend<T>(&self, machine: &mut Machine, work: impl FnOnce() -> T) -> T {
        let spare = self.spare.take().unwrap_or_else(idle_machine);
        *self.machine.borrow_mut() = Some(std::mem::replace(machine, spare));
        let result = work();
        if let Some(own) = self.machine.take() {
            *self.spare.borrow_mut() = Some(std::mem::replace(machine, own));
        }
        result
    }

    /// Whether a macro runs, waits or stands at a breakpoint.
    pub fn is_running(&self) -> bool {
        self.machine.borrow().as_ref().map_or(self.is_running.get(), |machine| machine.depth() > 0)
    }

    /// The macros that a user can run, by their names.
    pub fn list(&self) -> Vec<MacroInfo> {
        let project = self.project.borrow();
        let Some(project) = project.as_ref() else { return Vec::new() };
        let (options, keys) = (project.parse_options(), project.shortcuts());
        let mut list = Vec::new();
        for module in project.modules.iter().filter(|module| module.kind != ModuleKind::Class && module.kind != ModuleKind::Form)
        {
            for name in macros_of(&module.to_compiler(&options)) {
                let description = match module.member_attribute(&name, "VB_Description") {
                    Some(Literal::String(text)) => text.to_string(),
                    _ => String::new(),
                };
                let info = MacroInfo { module: module.name.clone(), name: name.to_string(), description, key: None };
                let full = info.full_name();
                let key = keys.iter().find(|(own, _)| own.eq_ignore_ascii_case(&full)).map(|(_, key)| *key);
                list.push(MacroInfo { key, ..info });
            }
        }
        list.sort_by_key(|own| (fold(&own.name), fold(&own.module)));
        list
    }

    /// The functions that formulas can call: the public ones of standard modules.
    pub fn functions(&self) -> Rc<Functions> {
        if let Some(functions) = &*self.functions.borrow() {
            return functions.clone();
        }
        let mut functions = Functions::default();
        if let Some(project) = &*self.project.borrow() {
            let options = project.parse_options();
            for module in project.modules.iter().filter(|module| module.kind == ModuleKind::Standard) {
                for item in &module.to_compiler(&options).module.items {
                    if let Item::Procedure(own) = item {
                        if own.kind == ProcedureKind::Function && own.access != Access::Private {
                            functions.entry(fold(&own.name.text)).or_insert_with(|| own.name.text.clone());
                        }
                    }
                }
            }
        }
        let functions = Rc::new(functions);
        *self.functions.borrow_mut() = Some(functions.clone());
        functions
    }

    /// Runs a function for a formula to its end. It cannot wait for the user.
    pub fn call_function(&self, name: &str, arguments: Vec<Value>) -> Outcome {
        if !self.is_enabled.get() {
            return Err(Fault::error(1004));
        }
        let called = self.with_machine(|machine| {
            let planned = machine.plan_named(name, arguments).ok_or_else(|| Fault::error(35))?;
            machine.call(planned).map(|finished| finished.result)
        });
        called.unwrap_or_else(|| Err(Fault::error(28)))
    }

    /// Starts a macro. [`Self::step`] has to run it.
    pub fn start(&self, name: &str, arguments: Vec<Value>) -> Result<(), MacroError> {
        if !self.is_enabled.get() {
            return Err(MacroError::Disabled);
        }
        let compilation = self.compilation();
        let found = compilation.program.procedure_named(name);
        let Some(at) = found else { return Err(MacroError::NotFound(name.to_owned())) };
        let module = usize::from(compilation.program.procedures[usize::from(at)].module);
        // The whole module has to be right, as with Office.
        if let Some(problem) = compilation.problems.iter().find(|own| own.module == module && !own.is_warning) {
            return Err(MacroError::Problem(problem.clone()));
        }
        let started = self.with_machine(|machine| {
            let planned = machine.plan_named(name, arguments).ok_or_else(|| MacroError::NotFound(name.to_owned()))?;
            self.begin(machine, planned)
        });
        started.unwrap_or(Err(MacroError::Disabled))
    }

    fn begin(&self, machine: &mut Machine, planned: Planned) -> Result<(), MacroError> {
        machine.start_call(planned).map_err(|fault| MacroError::Failed(fault.as_error().cloned().unwrap_or_default()))
    }

    /// Starts something that needs the machine and can raise events, such as what the user does with
    /// a form. [`Self::step`] runs what it leaves to do.
    pub fn start_action(&self, work: impl FnOnce(&mut Machine) -> Outcome + 'static) -> Result<(), MacroError> {
        if !self.is_enabled.get() {
            return Err(MacroError::Disabled);
        }
        let action = Continuation { calls: Vec::new(), then: Some(Box::new(move |machine, _| work(machine))) };
        let failed = |fault: Fault| MacroError::Failed(fault.as_error().cloned().unwrap_or_default());
        self.with_machine(|machine| machine.start(action).map_err(failed)).unwrap_or(Err(MacroError::Disabled))
    }

    /// Starts statements of the window for immediate results, in the scope of a module or, while
    /// the program stands still, of one of its [calls](Machine::calls): the last one is 0.
    pub fn start_statements(&self, scope: Scope, level: usize, text: &str) -> Result<(), MacroError> {
        if !self.is_enabled.get() {
            return Err(MacroError::Disabled);
        }
        let procedure = self.compilation().statements(scope, text).map_err(MacroError::Problem)?;
        let started = self.with_machine(|machine| {
            let planned = self.plan_in(machine, scope, level, procedure);
            self.begin(machine, planned)
        });
        started.unwrap_or(Err(MacroError::Disabled))
    }

    /// The value of an expression in the scope of a module, or of a call of a program that stands
    /// still. The program does not see its errors, and breakpoints do not stop it.
    pub fn evaluate(&self, scope: Scope, level: usize, text: &str) -> Result<Value, MacroError> {
        if !self.is_enabled.get() {
            return Err(MacroError::Disabled);
        }
        let known = self.expressions.borrow().iter().find(|own| own.0 == scope && own.1 == text).map(|own| own.2.clone());
        let procedure = match known {
            Some(procedure) => procedure,
            None => {
                let made = self.compilation().expression(scope, text).map_err(MacroError::Problem)?;
                let mut expressions = self.expressions.borrow_mut();
                if expressions.len() >= MOST_EXPRESSIONS {
                    expressions.clear();
                }
                expressions.push((scope, text.to_owned(), made.clone()));
                made
            }
        };
        let value = self.with_machine(|machine| {
            let planned = self.plan_in(machine, scope, level, procedure);
            machine.look(planned).map_err(|fault| MacroError::Failed(fault.as_error().cloned().unwrap_or_default()))
        });
        value.unwrap_or(Err(MacroError::Disabled))
    }

    /// Plans code that was compiled for a scope: the variables of a procedure are its arguments.
    fn plan_in(&self, machine: &mut Machine, scope: Scope, level: usize, procedure: Rc<Procedure>) -> Planned {
        let (this, arguments) = match scope {
            Scope::Procedure(_) => (machine.object_of_call(level), machine.places(level)),
            Scope::Module(at) => {
                let name = machine.program().modules.get(at).map(|own| own.name.clone());
                (name.and_then(|name| machine.object_of_module(&name)), Vec::new())
            }
            Scope::Project => (None, Vec::new()),
        };
        machine.plan_code(procedure, this, arguments)
    }

    /// Ends what was started last, and what it ran on top of stands where it did.
    pub fn abandon(&self) {
        self.with_machine(Machine::abandon);
    }

    /// Raises an event of an object of the application, for the next [`Self::step`]. Says whether
    /// there is a procedure for it.
    pub fn raise(&self, connections: &Connections, event: &str, arguments: &[Value]) -> bool {
        if !self.is_enabled.get() || !self.has_code() {
            return false;
        }
        let raised = self.with_machine(|machine| {
            let has_any = !machine.handlers(connections, event, arguments).is_empty();
            machine.raise(connections, event, arguments);
            has_any
        });
        raised.unwrap_or(false)
    }

    /// Runs the procedures for an event of an object to their end, for a macro of another document
    /// that raises it. They cannot wait for the user. Nothing runs when this project has the running
    /// macro itself: its own machine has to do it.
    pub fn handle(&self, connections: &Connections, event: &str, arguments: &[Value]) -> Vec<Finished> {
        if !self.is_enabled.get() || !self.has_code() {
            return Vec::new();
        }
        let handled = self.with_machine(|machine| {
            let handlers = machine.handlers(connections, event, arguments).into_iter();
            handlers.filter_map(|planned| machine.call(planned).ok()).collect()
        });
        handled.unwrap_or_default()
    }

    /// Runs what was started and the procedures for events for a while: so many calls and loops.
    pub fn step(&self, budget: u32) -> Progress {
        self.with_machine(|machine| machine.run(budget)).unwrap_or(Progress::Idle)
    }

    /// Gives the running macro what it waits for.
    pub fn answer(&self, answer: Outcome) {
        self.with_machine(|machine| machine.answer(answer));
    }

    /// Ends what runs. The variables of the modules keep their values.
    pub fn stop(&self) {
        if let Some(machine) = &mut *self.machine.borrow_mut() {
            machine.stop();
        }
    }

    /// Ends what runs, and gives the variables of the modules their first values. The forms of the
    /// program are gone.
    pub fn reset(&self) {
        self.stop();
        self.is_ready.set(false);
        let old = self.machine.take();
        drop(old);
    }
}
