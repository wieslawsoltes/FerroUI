//! Macros that run with the object model.

use crate::{Excel, MemoryBook, MemoryHost};
use ferroui_spreadsheet_core::Workbook;
use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject, SHEET_BASE, WORKBOOK_BASE};
use ferroui_visualbasic_runtime::Value;
use std::rc::Rc;

mod charts;
mod members;
mod modules;
mod pivots;
mod shapes;

/// An application with a workbook whose first worksheet is `Sheet1`.
pub(crate) struct Stage {
    pub host: Rc<MemoryHost>,
    pub excel: Excel,
    pub book: Rc<MemoryBook>,
}

/// A workbook with these macros, and with the code of its own modules.
pub(crate) fn stage_with(code: &str, of_book: &str, of_sheet: &str) -> Stage {
    let host = Rc::new(MemoryHost::default());
    let excel = Excel::new(host.clone());
    let mut workbook = Workbook::default();
    let first = workbook.active_sheet;
    if let Some(sheet) = workbook.sheet_mut(first) {
        sheet.code_name = Some("Sheet1".into());
    }
    let book = host.add_book(&excel, "Book1.xlsm", workbook);
    let mut project = VisualBasicProject::new("VBAProject");
    project.modules.push(ProjectModule::document("ThisWorkbook", WORKBOOK_BASE, of_book));
    project.modules.push(ProjectModule::document("Sheet1", SHEET_BASE, of_sheet));
    project.modules.push(ProjectModule::standard("Module1", code));
    book.macros().set_project(Some(project));
    book.macros().set_enabled(true);
    let problems = book.macros().compilation().problems.clone();
    assert!(problems.iter().all(|problem| problem.is_warning), "{problems:#?}");
    Stage { host, excel, book }
}

pub(crate) fn stage(code: &str) -> Stage {
    stage_with(code, "", "")
}

impl Stage {
    pub fn run(&self, name: &str) {
        if let Err(error) = self.book.run(&self.excel, name) {
            panic!("{name}: error {} {} {error:?}", error.number, error.description);
        }
    }

    pub fn error(&self, name: &str) -> (i32, String) {
        let error = self.book.run(&self.excel, name).expect_err("the macro fails");
        (error.number, error.description.to_str())
    }

    pub fn texts(&self, cells: &str) -> Vec<String> {
        cells.split(' ').map(|cell| self.book.text(cell)).collect()
    }

    pub fn formula(&self, cell: &str) -> String {
        let document = self.book.document();
        let workbook = document.workbook();
        let sheet = workbook.sheet(workbook.active_sheet).unwrap();
        sheet.cells.cell(cell.parse().unwrap()).formula.map(|own| own.expression.to_string()).unwrap_or_default()
    }
}

/// Runs statements, and gives what the last of them leaves in the function `Main`.
pub(crate) fn result(statements: &str) -> Value {
    let stage = stage(&format!("Function Main()\n{statements}\nEnd Function\n"));
    match stage.book.run(&stage.excel, "Main") {
        Ok(value) => value,
        Err(error) => panic!("error {} {}", error.number, error.description),
    }
}

/// The same as a text.
pub(crate) fn text(statements: &str) -> String {
    result(statements).to_str().unwrap_or_default()
}

