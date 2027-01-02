//! The machine that runs programs.

mod calls;
mod debug;
mod errors;
mod inspect;
mod places;
mod run;
mod simple;
#[cfg(test)]
mod tests;

pub use calls::{Call, Continuation, Finished, Planned, Then};
pub use debug::{FrameInfo, Step as DebugStep, Variable};
pub use inspect::Part;
pub use places::Place;

use crate::object::Graveyard;
use crate::program::{Link, ModuleKind};
use crate::{Connections, Environment, ErrorInfo, Fault, Library, Object, Outcome, Procedure, Program, Text, Type, Value};
use calls::{Activation, Frame};
use rustc_hash::{FxHashMap, FxHashSet};
use std::any::{Any, TypeId};
use std::rc::Rc;

/// The most values that the variables of running procedures can have together, and the most
/// procedures that can wait for each other.
const MOST_VALUES: usize = 1 << 22;
const MOST_FRAMES: usize = 20_000;

/// What a program asks its host for. The program waits for the answer.
#[derive(Clone, Debug)]
pub enum Request {
    /// `MsgBox`. The answer is the number of the button, such as 1 for OK.
    Message { text: Text, buttons: i32, title: Option<Text> },
    /// `InputBox`. The answer is the text, which is empty when the user cancels.
    Input { text: Text, title: Option<Text>, usual: Text },
    /// A form is shown, and the program goes on when it closes.
    Form(Object),
    /// `DoEvents`: the host handles what the user did. Any value is an answer.
    Events,
    /// The program sleeps until a time, as a date of Visual Basic.
    Wait(f64),
    /// Something of the host's own.
    Host(Rc<dyn Any>),
}

/// How far a program got.
#[derive(Debug)]
pub enum Progress {
    /// The procedure is done, with this value.
    Finished(Value),
    /// The host is asked; [`Machine::answer`] lets the program go on.
    Waiting(Request),
    /// The budget is used up.
    Yielded,
    /// The program stands at a breakpoint, after a step or at `Stop`.
    Paused,
    /// An error that no procedure handles. The procedures are still there to look at, until
    /// [`Machine::stop`].
    Failed(ErrorInfo),
    /// `End`.
    Ended,
    /// Nothing runs.
    Idle,
}

