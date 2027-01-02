//! Tests of the lexer, of the parser and of the arrangement of lines.

use super::*;

fn module(source: &str) -> Module {
    parse(source, &ParseOptions::default())
}

/// The statements of a procedure with these lines.
fn body(lines: &str) -> Vec<Statement> {
    let module = module(&format!("Sub Test()\n{lines}\nEnd Sub\n"));
    assert_eq!(module.errors, [], "{lines}");
    let procedure = module.procedures().next().expect("a procedure");
    procedure.body.clone()
}

/// The messages for a procedure with these lines.
fn mistakes(lines: &str) -> Vec<String> {
    module(&format!("Sub Test()\n{lines}\nEnd Sub\n")).errors.iter().map(|error| error.message.clone()).collect()
}

/// An expression with all of its parentheses.
fn shown(expression: &Expression) -> String {
    use ExpressionKind as E;
    let list = |arguments: &[Argument]| {
        let shown = arguments.iter().map(|argument| {
            let value = argument.value.as_ref().map(shown).unwrap_or_default();
            argument.name.as_ref().map_or(value.clone(), |name| format!("{}:={value}", name.text))
        });
        shown.collect::<Vec<_>>().join(", ")
    };
    match &expression.kind {
        E::Literal(literal) => match literal {
            Literal::String(text) => format!("\"{text}\""),
            literal => format!("{literal:?}"),
        },
        E::Name(name) => name.text.to_string(),
        E::Bracketed(text) => format!("[{text}]"),
        E::Me => "Me".into(),
        E::Member(object, name) => format!("{}.{}", object.as_deref().map(shown).unwrap_or_default(), name.text),
        E::Item(object, name) => format!("{}!{}", object.as_deref().map(shown).unwrap_or_default(), name.text),
        E::Call(callee, arguments) => format!("{}({})", shown(callee), list(arguments)),
        E::Group(inner) => format!("<{}>", shown(inner)),
        E::Unary(operator, inner) => format!("{operator:?}({})", shown(inner)),
        E::Binary(operator, left, right) => format!("({} {} {})", shown(left), operator.text(), shown(right)),
        E::IsType(object, of) => format!("{} is {:?}", shown(object), of.kind),
        E::New(_) => "New".into(),
        E::AddressOf(procedure) => format!("@{}", shown(procedure)),
        E::Mistake => "?".into(),
    }
}

fn expression(source: &str) -> String {
    shown(&parse_expression(source).unwrap_or_else(|error| panic!("{source}: {error}")))
}

fn call(line: &str) -> String {
    match &body(line)[..] {
        [Statement { kind: StatementKind::Call(called), .. }] => shown(called),
        other => panic!("{line}: {other:?}"),
    }
}

#[test]
fn numbers_have_the_smallest_type() {
    for (source, value) in [
        ("32767", "Integer(32767)"),
        ("32768", "Long(32768)"),
        ("-32768", "Integer(-32768)"),
        ("2147483648", "Double(2147483648.0)"),
        ("1.5", "Double(1.5)"),
        (".5", "Double(0.5)"),
        ("1E3", "Double(1000.0)"),
        ("2d-1", "Double(0.2)"),
        ("5&", "Long(5)"),
        ("5%", "Integer(5)"),
        ("5^", "LongLong(5)"),
        ("1.5!", "Single(1.5)"),
        ("2#", "Double(2.0)"),
        ("1.25@", "Currency(12500)"),
        ("&HFFFF", "Integer(-1)"),
        ("&HFFFF&", "Long(65535)"),
        ("&H10000", "Long(65536)"),
        ("&O17", "Integer(15)"),
        ("&17", "Integer(15)"),
        ("#1/31/2020#", "Date(43861.0)"),
        ("#1:30:00 PM#", "Date(0.5625)"),
        ("#2020-02-29 06:00#", "Date(43890.25)"),
    ] {
        assert_eq!(expression(source), value, "{source}");
    }
    assert!(parse_expression("99999%").is_err());
}