#[test]
fn cells_are_written_and_read() {
    let stage = stage(
        "Sub Main()
            Range(\"A1\").Value = 5
            Cells(2, 1) = \"=A1*2\"
            Range(\"B1:C2\").Value = Array(1, 2)
            Range(\"A3\").Formula = \"=SUM(A1:C2)\"
            Range(\"D1\").FormulaR1C1 = \"=RC[-3]+R[1]C1\"
            [E1] = [A1] + 1
            Dim data
            data = Range(\"A1:C2\").Value
            Range(\"A5\").Resize(2, 3).Value = data
            Range(\"F1\") = UBound(data, 1) & \"x\" & UBound(data, 2)
            Range(\"G1\") = #3/1/2026#
            Range(\"H1\").Value = \"1,234.50\"
            Range(\"I1\") = CCur(2.5)
        End Sub",
    );
    stage.run("Main");
    assert_eq!(stage.texts("A1 A2 A3 B1 C1 B2 C2 D1 E1"), ["5", "10", "21", "1", "2", "1", "2", "15", "6"]);
    assert_eq!(stage.texts("A5 B5 C5 A6 B6 C6 F1"), ["5", "1", "2", "10", "1", "2", "2x3"]);
    assert_eq!(stage.texts("G1 H1 I1"), ["3/1/2026", "1,234.50", "$2.50"]);
    assert_eq!(stage.formula("D1"), "A1+$A2");
    // All of it is one step.
    let names: Vec<String> = stage.book.document().undo_names().map(str::to_owned).collect();
    assert_eq!(names, ["Main"]);
}

#[test]
fn ranges_are_found_and_described() {
    assert_eq!(text("Main = Range(\"B2:D5\").Address"), "$B$2:$D$5");
    assert_eq!(text("Main = Range(\"B2\").Address(False, False)"), "B2");
    assert_eq!(text("Main = Cells(3, 4).Address(ReferenceStyle:=xlR1C1)"), "R3C4");
    assert_eq!(text("Main = Range(\"B2\").Offset(1, 2).Resize(2).Address"), "$D$3:$D$4");
    assert_eq!(text("Main = Union(Range(\"A1\"), Range(\"A2\"), Range(\"C1\")).Address"), "$A$1:$A$2,$C$1");
    assert_eq!(text("Main = Intersect(Range(\"A1:C3\"), Range(\"B2:D4\")).Address"), "$B$2:$C$3");
    assert_eq!(text("Main = Intersect(Range(\"A1\"), Range(\"B2\")) Is Nothing"), "True");
    assert_eq!(text("Main = Range(\"B2:D5\").Rows(2).Address & Range(\"B2:D5\").Columns.Count"), "$B$3:$D$33");
    assert_eq!(text("Main = Range(\"A1\", \"C3\").Cells.Count & Rows(3).Address & Columns(\"B:C\").Address"), "9$3:$3$B:$C");
    assert_eq!(text("Range(\"A1:A4\") = 1\nMain = Cells(Rows.Count, 1).End(xlUp).Row"), "4");
    assert_eq!(
        text("Range(\"B2:D4\") = 1\nMain = Range(\"C3\").CurrentRegion.Address & ActiveSheet.UsedRange.Address"),
        "$B$2:$D$4$B$2:$D$4"
    );
    let each = "Dim cell, all\nFor Each cell In Range(\"A1:B2\")\nall = all & cell.Address(0, 0) & \" \"\nNext\nMain = all";
    assert_eq!(text(each), "A1 B1 A2 B2 ");
    assert_eq!(text("Range(\"A1:B3\").Select\nActiveCell.Offset(1) = 9\nMain = Selection.Address & Range(\"A2\")"), "$A$1:$B$39");
}

#[test]
fn ranges_follow_their_cells() {
    let stage = stage(
        "Sub Main()
            Dim cell As Range
            Set cell = Range(\"B3\")
            cell = \"here\"
            Rows(1).Insert
            Columns(\"A\").Delete
            Range(\"C1\") = cell.Address & cell.Value
            Rows(4).Delete
            On Error Resume Next
            Range(\"C2\") = cell.Address
            Range(\"C2\") = Err.Number
        End Sub",
    );
    stage.run("Main");
    assert_eq!(stage.texts("C1 C2"), ["$A$4here", "424"]);
}

#[test]
fn cells_are_formatted() {
    let stage = stage(
        "Sub Main()
            With Range(\"A1:B2\")
                .Font.Bold = True
                .Font.Color = vbRed
                .Font.Size = 14
                .Interior.Color = RGB(0, 128, 255)
                .NumberFormat = \"0.00\"
                .HorizontalAlignment = xlCenter
                .Borders.LineStyle = xlContinuous
                .Borders(xlEdgeBottom).Weight = xlThick
                .Value = 2
            End With
            Range(\"A1\").Font.Italic = True
            Range(\"D1\") = Range(\"A1:B2\").Font.Bold & \" \" & IsNull(Range(\"A1:B2\").Font.Italic)
            Range(\"D2\") = Range(\"B2\").Font.Color & \" \" & Hex(Range(\"A1\").Interior.Color)
            Range(\"D3\") = Range(\"A1\").Text & Range(\"B2\").Borders(xlEdgeBottom).Weight
            Columns(1).ColumnWidth = 20
            Rows(1).RowHeight = 30
            Range(\"D4\") = Columns(1).ColumnWidth & \" \" & Rows(1).RowHeight & \" \" & Range(\"A2\").Top
            Range(\"A5:B5\").Merge
            Range(\"D5\") = Range(\"B5\").MergeArea.Address & Range(\"B5\").MergeCells
            Range(\"A7\").Style = \"Good\"
            Range(\"D6\") = Range(\"A7\").Style.Name
        End Sub",
    );
    stage.run("Main");
    let found = stage.texts("D1 D2 D3 D4 D5 D6");
    assert_eq!(found, ["True True", "255 FF8000", "2.004", "20 30 30", "$A$5:$B$5True", "Good"]);
}

#[test]
fn worksheets_are_added_moved_and_removed() {
    let stage = stage(
        "Sub Main()
            Dim sheet As Worksheet, names
            Set sheet = Worksheets.Add(After:=Worksheets(Worksheets.Count))
            sheet.Name = \"Data\"
            sheet.Range(\"A1\") = 4
            Worksheets(\"Sheet1\").Range(\"A1\").Formula = \"=Data!A1+1\"
            sheet.Copy Before:=Sheets(1)
            ActiveSheet.Name = \"Copy\"
            Sheets(\"Copy\").Move After:=Sheets(Sheets.Count)
            For Each sheet In ThisWorkbook.Worksheets
                names = names & sheet.Name & sheet.Index & \" \"
            Next
            Application.DisplayAlerts = False
            Sheets(\"Copy\").Delete
            Sheets(\"Sheet1\").Activate
            Range(\"B1\") = names & Sheets.Count
            Range(\"B2\") = Sheet1.Name & (ActiveSheet Is Sheet1) & ActiveSheet.Next.Name
        End Sub",
    );
    stage.run("Main");
    assert_eq!(stage.texts("A1 B1 B2"), ["5", "Sheet11 Data2 Copy3 2", "Sheet1TrueData"]);
}

#[test]
fn names_and_functions_work() {
    let stage = stage(
        "Sub Main()
            Range(\"A1:A3\").Value = Application.Transpose(Array(3, 1, 2))
            Range(\"A1:A3\").Name = \"Values\"
            ActiveWorkbook.Names.Add Name:=\"Rate\", RefersTo:=\"=0.5\"
            Range(\"B1\").Formula = \"=SUM(Values)*Rate\"
            Range(\"B2\") = \"at\" & Names(\"Values\").RefersTo & Names.Count
            Range(\"B3\") = WorksheetFunction.Max(Range(\"Values\")) + Application.WorksheetFunction.Sum(1, 2)
            Range(\"B4\") = Application.VLookup(2, Range(\"A1:B3\"), 1, False)
            Range(\"B5\") = IsError(Application.Match(9, Range(\"A1:A3\"), 0))
            On Error Resume Next
            Range(\"B6\") = WorksheetFunction.Match(9, Range(\"A1:A3\"), 0)
            Range(\"B6\") = Err.Number & Err.Description
            Range(\"B7\") = Evaluate(\"SUM(A1:A3)\") & [Rate]
        End Sub",
    );
    stage.run("Main");
    assert_eq!(stage.texts("A1 A2 A3 B1 B2"), ["3", "1", "2", "3", "at=Sheet1!$A$1:$A$32"]);
    assert_eq!(stage.texts("B3 B4 B5"), ["6", "2", "TRUE"]);
    assert_eq!(stage.book.text("B6"), "1004Unable to get the Match property of the WorksheetFunction class");
    assert_eq!(stage.book.text("B7"), "60.5");
}

#[test]
fn cells_are_copied_found_and_sorted() {
    let stage = stage(
        "Sub Main()
            Range(\"A1\") = 1
            Range(\"A2\") = 2
            Range(\"A1:A2\").AutoFill Range(\"A1:A6\")
            Range(\"A1:A3\").Copy Range(\"C1\")
            Range(\"C1:C3\").Copy
            Range(\"E1\").PasteSpecial Paste:=xlPasteValues, Transpose:=True
            Application.CutCopyMode = False
            Range(\"A6\").Cut Range(\"A8\")
            Range(\"H1\") = Columns(1).Find(4, LookAt:=xlWhole).Address & (Columns(1).Find(\"no\") Is Nothing)
            Range(\"A1:A5\").Replace 3, 30, xlWhole
            Range(\"I1:I5\").FormulaR1C1 = \"=RC1*10\"
        End Sub",
    );
    stage.run("Main");
    assert_eq!(stage.texts("A3 A5 A6 A8 C3 E1 F1 G1"), ["30", "5", "", "6", "3", "1", "2", "3"]);
    assert_eq!(stage.texts("H1 I3"), ["$A$4True", "300"]);
}

#[test]
fn events_run_their_procedures() {
    let stage = stage_with(
        "Public Log
         Sub Main()
            Worksheets(1).Range(\"A1\") = 1
            Range(\"B2\").Select
            Application.EnableEvents = False
            Range(\"A1\") = 2
            Application.EnableEvents = True
            Worksheets.Add
            Sheet1.Range(\"D1\") = Log
         End Sub",
        "Private Sub Workbook_SheetChange(ByVal Sh As Object, ByVal Target As Range)
            If Target.Column < 4 Then Log = Log & \"[\" & Sh.Name & Target.Address & \"]\"
         End Sub
         Private Sub Workbook_NewSheet(ByVal Sh As Object)
            Log = Log & \"new\" & Sh.Name
         End Sub",
        "Private Sub Worksheet_Change(ByVal Target As Range)
            If Target.Column = 1 Then Target.Offset(0, 2) = Target.Value * 10
         End Sub
         Private Sub Worksheet_SelectionChange(ByVal Target As Range)
            Log = Log & \"sel\" & Target.Address
         End Sub",
    );
    stage.run("Main");
    let document = stage.book.document();
    let workbook = document.workbook();
    let sheet = workbook.sheet_named("Sheet1").unwrap();
    let shown = |cell: &str| workbook.shown_text(sheet.id, cell.parse().unwrap());
    assert_eq!(shown("C1"), "10");
    assert_eq!(shown("D1"), "[Sheet1$C$1][Sheet1$A$1]sel$B$2newSheet2");
}

#[test]
fn formulas_call_functions_of_macros() {
    let stage = stage(
        "Function Area(width, height)
            Area = width * height
         End Function
         Function Total(cells As Range)
            Dim cell
            For Each cell In cells
                Total = Total + cell.Value
            Next
         End Function
         Function Where()
            Where = Application.Caller.Address
         End Function
         Sub Main()
            Range(\"A1:A3\") = 2
            Range(\"B1\") = \"=Area(A1,A2+1)\"
            Range(\"B2\") = \"=Total(A1:A3)*2\"
            Range(\"B3\") = \"=Where()\"
            Range(\"C1\") = Range(\"B1\").Value
         End Sub",
    );
    let registration = {
        let book: Rc<dyn crate::Book> = stage.book.clone();
        stage.excel.register_functions(&book, stage.book.macros())
    };
    crate::Book::with(&*stage.book, &mut |document| document.set_functions(registration.functions()));
    stage.run("Main");
    assert_eq!(stage.texts("B1 B2 B3 C1"), ["6", "12", "$B$3", "6"]);
}

#[test]
fn questions_are_asked_and_mistakes_told() {
    let stage = stage(
        "Sub Main()
            Range(\"A1\") = MsgBox(\"Go on?\", vbYesNo)
            Range(\"A2\") = Application.InputBox(\"How many?\", Type:=1) + 1
            Range(\"A3\") = Application.InputBox(\"Where?\", Type:=8).Address
            Range(\"A4\") = Application.Run(\"Twice\", 4)
         End Sub
         Function Twice(x)
            Twice = x * 2
         End Function
         Sub Wrong()
            Worksheets(\"none\").Range(\"A1\") = 1
         End Sub
         Sub Locked()
            ActiveSheet.Protect
            Range(\"A1\") = 1
         End Sub",
    );
    stage.book.set_answers(vec![Value::Long(6), Value::text("x"), Value::text("41"), Value::text("B2:C3")]);
    stage.run("Main");
    assert_eq!(stage.texts("A1 A2 A3 A4"), ["6", "42", "$B$2:$C$3", "8"]);
    assert_eq!(stage.book.take_questions(), ["Go on?", "How many?", "How many?", "Where?"]);
    assert_eq!(stage.error("Wrong"), (9, "Subscript out of range".to_owned()));
    assert_eq!(stage.error("Locked").0, 1004);
}

#[test]
fn workbooks_are_made_and_closed() {
    let stage = stage(
        "Sub Main()
            Dim book As Workbook
            Set book = Workbooks.Add
            book.Worksheets(1).Range(\"A1\") = 3
            book.Worksheets(1).Range(\"A1\").Copy ThisWorkbook.Worksheets(1).Range(\"A1\")
            ThisWorkbook.Worksheets(1).Copy After:=book.Sheets(1)
            ThisWorkbook.Worksheets(1).Range(\"A2\") = Workbooks.Count & ActiveWorkbook.Name & book.Sheets.Count
            book.Close SaveChanges:=False
            Range(\"A3\") = Workbooks.Count & ActiveWorkbook.Name & ThisWorkbook.Saved
         End Sub",
    );
    stage.run("Main");
    assert_eq!(stage.texts("A1 A2 A3"), ["3", "2Book12", "1Book1.xlsmFalse"]);
    assert_eq!(stage.host.open_books().len(), 1);
}

/// Runs the macros of a file, one function after the other, for trying things out.
#[test]
#[ignore = "only for trying things out"]
fn probe() {
    let Ok(file) = std::env::var("PROBE") else { return };
    for code in std::fs::read_to_string(file).unwrap().split("\n---\n") {
        let stage = stage(&format!("Function Main()\n{code}\nEnd Function\n"));
        match stage.book.run(&stage.excel, "Main") {
            Ok(value) => println!("{code}\n  => {}", value.to_str().unwrap_or_else(|_| format!("{value:?}"))),
            Err(error) => println!("{code}\n  => error {} {}", error.number, error.description),
        }
    }
}

#[test]
fn lists_are_sorted_and_filtered() {
    let stage = stage(
        "Sub Fill()
            Range(\"A1:B1\") = Array(\"Name\", \"Count\")
            Range(\"A2:B2\") = Array(\"Pear\", 3)
            Range(\"A3:B3\") = Array(\"Apple\", 5)
            Range(\"A4:B4\") = Array(\"Fig\", 1)
            Range(\"A5:B5\") = Array(\"Plum\", 5)
         End Sub
         Sub Main()
            Fill
            Range(\"A1\").Sort Key1:=Range(\"B1\"), Order1:=xlDescending, Key2:=Range(\"A1\"), Header:=xlYes
            Range(\"D1\") = Range(\"A2\") & Range(\"A3\") & Range(\"A4\") & Range(\"A5\")
            With ActiveSheet.Sort
                .SortFields.Clear
                .SortFields.Add Key:=Range(\"A2:A5\"), SortOn:=xlSortOnValues, Order:=xlAscending
                .SetRange Range(\"A1:B5\")
                .Header = xlYes
                .Apply
            End With
            Range(\"D2\") = Range(\"A2\") & Range(\"A3\") & Range(\"A4\") & Range(\"A5\")
            Range(\"A1\").AutoFilter Field:=2, Criteria1:=\">1\", Operator:=xlAnd, Criteria2:=\"<5\"
            Range(\"D3\") = Range(\"A1:A5\").SpecialCells(xlCellTypeVisible).Address & ActiveSheet.FilterMode
            With ActiveSheet.AutoFilter.Filters(2)
                Range(\"D4\") = \"c\" & .Criteria1 & .Criteria2 & .Operator & ActiveSheet.AutoFilter.Range.Address
            End With
            Range(\"A1\").AutoFilter Field:=1, Criteria1:=Array(\"Pear\", \"Plum\"), Operator:=xlFilterValues
            Range(\"D5\") = Range(\"A1:A5\").SpecialCells(xlCellTypeVisible).Count
            ActiveSheet.ShowAllData
            ActiveSheet.AutoFilterMode = False
            Range(\"D6\") = ActiveSheet.AutoFilter Is Nothing
         End Sub",
    );
    stage.run("Main");
    assert_eq!(stage.texts("D1 D2"), ["ApplePlumPearFig", "AppleFigPearPlum"]);
    assert_eq!(stage.texts("D3 D4 D5 D6"), ["$A$1,$A$4True", "c>1<51$A$1:$B$5", "2", "TRUE"]);
}

#[test]
fn tables_grow_and_are_read() {
    let stage = stage(
        "Sub Main()
            Dim list As ListObject, column As ListColumn
            Range(\"A1:B1\") = Array(\"Name\", \"Count\")
            Range(\"A2:B2\") = Array(\"Pear\", 3)
            Range(\"A3:B3\") = Array(\"Fig\", 4)
            Set list = ActiveSheet.ListObjects.Add(xlSrcRange, Range(\"A1:B3\"), , xlYes)
            list.Name = \"Fruit\"
            list.TableStyle = \"TableStyleLight9\"
            list.ListRows.Add.Range.Value = Array(\"Kiwi\", 5)
            list.ListRows.Add(1).Range.Value = Array(\"Plum\", 1)
            Set column = list.ListColumns.Add
            column.Name = \"Twice\"
            column.DataBodyRange.Formula = \"=[@Count]*2\"
            Range(\"F1\") = list.Range.Address & list.ListRows.Count & list.TableStyle
            Range(\"F2\").Formula = \"=SUM(Fruit[Twice])\"
            list.ShowTotals = True
            list.ListColumns(\"Count\").TotalsCalculation = xlTotalsCalculationSum
            Range(\"F3\") = list.TotalsRowRange.Cells(1, 2).Value & list.ListColumns(3).Name
            list.ListRows(1).Delete
            Range(\"F4\") = list.DataBodyRange.Address & (Range(\"B2\").ListObject.Name = \"Fruit\")
            list.ShowTotals = False
            list.Unlist
            Range(\"F5\") = ActiveSheet.ListObjects.Count
         End Sub",
    );
    stage.run("Main");
    assert_eq!(stage.texts("F1 F2 F3"), ["$A$1:$C$54TableStyleLight9", "24", "13Twice"]);
    assert_eq!(stage.texts("F4 F5"), ["$A$2:$C$4True", "0"]);
}

#[test]
fn rules_are_set_and_read() {
    let stage = stage(
        "Sub Main()
            Range(\"A1:A5\").Formula = \"=ROW()\"
            With Range(\"B1:B5\").Validation
                .Delete
                .Add Type:=xlValidateList, AlertStyle:=xlValidAlertStop, Formula1:=\"yes,no\"
                .ErrorMessage = \"yes or no\"
                .InCellDropdown = True
            End With
            Range(\"D1\") = Range(\"B3\").Validation.Formula1 & Range(\"B3\").Validation.Type & Range(\"B3\").Validation.ErrorMessage
            Range(\"B2\") = \"maybe\"
            Range(\"D2\") = Range(\"B1:B5\").Validation.Value & Range(\"B3\").Validation.Value
            Dim rule As FormatCondition, scaled As ColorScale, icons As IconSetCondition
            Range(\"A3\").Select
            Set rule = Range(\"A1:A5\").FormatConditions.Add(xlExpression, , \"=$A3>3\")
            rule.Interior.Color = vbYellow
            rule.Font.Bold = True
            rule.StopIfTrue = False
            Range(\"D3\") = \"f\" & rule.Formula1 & Hex(rule.Interior.Color) & rule.Priority
            Range(\"D4\") = Hex(Range(\"A4\").DisplayFormat.Interior.Color) & Hex(Range(\"A3\").DisplayFormat.Interior.Color)
            Set scaled = Range(\"A1:A5\").FormatConditions.AddColorScale(2)
            scaled.ColorScaleCriteria(1).Type = xlConditionValueNumber
            scaled.ColorScaleCriteria(1).Value = 2
            scaled.ColorScaleCriteria(1).FormatColor.Color = RGB(1, 2, 3)
            scaled.SetFirstPriority
            Range(\"D5\") = rule.Priority & scaled.Priority & scaled.ColorScaleCriteria(1).Value & scaled.ColorScaleCriteria.Count
            Set icons = Range(\"A1:A5\").FormatConditions.AddIconSetCondition
            icons.IconSet = ActiveWorkbook.IconSets(xl5Arrows)
            icons.IconCriteria(2).Value = 30
            icons.IconCriteria(5).Icon = xlIconGoldStar
            Range(\"D6\") = icons.IconSet.ID & icons.IconCriteria.Count & icons.IconCriteria(5).Icon & icons.IconCriteria(2).Value
            With Range(\"A1:A5\").FormatConditions.AddDatabar
                .BarColor.Color = vbRed
                .MinPoint.Modify xlConditionValueNumber, 1
                .BarFillType = xlDataBarFillSolid
            End With
            Range(\"D7\") = Range(\"A1\").FormatConditions.Count & TypeName(Range(\"A1\").FormatConditions(4))
            Range(\"A1:A5\").FormatConditions.Delete
            Range(\"D8\") = Range(\"A1\").FormatConditions.Count
         End Sub",
    );
    stage.run("Main");
    assert_eq!(stage.texts("D1 D2 D3 D4"), ["yes,no3yes or no", "FalseTrue", "f=$A3>3FFFF1", "FFFFFFFFFF"]);
    assert_eq!(stage.texts("D5 D6 D7 D8"), ["2122", "1454230", "4Databar", "0"]);
}
