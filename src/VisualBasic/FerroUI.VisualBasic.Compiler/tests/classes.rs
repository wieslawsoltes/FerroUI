//! Classes, their objects and events.

use super::{printed, prints};
use crate::Source;

const ACCOUNT: &str = r#"
    Private total As Currency
    Public Owner As String
    Public Partner As Account
    Event Changed(ByVal by As Currency, cancel As Boolean)

    Private Sub Class_Initialize()
        total = 10: Debug.Print "made"
    End Sub
    Private Sub Class_Terminate()
        Debug.Print "gone " & Owner
    End Sub
    Property Get Balance() As Currency
        Balance = total
    End Property
    Property Let Balance(ByVal value As Currency)
        total = value
    End Property
    Property Get Item(ByVal at As Long) As String
        Item = Owner & at
    End Property
    Sub Pay(amount As Currency)
        Dim cancel As Boolean
        RaiseEvent Changed(amount, cancel)
        If Not cancel Then total = total + amount
    End Sub
    Function Me_() As Account
        Set Me_ = Me
    End Function
    Friend Function Secret(): Secret = "secret": End Function
"#;

#[test]
fn objects_live_as_long_as_they_are_used() {
    let main = r#"
        Sub Main()
            Dim a As Account, b As Account, c As New Account
            Set a = New Account: a.Owner = "Ann"
            Set b = a: Set a = Nothing
            Debug.Print b.Owner; b.Balance: b.Balance = b.Balance + 1.5: Debug.Print b.Balance
            Debug.Print b.Item(3); b.Me_.Me_.Balance; b.Secret
            Set b = Nothing
            Debug.Print "before c": c.Owner = "Cid": Debug.Print c Is Nothing
            Local_
            Set c.Partner = New Account: c.Partner.Owner = "Pat": Debug.Print c.Partner.Owner
            Debug.Print "end"
        End Sub
        Sub Local_()
            Dim l As New Account
            l.Owner = "Liz": Debug.Print "leaves"
        End Sub
    "#;
    let printed = printed(vec![Source::standard("Module1", main), Source::class("Account", ACCOUNT)]);
    let expected = "made\nAnn 10 \n 11.5 \nAnn3 11.5 secret\ngone Ann\nbefore c\nmade\nFalse\nmade\nleaves\ngone Liz\nmade\nPat\nend\ngone Cid\ngone Pat";
    assert_eq!(printed, expected);
}

#[test]
fn events_reach_their_handlers() {
    let watcher = r#"
        Private WithEvents mine As Account
        Sub Watch(a As Account): Set mine = a: End Sub
        Sub Leave(): Set mine = Nothing: End Sub
        Private Sub mine_Changed(ByVal by As Currency, cancel As Boolean)
            Debug.Print "changed by"; by: cancel = by > 100
        End Sub
    "#;
    let main = r#"
        Sub Main()
            Dim a As New Account, w As New Watcher
            a.Owner = "A": a.Pay 5: w.Watch a: a.Pay 50: a.Pay 500: Debug.Print a.Balance
            w.Leave: a.Pay 1000: Debug.Print a.Balance
        End Sub
    "#;
    let sources = vec![Source::standard("Module1", main), Source::class("Account", ACCOUNT), Source::class("Watcher", watcher)];
    assert_eq!(printed(sources), "made\nchanged by 50 \nchanged by 500 \n 65 \n 1065 \ngone A");
}

#[test]
fn interfaces() {
    let shape = "Public Name As String\nFunction Area() As Double: End Function\nProperty Get Sides() As Long: End Property";
    let square = r#"
        Implements IShape
        Public Size As Double
        Private own As String
        Private Function IShape_Area() As Double: IShape_Area = Size * Size: End Function
        Private Property Get IShape_Sides() As Long: IShape_Sides = 4: End Property
        Private Property Get IShape_Name() As String: IShape_Name = "Square" & own: End Property
        Private Property Let IShape_Name(ByVal value As String): own = value: End Property
    "#;
    let main = r#"
        Sub Main()
            Dim s As IShape, q As New Square, o As Object, v
            q.Size = 3: Set s = q: s.Name = "!"
            Debug.Print s.Area; s.Sides; s.Name; TypeName(s); TypeOf s Is Square; TypeOf q Is IShape
            Set o = q: Debug.Print o.Size; s Is q
            Dim all As New Collection: all.Add q: all.Add q
            For Each s In all: Debug.Print s.Area;: Next
            Debug.Print
            On Error Resume Next
            Set s = New Collection: Debug.Print Err.Number
        End Sub
    "#;
    let sources = vec![Source::standard("Module1", main), Source::class("IShape", shape), Source::class("Square", square)];
    assert_eq!(printed(sources), " 9  4 Square!SquareTrueTrue\n 3 True\n 9  9 \n 13 ");
}

