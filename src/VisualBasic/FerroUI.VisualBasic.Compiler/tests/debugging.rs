//! What the editor does with a program that is paused.

use super::{running, Running};
use crate::{Scope, Source};
use ferroui_visualbasic_runtime::{DebugStep, Progress, Value};

const PROGRAM: &str = "Dim shared_ As Long
Sub Main()
    Dim a As Long, s As String
    a = 5
    s = \"text\"
    Call Inner(a)
    Debug.Print a; s; shared_
End Sub
Sub Inner(x As Long)
    Dim l As Collection
    Set l = New Collection
    x = x + 1
End Sub
";

fn line(running: &Running) -> usize {
    let calls = running.machine.calls();
    crate::line_of(PROGRAM, calls[0].statement.expect("it runs").start).0
}

fn place(text: &str) -> u32 {
    PROGRAM.find(text).expect("the statement is there") as u32
}

fn evaluate(running: &mut Running, scope: Scope, text: &str) -> Value {
    let procedure = running.compilation.expression(scope, text).unwrap_or_else(|problem| panic!("{problem}"));
    run(running, scope, procedure)
}

fn run(running: &mut Running, scope: Scope, procedure: std::rc::Rc<ferroui_visualbasic_runtime::Procedure>) -> Value {
    let arguments = if matches!(scope, Scope::Procedure(_)) { running.machine.places(0) } else { Vec::new() };
    let this = running.machine.object_of_call(0);
    let call = running.machine.plan_code(procedure, this, arguments);
    running.machine.start_call(call).expect("it starts");
    match running.machine.run(1_000) {
        Progress::Finished(value) => value,
        other => panic!("{other:?}"),
    }
}

#[test]
fn breakpoints_and_steps() {
    let mut running = running(vec![Source::standard("M", PROGRAM)]);
    running.machine.set_breakpoints([(0, place("s = "))]);
    assert!(matches!(running.call("Main", Vec::new()), Progress::Paused));
    assert_eq!(line(&running), 5);
    running.machine.set_step(DebugStep::Into);
    assert!(matches!(running.machine.run(100), Progress::Paused));
    assert_eq!(line(&running), 6);
    running.machine.set_step(DebugStep::Into);
    assert!(matches!(running.machine.run(100), Progress::Paused));
    assert_eq!(running.machine.calls().len(), 2);
    assert_eq!(line(&running), 11);
    running.machine.set_step(DebugStep::Out(2));
    assert!(matches!(running.machine.run(100), Progress::Paused));
    assert_eq!(line(&running), 7);
    running.machine.set_step(DebugStep::Run);
    assert!(matches!(running.machine.run(100), Progress::Finished(_)));
    assert_eq!(running.lines(), " 6 text 0 ");
}

#[test]
fn code_in_a_procedure_that_is_paused() {
    let mut running = running(vec![Source::standard("M", PROGRAM)]);
    running.machine.set_breakpoints([(1, place("x = x"))]);
    assert!(matches!(running.call("Main", Vec::new()), Progress::Paused));
    let scope = Scope::Procedure(1);
    assert!(matches!(evaluate(&mut running, scope, "x * 2"), Value::Long(10)));
    assert!(matches!(evaluate(&mut running, scope, "l.Count + Len(\"ab\")"), Value::Long(2)));
    let names: Vec<_> = running.machine.variables(0).iter().map(|own| own.name.to_string()).collect();
    assert_eq!(names, ["x", "l"]);
    let change = running.compilation.statements(scope, "x = 40: shared_ = 7: y = 3: ?x; y").expect("it compiles");
    run(&mut running, scope, change);
    running.machine.set_step(DebugStep::Run);
    assert!(matches!(running.machine.run(100), Progress::Finished(_)));
    assert_eq!(running.lines(), " 40  3 \n 41 text 7 ");
    assert!(running.compilation.expression(scope, "x +").is_err());
    assert!(running.compilation.expression(scope, "nothing_(1)").is_err());
}

#[test]
fn code_without_a_procedure() {
    let mut running = running(vec![Source::standard("M", PROGRAM)]);
    assert!(matches!(evaluate(&mut running, Scope::Project, "1 + 2"), Value::Integer(3)));
    let call = running.compilation.statements(Scope::Module(0), "shared_ = 3: Inner shared_: ? shared_").expect("it compiles");
    run(&mut running, Scope::Module(0), call);
    assert_eq!(running.lines(), " 4 ");
}
