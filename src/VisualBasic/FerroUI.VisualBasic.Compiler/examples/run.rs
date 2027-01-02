//! Runs the procedure `Main` of modules in text files, and tells how long it took.
//!
//! `cargo run --release -p ferroui-visualbasic-compiler --example run -- Module1.bas Account.cls`

use ferroui_visualbasic_compiler::{compile, line_of, Project, Source};
use ferroui_visualbasic_runtime::{Environment, Machine, ModuleKind, Progress, Value};
use std::path::Path;
use std::rc::Rc;
use std::time::Instant;

struct Terminal;

impl Environment for Terminal {
    fn print(&self, line: &str) {
        println!("{line}");
    }
}

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let mut project = Project::new("Program");
    for path in std::env::args().skip(1) {
        let text = std::fs::read_to_string(&path)?;
        let name = Path::new(&path).file_stem().map(|name| name.to_string_lossy().into_owned()).unwrap_or_default();
        let kind = if path.ends_with(".cls") { ModuleKind::Class } else { ModuleKind::Standard };
        project = project.with(Source::new(&name, kind, &text));
    }
    let begun = Instant::now();
    let compilation = compile(&project);
    eprintln!("compiled in {:?}", begun.elapsed());
    for problem in &compilation.problems {
        let source = &project.modules[problem.module];
        let (line, column) = line_of(&source.text, problem.span.start);
        eprintln!("{}:{line}:{column}: {problem}", source.name);
    }
    let mut machine = Machine::new(compilation.program, project.libraries, Rc::new(Terminal));
    let main = machine.plan_named("Main", Vec::new()).ok_or("there is no procedure Main")?;
    let begun = Instant::now();
    machine.start_call(main).map_err(|fault| format!("{fault:?}"))?;
    loop {
        match machine.run(1_000_000) {
            Progress::Yielded => {}
            Progress::Waiting(_) => machine.answer(Ok(Value::Long(1))),
            Progress::Failed(info) => {
                eprintln!("error {}: {}", info.number, info.description.to_str());
                break;
            }
            _ => break,
        }
    }
    eprintln!("ran in {:?}", begun.elapsed());
    Ok(())
}
