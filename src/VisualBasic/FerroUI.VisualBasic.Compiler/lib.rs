//! The compiler of Visual Basic 6 and of Visual Basic for Applications.
//!
//! [`compile`] checks the modules of a [`Project`] and makes a program for the machine of
//! `ferroui-visualbasic-runtime`. It reports every mistake that it finds, and the program can run
//! all the same: only a procedure that has a mistake fails, when it is called.
//!
//! ```
//! use ferroui_visualbasic_compiler::{compile, Project, Source};
//! use ferroui_visualbasic_runtime::{Machine, NoEnvironment, Progress, Value};
//! use std::rc::Rc;
//!
//! let module = Source::standard("Module1", "
//!     Function Triangle(ByVal size As Long) As Long
//!         Dim row As Long
//!         For row = 1 To size
//!             Triangle = Triangle + row
//!         Next
//!     End Function
//! ");
//! let project = Project::new("Example").with(module);
//! let compilation = compile(&project);
//! assert!(compilation.problems.is_empty());
//!
//! let mut machine = Machine::new(compilation.program, project.libraries, Rc::new(NoEnvironment));
//! let call = machine.plan_named("Triangle", vec![Value::Long(100)]).expect("the function is there");
//! machine.start_call(call)?;
//! assert!(matches!(machine.run(1_000_000), Progress::Finished(Value::Long(5_050))));
//! # Ok::<(), ferroui_visualbasic_runtime::Fault>(())
//! ```

mod assist;
mod body;
mod project;
mod snippet;
#[cfg(test)]
mod tests;
mod types;
mod walk;
mod world;

pub use assist::{Completion, Definition, EventSource, Handler, OutlineItem, SignatureHelp, Suggestion, SuggestionKind};
pub use project::{line_of, Part, Problem, Project, Source};
pub use snippet::Scope;

use ferroui_visualbasic_runtime::Program;
use ferroui_visualbasic_syntax::Item;
use rustc_hash::FxHashMap;
use std::cell::OnceCell;
use std::rc::Rc;
use world::World;

/// What the compiler made of a project.
pub struct Compilation {
    pub program: Rc<Program>,
    /// The mistakes, in the order of the modules and of their places.
    pub problems: Vec<Problem>,
    world: World,
    /// The names as they are declared, by their folded ones.
    spellings: OnceCell<FxHashMap<String, Rc<str>>>,
}

impl Compilation {
    /// The first mistake that keeps a program from being right.
    pub fn first_error(&self) -> Option<&Problem> {
        self.problems.iter().find(|problem| !problem.is_warning)
    }
}

/// Compiles a project.
pub fn compile(project: &Project) -> Compilation {
    let world = World::new(project);
    let mut problems = Vec::new();
    for (module, source) in world.sources.iter().enumerate() {
        let procedures: Vec<_> = source.module.procedures().map(|procedure| procedure.span).collect();
        let outside = source.module.errors.iter().filter(|error| !procedures.iter().any(|span| span.contains(error.span.start)));
        problems.extend(outside.map(|error| Problem::of_syntax(module, error)));
    }
    let mut procedures = Vec::with_capacity(world.procedures.len());
    for at in 0..world.procedures.len() {
        let (procedure, own) = body::compile_procedure(&world, at as u16);
        procedures.push(Rc::new(procedure));
        problems.extend(own);
    }
    // Also those that nothing uses.
    for at in 0..world.constants.len() {
        world.constant(at);
    }
    let modules = world.modules();
    world.is_closed.set(true);
    let tables = world.tables.borrow();
    problems.extend(tables.problems.iter().cloned());
    problems.sort_by_key(|problem| (problem.module, problem.span.start, problem.is_warning));
    problems.dedup();
    let mut program = Program {
        name: world.name.clone(),
        modules,
        procedures,
        records: world.records.clone(),
        classes: tables.classes.clone(),
        declared: world.externals.iter().map(|own| own.declared.clone()).collect(),
        globals: tables.globals.clone(),
        start: None,
    };
    drop(tables);
    program.start = world.start(&program, project.start.as_deref());
    Compilation { program: Rc::new(program), problems, world, spellings: OnceCell::new() }
}

impl Problem {
    fn of_syntax(module: usize, error: &ferroui_visualbasic_syntax::SyntaxError) -> Self {
        Self { module, span: error.span, message: error.message.clone(), is_warning: false }
    }
}

/// The names of the procedures of a module that a user can run: those without parameters.
pub fn macros_of(source: &Source) -> Vec<Rc<str>> {
    use ferroui_visualbasic_syntax::{Access, ProcedureKind};
    let procedures = source.module.items.iter().filter_map(|item| match item {
        Item::Procedure(own) => Some(own),
        _ => None,
    });
    procedures
        .filter(|own| own.kind == ProcedureKind::Sub && own.parameters.is_empty() && own.access != Access::Private)
        .map(|own| own.name.text.clone())
        .collect()
}
