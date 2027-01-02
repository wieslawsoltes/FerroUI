//! Members that Excel has: those of this crate and those that only say that they are not there.

use super::{result, stage, text};
use crate::{DialogRequest, MISSING};
use ferroui_visualbasic_runtime::{Library, Value};
use std::rc::Rc;

/// The table that the macros of these tests work with.
const TABLE: &str = "Range(\"A1:D1\") = Array(\"\", \"East\", \"West\", \"North\")\n\
                     Range(\"A2:D2\") = Array(\"Jan\", 10, 20, 30)\n\
                     Range(\"A3:D3\") = Array(\"Feb\", 15, 25, 35)\n\
                     Range(\"A4:D4\") = Array(\"Mar\", 20, 10, 5)\n";

fn with_table(statements: &str) -> String {
    text(&format!("{TABLE}{statements}"))
}

#[test]
fn members_that_are_not_there_have_their_own_error() {
    let mut library = crate::library_without_missing();
    assert_eq!(library.complete(MISSING), Vec::<String>::new(), "the list has members that are there");
    let stage =
        stage("Sub Main()\nActiveWorkbook.SendMail \"somebody\"\nEnd Sub\nSub Other()\nApplication.DDETerminate 1\nEnd Sub");
    let message = "'Workbook.SendMail' is not available in this application";
    assert_eq!(stage.error("Main"), (445, message.to_owned()));
    assert_eq!(stage.error("Other").0, 445);
    let mut empty = Library::new("Excel", "");
    assert!(empty.complete("Shape M:Turn([Angle]) P:Size E:Turned(ByVal_Angle_As_Long)").is_empty());
    let shape = &empty.classes[0];
    assert!(shape.members.iter().all(|member| member.is_hidden));
    assert_eq!(shape.events[0].text(), "Turned(ByVal Angle As Long)");
}

#[test]
fn sparklines() {
    let shown = with_table(
        "With Range(\"F1:F3\").SparklineGroups.Add(Type:=xlSparkColumn, SourceData:=\"B2:D4\")\n\
         .SeriesColor.Color = RGB(255, 0, 0)\n\
         .Points.Highpoint.Visible = True\n\
         .Points.Highpoint.Color.Color = vbGreen\n\
         .Axes.Vertical.MinScaleType = xlSparkScaleCustom\n\
         .Axes.Vertical.CustomMinScaleValue = -5\n\
         Main = .Count & \"|\" & .Type & \"|\" & .SourceData & \"|\" & .Location.Address & \"|\" & .SeriesColor.Color\n\
         Main = Main & \"|\" & .Points.Highpoint.Color.Color & \"|\" & .Axes.Vertical.CustomMinScaleValue\n\
         .Modify Range(\"G1:G2\"), \"B2:D3\"\n\
         Main = Main & \"|\" & .Location.Address & \"|\" & .Item(2).SourceData\n\
         End With\n\
         Range(\"G1\").SparklineGroups.Ungroup\n\
         Main = Main & \"|\" & Range(\"G1:G2\").SparklineGroups.Count\n\
         Range(\"G1:G2\").SparklineGroups.Group Range(\"G1\")\n\
         Main = Main & \"|\" & Range(\"G1:G2\").SparklineGroups.Count\n\
         Range(\"G1:G2\").SparklineGroups.Clear\n\
         Main = Main & \"|\" & Range(\"G1:G2\").SparklineGroups.Count\n",
    );
    assert_eq!(shown, "3|2|B2:D4|$F$1:$F$3|255|65280|-5|$G$1:$G$2|B3:D3|2|1|0");
}

