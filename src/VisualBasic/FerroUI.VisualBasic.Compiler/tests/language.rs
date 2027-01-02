//! Statements and expressions.

use super::prints;

#[test]
fn numbers_have_the_types_of_basic() {
    prints(
        r#"
        Dim i As Integer, l As Long, d As Double, v As Variant
        i = 7: l = 100000: d = 2.5
        Debug.Print TypeName(i + i); " "; TypeName(i + l); " "; TypeName(i * d); " "; TypeName(i / i); " "; TypeName(i \ 2)
        Debug.Print 7 \ 2; 7 Mod 3; -7 \ 2; -7 Mod 3; 2 ^ 10; 7 / 2
        Debug.Print 1 + 2 * 3 - 4 / 2; -2 ^ 2; (1 + 2) * 3
        Debug.Print 10.5 \ 2; 2.5 Mod 2; 11.5 Mod 3
        i = 2.5: Debug.Print i;
        i = 3.5: Debug.Print i;
        i = -2.5: Debug.Print i
        v = 32767: v = v + 1: Debug.Print v; TypeName(v)
        Debug.Print &HFF; &HFFFF; &HFFFF&; &O17; 1E3; 1#; 1.5!
        Debug.Print 0.1 + 0.2; 1 / 3; 100000000000000#; 1E+15; 1E+16; 1E-05; 123456789.123
        Debug.Print CSng(1 / 3); CCur(1.23456); CDec("1.10"); CByte(200)
        Debug.Print True + 1; True And 3; 5 Or 2; 5 Xor 1; Not 5; True Eqv False; True Imp False
        "#,
        r#"
        Integer Long Double Double Integer
         3  1 -3 -1  1024  3.5
         5 -4  9
         5  0  0
         2  4 -2
         32768 Long
         255 -1  65535  15  1000  1  1.5
         0.3  0.333333333333333  100000000000000  1E+15  1E+16  1E-05  123456789.123
         0.3333333  1.2346  1.1  200
         0  3  7  4 -6 FalseFalse
        "#,
    );
}

#[test]
fn overflow_depends_on_the_types() {
    prints(
        r#"
        On Error Resume Next
        Dim i As Integer, l As Long, b As Byte
        i = 200: i = i * i: Debug.Print Err.Number; Err.Description; i: Err.Clear
        l = 2147483647: l = l + 1: Debug.Print Err.Number; l: Err.Clear
        b = 200: b = b + 100: Debug.Print Err.Number; b: Err.Clear
        l = 300 * 200: Debug.Print Err.Number: Err.Clear
        l = CLng(300) * 200: Debug.Print Err.Number; l: Err.Clear
        l = 1 / 0: Debug.Print Err.Number; Err.Description: Err.Clear
        l = 1 \ 0: Debug.Print Err.Number: Err.Clear
        l = "abc": Debug.Print Err.Number; Err.Description: Err.Clear
        l = "12": Debug.Print Err.Number; l
        "#,
        r#"
         6 Overflow 200
         6  2147483647
         6  200
         6
         0  60000
         11 Division by zero
         11
         13 Type mismatch
         0  12
        "#,
    );
}

#[test]
fn texts() {
    prints(
        r#"
        Dim s As String, t As String * 5, v
        s = "Hello": s = s & ", " & "World" & "!": Debug.Print s; Len(s)
        t = "ab": Debug.Print "[" & t & "]": t = "abcdefgh": Debug.Print t
        Mid(s, 1, 4) = "J___": Debug.Print s
        Mid(s, 12) = "..........": Debug.Print s
        Debug.Print "a" < "b"; "a" < "B"; "a" = "A"; "abc" Like "a*"; "a1c" Like "a#c"; "x" Like "[!a-c]"
        Debug.Print 1 & 2; "1" + "2"; "1" + 2; 1 + "2"
        v = "3": Debug.Print v + 4; v & 4; v * 2
        LSet t = "xy": Debug.Print "[" & t & "]"
        RSet t = "xy": Debug.Print "[" & t & "]"
        v = Null: Debug.Print v & "a"; IsNull(v & v); IsNull(v + 1)
        Debug.Print Chr(65) & ChrW(8364); AscW(ChrW(8364)); Asc("A")
        "#,
        r#"
        Hello, World! 13
        [ab   ]
        abcde
        J___o, World!
        J___o, Worl..
        TrueFalseFalseTrueTrueTrue
        1212 3  3
         7 34 6
        [xy   ]
        [   xy]
        aTrueTrue
        A€ 8364  65
        "#,
    );
}