#[test]
fn operators_bind_as_in_visual_basic() {
    for (source, tree) in [
        ("a + b * c ^ d", "(a + (b * (c ^ d)))"),
        ("-a ^ b", "Negate((a ^ b))"),
        ("a ^ -b", "(a ^ Negate(b))"),
        ("a & b + c", "(a & (b + c))"),
        ("a \\ b * c Mod d", "((a \\ (b * c)) Mod d)"),
        ("Not a = b And c", "(Not((a = b)) And c)"),
        ("a Or b And c Xor d", "((a Or (b And c)) Xor d)"),
        ("a Imp b Eqv c", "(a Imp (b Eqv c))"),
        ("a - b - c", "((a - b) - c)"),
        ("a < b = c", "((a < b) = c)"),
        ("x Like \"a*\" & b", "(x Like (\"a*\" & b))"),
        ("a Is Nothing", "(a Is Nothing)"),
        ("(a + b) * c", "(<(a + b)> * c)"),
        ("a = Not b", "(a = Not(b))"),
        ("a&b", "(a & b)"),
        ("a$ & b%", "(a & b)"),
        ("TypeOf a Is Range", "a is Named([Name { text: \"Range\", span: Span { start: 12, end: 17 }, sign: None }])"),
    ] {
        assert_eq!(expression(source), tree, "{source}");
    }
}

#[test]
fn members_and_arguments_follow_each_other() {
    for (source, tree) in [
        ("Range(\"A1\").Cells(1, 2).Value", "Range(\"A1\").Cells(Integer(1), Integer(2)).Value"),
        ("f(a, , c:=2)", "f(a, , c:=Integer(2))"),
        ("f(1,)", "f(Integer(1), )"),
        ("a!b.c", "a!b.c"),
        ("rs!Name", "rs!Name"),
        ("[A1:B2].Count", "[A1:B2].Count"),
        ("Me.End", "Me.End"),
        ("Range(\"A1\") _\r\n    .Value", "Range(\"A1\").Value"),
        ("Date", "Date"),
        ("String$(3, \"x\")", "String(Integer(3), \"x\")"),
        ("\"say \"\"no\"\"\"", "\"say \"no\"\""),
    ] {
        assert_eq!(expression(source), tree, "{source}");
    }
}

#[test]
fn a_call_needs_no_parentheses() {
    assert_eq!(call("MsgBox \"a\", vbOK"), "MsgBox(\"a\", vbOK)");
    assert_eq!(call("Call Show(a, b)"), "Show(a, b)");
    assert_eq!(call("Show"), "Show");
    assert_eq!(call("Show (a)"), "Show(<a>)");
    assert_eq!(call("Show (a + b) * 2, c"), "Show((<(a + b)> * Integer(2)), c)");
    assert_eq!(call("Show (a), b"), "Show(<a>, b)");
    assert_eq!(call("Show (a) & \"x\""), "Show((<a> & \"x\"))");
    assert_eq!(call("Show -1"), "Show(Integer(-1))".replace("Integer(-1)", "Negate(Integer(1))"));
    assert_eq!(call("book.Sheets(1).Copy After:=x"), "book.Sheets(Integer(1)).Copy(After:=x)");
    assert_eq!(call("Show , b"), "Show(, b)");
    assert_eq!(mistakes("Show (a, b)"), ["Expected: ="]);
    // In a `With`, a member behind a blank is an argument.
    let lines = body("With a\nShow .Name\nEnd With");
    let StatementKind::With { body, .. } = &lines[0].kind else { panic!() };
    assert!(matches!(&body[0].kind, StatementKind::Call(called) if shown(called) == "Show(.Name)"));
}

