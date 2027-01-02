//! Shapes, pictures, controls and the older names for them.

use super::{stage, text};

#[test]
fn shapes_have_a_look_and_text() {
    let found = text(
        "Dim s, t, r, g
         Set s = ActiveSheet.Shapes.AddShape(msoShapeRectangle, 10, 20, 100, 50)
         s.Name = \"Box\"
         s.Fill.ForeColor.RGB = RGB(255, 0, 0)
         s.Line.Weight = 2.5
         s.TextFrame2.TextRange.Text = \"Hello World\"
         s.TextFrame2.TextRange.Font.Bold = msoTrue
         s.TextFrame.Characters(1, 5).Font.Size = 20
         s.Rotation = 30
         Main = s.Name & \"|\" & s.Type & \"|\" & s.AutoShapeType & \"|\" & s.Left & \"|\" & s.Top & \"|\" & s.Width & \"|\" & s.Height & \"|\" & Hex(s.Fill.ForeColor.RGB) & \"|\" & s.Line.Weight & \"|\" & s.TextFrame2.TextRange.Characters(1, 5).Font.Size & \"|\" & s.TextFrame2.TextRange.Font.Size & \"|\" & s.TextFrame.Characters.Text & \"|\" & s.Rotation & \"|\" & s.TopLeftCell.Address & s.BottomRightCell.Address & s.ShapeStyle",
    );
    assert_eq!(found, "Box|1|1|10|20|100|50|FF|2.5|20|-2|Hello World|30|$A$2$C$59");
}

#[test]
fn groups_change_their_members() {
    let found = text(
        "Dim a, b, c, g, m
         Set a = ActiveSheet.Shapes.AddShape(msoShapeOval, 10, 10, 50, 50)
         Set b = ActiveSheet.Shapes.AddTextbox(msoTextOrientationHorizontal, 100, 40, 80, 20)
         Set c = ActiveSheet.Shapes.AddLine(10, 200, 150, 100)
         Set g = ActiveSheet.Shapes.Range(Array(a.Name, b.Name, c.Name)).Group
         g.Width = g.Width * 2
         g.GroupItems(1).Left = 30
         g.GroupItems(2).TextFrame2.TextRange.Text = \"in\"
         g.GroupItems(1).Fill.ForeColor.ObjectThemeColor = msoThemeColorAccent2
         For Each m In g.GroupItems
           Main = Main & m.Name & \":\" & m.Left & \",\" & m.Top & \",\" & m.Width & \",\" & m.Height & \",\" & m.Type & \";\"
         Next
         Main = Main & g.Name & g.Type & \"/\" & g.GroupItems.Count & \"/\" & g.GroupItems(2).TextFrame.Characters.Text & Hex(g.GroupItems(1).Fill.ForeColor.RGB)
         Main = Main & \"|\" & g.Ungroup.Count & ActiveSheet.Shapes.Count",
    );
    assert_eq!(
        found,
        "Oval 1:30,10,100,50,1;TextBox 1:190,40,160,20,17;Straight Connector 1:10,100,280,100,9;Group 46/3/in317DED|33"
    );
}

#[test]
fn buttons_are_made_and_selected() {
    let found = text(
        "Dim b
         Set b = ActiveSheet.Buttons.Add(10, 10, 80, 24)
         b.OnAction = \"Hello\"
         b.Characters.Text = \"Press me\"
         b.Font.Bold = True
         b.Select
         Main = TypeName(Selection) & Selection.Caption & Selection.OnAction & ActiveSheet.Buttons.Count & ActiveSheet.Shapes(1).FormControlType & ActiveSheet.Shapes(1).Type",
    );
    assert_eq!(found, "ButtonPress meBook1.xlsm!Hello108");
}

