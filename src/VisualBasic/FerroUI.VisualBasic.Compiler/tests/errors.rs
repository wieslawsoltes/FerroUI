//! Errors while a program runs.

use super::{prints, running};
use crate::Source;
use ferroui_visualbasic_runtime::Progress;

#[test]
fn handlers() {
    prints(
        r#"
        Sub Main()
            Debug.Print Divide(6, 2); Divide(1, 0)
            Outer
            Debug.Print "after"; Err.Number
            Again
            Lines
        End Sub
        Function Divide(a, b)
            On Error GoTo Wrong
            Divide = a / b
            Exit Function
Wrong:      Divide = "error" & Err.Number
        End Function
        Sub Outer()
            On Error GoTo Wrong
            Inner
            Debug.Print "not here"
            Exit Sub
Wrong:      Debug.Print "caught"; Err.Number; Err.Description; Err.Source
            Resume Next
        End Sub
        Sub Inner()
            Err.Raise vbObjectError + 5, "Inner", "own error"
        End Sub
        Sub Again()
            Dim n: On Error GoTo Wrong
            Debug.Print 10 / n
            Exit Sub
Wrong:      n = 5: Resume
        End Sub
        Sub Lines()
            On Error Resume Next
10          Debug.Print "ten"
20          Error 7
            Debug.Print Erl; Err.Description
        End Sub
        "#,
        r#"
         3 error11
        caught-2147221499 own errorInner
        not here
        after 0
         2
        ten
         20 Out of memory
        "#,
    );
}

#[test]
fn errors_inside_of_blocks_go_on_with_the_next_statement() {
    prints(
        r#"
        Dim i As Long, n As Long, a(2) As Long
        On Error Resume Next
        For i = 1 To 4
            a(i) = 1 / (i - 2)
            n = n + 1
        Next
        Debug.Print i; n; a(1); a(2); Err.Number: Err.Clear
        If 1 / 0 > 1 Then
            Debug.Print "then"
        Else
            Debug.Print "else"
        End If
        Debug.Print Err.Number
        On Error GoTo 0
        Debug.Print Err.Number
        "#,
        r#"
         5  4 -1  0  9
        then
         11
         0
        "#,
    );
}

#[test]
fn an_error_that_nobody_handles_stops_the_program() {
    let source = "Sub Main()\nInner 1\nEnd Sub\nSub Inner(n)\nDim x\nx = 5\nx = x / (n - 1)\nEnd Sub";
    let mut running = running(vec![Source::standard("Module1", source)]);
    let progress = running.call("Main", Vec::new());
    assert!(matches!(&progress, Progress::Failed(info) if info.number == 11), "{progress:?}");
    let calls = running.machine.calls();
    assert_eq!(calls.len(), 2);
    let text = calls[0].statement.expect("it runs");
    assert_eq!(&source[text.start as usize..text.end as usize], "x = x / (n - 1)");
    running.machine.stop();
    assert!(!running.machine.is_running());
}

#[test]
fn recursion_without_an_end_is_an_error() {
    prints(
        r#"
        Sub Main()
            On Error Resume Next
            Forever 1
            Debug.Print Err.Number; Err.Description
        End Sub
        Sub Forever(ByVal n As Long): Forever n + 1: End Sub
        "#,
        " 28 Out of stack space",
    );
}

#[test]
fn errors_in_handlers_go_to_the_caller() {
    prints(
        r#"
        Sub Main()
            On Error GoTo Wrong
            Inner
            Exit Sub
Wrong:      Debug.Print "main"; Err.Number
            On Error GoTo -1
            On Error GoTo Other
            Error 6
Other:      Debug.Print "other"; Err.Number
        End Sub
        Sub Inner()
            On Error GoTo Wrong
            Error 5
Wrong:      Debug.Print "inner"; Err.Number
            Error 9
        End Sub
        "#,
        "inner 5\nmain 9\nother 6",
    );
}