#[test]
fn usual_members_and_lists() {
    let list = r#"
        Private items As New Collection
        Sub Add(value): items.Add value: End Sub
        Property Get Item(ByVal at As Long)
            Attribute Item.VB_UserMemId = 0
            Item = items(at)
        End Property
        Property Let Item(ByVal at As Long, value)
            items.Add value, , , at: items.Remove at
        End Property
        Property Get NewEnum() As IUnknown
            Attribute NewEnum.VB_UserMemId = -4
            Set NewEnum = items.[_NewEnum]
        End Property
        Property Get Count() As Long: Count = items.Count: End Property
    "#;
    let main = r#"
        Sub Main()
            Dim l As New List, v, o As Object
            l.Add "a": l.Add "b": l(2) = "B"
            Debug.Print l(1); l(2); l.Item(1); l.Count
            For Each v In l: Debug.Print v;: Next
            Debug.Print
            Set o = l: Debug.Print o(2); o.Count; CallByName(o, "Item", VbGet, 1)
            o(1) = "A": Debug.Print o.Item(1)
        End Sub
    "#;
    let sources = vec![Source::standard("Module1", main), Source::class("List", list)];
    assert_eq!(printed(sources), "aBa 2 \naB\nB 2 a\nA");
}

#[test]
fn late_calls() {
    let sources = |main: &str| vec![Source::standard("Module1", main), Source::class("Account", ACCOUNT)];
    let main = r#"
        Sub Main()
            Dim o As Object, n As Currency: n = 7
            Set o = New Account
            o.Owner = "Olga": o.Balance = 5: o.Pay n: o.Pay amount:=n
            Debug.Print o.Balance; o.Item(at:=4)
            On Error Resume Next
            o.Missing: Debug.Print Err.Number; Err.Description: Err.Clear
            Debug.Print o.Secret: Debug.Print Err.Number: Err.Clear
            Set o = Nothing
            o.Pay 1: Debug.Print Err.Number; Err.Description
        End Sub
    "#;
    let expected = "made\n 19 Olga4\n 438 Object doesn't support this property or method\n 438 \ngone Olga\n 91 Object variable or With block variable not set";
    assert_eq!(printed(sources(main)), expected);
}

#[test]
fn collections_and_dictionaries() {
    prints(
        r#"
        Dim c As New Collection, d As New Dictionary, v, o As Object
        c.Add 1, "one": c.Add 2, "two": c.Add 3, Before:=1: c.Add 4, After:="one"
        For Each v In c: Debug.Print v;: Next
        Debug.Print c.Count; c("two"); c("ONE"); c(1)
        c.Remove "two": c.Remove 1: Debug.Print c.Count; c(2)
        On Error Resume Next
        c.Add 5, "one": Debug.Print Err.Number; Err.Description: Err.Clear
        Debug.Print c("none"): Debug.Print Err.Number: Err.Clear
        On Error GoTo 0
        d("b") = 2: d.Add "a", 1: d("b") = d("b") + 5: d!c = "x"
        Debug.Print d.Count; d("b"); d.Exists("a"); d.Exists("A"); Join(d.Keys, ","); d!c
        For Each v In d: Debug.Print v & "=" & d(v) & " ";: Next
        d.Remove "b": Debug.Print d.Count
        Set o = CreateObject("Scripting.Dictionary"): o.CompareMode = vbTextCompare: o("X") = 1: Debug.Print o("x"); TypeName(o)
        With CreateObject("VBScript.RegExp")
            .Pattern = "(\d+)-(\w)": .Global = True
            Debug.Print .Test("a 12-b 3-c"); .Replace("a 12-b 3-c", "$2$1"); .Execute("a 12-b 3-c")(1).SubMatches(0)
        End With
        "#,
        r#"
         3  1  4  2  4  2  1  3
         2  4
         457 This key is already associated with an element of this collection
         5
         3  7 TrueFalseb,a,cx
        b=7 a=1 c=x  2
         1 Dictionary
        Truea b12 c33
        "#,
    );
}

#[test]
fn what_is_read_as_an_object_is_changed_through_it() {
    let cell = "Private held\nPublic Property Get Value()\nAttribute Value.VB_UserMemId = 0\nValue = held\nEnd Property\n\
                Public Property Let Value(text)\nheld = \"<\" & text & \">\"\nEnd Property\n";
    let sheet = "Private cells(1 To 3) As New Cell\nPublic Property Get Item(at As Long) As Cell\n\
                 Attribute Item.VB_UserMemId = 0\nSet Item = cells(at)\nEnd Property\nPublic Property Get First() As Cell\n\
                 Set First = cells(1)\nEnd Property\nPublic Property Get Count() As Long\nCount = 3\nEnd Property\n";
    let main = "Sub Main()\nDim known As New Sheet, late As Object\nSet late = known\n\
                known.First = 1: known(2) = 2: known.Item(3) = 3\nDebug.Print known(1); known(2); late(3)\n\
                late.First = 4: late(2) = 5: late.Item(3) = 6\nDebug.Print known(1); known(2); late(3)\n\
                On Error Resume Next\nlate.Count = 1: Debug.Print Err.Number\nEnd Sub\n";
    let sources = vec![Source::standard("M", main), Source::class("Cell", cell), Source::class("Sheet", sheet)];
    assert_eq!(printed(sources), "<1><2><3>\n<4><5><6>\n 438 ");
}