#[test]
fn statements_are_read() {
    let lines = [
        "a = 1",
        "Let a(1) = b",
        "Set a = New Collection",
        "Mid$(s, 2, 1) = \"x\"",
        "LSet a = b",
        "ReDim Preserve a(1 To 5, n), b(3) As Long",
        "Erase a, b",
        "GoSub Part",
        "On Error GoTo Failed",
        "On Error GoTo 0",
        "On Error GoTo -1",
        "On Error Resume Next",
        "On n GoTo 10, Part",
        "Resume Next",
        "Exit Sub",
        "Error 5",
        "Open \"a.txt\" For Input As #1",
        "Open p For Random Access Read Write Lock Read As f Len = 20",
        "Print #1, a; Tab(5); b, Spc(2)",
        "Write #1, a, b",
        "Input #1, a, b",
        "Line Input #1, s",
        "Get #1, , a",
        "Put #1, 5, a",
        "Seek #1, 1",
        "Lock #1, 1 To 5",
        "Close #1, #2",
        "Close",
        "Name a As b",
        "Name = \"b\"",
        "Debug.Print a, b;",
        "Debug.Assert a",
        "RaiseEvent Changed(a)",
        "Dim a As Long, b(), c$, d(1 To 2, 3) As New Collection, e As String * 5",
        "Static n As Long",
        "Const PI = 3.14, E As Double = 2.7",
        "Date = #1/1/2020#",
        "If a Then b = 1 Else b = 2: c = 3",
        "If a Then 10",
        "If a GoTo Part",
        "x.Print 5",
        "Stop: End",
        "Width #1, 80",
        "Part: 10 a = 5",
    ];
    body(&lines.join("\n"));
    for line in lines {
        let found = body(line);
        assert!(!found.iter().any(|statement| statement.kind == StatementKind::Mistake), "{line}");
    }
}

#[test]
fn blocks_hold_their_statements() {
    let lines = "For i = 1 To 3\nFor j = 3 To 1 Step -1\nx = x + 1\nNext j, i\n\
        For Each c In list: y = c: Next\n\
        Do While a\nExit Do\nLoop\nDo\nLoop Until b\nWhile c\nWend\n\
        If a Then\nb = 1\nElseIf c Then\nb = 2\nElse\nb = 3\nEnd If\n\
        Select Case a\nCase 1, 3 To 5, Is > 9\nb = 1\nCase Else\nb = 2\nEnd Select";
    let found = body(lines);
    assert_eq!(found.len(), 7, "{found:#?}");
    let StatementKind::For(outer) = &found[0].kind else { panic!("{found:?}") };
    assert!(matches!(&outer.body[..], [Statement { kind: StatementKind::For(inner), .. }] if inner.body.len() == 1));
    let StatementKind::If(condition) = &found[5].kind else { panic!("{found:?}") };
    assert!(condition.branches.len() == 2 && condition.otherwise.is_some() && condition.end.is_some());
    let StatementKind::Select(select) = &found[6].kind else { panic!("{found:?}") };
    assert!(select.cases.len() == 1 && select.cases[0].tests.len() == 3);
    assert_eq!(body("If a Then For Each b In c: d: Next").len(), 1);
}

#[test]
fn all_mistakes_are_told() {
    assert_eq!(mistakes("If a\nb = 1\nEnd If"), ["Expected: Then or GoTo"]);
    assert_eq!(mistakes("If a Then\nb = 1"), ["Block If without End If"]);
    assert_eq!(mistakes("End If"), ["End If without block If"]);
    assert_eq!(mistakes("For i = 1 To 5"), ["For without Next"]);
    assert_eq!(mistakes("Next"), ["Next without For"]);
    assert_eq!(mistakes("For i = 1 To 5\nIf a Then\nNext"), ["Block If without End If"]);
    assert_eq!(mistakes("Do\nWend"), ["Do without Loop", "Wend without While"]);
    assert_eq!(mistakes("a = \nb = )\nc = 1"), ["Expected: expression", "Expected: expression"]);
    assert_eq!(mistakes("a = 1 2"), ["Expected: end of statement"]);
    assert_eq!(mistakes("5 = a"), ["Expected: expression"]);
    let broken = module("Sub A(\nx = 1\nEnd Sub\nSub B()\nEnd Sub\nfoo\n");
    assert_eq!(broken.procedures().count(), 1);
    assert_eq!(broken.errors.len(), 2, "{:?}", broken.errors);
    // A procedure without its end leaves the next one alone.
    let open = module("Sub A()\nx = 1\nSub B()\nEnd Sub\n");
    assert_eq!((open.procedures().count(), open.errors.len()), (2, 1), "{:?}", open.errors);
}