#[test]
fn comparisons_depend_on_what_is_known() {
    prints(
        r#"
        Dim v As Variant, s As String, n As Long
        v = "10": s = "9": n = 9
        Debug.Print v > s; v > n; s > n; Empty = ""; Empty = 0; v = 10; v = "10.0"
        v = 10: Debug.Print v > s; "a" > v; v = "10"
        Dim w As Variant: w = "9"
        v = 10: Debug.Print v > w; w > v
        If Null = 1 Then Debug.Print "yes" Else Debug.Print "no"
        If Not (Null = 1) Then Debug.Print "yes" Else Debug.Print "no"
        If 5 And 2 Then Debug.Print "and" Else Debug.Print "no and"
        If n > 5 And n < 10 Or n = 100 Then Debug.Print "inside"
        If Not n > 5 Then Debug.Print "small" Else Debug.Print "large"
        If Not (n > 5 And n < 7) Then Debug.Print "outside"
        "#,
        r#"
        FalseTrueFalseTrueTrueTrueFalse
        FalseTrueTrue
        FalseTrue
        no
        no
        no and
        inside
        large
        outside
        "#,
    );
}

#[test]
fn loops() {
    prints(
        r#"
        Dim i As Integer, d As Double, s As String, v, c As Long
        For i = 1 To 3: s = s & i: Next: Debug.Print s; i
        s = "": For i = 10 To 1 Step -3: s = s & i & " ": Next i: Debug.Print s; i
        s = "": For d = 0 To 1 Step 0.25: s = s & d & " ": Next: Debug.Print s
        For i = 5 To 1: Debug.Print "never": Next: Debug.Print i
        s = "": For v = 1 To 2.5 Step 0.5: s = s & v & ";": Next: Debug.Print s
        s = ""
        For i = 1 To 3
            For c = 1 To 3
                If c = 2 Then Exit For
                s = s & i & c & " "
            Next c, i
        Debug.Print s
        i = 0: Do While i < 3: i = i + 1: Loop: Debug.Print i;
        Do Until i = 0: i = i - 1: Loop: Debug.Print i;
        Do: i = i + 1: If i = 7 Then Exit Do
        Loop: Debug.Print i;
        Do: i = i + 1: Loop While i < 10: Debug.Print i;
        Do: i = i + 1: Loop Until i >= 10: Debug.Print i;
        While i > 5: i = i - 1: Wend: Debug.Print i
        Dim a(1 To 3) As Long: a(1) = 5: a(3) = 7
        s = "": For Each v In a: s = s & v & " ": Next: Debug.Print s
        s = "": For Each v In Array("x", 2, Empty): s = s & "<" & v & ">": Next: Debug.Print s
        "#,
        r#"
        123 4
        10 7 4 1 -2
        0 0.25 0.5 0.75 1
         5
        1;1.5;2;2.5;
        11 21 31
         3  0  7  10  11  5
        5 0 7
        <x><2><>
        "#,
    );
}

#[test]
fn branches_and_jumps() {
    prints(
        r#"
        Dim n As Long, v
        For n = 1 To 9
            Select Case n
                Case 1: Debug.Print "one";
                Case 2, 3: Debug.Print " two or three";
                Case 4 To 5, 9: Debug.Print " 4 to 5, 9";
                Case Is > 7: Debug.Print " > 7";
                Case Else: Debug.Print " else";
            End Select
        Next
        Debug.Print
        v = "Bob"
        Select Case v
            Case "Alice" To "Beth": Debug.Print "no"
            Case "bob": Debug.Print "no"
            Case "Bob": Debug.Print "Bob"
        End Select
        Select Case True
            Case 1 > 2: Debug.Print "no"
            Case 2 > 1: Debug.Print "yes"
        End Select
        n = 0
again:  n = n + 1
        If n < 3 Then GoTo again
        Debug.Print n
        GoSub part: GoSub part
        On 2 GoTo first, second
        Debug.Print "not here"
first:  Debug.Print "first"
second: Debug.Print "second"
        On 3 GoSub part, part
        If n = 5 Then Debug.Print "five" Else If n = 6 Then Debug.Print "six" Else Debug.Print "other"
        Exit Sub
part:   n = n + 1: Return
        "#,
        r#"
        one two or three two or three 4 to 5, 9 4 to 5, 9 else else > 7 4 to 5, 9
        Bob
        yes
         3
        second
        five
        "#,
    );
}

