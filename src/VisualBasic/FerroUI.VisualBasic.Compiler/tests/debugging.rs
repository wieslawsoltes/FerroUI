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
    assert_eq!(line(&running), 9);
    running.machine.set_step(DebugStep::Into);
    assert!(matches!(running.machine.run(100), Progress::Paused));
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

const LOOKS: &str = "Type Order
    Number As Long
    Customer As String
End Type
Sub Main()
    Dim amount As Currency, place As Integer
    amount = 100: place = 2
    Debug.Print Discount(amount, place)
    Debug.Print 1 / (place - 2)
End Sub
Function Discount(ByVal amount As Currency, ByVal place As Integer) As Currency
    Dim list(1 To 2) As Long, one As Order, all As New Collection
    one.Number = 7: one.Customer = \"Rossi\": list(2) = 5
    all.Add 1: all.Add \"two\", \"key\"
    Discount = amount * 0.9
    Discount = Discount - place
End Function
Function Fails() As Long
    Fails = 1 \\ 0
End Function
";

fn stands(running: &Running) -> (usize, &str) {
    let calls = running.machine.calls();
    let start = calls[0].statement.expect("it stands").start;
    let (line, _) = crate::line_of(LOOKS, start);
    (line, LOOKS.lines().nth(line - 1).unwrap_or_default().trim())
}

#[test]
fn a_program_begins_at_the_first_line_of_its_procedure() {
    let mut running = running(vec![Source::standard("M", LOOKS)]);
    running.machine.set_step(DebugStep::Into);
    assert!(matches!(running.call("Main", Vec::new()), Progress::Paused));
    assert_eq!(stands(&running), (5, "Sub Main()"));
    for line in [7, 7, 8, 11] {
        running.machine.set_step(DebugStep::Into);
        assert!(matches!(running.machine.run(100), Progress::Paused));
        assert_eq!(stands(&running).0, line);
    }
    running.machine.set_breakpoints([(1, LOOKS.find("Discount = Dis").expect("it is there") as u32)]);
    running.machine.set_step(DebugStep::Run);
    assert!(matches!(running.machine.run(100), Progress::Paused));
    assert!(running.machine.is_at_stop());

    // What the windows show.
    let values: Vec<_> =
        running.machine.variables(0).into_iter().map(|own| (own.name.to_string(), own.kind, own.value)).collect();
    let shown = |running: &Running, at: usize| {
        let (name, kind, value) = &values[at];
        format!("{name}|{}|{}", running.machine.text_of(value), running.machine.type_text(kind, value))
    };
    let texts: Vec<_> = (0..values.len()).map(|at| shown(&running, at)).collect();
    assert_eq!(texts[..3], ["Discount|90|Currency", "amount|100|Currency", "place|2|Integer"]);
    let parts = |running: &mut Running, at: usize| -> Vec<String> {
        assert!(running.machine.has_parts(&values[at].2));
        let parts = running.machine.parts(&values[at].2, 10);
        parts
            .iter()
            .map(|own| format!("{}={}", own.name, running.machine.text_of(own.value.as_ref().expect("it has a value"))))
            .collect()
    };
    assert_eq!(parts(&mut running, 3), ["(1)=0", "(2)=5"]);
    assert_eq!(parts(&mut running, 4), ["Number=7", "Customer=\"Rossi\""]);
    assert_eq!(parts(&mut running, 5), ["Item 1=1", "Item 2=\"two\""]);
}

#[test]
fn a_line_leaves_a_program_where_it_stands() {
    let mut running = running(vec![Source::standard("M", LOOKS)]);
    running.machine.set_breakpoints([(1, LOOKS.find("Discount = Dis").expect("it is there") as u32)]);
    assert!(matches!(running.call("Main", Vec::new()), Progress::Paused));
    let scope = Scope::Procedure(1);
    let before = stands(&running).0;
    for text in ["amount = amount + 1", "Debug.Print Discount; amount"] {
        let line = running.compilation.statements(scope, text).expect("it compiles");
        run(&mut running, scope, line);
        assert_eq!(stands(&running).0, before);
        assert!(running.machine.is_at_stop());
    }
    let look = |running: &mut Running, text: &str| {
        let code = running.compilation.expression(scope, text).expect("it compiles");
        let (this, arguments) = (running.machine.object_of_call(0), running.machine.places(0));
        let call = running.machine.plan_code(code, this, arguments);
        running.machine.look(call)
    };
    // A look stops nowhere, and its mistakes are its own.
    assert!(matches!(look(&mut running, "place * 3"), Ok(Value::Integer(6))));
    assert_eq!(look(&mut running, "place / 0").expect_err("it fails").number(), 11);
    assert_eq!(stands(&running).0, before);
    running.machine.set_step(DebugStep::Run);
    let Progress::Failed(info) = running.machine.run(100) else { panic!("it divides by nothing") };
    assert_eq!(info.number, 11);
    assert_eq!(running.lines(), " 90  101 \n 88 ");
}

#[test]
fn a_program_stands_at_its_mistake() {
    let mut running = running(vec![Source::standard("M", LOOKS)]);
    assert!(matches!(running.call("Main", Vec::new()), Progress::Failed(_)));
    assert_eq!(stands(&running).0, 9);
    running.machine.stand_at_error();
    let scope = Scope::Procedure(0);
    let line = running.compilation.statements(scope, "place = 3").expect("it compiles");
    run(&mut running, scope, line);
    assert_eq!(stands(&running).0, 9);
    // The statement runs again.
    running.machine.set_step(DebugStep::Run);
    assert!(matches!(running.machine.run(100), Progress::Finished(_)));
    assert_eq!(running.lines(), " 88 \n 1 ");
}