#[test]
fn nothing_makes_the_parser_panic() {
    let source =
        "Sub A(ByVal b As Long) ' x\n#If VBA7 Then\nIf (a(1).b!c & \"x\") Then GoTo 10\n#End If\nEnd Sub\n[x] #1/1/2020# é";
    for (at, _) in source.char_indices() {
        module(&source[..at]);
        module(&source[at..]);
        for piece in ["\n", "(", "#", "End ", "Next ", "\"", " _\n", ":"] {
            module(&format!("{}{piece}{}", &source[..at], &source[at..]));
        }
    }
    module(&format!("Sub A()\nx = {}1", "(".repeat(100_000)));
    module(&format!("Sub A()\nx = 1{}", " + 1".repeat(100_000)));
    module(&format!("Sub A()\nx = a{}", ".b".repeat(100_000)));
    module(&format!("Sub A()\n{}", "If a Then\n".repeat(50_000)));
    module(&format!("Sub A()\n{}", "If a Then ".repeat(50_000)));
    module(&format!("Sub A()\n{}", "With a\n".repeat(50_000)));
}

#[test]
fn a_module_declares_things() {
    let source = "Attribute VB_Name = \"Shapes\"\n\
        Option Explicit\nOption Base 1\nOption Compare Text\nOption Private Module\n\
        Implements IShape\n\
        DefInt I-N, X\n\
        Public Const Limit As Long = 5\n\
        Private mName As String, mItems() As Variant\n\
        Private WithEvents App As Excel.Application\n\
        Public Event Changed(ByVal Name As String, Cancel As Boolean)\n\
        Public Type Point\nX As Double\nY(1 To 2) As Double\nName As String * 8\nEnd Type\n\
        Enum Color\nRed = 1\nGreen\n[_Last]\nEnd Enum\n\
        Private Declare PtrSafe Function GetTickCount Lib \"kernel32\" () As Long\n\
        Declare Sub Sleep Lib \"kernel32\" Alias \"Sleep\" (ByVal ms As Long)\n\
        Public Property Get Name() As String\nAttribute Name.VB_UserMemId = 0\nName = mName\nEnd Property\n\
        Friend Static Function Sum(ParamArray values() As Variant) As Double\nEnd Function\n\
        Sub Show(Optional ByVal Title As String = \"none\", Optional x)\nEnd Sub\n";
    let module = module(source);
    assert_eq!(module.errors, []);
    assert_eq!(module.options, Options { is_explicit: true, base: 1, compares_text: true, is_private: true });
    assert_eq!(module.attribute("vb_name"), Some(&Literal::String("Shapes".into())));
    assert_eq!(module.items.len(), 13);
    let procedures: Vec<_> = module.procedures().collect();
    assert_eq!(procedures[0].attributes.len(), 1);
    assert!(procedures[1].is_static && procedures[1].parameters[0].is_list && procedures[1].parameters[0].is_array);
    assert!(procedures[2].parameters[0].usual.is_some() && procedures[2].parameters[1].is_optional);
    assert_eq!(procedures[2].header.of(source), "Sub Show(Optional ByVal Title As String = \"none\", Optional x)");
}

#[test]
fn conditions_choose_lines() {
    let source =
        "#Const Debugging = 1\n#If Debugging > 0 And Not Mac Then\nDim a\n#ElseIf VBA7 Then\nDim b\n#Else\nDim c\n#End If\n\
        #If Mac Then\n#If VBA7 Then\nDim d(\n#Else\nDim e\n#End If\n#End If\nDim f\n";
    let module = module(source);
    assert_eq!(module.errors, []);
    let names = module.items.iter().map(|item| match item {
        Item::Variables(variables) => variables.list[0].name.text.to_string(),
        other => panic!("{other:?}"),
    });
    assert_eq!(names.collect::<Vec<_>>(), ["a", "f"]);
    let open = super::parse("#If 1 Then\n", &ParseOptions::default());
    assert_eq!(open.errors.len(), 1);
}