#[test]
fn scenarios() {
    let shown = with_table(
        "Dim s\n\
         Set s = ActiveSheet.Scenarios.Add(\"Best\", Range(\"B2:B3\"), Array(100, 200), \"the best\")\n\
         ActiveSheet.Scenarios.Add \"Worst\", Range(\"B2:B3\"), Array(1, 2)\n\
         s.Show\n\
         Main = Range(\"B2\").Value & \"|\" & Range(\"B3\").Value & \"|\" & s.ChangingCells.Address & \"|\" & s.Values(2)\n\
         ActiveSheet.Scenarios(\"Worst\").Show\n\
         Main = Main & \"|\" & Range(\"B2\").Value\n\
         ActiveSheet.Scenarios.CreateSummary ResultCells:=Range(\"B4\")\n\
         Main = Main & \"|\" & ActiveSheet.Name\n\
         Worksheets(\"Sheet1\").Scenarios(\"Best\").Delete\n\
         Main = Main & \"|\" & Worksheets(\"Sheet1\").Scenarios.Count\n",
    );
    assert_eq!(shown, "100|200|$B$2:$B$3|200|1|Scenario Summary|1");
}

#[test]
fn errors_of_cells() {
    let shown = with_table(
        "Range(\"K1\").NumberFormat = \"@\"\n\
         Range(\"K1\").Value = \"12\"\n\
         Range(\"K2\").Formula = \"=1/0\"\n\
         Main = Range(\"K1\").Errors(xlNumberAsText).Value & \"|\" & Range(\"K2\").Errors(xlEvaluateToError).Value\n\
         Range(\"K1\").Errors(xlNumberAsText).Ignore = True\n\
         Main = Main & \"|\" & Range(\"K1\").Errors(xlNumberAsText).Value\n",
    );
    assert_eq!(shown, "True|True|False");
}

#[test]
fn formats_are_sought_and_replaced() {
    let shown = with_table(
        "Range(\"B3,C4\").Font.Bold = True\n\
         Application.FindFormat.Font.Bold = True\n\
         Application.ReplaceFormat.Interior.Color = vbYellow\n\
         Application.ReplaceFormat.Font.Bold = False\n\
         Main = Range(\"B2:D4\").Find(\"\", SearchFormat:=True).Address\n\
         Range(\"B2:D4\").Replace \"\", \"\", SearchFormat:=True, ReplaceFormat:=True\n\
         Main = Main & \"|\" & Range(\"C4\").Interior.Color & \"|\" & Range(\"B3\").Font.Bold & \"|\" & Range(\"B3\").Value\n\
         Main = Main & \"|\" & (Range(\"B2:D4\").Find(\"\", SearchFormat:=True) Is Nothing)\n",
    );
    assert_eq!(shown, "$B$3|65535|False|15|True");
}

#[test]
fn custom_lists_sort_cells() {
    let shown = text(
        "Application.AddCustomList Array(\"low\", \"mid\", \"high\")\n\
         Main = Application.CustomListCount & \"|\" & Application.GetCustomListNum(Array(\"low\", \"mid\", \"high\"))\n\
         Range(\"M1:M4\").Value = Application.Transpose(Array(\"high\", \"low\", \"mid\", \"low\"))\n\
         Range(\"M1:M4\").Sort Key1:=Range(\"M1\"), OrderCustom:=Application.CustomListCount + 1, Header:=xlNo\n\
         Main = Main & \"|\" & Join(Application.Transpose(Range(\"M1:M4\").Value), \",\")\n\
         Application.DeleteCustomList 5\n\
         Main = Main & \"|\" & Application.CustomListCount\n",
    );
    assert_eq!(shown, "5|5|low,low,mid,high|4");
}

#[test]
fn texts_outlines_and_names_of_ranges() {
    let shown = with_table(
        "Range(\"B6\").Formula = \"=SUM(B2:B5)\"\n\
         Range(\"A1:D6\").AutoOutline\n\
         Main = Rows(3).OutlineLevel & \"|\" & Rows(6).OutlineLevel\n\
         ActiveWorkbook.Names.Add \"Amounts\", \"=Sheet1!$B$2:$B$5\"\n\
         Range(\"B6\").ApplyNames\n\
         Main = Main & \"|\" & Range(\"B6\").Formula\n\
         Range(\"P1\").Value = \"ab12cd\"\n\
         Range(\"P1\").Parse \"[xx][xx][xx]\", Range(\"Q1\")\n\
         Main = Main & \"|\" & Range(\"Q1\").Value & \",\" & Range(\"R1\").Value & \",\" & Range(\"S1\").Value\n\
         Range(\"U1\").Value = \"The quick brown fox jumps over the lazy dog\"\n\
         Range(\"U1:U9\").Justify\n\
         Main = Main & \"|\" & Range(\"U1\").Value & \"/\" & Range(\"U2\").Value\n",
    );
    assert_eq!(shown, "2|1|=SUM(Amounts)|ab,12,cd|The quick/brown fox");
}

