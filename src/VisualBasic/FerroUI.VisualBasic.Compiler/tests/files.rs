//! Files.

use super::prints;

#[test]
fn text_files() {
    prints(
        r#"
        Dim f As Integer, s As String, a, b, c, n As Long
        f = FreeFile
        Open "/home/a.txt" For Output As #f
        Print #f, "first line"
        Write #f, "text", 12.5, True, #1/2/2024#, Null
        Print #f, "last";
        Close #f
        Open "/home/a.txt" For Append As #1: Print #1, " one": Close
        Debug.Print FileLen("/home/a.txt"); Dir("/home/*.txt"); "|"; Dir(); "|"
        Open "/home/a.txt" For Input As #1
        Line Input #1, s: Debug.Print s
        Input #1, a, b, c: Debug.Print a; b; c; TypeName(b)
        Input #1, a, b: Debug.Print a; IsNull(b)
        Do Until EOF(1): Line Input #1, s: n = n + 1: Loop: Debug.Print s; n; LOF(1)
        Close #1
        Open "/home/a.txt" For Input As #1: s = Input(5, #1): Close #1: Debug.Print s
        Name "/home/a.txt" As "/home/b.txt": Debug.Print Dir("/home/a.txt"); "|"; Dir("/home/b.txt")
        Kill "/home/b.txt"
        On Error Resume Next
        Open "/home/b.txt" For Input As #1: Debug.Print Err.Number; Err.Description
        "#,
        r#"
         62 a.txt||
        first line
        text 12.5 TrueDouble
        1/2/2024True
        last one 1  62
        first
        |b.txt
         53 File not found
        "#,
    );
}

#[test]
fn records_in_files() {
    prints(
        r#"
        Private Type Entry
            Id As Integer
            Name As String * 6
            Value As Double
        End Type
        Sub Main()
            Dim e As Entry, r As Entry, i As Long, b() As Byte, l As Long
            Open "/home/r.dat" For Random As #1 Len = Len(e)
            For i = 1 To 3: e.Id = i: e.Name = "n" & i: e.Value = i / 2: Put #1, i, e: Next
            Get #1, 2, r: Debug.Print r.Id; r.Name; "|"; r.Value; LOF(1); Len(e)
            Close #1
            Open "/home/b.dat" For Binary As #1
            Put #1, , 258&: Put #1, , "ab": Debug.Print Loc(1); LOF(1)
            Seek #1, 1: ReDim b(0 To 5): Get #1, , b: Debug.Print b(0); b(1); b(4); b(5)
            Get #1, 1, l: Debug.Print l; Seek(1)
            Close #1
        End Sub
        "#,
        r#"
         2 n2    | 1  48  16
         6  6
         2  1  97  98
         258  5
        "#,
    );
}

#[test]
fn the_file_system_object() {
    prints(
        r#"
        Dim fs As New FileSystemObject, t As TextStream, f
        fs.CreateFolder "/home"
        Set t = fs.CreateTextFile("/home/x.txt"): t.WriteLine "one": t.Write "two": t.Close
        Debug.Print fs.FileExists("/home/x.txt"); fs.FolderExists("/home"); fs.GetExtensionName("/home/x.txt"); fs.GetBaseName("/home/x.txt"); fs.BuildPath("/home", "y")
        Set t = fs.OpenTextFile("/home/x.txt", ForReading): Debug.Print t.ReadLine; t.AtEndOfStream; t.ReadAll; t.AtEndOfStream: t.Close
        For Each f In fs.GetFolder("/home").Files: Debug.Print f.Name; f.Size: Next
        fs.DeleteFile "/home/x.txt": Debug.Print fs.FileExists("/home/x.txt")
        "#,
        r#"
        TrueTruetxtx/home/y
        oneFalsetwoTrue
        x.txt 8
        False
        "#,
    );
}