#[test]
fn statements_that_draw_are_calls() {
    let lines = "Line (1, 2)-Step(3, 4), vbRed, BF\nMe.Line -(5, 6)\nPicture1.Circle Step(1, 2), 3, , 0, x\n\
                 PSet (1, 2)\nScale (0, 10)-(10, 0)\nScale\nLine (1)\nline(1, 2) = 5\nMove 1, 2";
    let (statements, errors) = parse_statements(lines, &ParseOptions::default());
    assert_eq!(errors, []);
    let count = |at: usize| match &statements[at].kind {
        StatementKind::Call(Expression { kind: ExpressionKind::Call(callee, arguments), .. }) => {
            assert!(matches!(callee.kind, ExpressionKind::Name(_) | ExpressionKind::Member(..)));
            let flags = match &arguments[0].value {
                Some(Expression { kind: ExpressionKind::Literal(Literal::Integer(flags)), .. }) => *flags,
                _ => -1,
            };
            (flags, arguments.len())
        }
        StatementKind::Call(_) => (-1, 0),
        _ => (-2, 0),
    };
    let counts: Vec<(i16, usize)> = (0..statements.len()).map(count).collect();
    assert_eq!(counts, [(4 + 8 + 16, 6), (2, 5), (1, 7), (0, 3), (0, 5), (-1, 0), (-1, 1), (-2, 0), (1, 2)]);
    let (_, errors) = parse_statements("Line (1, 2)-(3, 4), , C", &ParseOptions::default());
    assert_eq!(errors[0].message, "Expected: B or BF");
}

#[test]
fn a_line_is_written_as_in_office() {
    let names = ["Total", "MsgBox", "Range", "Value"];
    let casing = |name: &str| names.iter().find(|known| is_same_name(known, name)).map(|known| (*known).into());
    for (source, arranged) in [
        ("if TOTAL>5 then msgbox \"a>b\",vbok", "If Total > 5 Then MsgBox \"a>b\", vbok"),
        ("\tx=-1+range(\"A1\").VALUE*2   ' why", "    x = -1 + Range(\"A1\").Value * 2   ' why"),
        ("msgbox (x)", "MsgBox (x)"),
        ("f a:=1,b:=-x", "f a:=1, b:=-x"),
        ("print #1,a;b", "Print #1, a; b"),
        ("for i=1 to 10 step-1", "For i = 1 To 10 Step -1"),
        ("  done:", "  done:"),
        ("me.line(0,-1)-step( 5,x-1 ) ,,bf", "Me.Line(0, -1)-Step(5, x - 1), , bf"),
        ("dim s$,t as string*5", "Dim s$, t As String * 5"),
        ("a=b _", "a = b _"),
        ("if(a)then", "If (a) Then"),
        ("x=not(a and b)", "x = Not (a And b)"),
        ("'  kept  as it is", "'  kept  as it is"),
        ("", ""),
    ] {
        assert_eq!(arrange_line(source, &casing), arranged, "{source}");
        assert_eq!(arrange_line(arranged, &casing), arranged, "again: {source}");
    }
}

#[test]
fn arrays_in_records_can_be_sized() {
    let (statements, errors) = parse_statements(
        "ReDim Preserve state.rows(2).cells(1 To n) As Long, b(5)\nx = Input(3, #1)\n",
        &ParseOptions::default(),
    );
    assert!(errors.is_empty(), "{errors:?}");
    let StatementKind::ReDim { preserves: true, list } = &statements[0].kind else { panic!("{statements:?}") };
    assert!(matches!(&list[0].target.kind, ExpressionKind::Member(Some(_), name) if &*name.text == "cells"));
    assert!(matches!(&list[1].target.kind, ExpressionKind::Name(name) if &*name.text == "b"));
}