#[test]
fn links_to_workbooks() {
    let shown = text(
        "Range(\"K5\").Formula = \"=[Other.xlsx]Data!A1*2\"\n\
         Main = ActiveWorkbook.LinkSources(1)(1) & \"|\" & Range(\"K5\").Formula\n\
         ActiveWorkbook.ChangeLink \"Other.xlsx\", \"Else.xlsx\"\n\
         Main = Main & \"|\" & Range(\"K5\").Formula\n\
         ActiveWorkbook.BreakLink \"Else.xlsx\", xlLinkTypeExcelLinks\n\
         Main = Main & \"|\" & IsEmpty(ActiveWorkbook.LinkSources)\n",
    );
    assert_eq!(shown, "Other.xlsx|=[Other.xlsx]Data!A1*2|=[Else.xlsx]Data!A1*2|True");
}

#[test]
fn settings_are_kept() {
    let shown = text(
        "Main = Application.AddIns.Count & Application.ErrorCheckingOptions.NumberAsText & ActiveSheet.OLEObjects.Count\n\
         Application.AutoCorrect.AddReplacement \"teh\", \"the\"\n\
         Application.AutoCorrect.ReplaceText = False\n\
         Main = Main & \"|\" & Application.AutoCorrect.ReplacementList(1)(2) & \"|\" & Application.AutoCorrect.ReplaceText\n\
         ActiveSheet.Hyperlinks.Add Range(\"A1\"), \"mailto:a@b.c?subject=One%20two\"\n\
         Main = Main & \"|\" & ActiveSheet.Hyperlinks(1).EmailSubject\n\
         ActiveSheet.Hyperlinks(1).EmailSubject = \"x & y\"\n\
         Main = Main & \"|\" & ActiveSheet.Hyperlinks(1).Address\n",
    );
    assert_eq!(shown, "0True0|the|False|One two|mailto:a@b.c?subject=x%20%26%20y");
}

#[test]
fn dialogs_are_asked_for() {
    assert_eq!(result("Main = Application.Dialogs(xlDialogPrint).Show").to_bool().ok(), Some(true));
    let request = DialogRequest { number: 8, arguments: vec![Value::Long(1)] };
    let request: Rc<dyn std::any::Any> = Rc::new(request);
    assert_eq!(request.downcast_ref::<DialogRequest>().map(|own| own.number), Some(8));
}

#[test]
fn panes_freeze_where_the_window_is_split() {
    let shown = text(
        "With ActiveWindow\n\
         .SplitColumn = 1\n\
         .SplitRow = 2\n\
         .FreezePanes = True\n\
         Main = .FreezePanes & \"|\" & .SplitColumn & \"|\" & .SplitRow\n\
         .FreezePanes = False\n\
         .Split = False\n\
         Range(\"C4\").Select\n\
         .FreezePanes = True\n\
         Main = Main & \"|\" & .SplitColumn & \"|\" & .SplitRow\n\
         End With\n",
    );
    assert_eq!(shown, "True|1|2|2|3");
}

#[test]
fn pasted_cells_are_selected() {
    let shown = with_table(
        "Range(\"A1:B2\").Copy\n\
         Range(\"F1\").Select\n\
         ActiveSheet.Paste\n\
         Main = Selection.Address\n\
         Range(\"H3\").PasteSpecial xlPasteValues\n\
         Main = Main & \"|\" & Selection.Address\n\
         Range(\"A1:B2\").Copy Range(\"K1\")\n\
         Main = Main & \"|\" & Selection.Address\n",
    );
    assert_eq!(shown, "$F$1:$G$2|$H$3:$I$4|$H$3:$I$4");
}
