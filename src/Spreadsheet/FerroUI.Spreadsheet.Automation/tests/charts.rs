//! Charts: made by macros as people write them, and as older and newer versions record them.

use super::{stage_with, text, Stage};

/// Runs statements with a small table in `A1:D4`.
fn with_table(statements: &str) -> String {
    text(&format!(
        "Range(\"A1:D1\") = Array(\"\", \"East\", \"West\", \"North\")
         Range(\"A2:D2\") = Array(\"Jan\", 10, 20, 30)
         Range(\"A3:D3\") = Array(\"Feb\", 15, 25, 35)
         Range(\"A4:D4\") = Array(\"Mar\", 20, 10, 5)
         {statements}"
    ))
}

#[test]
fn charts_take_their_data_from_cells() {
    let found = with_table(
        "Dim co As ChartObject, ch As Chart, s As Series
         Set co = ActiveSheet.ChartObjects.Add(Left:=100, Top:=20, Width:=300, Height:=200)
         co.Name = \"Sales\"
         Set ch = co.Chart
         ch.ChartType = xlLineMarkers
         Set s = ch.SeriesCollection.NewSeries
         s.Name = \"=Sheet1!$B$1\"
         s.Values = Range(\"B2:B4\")
         s.XValues = Range(\"A2:A4\")
         With ch.SeriesCollection.NewSeries
             .Name = \"Plan\"
             .Values = Array(1, 2, 3)
         End With
         Main = s.Formula & \"|\" & ch.SeriesCollection(2).Formula & \"|\" & ch.SeriesCollection(\"Plan\").Name & \"|\" & co.Index & \"|\" & ActiveSheet.ChartObjects(\"Sales\").Width & \"|\" & UBound(s.Values) & \"|\" & s.XValues(2)",
    );
    assert_eq!(found, "=SERIES(Sheet1!$B$1,Sheet1!$A$2:$A$4,Sheet1!$B$2:$B$4,1)|=SERIES(\"Plan\",,{1,2,3},2)|Plan|1|300|3|Feb");
    let found = with_table(
        "Dim s As Series
         With ActiveSheet.ChartObjects.Add(0, 0, 200, 200).Chart
             .SeriesCollection.Add Source:=Range(\"B1:B4\")
             .SeriesCollection.NewSeries.Formula = \"=SERIES(Sheet1!$C$1,Sheet1!$A$2:$A$4,Sheet1!$C$2:$C$4,2)\"
             For Each s In .SeriesCollection
                 Main = Main & s.Name & \":\" & s.Formula & \"|\"
             Next
             .SeriesCollection(1).Delete
             Main = Main & .SeriesCollection.Count
         End With",
    );
    assert_eq!(
        found,
        "East:=SERIES(Sheet1!$B$1,,Sheet1!$B$2:$B$4,1)|West:=SERIES(Sheet1!$C$1,Sheet1!$A$2:$A$4,Sheet1!$C$2:$C$4,2)|1"
    );
    let found = with_table(
        "Dim ch
         Range(\"A1:A4,C1:C4\").Select
         Set ch = ActiveSheet.Shapes.AddChart2(251, xlPie).Chart
         Main = ch.SeriesCollection.Count & ch.SeriesCollection(1).Name & ch.SeriesCollection(1).Formula
         ch.SeriesCollection(1).Explosion = 10
         ch.SeriesCollection(1).ApplyDataLabels xlDataLabelsShowPercent
         Range(\"C2\") = 99
         Main = Main & ch.SeriesCollection(1).Values(1) & TypeName(ch.Parent) & ch.Parent.Parent.Name",
    );
    assert_eq!(found, "1West=SERIES(Sheet1!$C$1,Sheet1!$A$2:$A$4,Sheet1!$C$2:$C$4,1)99ChartObjectSheet1");
}

#[test]
fn charts_are_formatted() {
    let found = with_table(
        "Dim ch As Chart
         Set ch = ActiveSheet.Shapes.AddChart(xlColumnClustered, 10, 10, 300, 200).Chart
         ch.SetSourceData Range(\"A1:D4\"), xlRows
         ch.HasTitle = True
         ch.ChartTitle.Text = \"Sales\"
         ch.ChartTitle.Font.Size = 20
         ch.ChartTitle.Characters(1, 2).Font.Bold = True
         With ch.Axes(xlValue)
             .MinimumScale = 0
             .MaximumScale = 50
             .MajorUnit = 10
             .HasTitle = True
             .AxisTitle.Text = \"Units\"
             .TickLabels.NumberFormat = \"0.0\"
             .MajorGridlines.Format.Line.ForeColor.RGB = RGB(200, 0, 0)
         End With
         ch.Axes(xlCategory).TickLabels.Font.Color = vbBlue
         Main = ch.SeriesCollection.Count & \"|\" & ch.ChartTitle.Font.Size & \"|\" & ch.ChartTitle.Caption & \"|\" & ch.Axes(xlValue).MaximumScale & \"|\" & ch.Axes(xlValue).AxisTitle.Text & \"|\" & ch.Axes(xlCategory).TickLabels.Font.Color & \"|\" & ch.PlotBy",
    );
    assert_eq!(found, "3|20|Sales|50|Units|16711680|1");
    let found = with_table(
        "Dim ch As Chart
         Set ch = ActiveSheet.Shapes.AddChart2(227, xlLine).Chart
         With ch.SeriesCollection(1)
             .Format.Line.Weight = 3
             .Format.Line.ForeColor.RGB = RGB(255, 0, 0)
             .MarkerStyle = xlMarkerStyleCircle
             .MarkerSize = 9
             .HasDataLabels = True
             .DataLabels.Position = xlLabelPositionAbove
             .DataLabels.ShowSeriesName = True
             .Trendlines.Add Type:=xlLinear, DisplayEquation:=True
             .ErrorBar xlY, xlErrorBarIncludeBoth, xlErrorBarTypePercent, 10
         End With
         With ch.SeriesCollection(2)
             .AxisGroup = xlSecondary
             .ChartType = xlColumnClustered
             .Interior.Color = vbYellow
             .Border.LineStyle = xlDash
             .Border.Weight = xlMedium
             .Border.Color = vbRed
         End With
         Main = ch.ChartType & \"|\" & ch.SeriesCollection(1).Trendlines.Count & \"|\" & ch.SeriesCollection(1).Trendlines(1).DisplayEquation & \"|\" & ch.SeriesCollection(\"West\").AxisGroup & \"|\" & ch.SeriesCollection(\"West\").Interior.Color & \"|\" & ch.SeriesCollection(\"West\").Border.LineStyle & \"|\" & ch.SeriesCollection(\"West\").Border.Weight & \"|\" & ch.ChartGroups.Count & \"|\" & ch.HasAxis(xlValue, xlSecondary) & \"|\" & ch.SeriesCollection(1).Format.Line.Weight",
    );
    assert_eq!(found, "-4152|1|True|1|65535|-4115|-4138|2|True|3");
    let found = with_table(
        "Dim ch
         Set ch = ActiveSheet.Shapes.AddChart2(-1, xlColumnClustered).Chart
         ch.SetElement msoElementChartTitleNone
         ch.SetElement msoElementLegendRight
         ch.SetElement msoElementDataLabelOutSideEnd
         ch.ApplyLayout 3
         ch.ChartStyle = 42
         ch.SeriesCollection(1).Points(2).Format.Fill.ForeColor.ObjectThemeColor = msoThemeColorAccent3
         ch.ChartGroups(1).GapWidth = 50
         ch.ChartGroups(1).Overlap = 20
         Main = ch.HasTitle & ch.HasLegend & ch.Legend.Position & ch.ChartStyle & \"|\" & ch.ChartGroups(1).GapWidth & \"|\" & ch.SeriesCollection(1).Points(2).Format.Fill.ForeColor.RGB & \"|\" & ch.SeriesCollection(1).HasDataLabels",
    );
    assert_eq!(found, "TrueTrue-410742|50|10855845|False");
    let found = with_table(
        "Dim c, i
         Set c = ActiveSheet.Shapes.AddChart2(, xlLine, 0, 0, 400, 300, True).Chart
         c.SeriesCollection(1).Format.Line.DashStyle = msoLineDash
         c.SeriesCollection(1).Smooth = True
         c.Axes(xlCategory, xlPrimary).HasTitle = True
         c.Axes(xlCategory, xlPrimary).AxisTitle.Characters.Text = \"Month\"
         c.Axes(xlValue).ScaleType = xlScaleLogarithmic
         c.Axes(xlValue).Crosses = xlMaximum
         c.Axes(xlCategory).TickLabelPosition = xlLow
         c.Axes(xlCategory).TickLabels.Orientation = 45
         c.Axes(xlCategory).ReversePlotOrder = True
         c.HasDataTable = True
         c.DataTable.ShowLegendKey = False
         c.DisplayBlanksAs = xlInterpolated
         c.PlotVisibleOnly = False
         Main = c.Axes(xlValue).ScaleType & \"|\" & c.Axes(xlValue).Crosses & \"|\" & c.Axes(xlCategory).AxisTitle.Text & \"|\" & c.Axes(xlCategory).TickLabels.Orientation & \"|\" & c.Axes.Count & \"|\" & c.ChartArea.Width & \"|\" & c.PlotArea.InsideWidth & \"|\" & c.DisplayBlanksAs & c.SeriesCollection(1).Format.Line.DashStyle
         For i = 1 To c.SeriesCollection.Count
             c.SeriesCollection(i).Border.Color = RGB(i * 50, 0, 0)
             c.SeriesCollection(i).MarkerBackgroundColor = vbGreen
             Main = Main & \"|\" & c.SeriesCollection(i).Border.Color & c.SeriesCollection(i).Type & c.SeriesCollection(i).PlotOrder
         Next",
    );
    assert_eq!(found, "-4133|2|Month|45|2|400|360|34|5041|10042|15043");
    let found = with_table(
        "Dim c, s, l
         Set c = ActiveSheet.ChartObjects.Add(10, 10, 300, 300).Chart
         c.ChartType = xlBarStacked
         c.SetSourceData Range(\"A1:C4\"), xlColumns
         For Each s In c.SeriesCollection
             s.ApplyDataLabels
             For Each l In s.DataLabels
                 Main = Main & l.Text & \",\"
             Next
             s.DataLabels.NumberFormat = \"0.00\"
             s.DataLabels(1).Text = \"first\"
             s.Points(2).DataLabel.Font.Bold = True
             s.Points(3).HasDataLabel = False
             Main = Main & s.Points(1).DataLabel.Text & s.Points(3).HasDataLabel & \";\"
         Next
         c.ChartGroups(1).HasSeriesLines = True
         c.Legend.Left = 10
         c.PlotArea.Top = 40",
    );
    assert_eq!(found, "10,15,20,firstFalse;20,25,10,firstFalse;");
}

#[test]
fn recorded_macros_make_charts() {
    let found = with_table(
        "Range(\"A1\").Select
         ActiveSheet.Shapes.AddChart2(201, xlColumnClustered).Select
         ActiveChart.SetSourceData Source:=Range(\"Sheet1!$A$1:$C$4\")
         Main = TypeName(Selection) & \"|\" & ActiveChart.Name & \"|\" & ActiveChart.SeriesCollection.Count & \"|\" & ActiveChart.SeriesCollection(2).Formula & \"|\" & ActiveChart.ChartType & \"|\" & ActiveChart.Parent.Name",
    );
    assert_eq!(found, "ChartObject|Sheet1 Chart 1|2|=SERIES(Sheet1!$C$1,Sheet1!$A$2:$A$4,Sheet1!$C$2:$C$4,2)|51|Chart 1");
    let found = with_table(
        "Range(\"A1:C4\").Select
         ActiveSheet.Shapes.AddChart2(201, xlColumnClustered).Select
         ActiveChart.SetSourceData Source:=Range(\"Sheet1!$A$1:$C$4\")
         ActiveChart.ChartTitle.Select
         ActiveChart.ChartTitle.Text = \"Recorded Title\"
         Selection.Format.TextFrame2.TextRange.Characters.Text = \"Recorded Title\"
         With Selection.Format.TextFrame2.TextRange.Characters(1, 8).ParagraphFormat
             .TextDirection = msoTextDirectionLeftToRight
             .Alignment = msoAlignCenter
         End With
         With Selection.Format.TextFrame2.TextRange.Characters(1, 8).Font
             .BaselineOffset = 0
             .Bold = msoFalse
             .NameComplexScript = \"+mn-cs\"
             .NameFarEast = \"+mn-ea\"
             .Fill.Visible = msoTrue
             .Fill.ForeColor.RGB = RGB(89, 89, 89)
             .Fill.Transparency = 0
             .Fill.Solid
             .Size = 14
             .Italic = msoFalse
             .Kerning = 12
             .Name = \"+mn-lt\"
             .UnderlineStyle = msoNoUnderline
             .Spacing = 0
             .Strike = msoNoStrike
         End With
         ActiveChart.ChartArea.Select
         ActiveChart.FullSeriesCollection(1).Select
         With Selection.Format.Fill
             .Visible = msoTrue
             .ForeColor.ObjectThemeColor = msoThemeColorAccent2
             .ForeColor.TintAndShade = 0
             .ForeColor.Brightness = 0
             .Transparency = 0
             .Solid
         End With
         Main = TypeName(Selection) & Selection.Name
         ActiveChart.FullSeriesCollection(1).Points(3).Select
         Main = Main & TypeName(Selection) & Selection.Name
         ActiveChart.PlotArea.Select
         ActiveChart.Axes(xlValue).Select
         ActiveChart.Axes(xlValue).MaximumScale = 60
         Selection.TickLabels.NumberFormat = \"#,##0\"
         ActiveChart.Axes(xlValue).MajorGridlines.Select
         Selection.Format.Line.Visible = msoFalse
         ActiveChart.SetElement (msoElementLegendRight)
         ActiveChart.Legend.Select
         Selection.Position = xlTop
         ActiveSheet.Shapes(\"Chart 1\").ScaleWidth 1.5, msoFalse, msoScaleFromTopLeft
         ActiveSheet.Shapes(\"Chart 1\").IncrementLeft 20
         Application.CommandBars(\"Format Object\").Visible = False
         ActiveChart.ClearToMatchStyle
         ActiveChart.ChartStyle = 207
         Main = Main & \"|\" & ActiveChart.ChartTitle.Text & \"|\" & ActiveSheet.Shapes(\"Chart 1\").Width & TypeName(Selection) & ActiveChart.Axes(xlValue).HasMajorGridlines",
    );
    assert_eq!(found, "SeriesEastPointS1P3|Recorded Title|540LegendTrue");
    let found = with_table(
        "ActiveSheet.ChartObjects.Add(0, 0, 200, 200).Chart.ChartWizard Range(\"A1:C4\"), xl3DColumn, , xlRows, , , True, \"Title\", \"Months\", \"Units\"
         With ActiveSheet.ChartObjects(1).Chart
            Main = .ChartType & \"|\" & .ChartTitle.Text & \"|\" & .Axes(1).AxisTitle.Caption & \"|\" & .Elevation & \"|\" & .Rotation & \"|\" & .SeriesCollection(1).Values(1)
            .ChartArea.Interior.ColorIndex = 6
            .PlotArea.Interior.ColorIndex = xlNone
            .ChartArea.Border.LineStyle = xlNone
            .ChartArea.Font.Size = 8
            .Legend.Position = xlBottom
            .Legend.LegendEntries(2).Delete
            Main = Main & \"|\" & .ChartArea.Interior.Color & \"|\" & .Legend.LegendEntries.Count & \"|\" & .PlotArea.Interior.ColorIndex & \"|\" & .Legend.Font.Size
         End With",
    );
    assert_eq!(found, "-4100|Title|Months|15|20|10|65535|2|-4142|8");
}

#[test]
fn charts_move_between_sheets() {
    let found = with_table(
        "Range(\"A1:B4\").Select
         Charts.Add
         ActiveChart.ChartType = xlPie
         ActiveChart.SetSourceData Source:=Sheets(\"Sheet1\").Range(\"A1:B4\"), PlotBy:=xlColumns
         ActiveChart.Location Where:=xlLocationAsObject, Name:=\"Sheet1\"
         Main = ActiveChart.Name & \"|\" & Charts.Count & \"|\" & Sheets.Count & \"|\" & ActiveChart.ChartType
         ActiveChart.Location Where:=xlLocationAsNewSheet, Name:=\"Pie\"
         Main = Main & \"|\" & ActiveChart.Name & \"|\" & ActiveSheet.Name & \"|\" & TypeName(ActiveSheet) & \"|\" & TypeName(Selection) & Charts(\"Pie\").SeriesCollection(1).Points.Count",
    );
    assert_eq!(found, "Sheet1 Chart 1|0|1|5|Pie|Pie|Chart|ChartArea3");
    let found = with_table(
        "Dim c, t
         Charts.Add After:=Worksheets(Worksheets.Count)
         Set c = Charts.Add(Before:=Worksheets(1))
         For Each t In Sheets
             Main = Main & t.Name & \",\"
         Next
         Main = Main & ActiveSheet.Name
         Application.DisplayAlerts = False
         c.Delete
         Main = Main & Sheets.Count",
    );
    assert_eq!(found, "Chart2,Sheet1,Chart1,Chart22");
}

#[test]
fn charts_are_objects_on_a_worksheet() {
    let found = with_table(
        "Dim co
         Range(\"A1:B4\").Select
         ActiveSheet.Shapes.AddChart.Select
         ActiveChart.ChartType = xlXYScatterLines
         ActiveChart.ChartArea.Select
         ActiveChart.ChartArea.Copy
         Range(\"F10\").Select
         ActiveSheet.Paste
         For Each co In ActiveSheet.ChartObjects
             Main = Main & co.Name & \"@\" & co.TopLeftCell.Address & \":\" & co.Chart.ChartType & \"|\"
         Next
         ActiveSheet.ChartObjects(1).Activate
         Main = Main & ActiveChart.Parent.Name
         ActiveSheet.ChartObjects.Delete
         Main = Main & ActiveSheet.ChartObjects.Count",
    );
    assert_eq!(found, "Chart 1@$C$4:74|Chart 2@$F$10:74|Chart 10");
    let found = with_table(
        "Dim c
         Set c = ActiveSheet.ChartObjects.Add(10, 10, 300, 300)
         c.Chart.SetSourceData Range(\"A1:C4\"), xlColumns
         c.Left = Range(\"H2\").Left: c.Top = Range(\"H2\").Top
         c.Width = 100
         c.Placement = xlFreeFloating
         c.RoundedCorners = True
         c.Shadow = True
         c.Border.ColorIndex = 3
         c.Interior.Color = vbCyan
         c.BringToFront
         c.ShapeRange.LockAspectRatio = msoTrue
         Main = c.TopLeftCell.Address & c.Width & c.RoundedCorners & c.Shadow & c.Border.ColorIndex & \"|\" & c.Interior.Color & c.Placement & c.Visible & c.ZOrder
         c.Duplicate
         Main = Main & ActiveSheet.ChartObjects.Count & ActiveSheet.ChartObjects(2).Name & ActiveSheet.Shapes(2).Type & ActiveSheet.Shapes(2).HasChart & ActiveSheet.Shapes(2).Chart.Name",
    );
    assert_eq!(found, "$H$2100TrueTrue3|167769603True12Chart 23-1Sheet1 Chart 2");
}

/// A chart that is activated, one that another object listens to, and one that follows its cells.
#[test]
fn charts_are_activated() {
    let listener = "Public WithEvents Shown As Chart
        Private Sub Shown_Activate()
            Worksheets(1).Range(\"E1\") = Worksheets(1).Range(\"E1\") & \"on\"
        End Sub
        Private Sub Shown_Deactivate()
            Worksheets(1).Range(\"E1\") = Worksheets(1).Range(\"E1\") & \"off\"
        End Sub";
    let stage: Stage = stage_with(
        "Sub Main()
            Range(\"A1:B1\") = Array(1, 2)
            Dim one, two
            Set one = ActiveSheet.ChartObjects.Add(0, 0, 100, 100)
            one.Chart.SetSourceData Range(\"A1:B1\")
            Set two = ActiveSheet.ChartObjects.Add(0, 200, 100, 100)
            Set ThisWorkbook.Shown = one.Chart
            one.Activate
            Range(\"D1\") = TypeName(ActiveChart) & TypeName(Selection) & (ActiveChart Is one.Chart)
            two.Activate
            Range(\"D2\") = (ActiveChart Is one.Chart)
            Range(\"A1\").Select
            Range(\"D3\") = (ActiveChart Is Nothing)
            Range(\"A1\") = 7
            Range(\"D4\") = one.Chart.SeriesCollection(1).Values(1)
        End Sub",
        listener,
        "",
    );
    stage.run("Main");
    assert_eq!(stage.texts("D1 D2 D3 D4 E1"), ["ChartChartAreaTrue", "FALSE", "TRUE", "7", "onoff"]);
}