#[test]
fn arrays() {
    prints(
        r#"
        Dim a(3) As Integer, b() As String, c(1 To 2, 0 To 1) As Double, v, w
        a(0) = 1: a(3) = 4
        Debug.Print LBound(a); UBound(a); a(0) + a(3); a(1)
        ReDim b(1 To 2): b(1) = "x": b(2) = "y"
        ReDim Preserve b(1 To 4): b(4) = "z": Debug.Print Join(b, "-"); UBound(b)
        ReDim b(0): Debug.Print "[" & b(0) & "]"
        c(1, 1) = 1.5: c(2, 0) = 2: Debug.Print c(1, 1) + c(2, 0); UBound(c, 2); LBound(c, 1)
        v = Array(1, "two", 3.5): w = v: w(1) = "TWO": Debug.Print v(1); w(1); UBound(v)
        v(0) = Array(7, 8): Debug.Print v(0)(1)
        v(0)(1) = 9: Debug.Print v(0)(1)
        Erase a: Debug.Print a(3)
        ReDim x(2, 3) As Long: x(2, 3) = 5: Debug.Print x(2, 3); UBound(x, 1); UBound(x, 2)
        Dim parts: parts = Split("a,b,c", ","): Debug.Print parts(2); UBound(parts); Split("1 2 3")(1)
        On Error Resume Next
        Debug.Print a(4): Debug.Print Err.Number; Err.Description: Err.Clear
        Dim e() As Long: Debug.Print UBound(e): Debug.Print Err.Number
        "#,
        r#"
         0  3  5  0
        x-y--z 4
        []
         3.5  1  1
        twoTWO 2
         8
         9
         0
         5  2  3
        c 2 2
         9 Subscript out of range
         9
        "#,
    );
}

#[test]
fn records() {
    prints(
        r#"
        Private Type Point
            X As Double
            Y As Double
            Tags(1 To 2) As String
        End Type
        Private Type Line
            From As Point
            Target As Point
            Name As String * 4
        End Type
        Private all(1 To 3) As Line

        Sub Main()
            Dim a As Point, b As Point, l As Line
            a.X = 1.5: a.Tags(2) = "tag": b = a: b.X = 2: b.Tags(1) = "other"
            Debug.Print a.X; b.X; a.Tags(1); b.Tags(1); b.Tags(2)
            l.From = a: l.Target.X = l.From.X * 2: l.Name = "long name"
            Debug.Print l.Target.X; l.Name; "|"
            all(2) = l: all(2).From.Tags(1) = "deep"
            Debug.Print all(2).From.Tags(1); l.From.Tags(1); "|"; all(3).Name = String(4, 0)
            With all(2).Target
                .X = .X + 1: .Y = 5
                Debug.Print .X; .Y
            End With
            Debug.Print all(2).Target.X; Length(all(2).Target)
            Move l.Target, 10: Debug.Print l.Target.X
        End Sub

        Private Function Length(p As Point) As Double
            Length = p.X * p.X + p.Y * p.Y
        End Function

        Private Sub Move(p As Point, ByVal by As Double)
            p.X = p.X + by
        End Sub
        "#,
        r#"
         1.5  2 othertag
         3 long|
        deep|True
         4  5
         4  41
         13
        "#,
    );
}

#[test]
fn constants_and_enumerations() {
    prints(
        r#"
        Private Const Size = 4, Name As String = "n" & "m", Half# = Size / 8
        Enum Color
            Red
            Green = 5
            Blue
            [_last] = Blue * 2
        End Enum
        Const Start = #1/2/2024#
        Sub Main()
            Const Inner = Size * 2
            Dim c As Color, a(1 To Size) As Byte
            c = Blue: Debug.Print c; Color.Green; Red; [_last]; Inner; Name; Half; UBound(a)
            Debug.Print Start; Year(Start); vbYes; vbCrLf = Chr(13) & Chr(10); VbMsgBoxResult.vbCancel; VBA.vbTab = vbTab
            Debug.Print TypeName(Size); TypeName(Half); TypeName(c); &H10; True
        End Sub
        "#,
        r#"
         6  5  0  12  8 nm 0.5  4
        1/2/2024 2024  6 True 2 True
        IntegerDoubleLong 16 True
        "#,
    );
}

#[test]
fn printing() {
    prints(
        r#"
        Debug.Print "a", "b"; "c", 1, -1
        Debug.Print Tab(5); "x"; Spc(3); "y"; Tab(20); "z"
        Debug.Print "no end";
        Debug.Print " of line"
        Debug.Print #3/4/2024#; #3/4/2024 5:06:07 PM#; #5:06:00 AM#; Null; Empty; True; CVErr(5)
        Debug.Print
        Debug.Print 1; "a"; 2
        "#,
        "
        a             bc             1            -1
            x   y          z
        no end of line
        3/4/20243/4/2024 5:06:07 PM5:06:00 AMNullTrueError 5

         1 a 2
        ",
    );
}

#[test]
fn variables_without_declaration() {
    prints(
        r#"
        DefInt I-N
        DefStr S
        Sub Main()
            count = count + 1: total = total + 2.5
            i = 2.6: s = 12: x% = 3.7: y$ = 5
            Debug.Print count; total; i; s & s; x%; y$ & y$; TypeName(i); TypeName(z)
        End Sub
        "#,
        " 1  2.5  3 1212 4 55IntegerEmpty",
    );
}
