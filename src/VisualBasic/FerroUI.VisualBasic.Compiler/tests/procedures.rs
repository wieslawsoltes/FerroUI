//! Procedures, their parameters and their results.

use super::{prints, running};
use crate::Source;
use ferroui_visualbasic_runtime::{Progress, Value};

#[test]
fn arguments() {
    prints(
        r#"
        Sub Main()
            Dim a As Long, v, s As String, n As Integer
            a = 1: Change a: Debug.Print a;
            a = 1: Change (a): Debug.Print a;
            a = 1: Keep a: Debug.Print a;
            v = 1: ChangeAny v: Debug.Print v;
            a = 1: ChangeAny a: Debug.Print a;
            n = 5: ChangeAny n: Debug.Print n
            Debug.Print Add(1); Add(1, 2); Add(1, , 3); Add(1, c:=4); Add(b:=7, a:=1)
            Debug.Print Sum(1, 2, 3.5); Sum(); Count(1, , "x")
            Debug.Print Given(); Given(5); Given("x")
            Call Change(a): Debug.Print a
            Dim l(1 To 3) As Long: l(2) = 5: Change l(2): Debug.Print l(2);
            ChangeAny l(2): Debug.Print l(2);
            Fill l: Debug.Print l(1); l(3)
            s = "x": Twice s: Debug.Print s
        End Sub
        Sub Change(x As Long): x = x + 10: End Sub
        Sub Keep(ByVal x As Long): x = x + 10: End Sub
        Sub ChangeAny(x): x = x + 100: End Sub
        Function Add(a, Optional b = 10, Optional ByVal c As Long) As Long: Add = a + b + c: End Function
        Function Sum(ParamArray list()) As Double
            Dim v: For Each v In list: Sum = Sum + v: Next
        End Function
        Function Count(ParamArray list())
            Dim i: For i = LBound(list) To UBound(list): Count = Count & IsMissing(list(i)) & ";": Next
        End Function
        Function Given(Optional x) As String
            If IsMissing(x) Then Given = "missing" Else Given = TypeName(x)
        End Function
        Sub Fill(a() As Long)
            Dim i As Long: For i = LBound(a) To UBound(a): a(i) = i * i: Next
        End Sub
        Sub Twice(s As String): s = s & s: End Sub
        "#,
        r#"
         11  1  1  101  101  105
         11  3  14  15  8
         6.5  0 False;True;False;
        missingIntegerString
         111
         15  115  1  9
        xx
        "#,
    );
}

#[test]
fn results() {
    prints(
        r#"
        Sub Main()
            Debug.Print Factorial(10); Fibonacci(15); Names()(1); Join(Names, "+")
            Dim a() As Long: a = Squares(4): Debug.Print a(4); UBound(a)
            Debug.Print Even(10); Nothing_ Is Nothing; TypeName(Nothing_)
            Factorial 3
            Debug.Print Early(5); Early(-1)
        End Sub
        Function Factorial(ByVal n As Long) As Double
            If n <= 1 Then Factorial = 1 Else Factorial = n * Factorial(n - 1)
        End Function
        Function Fibonacci(n)
            If n < 2 Then Fibonacci = n: Exit Function
            Fibonacci = Fibonacci(n - 1) + Fibonacci(n - 2)
        End Function
        Function Names() As Variant
            Names = Array("a", "b")
        End Function
        Function Squares(n As Long) As Long()
            Dim i As Long
            Dim all() As Long: ReDim all(1 To n)
            For i = 1 To n: all(i) = i * i: Next
            Squares = all
        End Function
        Function Even(n) As Boolean
            If n = 0 Then Even = True Else Even = Odd(n - 1)
        End Function
        Function Odd(n) As Boolean
            If n = 0 Then Odd = False Else Odd = Even(n - 1)
        End Function
        Function Nothing_() As Object
        End Function
        Function Early(n) As String
            Early = "first"
            If n < 0 Then Exit Function
            Early = Early & " second"
        End Function
        "#,
        r#"
         3628800  610 ba+b
         16  4
        TrueTrueNothing
        first secondfirst
        "#,
    );
}

#[test]
fn modules_and_static_variables() {
    let one = Source::standard(
        "First",
        r#"
        Option Explicit
        Public Shared_ As Long
        Private hidden As String
        Sub Main()
            Shared_ = 5: Second.Change: Debug.Print Shared_; Second.Value; Value
            Call Counter: Counter: Debug.Print Counter
            hidden = "own": Debug.Print First.Shared_; hidden; Second.Hidden
            Debug.Print Test.Second.Value; VBA.Len("abc"); VBA.Strings.Len("abcd"); Second.Limit
        End Sub
        Function Counter() As Long
            Static count As Long
            count = count + 1: Counter = count
        End Function
        "#,
    );
    let two = Source::standard(
        "Second",
        r#"
        Public Value As Integer
        Public Const Limit = 77
        Sub Change()
            Shared_ = Shared_ + 1: Value = 9
        End Sub
        Function Hidden(): Hidden = "function": End Function
        "#,
    );
    let printed = super::printed(vec![one, two]);
    assert_eq!(printed, " 6  9  9 \n 3 \n 6 ownfunction\n 9  3  4  77 ");
}

#[test]
fn a_host_can_call_functions() {
    let source = "Function Add(a As Double, Optional b As Double = 2)\nAdd = a + b\nEnd Function";
    let mut running = running(vec![Source::standard("Module1", source)]);
    assert!(matches!(running.call("Module1.Add", vec![Value::Long(3)]), Progress::Finished(Value::Double(5.0))));
    assert!(matches!(running.call("add", vec![Value::text("1.5"), Value::Integer(1)]), Progress::Finished(Value::Double(2.5))));
}

#[test]
fn the_operand_keeps_its_value_when_a_call_changes_it() {
    prints(
        r#"
        Sub Main()
            Dim a As Long, v
            a = 1: Debug.Print a + Next_(a); a
            v = 1: Debug.Print v & "," & Next_(v) & "," & v
        End Sub
        Function Next_(x)
            x = x + 1: Next_ = x
        End Function
        "#,
        " 3  2\n1,2,2",
    );
}
