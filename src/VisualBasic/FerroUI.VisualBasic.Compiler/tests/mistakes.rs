//! Mistakes that the compiler finds.

use super::{place_of, Running};
use crate::{Project, Source};
use ferroui_visualbasic_runtime::Progress;

fn mistakes(source: &str) -> Vec<String> {
    let running = Running::new(
        Project::new("Test")
            .with(Source::standard("M", source))
            .with(Source::class("C", "Public A\nPrivate B\nSub D(x): End Sub")),
    );
    running.compilation.problems.iter().map(|own| place_of(&running, own)).collect()
}

#[test]
fn messages() {
    let in_sub = |body: &str| mistakes(&format!("Option Explicit\nSub T()\n{body}\nEnd Sub"));
    assert_eq!(in_sub("x = 1"), ["M:3:1: Variable not defined"]);
    assert_eq!(in_sub("Foo 1"), ["M:3:1: Sub or Function not defined"]);
    assert_eq!(in_sub("Dim a As Foo"), ["M:3:10: User-defined type not defined"]);
    assert_eq!(in_sub("Dim a, a"), ["M:3:8: Duplicate declaration in current scope"]);
    assert_eq!(in_sub("Dim a As Long: a(1) = 2"), ["M:3:16: Expected array"]);
    assert_eq!(in_sub("GoTo nowhere"), ["M:3:6: Label not defined"]);
    assert_eq!(in_sub("Exit Do"), ["M:3:1: Exit Do not within Do...Loop"]);
    assert_eq!(in_sub("Exit Function"), ["M:3:1: Exit Function not allowed in Sub or Property"]);
    assert_eq!(in_sub("Const a = 1: a = 2"), ["M:3:14: Assignment to constant not permitted"]);
    assert_eq!(in_sub("Dim c As C: c.Nothing_ = 1"), ["M:3:15: Method or data member not found"]);
    assert_eq!(in_sub("Dim c As C: c.B = 1"), ["M:3:15: Method or data member not found"]);
    assert_eq!(in_sub("Dim c As C: Set c = 1"), ["M:3:13: Object required"]);
    assert_eq!(in_sub("Dim a As Long: T = a.b"), ["M:3:16: Can't assign to read-only property", "M:3:22: Invalid qualifier"]);
    assert_eq!(in_sub("Debug.Print Left(\"a\")"), ["M:3:13: Argument not optional: Length"]);
    assert_eq!(in_sub("Debug.Print Left(\"a\", 1, 2)"), ["M:3:13: Wrong number of arguments or invalid property assignment"]);
    assert_eq!(in_sub("Debug.Print Left(\"a\", Long:=1)").len(), 1);
    assert_eq!(in_sub("Dim c As C: c.D y:=1"), ["M:3:17: Named argument not found"]);
    let by_ref = "Sub T()\nDim a As Integer\nU a\nEnd Sub\nSub U(x As Long): End Sub\nSub U(): End Sub";
    assert_eq!(mistakes(by_ref), ["M:3:3: ByRef argument type mismatch", "M:6:5: Ambiguous name detected: U"]);
    assert_eq!(
        mistakes("Const A = B\nConst B = A"),
        ["M:1:11: Constant expression required", "M:2:11: Constant expression required"]
    );
    assert_eq!(mistakes("Sub T()\nIf 1 Then\nEnd Sub").len(), 1);
}

#[test]
fn only_the_procedure_with_the_mistake_fails() {
    let source = "Option Explicit\nSub Good(): Debug.Print \"good\": End Sub\nSub Bad(): Debug.Print y: End Sub\nSub Calls(): Good: Bad: End Sub";
    let mut running = Running::new(Project::new("Test").with(Source::standard("M", source)));
    assert!(matches!(running.call("Good", Vec::new()), Progress::Finished(_)));
    let progress = running.call("Calls", Vec::new());
    assert!(
        matches!(&progress, Progress::Failed(info) if info.description.to_str() == "Compile error: Variable not defined"),
        "{progress:?}"
    );
    assert_eq!(running.lines(), "good\ngood");
}

/// Whatever is written, the compiler tells about it and stays alive.
#[test]
fn nothing_makes_the_compiler_panic() {
    let source = "Private Type T: A(3) As Long: B As String: End Type\nDim m As T, c As New C\n\
        Function F(ByRef x, Optional y As Long = 2) As String\nOn Error GoTo 9\nWith c\n.A = x(1).b!k & \"x\"\nEnd With\n\
        For Each v In c: ReDim Preserve q(1 To y, z): Next\n9 Resume Next\nDo While m.A(1) < 2: m.A(1) = F(y:=1, x:=2): Loop\n\
        Select Case y: Case 1 To 2, Is > 3: Case Else: End Select\nEnd Function\nEnum E\nP\nQ = P + 2\nEnd Enum\n";
    let compiled = |text: &str| {
        let project = Project::new("Test").with(Source::standard("M", text)).with(Source::class("C", "Public A"));
        let program = crate::compile(&project).program;
        assert_eq!(ferroui_visualbasic_runtime::Program::from_bytes(&program.to_bytes()).as_ref(), Some(&*program));
    };
    compiled(source);
    let tokens = ["\n", "(", ")", "End ", "Next ", "\"", ":", ".", "!", "=", "1", "x", "As ", "New ", "Set ", "Call ", ",", "#1"];
    for (at, _) in source.char_indices() {
        compiled(&source[..at]);
        compiled(&format!("Sub G()\n{}", &source[at..]));
        let token = tokens[at % tokens.len()];
        compiled(&format!("{}{token}{}", &source[..at], &source[at..]));
    }
    compiled(&format!("Sub A()\nx = {}1{}", "(".repeat(70), ")".repeat(70)));
    compiled(&format!("Sub A()\nx = {}1{}", "x(".repeat(70), ")".repeat(70)));
    compiled(&format!("Sub A()\nx = 1{}\nEnd Sub", " + y".repeat(390)));
    compiled(&format!("Sub A()\nx = a{}\nEnd Sub", ".b".repeat(5_000)));
    compiled(&format!("Sub A()\n{}{}End Sub", "If a Then\n".repeat(70), "End If\n".repeat(70)));
    compiled(&format!("Sub A()\n{}{}End Sub", "For i = 1 To 2\n".repeat(70), "Next\n".repeat(70)));
    compiled(&format!("Sub A()\n{}End Sub", "Dim a(1 To 5, 3) As Long\n".repeat(1_000)));
    compiled(&format!("Sub A()\n{}End Sub", (0..70_000).map(|at| format!("x{at} = 1\n")).collect::<String>()));
    compiled(&format!("Sub A()\n{}End Sub", "x = x + 1: y = Mid(x, 2)\n".repeat(40_000)));
}