#[test]
fn controls_are_linked_to_cells() {
    let found = text(
        "Dim c, d
         Set c = ActiveSheet.Shapes.AddFormControl(xlCheckBox, 10, 10, 80, 20)
         c.ControlFormat.LinkedCell = \"C3\"
         c.ControlFormat.Value = xlOn
         Main = c.ControlFormat.Value & Range(\"C3\").Value & c.ControlFormat.LinkedCell
         Set d = ActiveSheet.Shapes.AddFormControl(xlDropDown, 10, 40, 80, 20)
         d.ControlFormat.AddItem \"one\"
         d.ControlFormat.AddItem \"three\"
         d.ControlFormat.AddItem \"two\", 2
         d.ControlFormat.LinkedCell = \"$C$4\"
         d.ControlFormat.ListIndex = 3
         Main = Main & \"|\" & d.ControlFormat.ListCount & d.ControlFormat.List(2) & Range(\"C4\").Value & d.ControlFormat.Value",
    );
    assert_eq!(found, "1True$C$3|3two33");
}

#[test]
fn connectors_follow_what_they_connect() {
    let found = text(
        "Dim a, b, c
         Set a = ActiveSheet.Shapes.AddShape(msoShapeRectangle, 10, 10, 50, 50)
         Set b = ActiveSheet.Shapes.AddShape(msoShapeRoundedRectangle, 210, 110, 50, 50)
         Set c = ActiveSheet.Shapes.AddConnector(msoConnectorElbow, 0, 0, 10, 10)
         c.ConnectorFormat.BeginConnect a, 4
         c.ConnectorFormat.EndConnect b, 2
         c.Line.EndArrowheadStyle = msoArrowheadTriangle
         Main = c.Left & \",\" & c.Top & \",\" & c.Width & \",\" & c.Height & c.ConnectorFormat.BeginConnectedShape.Name & c.ConnectorFormat.EndConnectionSite & b.ConnectionSiteCount & \"|\" & b.Adjustments.Count & \":\" & b.Adjustments(1)
         b.Adjustments(1) = 0.5
         Main = Main & \":\" & b.Adjustments.Item(1)",
    );
    assert_eq!(found, "60,35,150,100Rectangle 124|1:0.16667:0.5");
}

#[test]
fn freeforms_are_built_and_copied() {
    let found = text(
        "Dim f, s
         Set f = ActiveSheet.Shapes.BuildFreeform(msoEditingAuto, 10, 10)
         f.AddNodes msoSegmentLine, msoEditingAuto, 110, 10
         f.AddNodes msoSegmentCurve, msoEditingAuto, 110, 110
         f.AddNodes msoSegmentLine, msoEditingAuto, 10, 10
         Set s = f.ConvertToShape
         s.Copy
         Range(\"F10\").Select
         ActiveSheet.Paste
         Main = s.Name & s.Type & \",\" & s.Width & \",\" & s.Height & \",\" & s.AutoShapeType & \"|\" & TypeName(Selection) & Selection.Name & Selection.TopLeftCell.Address",
    );
    assert_eq!(found, "Freeform 15,112.5,100,138|DrawingFreeform 2$F$10");
}

#[test]
fn notes_have_shapes() {
    let found = text(
        "Dim n
         Range(\"B2\").AddComment \"Note\"
         Set n = Range(\"B2\").Comment.Shape
         n.TextFrame.AutoSize = True
         n.Width = 200
         n.Fill.ForeColor.RGB = vbYellow
         Main = n.Width & n.TextFrame.Characters.Text & n.Visible",
    );
    assert_eq!(found, "200Note0");
}

#[test]
fn shapes_are_arranged() {
    let found = text(
        "Dim s, i
         For i = 1 To 4: ActiveSheet.Shapes.AddShape i, i * 30, i * i * 10, 20, 20: Next
         ActiveSheet.Shapes.SelectAll
         Selection.ShapeRange.Align msoAlignTops, msoFalse
         Selection.ShapeRange.Distribute msoDistributeHorizontally, msoFalse
         For Each s In ActiveSheet.Shapes: Main = Main & s.Name & s.Left & \"/\" & s.Top & \";\": Next
         ActiveSheet.Shapes(1).ZOrder msoBringToFront
         Main = Main & ActiveSheet.Shapes(4).Name & TypeName(Selection) & Selection.Count
         ActiveSheet.Shapes(4).ShapeStyle = msoShapeStylePreset12
         Main = Main & ActiveSheet.Shapes(4).ShapeStyle & Hex(ActiveSheet.Shapes(4).Fill.ForeColor.RGB)",
    );
    assert_eq!(found, "Rectangle 130/10;Parallelogram 160/10;Trapezoid 190/10;Diamond 1120/10;Rectangle 1DrawingObjects412C0FF");
}

#[test]
fn shapes_that_are_not_there_are_mistakes() {
    let stage = stage("Sub Main()\nActiveSheet.Shapes(\"Nope\").Delete\nEnd Sub");
    assert_eq!(stage.error("Main"), (1004, "The item with the specified name wasn't found.".into()));
}
