//! Pivot tables and slicers, as macros record them and as people write them.

use super::text;

/// Runs statements with 24 records in `Sheet1` and a pivot table `P` of them in `A3` of the worksheet
/// `ws`, which has the field `Region` in its rows and the sums of `Sales`.
fn with_pivot(statements: &str) -> String {
    text(&format!(
        "Dim i&, pt, ws
         With Worksheets(1)
             .Range(\"A1:D1\").Value = Array(\"Region\", \"Product\", \"Day\", \"Sales\")
             For i = 0 To 23
                 .Cells(i + 2, 1).Value = Array(\"East\", \"West\", \"North\")(i Mod 3)
                 .Cells(i + 2, 2).Value = Array(\"Apples\", \"Pears\")(i Mod 2)
                 .Cells(i + 2, 3).Value = DateSerial(2023, 1 + i, 5)
                 .Cells(i + 2, 4).Value = i
             Next
         End With
         Set ws = Sheets.Add
         Set pt = ActiveWorkbook.PivotCaches.Create(SourceType:=xlDatabase, SourceData:=\"Sheet1!R1C1:R25C4\", Version:=6) _
             .CreatePivotTable(TableDestination:=ws.Name & \"!R3C1\", TableName:=\"P\", DefaultVersion:=6)
         With ActiveSheet.PivotTables(\"P\").PivotFields(\"Region\")
             .Orientation = xlRowField
             .Position = 1
         End With
         pt.AddDataField pt.PivotFields(\"Sales\"), \"Sum of Sales\", xlSum
         {statements}"
    ))
}

/// The same with the texts of some columns of the table, a line for each row.
fn cells_after(statements: &str, columns: u32) -> String {
    with_pivot(&format!(
        "{statements}
         Dim line, cell
         For Each line In pt.TableRange1.Rows
             For Each cell In line.Resize(1, {columns}).Cells
                 Main = Main & cell.Text & \",\"
             Next
             Main = Main & \";\"
         Next"
    ))
}

#[test]
fn tables_are_made_of_records() {
    let found = cells_after("pt.PivotFields(\"Product\").Orientation = xlColumnField", 4);
    assert_eq!(
        found,
        "Sum of Sales,Column Labels,,,;Row Labels,Apples,Pears,Grand Total,;East,36,48,84,;North,44,56,100,;\
         West,52,40,92,;Grand Total,132,144,276,;"
    );
    let found = with_pivot(
        "pt.PivotFields(\"Product\").Orientation = xlColumnField
         Main = pt.TableRange1.Address & pt.DataBodyRange.Address & pt.RowRange.Address & pt.ColumnRange.Address
         Main = Main & \" \" & pt.SourceData & \" \" & pt.PivotCache.RecordCount & \" \" & pt.Location
         Main = Main & \" \" & pt.DataFields(1).Name & \" of \" & pt.DataFields(1).SourceName & \" \" & pt.PivotFields.Count
         Main = Main & \" \" & pt.GetPivotData(\"Sales\", \"Region\", \"East\", \"Product\", \"Pears\").Address",
    );
    assert_eq!(found, "$A$3:$D$8$B$5:$D$8$A$4:$A$8$B$3:$D$4 Sheet1!R1C1:R25C4 24 'Sheet2'!$A$3 Sum of Sales of Sales 4 $C$5");
    // The older way, with the fields by their names.
    let found = cells_after(
        "pt.TableRange2.Clear
         Set pt = ws.PivotTableWizard(xlDatabase, Worksheets(\"Sheet1\").Range(\"A1:D25\"), ws.Range(\"F3\"), \"Old\")
         pt.AddFields Array(\"Region\", \"Product\")
         With pt.PivotFields(\"Sales\")
             .Orientation = xlDataField
             .Function = xlAverage
             .NumberFormat = \"0.0\"
             .Caption = \"Mean\"
         End With
         pt.RowAxisLayout xlTabularRow
         pt.PivotFields(\"Region\").Subtotals(1) = False
         pt.RepeatAllLabels xlRepeatLabels",
        3,
    );
    assert_eq!(
        found,
        "Region,Product,Mean,;East,Apples,9.0,;East,Pears,12.0,;North,Apples,11.0,;North,Pears,14.0,;\
         West,Apples,13.0,;West,Pears,10.0,;Grand Total,,11.5,;"
    );
}

#[test]
fn items_are_hidden_moved_and_sorted() {
    let found = with_pivot(
        "Dim item, region
         Set region = pt.PivotFields(\"Region\")
         region.PivotItems(\"West\").Visible = False
         For Each item In region.PivotItems
             Main = Main & item.Name & item.Visible & item.Position & item.RecordCount & \" \"
         Next
         Main = Main & region.VisibleItems.Count & region.HiddenItems(1).Name & pt.TableRange1.Address
         region.ClearAllFilters
         region.PivotItems(\"West\").Position = 1
         Main = Main & \" \" & ws.Range(\"A4\").Text
         region.AutoSort xlDescending, \"Sum of Sales\"
         Main = Main & \" \" & ws.Range(\"A4\").Text & region.AutoSortOrder & region.AutoSortField
         region.PivotItems(\"East\").Caption = \"Orient\"
         Main = Main & \" \" & ws.Range(\"A6\").Text & \" \" & region.PivotItems(\"East\").SourceName
         On Error Resume Next
         For Each item In region.PivotItems
             item.Visible = False
         Next
         Main = Main & \" \" & Err.Number",
    );
    assert_eq!(found, "EastTrue18 NorthTrue28 WestFalse38 2West$A$3:$B$6 West North2Sum of Sales Orient East 1004");
}

#[test]
fn filters_above_the_table_choose_items() {
    let found = with_pivot(
        "Dim product
         Set product = pt.PivotFields(\"Product\")
         product.Orientation = xlPageField
         Main = product.CurrentPage & pt.PageRange.Address & pt.TableRange2.Address
         product.CurrentPage = \"Pears\"
         Main = Main & \" \" & product.CurrentPage & ws.Range(\"B1\").Text & pt.GetPivotData(\"Sales\").Value
         product.ClearAllFilters
         product.EnableMultiplePageItems = True
         product.PivotItems(\"Pears\").Visible = False
         Main = Main & \" \" & ws.Range(\"B1\").Text & pt.GetPivotData(\"Sales\").Value",
    );
    assert_eq!(found, "(All)$A$1:$B$1$A$1:$B$7 PearsPears144 (Multiple Items)132");
}

#[test]
fn labels_days_and_totals_filter_items() {
    let found = with_pivot(
        "Dim day
         pt.PivotFields(\"Region\").PivotFilters.Add2 xlCaptionContains, Value1:=\"st\"
         Main = pt.TableRange1.Rows.Count & pt.PivotFields(\"Region\").PivotFilters(1).Value1
         pt.PivotFields(\"Region\").ClearLabelFilters
         pt.PivotFields(\"Region\").PivotFilters.Add xlTopCount, pt.PivotFields(\"Sum of Sales\"), 1
         Main = Main & \" \" & ws.Range(\"A4\").Text & pt.PivotFields(\"Region\").PivotFilters(1).DataField.Name
         pt.ClearAllFilters
         pt.PivotFields(\"Region\").Orientation = xlHidden
         Set day = pt.PivotFields(\"Day\")
         day.Orientation = xlRowField
         day.PivotFilters.Add2 Type:=xlDateBetween, Value1:=\"3/1/2023\", Value2:=\"5/31/2023\"
         Main = Main & \" \" & pt.TableRange1.Rows.Count & \" \" & day.PivotFilters(1).FilterType & \" \" & day.PivotFilters.Count
         day.PivotFilters(1).Delete
         Main = Main & \" \" & pt.TableRange1.Rows.Count & day.PivotFilters.Count",
    );
    assert_eq!(found, "4st NorthSum of Sales 5 35 1 260");
}

#[test]
fn days_are_grouped() {
    let found = with_pivot(
        "Dim field
         pt.PivotFields(\"Region\").Orientation = xlHidden
         pt.PivotFields(\"Day\").Orientation = xlRowField
         ws.Range(\"A4\").Group Start:=True, End:=True, Periods:=Array(False, False, False, False, False, True, True)
         For Each field In pt.RowFields
             Main = Main & field.Name & field.PivotItems.Count & \" \"
         Next
         Main = Main & ws.Range(\"A4\").Text & ws.Range(\"A5\").Text & pt.TableRange1.Address
         ws.Range(\"A4\").ShowDetail = False
         Main = Main & \" \" & pt.TableRange1.Address & ws.Range(\"A4\").ShowDetail
         ws.Range(\"A4\").Ungroup
         Main = Main & \" \" & pt.TableRange1.Address & pt.RowFields.Count",
    );
    assert_eq!(found, "Years4 Day6 2023Qtr1$A$3:$B$14 $A$3:$B$10False $A$3:$B$281");
}

#[test]
fn values_are_calculated_and_shown_in_other_ways() {
    let found = with_pivot(
        "pt.CalculatedFields.Add \"Tax\", \"=Sales*0.1\", True
         Main = pt.DataFields.Count & pt.PivotFields(\"Tax\").IsCalculated & pt.PivotFormulas(1).Formula
         pt.PivotFields(\"Tax\").Orientation = xlDataField
         Main = Main & \" \" & pt.DataFields(2).Name & ws.Range(\"C4\").Value & pt.DataPivotField.Orientation
         pt.DataPivotField.Orientation = xlRowField
         Main = Main & \" \" & pt.DataPivotField.Orientation & pt.TableRange1.Address
         pt.DataFields(\"Sum of Tax\").Orientation = xlHidden
         With pt.PivotFields(\"Sum of Sales\")
             .Calculation = xlPercentOf
             .BaseField = \"Region\"
             .BaseItem = \"East\"
             .NumberFormat = \"0%\"
             Main = Main & \" \" & ws.Range(\"B4\").Text & ws.Range(\"B5\").Text & .BaseItem & .BaseField & .Calculation
         End With",
    );
    assert_eq!(found, "1TrueTax = Sales*0.1 Sum of Tax8.42 1$A$3:$B$14 100%119%EastRegion3");
}

#[test]
fn cells_know_their_part_of_the_table() {
    let found = with_pivot(
        "pt.PivotFields(\"Product\").Orientation = xlColumnField
         With ws.Range(\"C6\")
             Main = .PivotCell.PivotCellType & .PivotCell.RowItems(1).Name & .PivotCell.ColumnItems(1).Name & .PivotField.Name & .PivotTable.Name
         End With
         Main = Main & \" \" & ws.Range(\"A6\").PivotItem.Name & ws.Range(\"A6\").PivotCell.PivotCellType & ws.Range(\"A8\").PivotCell.PivotCellType
         With pt.PivotFields(\"Region\")
             Main = Main & \" \" & .DataRange.Address & .LabelRange.Address & .PivotItems(\"North\").DataRange.Address & .PivotItems(\"North\").LabelRange.Address
         End With
         pt.PivotSelect \"Product[Pears]\", xlDataAndLabel, True
         Main = Main & \" \" & Selection.Address & pt.PivotRowAxis.PivotLines.Count
         ws.Range(\"C6\").ShowDetail = True
         Main = Main & \" \" & ActiveSheet.Name & ActiveSheet.UsedRange.Address",
    );
    assert_eq!(found, "0NorthPearsSum of SalesP North13 $A$5:$A$7$A$4$B$6:$D$6$A$6 $C$4:$C$84 Sheet3$A$1:$D$5");
}

#[test]
fn slicers_filter_tables() {
    let found = with_pivot(
        "Dim cache, item
         ActiveWorkbook.SlicerCaches.Add2(pt, \"Region\").Slicers.Add ws, , \"Region\", \"Where\", 100, 300, 144, 200
         Set cache = ActiveWorkbook.SlicerCaches(\"Slicer_Region\")
         Main = cache.SourceName & cache.Slicers(1).Caption & cache.Slicers(\"Region\").Left & cache.PivotTables(1).Name
         With cache
             .SlicerItems(\"East\").Selected = True
             .SlicerItems(\"North\").Selected = False
             .SlicerItems(\"West\").Selected = False
         End With
         Main = Main & \" \" & pt.TableRange1.Address & cache.VisibleSlicerItems.Count & cache.FilterCleared
         For Each item In cache.SlicerItems
             Main = Main & item.Name & item.Selected
         Next
         cache.ClearManualFilter
         Main = Main & \" \" & pt.TableRange1.Address & pt.Slicers.Count
         cache.Slicers(1).NumberOfColumns = 3
         Main = Main & cache.Slicers(1).NumberOfColumns & ws.Shapes(\"Region\").Type
         cache.Delete
         Main = Main & \" \" & ActiveWorkbook.SlicerCaches.Count & ws.Shapes.Count",
    );
    assert_eq!(found, "RegionWhere300P $A$3:$B$51FalseEastTrueNorthFalseWestFalse $A$3:$B$71325 00");
}

#[test]
fn objects_follow_their_table() {
    let found = with_pivot(
        "Dim other
         Set other = ws.PivotTables(1)
         pt.Name = \"Renamed\"
         Main = other.Name & (other Is pt) & ws.PivotTables.Count
         pt.Location = \"Sheet2!R10C4\"
         Main = Main & \" \" & other.TableRange1.Address
         Worksheets(\"Sheet1\").Range(\"D2\") = 1000
         pt.RefreshTable
         Main = Main & \" \" & other.GetPivotData(\"Sales\").Value
         pt.TableRange2.Clear
         Main = Main & \" \" & ws.PivotTables.Count
         On Error Resume Next
         Main = Main & other.TableRange1.Address
         Main = Main & Err.Number",
    );
    assert_eq!(found, "RenamedTrue1 $D$10:$E$14 1276 0424");
}