/// A function that a link of a procedure stands for.
pub(crate) enum Linked {
    Function { function: Rc<dyn Fn(&mut Call<'_>) -> Outcome>, this: Option<Object> },
    Missing,
}

/// A procedure with its functions.
pub(crate) struct Code {
    pub index: u16,
    pub procedure: Rc<Procedure>,
    pub links: Vec<Linked>,
}

/// Runs programs. It never blocks: what has to wait for the user or for time is a
/// [`Progress::Waiting`].
pub struct Machine {
    pub(crate) program: Rc<Program>,
    libraries: Vec<Rc<Library>>,
    pub(crate) environment: Rc<dyn Environment>,
    codes: Vec<Option<Rc<Code>>>,
    pub(crate) globals: Vec<Value>,
    pub(crate) stack: Vec<Value>,
    /// Where the free part of the stack begins.
    pub(crate) top: usize,
    frames: Vec<Frame>,
    activations: Vec<Activation>,
    /// Procedures for events that a function of the host raised.
    queue: Vec<Planned>,
    /// What `Err` has.
    pub(crate) error: ErrorInfo,
    /// The number of the line of the last error.
    pub(crate) error_line: i32,
    graveyard: Rc<Graveyard>,
    fuel: u32,
    /// Where `Rnd` is.
    pub(crate) seed: u32,
    states: FxHashMap<TypeId, Box<dyn Any>>,
    breakpoints: FxHashSet<(u16, u32)>,
    step: debug::Step,
    stand: debug::Stand,
    /// The places of classes that were looked up for objects of the host.
    known: FxHashMap<(usize, usize), (usize, usize)>,
}

impl Machine {
    /// A machine for a program that was compiled for these libraries.
    pub fn new(program: Rc<Program>, libraries: Vec<Rc<Library>>, environment: Rc<dyn Environment>) -> Self {
        let mut machine = Self {
            codes: vec![None; program.procedures.len()],
            globals: Vec::new(),
            program,
            libraries,
            environment,
            stack: Vec::new(),
            top: 0,
            frames: Vec::new(),
            activations: Vec::new(),
            queue: Vec::new(),
            error: ErrorInfo::default(),
            error_line: 0,
            graveyard: Rc::default(),
            fuel: 0,
            seed: 0x50000,
            states: FxHashMap::default(),
            breakpoints: FxHashSet::default(),
            step: debug::Step::Run,
            stand: debug::Stand::default(),
            known: FxHashMap::default(),
        };
        machine.reset();
        machine
    }

    pub fn program(&self) -> &Rc<Program> {
        &self.program
    }

    pub fn libraries(&self) -> &[Rc<Library>] {
        &self.libraries
    }

    pub fn environment(&self) -> &Rc<dyn Environment> {
        &self.environment
    }

    /// Ends everything and gives the variables of the modules their first values.
    pub fn reset(&mut self) {
        self.stop();
        let old = std::mem::take(&mut self.graveyard);
        old.is_closed.set(true);
        old.terminations.borrow_mut().clear();
        self.states.clear();
        self.error = ErrorInfo::default();
        self.seed = 0x50000;
        let program = self.program.clone();
        self.globals = program.globals.iter().map(|global| global.first_value(&program.records)).collect();
        // The modules of a document are there from the beginning.
        for (at, module) in program.modules.iter().enumerate() {
            if let (ModuleKind::Document, Some(global)) = (module.kind, module.predeclared) {
                let object = self.instance(at as u16);
                self.globals[usize::from(global)] = object.into();
            }
        }
    }

    /// Makes an object of a class of the program, without `Class_Initialize`.
    fn instance(&mut self, at: u16) -> Object {
        let program = self.program.clone();
        let module = &program.modules[usize::from(at)];
        let inner = match module.kind {
            ModuleKind::Form | ModuleKind::Document => self.environment.object_of_module(&module.name),
            _ => None,
        };
        let object = Object::of_instance(crate::object::Instance {
            module: at,
            name: module.name.clone(),
            fields: module.fields.iter().map(|field| field.first_value(&program.records)).collect::<Vec<_>>().into(),
            is_document: module.kind == ModuleKind::Document,
            connections: Connections::default(),
            graveyard: self.graveyard.clone(),
            terminates: module.terminate.is_some().into(),
            inner,
        });
        for field in &module.parts {
            let name = ferroui_visualbasic_syntax::fold(&module.fields[usize::from(*field)].name);
            let Some(part) = object.host().and_then(|host| host.part(&name)) else { continue };
            if let Some(connections) = part.connections() {
                connections.connect(&object, *field);
            }
            if let Some(instance) = object.instance() {
                instance.fields.borrow_mut()[usize::from(*field)] = part.into();
            }
        }
        // The object of a form finds its module, whether it has procedures for events or not.
        let has_events = module.handlers.iter().any(|handlers| handlers.field == crate::object::OWN_MODULE);
        if has_events || module.kind == ModuleKind::Form {
            if let Some(connections) = object.host().and_then(|host| host.connections()) {
                connections.connect_module(&object);
            }
        }
        object
    }

    /// The object that a module of a class, of a form or of a document has of itself, where it is
    /// there already.
    pub fn object_of_module(&self, name: &str) -> Option<Object> {
        let module = &self.program.modules[usize::from(self.program.module_named(name)?)];
        match self.globals.get(usize::from(module.predeclared?))? {
            Value::Object(object) => object.clone(),
            _ => None,
        }
    }

    /// Lets a module forget the object that it has of itself, such as a form that is gone. The next
    /// use of its name makes another one.
    pub fn release(&mut self, object: &Object) {
        let Some(instance) = object.instance() else { return };
        let Some(global) = self.program.modules[usize::from(instance.module)].predeclared else { return };
        let own = &mut self.globals[usize::from(global)];
        if matches!(own, Value::Object(Some(own)) if own.address() == object.address()) {
            *own = Value::NOTHING;
        }
    }

    /// Something that a library keeps for a program until it ends.
    pub fn state<T: Default + 'static>(&mut self) -> &mut T {
        let state = self.states.entry(TypeId::of::<T>()).or_insert_with(|| Box::new(T::default()));
        state.downcast_mut().expect("the state has the type of its key")
    }

    /// The year of today, for dates that are written without one.
    pub fn year(&self) -> i32 {
        crate::convert::date_parts(self.environment.now()).0[0]
    }

    /// Converts a value, where an object stands for its usual member.
    pub(crate) fn convert(&mut self, value: &Value, kind: &Type) -> Outcome {
        match (value, kind) {
            (Value::Object(_), Type::Variant | Type::Object) => Ok(value.clone()),
            (Value::Object(None), Type::Class(_)) => Ok(Value::NOTHING),
            (Value::Object(Some(object)), Type::Class(class)) => {
                if self.is_of_class(object, *class) {
                    Ok(value.clone())
                } else {
                    Err(Fault::mismatch())
                }
            }
            (Value::Object(_), _) => {
                let plain = self.plain(value)?;
                plain.to_kind(kind, self.year())
            }
            (Value::String(_), Type::Date) => value.to_kind(kind, self.year()),
            _ => value.to_kind(kind, 0),
        }
    }

    /// The links of a procedure, which are found when it runs first.
    fn code(&mut self, index: u16) -> Rc<Code> {
        if let Some(code) = &self.codes[usize::from(index)] {
            return code.clone();
        }
        let procedure = self.program.procedures[usize::from(index)].clone();
        let code = Rc::new(self.link(index, procedure));
        self.codes[usize::from(index)] = Some(code.clone());
        code
    }

    fn link(&mut self, index: u16, procedure: Rc<Procedure>) -> Code {
        let links = procedure.links.iter().map(|link| self.linked(link)).collect();
        Code { index, procedure, links }
    }

    fn linked(&mut self, link: &Link) -> Linked {
        let Some(library) = self.libraries.iter().find(|library| library.name.eq_ignore_ascii_case(&link.library)) else {
            return Linked::Missing;
        };
        let Some(class) = library.class_named(&link.class).map(|at| &library.classes[at]) else { return Linked::Missing };
        let Some(member) = class.member(&ferroui_visualbasic_syntax::fold(&link.member), link.kind) else {
            return Linked::Missing;
        };
        let function = class.members[member].function.clone();
        let this =
            if class.is_module || link.has_object { None } else { self.environment.global_object(&library.name, &class.name) };
        Linked::Function { function, this }
    }

    /// The class that describes an object of the host.
    pub(crate) fn class_of(&mut self, object: &Object) -> Option<(usize, usize)> {
        let (library, class) = object.host()?.class();
        let key = (class.as_ptr() as usize, class.len() << 16 | library.len());
        if let Some(known) = self.known.get(&key) {
            return Some(*known);
        }
        let at = self.libraries.iter().position(|own| own.name.eq_ignore_ascii_case(library))?;
        let found = (at, self.libraries[at].class_named(class)?);
        self.known.insert(key, found);
        Some(found)
    }

    /// Whether an object is of one of the classes of the program, or implements it.
    pub(crate) fn is_of_class(&self, object: &Object, class: u16) -> bool {
        match self.program.classes.get(usize::from(class)) {
            Some(crate::ClassInfo::Module(module)) => object.instance().is_some_and(|instance| {
                let own = &self.program.modules[usize::from(instance.module)];
                instance.module == *module || own.interfaces.iter().any(|(interface, _)| interface == module)
            }),
            Some(crate::ClassInfo::Library { library, class }) => object.host().is_some_and(|host| {
                let (own_library, own_class) = host.class();
                (own_class.eq_ignore_ascii_case(class) || host.is_also(class)) && own_library.eq_ignore_ascii_case(library) || {
                    // `Object` and controls can stand for classes that the library does not tell.
                    self.libraries
                        .iter()
                        .filter(|own| own.name.eq_ignore_ascii_case(library))
                        .any(|own| own.class_named(class).is_some_and(|at| own.classes[at].members.is_empty()))
                }
            }),
            None => false,
        }
    }
}

impl Drop for Machine {
    fn drop(&mut self) {
        // Nothing runs any more when the last objects go.
        self.graveyard.is_closed.set(true);
        self.graveyard.terminations.borrow_mut().clear();
    }
}
