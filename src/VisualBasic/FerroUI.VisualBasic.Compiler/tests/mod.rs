//! Programs from their source to what they print.

mod assist;
mod classes;
mod debugging;
mod errors;
mod files;
mod language;
mod library;
mod mistakes;
mod procedures;

use crate::{compile, Compilation, Project, Source};
use ferroui_visualbasic_runtime::{
    Environment, Fault, FileInfo, FileSystem, Machine, Outcome, Program, Progress, Request, Value,
};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

/// An environment with files in memory, a clock that stands, and a list of the lines printed.
#[derive(Default)]
struct World {
    lines: RefCell<Vec<String>>,
    files: Rc<Files>,
}

impl Environment for World {
    fn now(&self) -> f64 {
        // 15 March 2024, 13:45:30
        45_366.0 + (13.0 * 3600.0 + 45.0 * 60.0 + 30.0) / 86_400.0
    }

    fn print(&self, line: &str) {
        self.lines.borrow_mut().extend(line.split("\r\n").map(String::from));
    }

    fn files(&self) -> Option<Rc<dyn FileSystem>> {
        Some(self.files.clone())
    }

    fn variable(&self, name: &str) -> Option<String> {
        (name == "USER").then(|| "tester".into())
    }
}

#[derive(Default)]
struct Files(RefCell<BTreeMap<String, Option<Vec<u8>>>>);

impl FileSystem for Files {
    fn read(&self, path: &str) -> Outcome<Vec<u8>> {
        self.0.borrow().get(path).cloned().flatten().ok_or_else(|| Fault::error(53))
    }

    fn write(&self, path: &str, content: &[u8]) -> Outcome<()> {
        self.0.borrow_mut().insert(path.into(), Some(content.to_vec()));
        Ok(())
    }

    fn info(&self, path: &str) -> Outcome<FileInfo> {
        let files = self.0.borrow();
        let content = files.get(path).ok_or_else(|| Fault::error(53))?;
        let name = path.rsplit('/').next().unwrap_or(path).into();
        let length = content.as_ref().map_or(0, |content| content.len() as u64);
        Ok(FileInfo {
            name,
            is_folder: content.is_none(),
            length,
            changed: 45_000.5,
            attributes: if content.is_none() { 16 } else { 32 },
        })
    }

    fn list(&self, folder: &str) -> Outcome<Vec<FileInfo>> {
        let prefix = format!("{}/", folder.trim_end_matches('/'));
        let files = self.0.borrow();
        let inside =
            files.keys().filter(|path| path.strip_prefix(&prefix).is_some_and(|rest| !rest.is_empty() && !rest.contains('/')));
        inside.map(|path| self.info(path)).collect()
    }

    fn delete(&self, path: &str) -> Outcome<()> {
        self.0.borrow_mut().remove(path).map(|_| ()).ok_or_else(|| Fault::error(53))
    }

    fn rename(&self, from: &str, to: &str) -> Outcome<()> {
        let content = self.0.borrow_mut().remove(from).ok_or_else(|| Fault::error(53))?;
        self.0.borrow_mut().insert(to.into(), content);
        Ok(())
    }

    fn create_folder(&self, path: &str) -> Outcome<()> {
        self.0.borrow_mut().insert(path.into(), None);
        Ok(())
    }

    fn delete_folder(&self, path: &str) -> Outcome<()> {
        self.delete(path)
    }

    fn current_folder(&self) -> String {
        "/home".into()
    }

    fn change_folder(&self, _path: &str) -> Outcome<()> {
        Ok(())
    }

    fn separator(&self) -> char {
        '/'
    }
}

/// A program that runs in a test.
struct Running {
    world: Rc<World>,
    machine: Machine,
    compilation: Compilation,
}

impl Running {
    fn new(project: Project) -> Self {
        let compilation = compile(&project);
        let world = Rc::new(World::default());
        // Every program runs as it comes back from its bytes.
        let program = Program::from_bytes(&compilation.program.to_bytes());
        assert_eq!(program.as_ref(), Some(&*compilation.program));
        let program = program.map_or_else(|| compilation.program.clone(), Rc::new);
        let machine = Machine::new(program, project.libraries, world.clone());
        Self { world, machine, compilation }
    }

    fn call(&mut self, name: &str, arguments: Vec<Value>) -> Progress {
        let call = self.machine.plan_named(name, arguments).unwrap_or_else(|| panic!("no procedure {name}"));
        if let Err(fault) = self.machine.start_call(call) {
            panic!("cannot start: {fault:?}");
        }
        loop {
            match self.machine.run(1_000_000) {
                Progress::Yielded => {}
                // The user presses the first button, and writes nothing else.
                Progress::Waiting(Request::Message { text, .. }) => {
                    self.world.print(&format!("[{}]", text.to_str()));
                    self.machine.answer(Ok(Value::Long(1)));
                }
                Progress::Waiting(Request::Input { usual, .. }) => self.machine.answer(Ok(Value::String(usual))),
                Progress::Waiting(_) => self.machine.answer(Ok(Value::Empty)),
                progress => return progress,
            }
        }
    }

    fn lines(&self) -> String {
        self.world.lines.borrow().join("\n")
    }
}

/// Compiles modules without mistakes.
fn running(sources: Vec<Source>) -> Running {
    let project = sources.into_iter().fold(Project::new("Test"), Project::with);
    let running = Running::new(project);
    let problems: Vec<String> = running.compilation.problems.iter().map(|own| place_of(&running, own)).collect();
    assert!(problems.is_empty(), "{problems:#?}");
    running
}

fn place_of(running: &Running, problem: &crate::Problem) -> String {
    let source = &running.compilation.world.sources[problem.module];
    let (line, column) = crate::line_of(&source.text, problem.span.start);
    format!("{}:{line}:{column}: {}", source.name, problem.message)
}

/// Runs `Main` of these modules, and gives the lines that it prints.
fn printed(sources: Vec<Source>) -> String {
    let mut running = running(sources);
    match running.call("Main", Vec::new()) {
        Progress::Finished(_) | Progress::Ended => running.lines(),
        Progress::Failed(info) => {
            let places: Vec<_> = running.machine.calls().iter().map(|own| (own.procedure, own.statement)).collect();
            panic!("{}\nerror {}: {} at {places:?}", running.lines(), info.number, info.description.to_str())
        }
        other => panic!("{}\n{other:?}", running.lines()),
    }
}

/// Checks the lines that statements print.
#[track_caller]
fn prints(body: &str, expected: &str) {
    let source = if body.contains("Sub Main") { body.to_string() } else { format!("Sub Main()\n{body}\nEnd Sub\n") };
    let printed = printed(vec![Source::standard("Module1", &source)]);
    let trimmed: Vec<&str> = expected.trim().lines().map(str::trim).collect();
    let lines: Vec<&str> = printed.lines().map(str::trim).collect();
    assert_eq!(lines, trimmed, "\n{printed}");
}
