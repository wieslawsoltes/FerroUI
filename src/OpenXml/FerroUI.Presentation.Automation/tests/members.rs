//! Every property of every object, read and written back.

use super::stage;
use ferroui_visualbasic_runtime::CallKind;
use std::collections::{BTreeMap, BTreeSet};

/// What walks through the objects: it reads all properties of each class once, writes what it read,
/// and reads again. `NamesOf` and `IsWritten` are made of the library.
const WALK: &str = "
Public Log As String, Seen As String, Known As String
Sub Walk(ByVal O As Object, ByVal Path As String)
    Dim N, K As String, A, B, X
    K = TypeName(O)
    If InStr(Seen, \",\" & K & \",\") > 0 Then Exit Sub
    Seen = Seen & K & \",\"
    For Each N In Split(NamesOf(K), \" \")
        If InStr(Known, \" \" & K & \".\" & N & \" \") = 0 Then
            A = Array(Empty)
            On Error Resume Next
            Err.Clear
            A = Array(CallByName(O, N, VbGet))
            If Err.Number <> 0 Then
                Log = Log & Path & \".\" & N & \": \" & Err.Number & \" \" & Err.Description & vbLf
            ElseIf IsObject(A(0)) Then
                On Error GoTo 0
                If Not A(0) Is Nothing Then Walk A(0), Path & \".\" & N
            ElseIf InStr(Written, \" \" & K & \".\" & N & \" \") > 0 And Not IsNull(A(0)) Then
                ' -2 is the number for what differs between the parts of an object.
                If CStr(A(0)) = \"-2\" Then GoTo Further
                CallByName O, N, VbLet, A(0)
                If Err.Number <> 0 Then
                    Log = Log & Path & \".\" & N & \" = \" & A(0) & \": \" & Err.Number & \" \" & Err.Description & vbLf
                Else
                    B = Array(CallByName(O, N, VbGet))
                    If Err.Number <> 0 Then
                        Log = Log & Path & \".\" & N & \" again: \" & Err.Number & vbLf
                    ElseIf CStr(B(0)) <> CStr(A(0)) Then
                        Log = Log & Path & \".\" & N & \": \" & A(0) & \" became \" & B(0) & vbLf
                    End If
                End If
            End If
Further:
            On Error GoTo 0
        End If
    Next
    If InStr(Lists, \" \" & K & \" \") > 0 Then
        On Error Resume Next
        Err.Clear
        For Each X In O
            If Err.Number <> 0 Then Exit For
            On Error GoTo 0
            If IsObject(X) Then Walk X, Path & \"(1)\"
            Exit For
        Next
        If Err.Number <> 0 Then Log = Log & Path & \" list: \" & Err.Number & \" \" & Err.Description & vbLf
        On Error GoTo 0
    End If
End Sub
";

/// Makes the macros that know all classes of the library.
fn walk() -> String {
    let library = crate::library_without_missing();
    let office = ferroui_visualbasic_host::office_library();
    let mut names: BTreeMap<String, BTreeSet<String>> = BTreeMap::new();
    let (mut written, mut lists) = (String::from(" "), String::from(" "));
    for class in library.classes.iter().chain(office.classes.iter()) {
        let own = names.entry(class.name.to_string()).or_default();
        // `For Each` does not go through the adjustments of a shape.
        if &*class.name != "Adjustments"
            && ["Item", "Count"].iter().all(|name| class.members.iter().any(|own| *own.name == **name))
        {
            lists += &format!("{} ", class.name);
        }
        for member in class.members.iter().filter(|member| !member.is_hidden) {
            let needs = member.signature().parameters.iter().filter(|parameter| !parameter.is_optional).count();
            match member.kind {
                CallKind::Get if needs == 0 => drop(own.insert(member.name.to_string())),
                CallKind::Let if needs == 1 => written += &format!("{}.{} ", class.name, member.name),
                _ => {}
            }
        }
    }
    let mut code = format!("{WALK}\nFunction NamesOf(ByVal K As String) As String\nSelect Case K\n");
    for (class, members) in &names {
        let members = members.iter().cloned().collect::<Vec<_>>();
        let lines = members.chunks(12).map(|part| part.join(" ")).collect::<Vec<_>>().join(" \" & _\n\"");
        code += &format!("Case \"{class}\": NamesOf = \"{lines}\"\n");
    }
    code += "End Select\nEnd Function\n";
    for (name, text) in [("Written", written), ("Lists", lists)] {
        code += &format!("Function {name}() As String\n");
        for part in text.trim().split(' ').collect::<Vec<_>>().chunks(12) {
            code += &format!("{name} = {name} & \" {} \"\n", part.join(" "));
        }
        code += "End Function\n";
    }
    code
}

/// Everything that a presentation can have, so that each class has an object.
const MAKE: &str = "
Sub Main()
    Dim P As Presentation, S As Slide, T As Shape, G As Shape, C As Chart, E As Effect, M As Shape
    Set P = ActivePresentation: Set S = P.Slides(1)
    S.Shapes(1).TextFrame.TextRange.Text = \"Title\"
    Set T = S.Shapes.AddShape(msoShapeRoundedRectangle, 100, 50, 200, 80)
    T.TextFrame.TextRange.Text = \"One two\"
    T.TextFrame.TextRange.ActionSettings(ppMouseClick).Hyperlink.Address = \"https://example.com/\"
    T.TextFrame.Ruler.TabStops.Add ppTabStopLeft, 50
    T.TextFrame2.TextRange.ParagraphFormat.TabStops.Add msoTabStopLeft, 60
    T.Tags.Add \"Kind\", \"Box\"
    S.TimeLine.MainSequence.AddEffect T, msoAnimEffectFly
    S.Comments.Add 10, 10, \"Ann\", \"A\", \"Text\"
    P.SectionProperties.AddBeforeSlide 1, \"First\"
    P.Guides.Add ppVerticalGuide, 100
    P.SlideShowSettings.NamedSlideShows.Add \"Some\", Array(S.SlideID)
    P.SlideShowSettings.SlideShowName = \"Some\"
    Walk T, \"Shape\"
    Walk T.TextFrame.TextRange, \"Text\"
    Walk T.TextFrame2.TextRange, \"Text2\"
    Walk S.Shapes.Range(Array(2)), \"Range\"
    T.Fill.TwoColorGradient msoGradientHorizontal, 1
    Walk T.Fill.GradientStops, \"Stops\"
    Walk S.Shapes.AddTable(2, 2).Table, \"Table\"
    Walk S.Shapes.AddConnector(msoConnectorElbow, 1, 1, 50, 50), \"Connector\"
    Set G = S.Shapes.Range(Array(S.Shapes.AddShape(msoShapeOval, 0, 0, 9, 9).Name, _
        S.Shapes.AddShape(msoShapeOval, 20, 0, 9, 9).Name)).Group
    Walk G.GroupItems, \"Group\"
    Walk S.Shapes(1).PlaceholderFormat, \"Placeholder\"
    Set M = S.Shapes.AddPicture(\"C:\\picture.png\", False, True, 10, 10)
    Walk M.PictureFormat, \"Picture\"
    Set M = S.Shapes.AddMediaObject2(\"C:\\sound.wav\", False, True, 10, 10)
    M.MediaFormat.MediaBookmarks.Add 50, \"Half\"
    Walk M.MediaFormat, \"Media\"
    For Each E In S.TimeLine.MainSequence
        Walk E, \"Effect\"
    Next
    Set E = S.TimeLine.MainSequence.AddEffect(T, msoAnimEffectPathCircle)
    Walk E.Behaviors, \"Path\"
    Set E = S.TimeLine.MainSequence.AddEffect(T, msoAnimEffectGrowShrink)
    Walk E.Behaviors, \"Grow\"
    Set E = S.TimeLine.MainSequence.AddEffect(T, msoAnimEffectSpin)
    Walk E.Behaviors, \"Spin\"
    Set E = S.TimeLine.MainSequence.AddEffect(T, msoAnimEffectChangeFillColor)
    Walk E.EffectParameters, \"Parameters\"
    Walk S.NotesPage, \"Notes\"
    Walk P.Slides.Range, \"Slides\"
    Walk P.SlideMaster, \"Master\"
    Set C = S.Shapes.AddChart2(-1, xlColumnClustered).Chart
    Walk C, \"Chart\"
    Walk C.SeriesCollection(1), \"Series\"
    C.SeriesCollection(1).HasDataLabels = True
    Walk C.SeriesCollection(1).DataLabels, \"Labels\"
    Walk C.SeriesCollection(1).Points(1), \"Point\"
    C.SeriesCollection(1).Trendlines.Add
    Walk C.SeriesCollection(1).Trendlines(1), \"Trend\"
    C.SeriesCollection(1).HasErrorBars = True
    Walk C.SeriesCollection(1).ErrorBars, \"Bars\"
    C.Axes(xlValue).HasTitle = True
    C.Axes(xlValue).DisplayUnit = xlThousands
    Walk C.Axes(xlValue), \"Axis\"
    Walk C.ChartGroups(1), \"Groups\"
    C.HasDataTable = True
    Walk C.DataTable, \"Data\"
    Walk C.Legend.LegendEntries(1), \"Entry\"
    P.SlideShowSettings.ShowType = ppShowTypeSpeaker
    P.SlideShowSettings.RangeType = ppShowAll
    Walk P.SlideShowSettings.Run, \"Show\"
    Walk Application, \"Application\"
End Sub
Function Result(): Result = Log: End Function
Function Classes(): Classes = Seen: End Function
Sub Without(Names As String): Known = Names: End Sub
";

/// What an object says about properties that it does not have.
const REFUSALS: [&str; 15] = [
    "can only be accessed",
    "Nothing appropriate is currently selected",
    "Object doesn't support this action",
    "There is no slide show view",
    "The behavior is of another type",
    "This effect is not for a paragraph",
    "The end is not connected",
    "The link is not on a text",
    "Slides have no header",
    "This chart has no depth",
    "Out of memory",
    "Unable to get the",
    "Unable to set the",
    // A group of columns has none of the values of pies and bubbles.
    "Groups.",
    // No preset of the theme, which cannot be chosen.
    "BackgroundStyle = 0: 5",
];

#[test]
fn every_property_is_read_and_written_back() {
    let stage = stage(&format!("{}{MAKE}", walk()));
    stage.run("Main");
    let log = stage.run("Result").to_str().unwrap().to_string();
    let wrong: Vec<&str> = log.lines().filter(|line| !REFUSALS.iter().any(|text| line.contains(text))).collect();
    assert!(wrong.is_empty(), "{wrong:#?}");
}

#[test]
#[ignore = "prints the members"]
fn members_are_listed() {
    for class in crate::library_without_missing().classes {
        let mut names: BTreeSet<String> = BTreeSet::new();
        for member in &class.members {
            let kind = if matches!(member.kind, CallKind::Method) { "M" } else { "P" };
            names.insert(format!("{kind}:{}", member.name));
        }
        println!("CLASS {} {}", class.name, names.into_iter().collect::<Vec<_>>().join(" "));
    }
}
