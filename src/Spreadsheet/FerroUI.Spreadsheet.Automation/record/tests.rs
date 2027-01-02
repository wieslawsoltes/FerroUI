//! What is recorded does what the user did, and reads like the macros of Excel.

use super::{distance, MacroDescription, RecordedStep, Recorder, StepDetails};
use crate::{Excel, MemoryHost};
use ferroui_spreadsheet_core::conditional::{ConditionKind, ConditionalFormat, DataBar, TextCondition};
use ferroui_spreadsheet_core::edit::{Clear, Clip, Entry, FillMode, Merge, PasteOptions, PasteWhat, Shift};
use ferroui_spreadsheet_core::filter::{FilterCondition, FilterCriteria, SortBy, SortKey, SortState};
use ferroui_spreadsheet_core::style::{Border, BorderStyle, Fill, HorizontalAlignment};
use ferroui_spreadsheet_core::validation::{ComparisonOperator, DataValidation, ValidationKind};
use ferroui_spreadsheet_core::worksheet::{Comment, Hyperlink, RichText, SheetProtection, SheetView};
use ferroui_spreadsheet_core::{
    parse_formula, CalculationEnvironment, CellRef, Color, Document, EditError, RangeRef, SheetId, StyleChange, Visibility,
    Workbook,
};
use ferroui_visualbasic_project::{ProjectModule, VisualBasicProject};
use std::rc::Rc;
use std::sync::Arc;

fn at(text: &str) -> RangeRef {
    text.parse().unwrap()
}

fn cell(text: &str) -> CellRef {
    text.parse().unwrap()
}

/// A user who works while a macro is recorded.
struct User {
    document: Document,
    recorder: Recorder,
    first: Workbook,
}

impl User {
    fn new(workbook: Workbook) -> Self {
        let document = Document::new(workbook, CalculationEnvironment::default());
        let first = document.workbook().clone();
        let description = MacroDescription { name: "Macro1".to_owned(), ..MacroDescription::default() };
        let recorder = Recorder::new(description, 1, &first, document.revision());
        Self { document, recorder, first }
    }

    /// With a list of products in `A1:C6`.
    fn with_list() -> Self {
        let mut workbook = Workbook::default();
        let rows = [
            ["Product", "Region", "Sales"],
            ["Apples", "North", "120"],
            ["Pears", "South", "80"],
            ["Plums", "North", "45"],
            ["Apples", "South", "60"],
            ["Plums", "West", "95"],
        ];
        for (row, texts) in rows.iter().enumerate() {
            for (column, text) in texts.iter().enumerate() {
                type_into(&mut workbook, CellRef::new(row as u32, column as u32), text).unwrap();
            }
        }
        Self::new(workbook)
    }

    fn record(&mut self, name: &str, details: Option<&StepDetails>) {
        let step = RecordedStep { name, revision: self.document.revision(), details };
        self.recorder.record(self.document.workbook(), step);
    }

    fn edit(&mut self, name: &'static str, change: impl FnOnce(&mut Workbook) -> Result<(), EditError>) {
        self.document.edit(name, change).unwrap();
        self.record(name, None);
    }

    fn view(&mut self, change: impl FnOnce(&mut SheetView)) {
        let sheet = self.document.workbook().active_sheet;
        self.document.change_view(sheet, change);
        self.record("", None);
    }

    fn select(&mut self, ranges: &str) {
        let ranges: Vec<RangeRef> = ranges.split(',').map(at).collect();
        self.view(|view| {
            view.active_cell = ranges[0].start;
            view.selection = ranges;
        });
    }

    /// Does with statements what a user does with the pointer.
    fn by(&mut self, name: &'static str, code: &str) {
        let host = Rc::new(MemoryHost::default());
        let excel = Excel::new(host.clone());
        let book = host.add_book(&excel, "Book1", self.document.workbook().clone());
        let mut project = VisualBasicProject::new("VBAProject");
        project.modules.push(ProjectModule::standard("Module1", &format!("Sub Work()\n{code}\nEnd Sub\n")));
        book.macros().set_project(Some(project));
        book.macros().set_enabled(true);
        if let Err(error) = book.run(&excel, "Work") {
            panic!("{}: {}\n{code}", error.number, error.description.to_str());
        }
        let result = book.document().workbook().clone();
        self.edit(name, |workbook| {
            *workbook = result;
            Ok(())
        });
    }

    fn sheet(&self) -> SheetId {
        self.document.workbook().active_sheet
    }

    /// The statements so far, after a check that they do what the user did.
    fn lines(&self) -> Vec<String> {
        let code = self.recorder.code();
        let host = Rc::new(MemoryHost::default());
        let excel = Excel::new(host.clone());
        let book = host.add_book(&excel, "Book1", self.first.clone());
        let mut project = VisualBasicProject::new("VBAProject");
        project.modules.push(ProjectModule::standard("Module1", &code));
        book.macros().set_project(Some(project));
        book.macros().set_enabled(true);
        if let Err(error) = book.run(&excel, "Macro1") {
            panic!("{}: {}\n{code}", error.number, error.description.to_str());
        }
        let (document, goal) = (book.document(), self.document.workbook());
        let result = document.workbook();
        assert_eq!(distance(result, goal), 0, "{}{code}", differences(result, goal));
        assert_eq!(result.active_sheet, goal.active_sheet, "{code}");
        let view = |workbook: &Workbook| {
            let view = workbook.sheet(workbook.active_sheet).unwrap().view.clone();
            let selection = if view.selection.is_empty() { vec![RangeRef::cell(view.active_cell)] } else { view.selection };
            (view.active_cell, selection, view.zoom, view.show_grid_lines, view.frozen)
        };
        assert_eq!(view(result), view(goal), "{code}");
        let body = code.lines().filter(|line| !line.starts_with('\'')).skip(1).map(str::trim);
        let mut lines: Vec<String> = body.map(str::to_owned).collect();
        assert_eq!(lines.pop().as_deref(), Some("End Sub"));
        lines
    }
}

/// What is not the same, for the message of a failed check.
fn differences(result: &Workbook, goal: &Workbook) -> String {
    let mut text = String::new();
    for new in goal.sheets() {
        let Some(old) = result.sheet(new.id) else { continue };
        let mut add = |name: &str, old: String, new: String| {
            if old != new {
                text += &format!("{name}:\n  result {old}\n  goal   {new}\n");
            }
        };
        add("names", format!("{:?}", result.names), format!("{:?}", goal.names));
        add("links", format!("{:?}", old.hyperlinks), format!("{:?}", new.hyperlinks));
        add("comments", format!("{:?}", old.comments), format!("{:?}", new.comments));
        add("rules", format!("{:?}", old.conditional_formats), format!("{:?}", new.conditional_formats));
        add("validations", format!("{:?}", old.validations), format!("{:?}", new.validations));
        add("page", format!("{:?}", old.page), format!("{:?}", new.page));
        add("protection", format!("{:?}", old.protection), format!("{:?}", new.protection));
        add("tab", format!("{:?}", old.tab_color), format!("{:?}", new.tab_color));
        add("filter", format!("{:?}", old.auto_filter), format!("{:?}", new.auto_filter));
        add("tables", format!("{:?}", old.tables), format!("{:?}", new.tables));
        add("drawings", format!("{:?}", old.drawings), format!("{:?}", new.drawings));
        add("scenarios", format!("{:?}", old.scenarios), format!("{:?}", new.scenarios));
    }
    text
}

fn type_into(workbook: &mut Workbook, cell: CellRef, text: &str) -> Result<(), EditError> {
    let sheet = workbook.active_sheet;
    workbook.enter(sheet, &[RangeRef::cell(cell)], cell, Entry { text, now: 45_000.0 }).map(drop)
}

#[test]
fn typing_and_selecting() {
    let mut user = User::new(Workbook::default());
    user.edit("Typing", |workbook| type_into(workbook, cell("A1"), "Total"));
    user.select("B1");
    user.select("B2");
    user.edit("Typing", |workbook| type_into(workbook, cell("B2"), "=A1&\"!\""));
    user.select("B3");
    user.edit("Typing", |workbook| type_into(workbook, cell("B3"), "12.5"));
    assert_eq!(
        user.lines(),
        [
            "ActiveCell.FormulaR1C1 = \"Total\"",
            "Range(\"B2\").Select",
            "ActiveCell.FormulaR1C1 = \"=R[-1]C[-1]&\"\"!\"\"\"",
            "Range(\"B3\").Select",
            "ActiveCell.FormulaR1C1 = \"12.5\"",
        ]
    );
}

#[test]
fn formats_are_blocks() {
    let mut user = User::with_list();
    let sheet = user.sheet();
    user.select("A1:C1");
    user.edit("Font", |workbook| {
        let change = StyleChange { bold: Some(true), ..StyleChange::default() };
        workbook.format(sheet, &[at("A1:C1")], &change)
    });
    user.edit("Fill", |workbook| {
        let change = StyleChange { fill: Some(Fill::solid(Color::rgb(0xFF_FF00))), ..StyleChange::default() };
        workbook.format(sheet, &[at("A1:C1")], &change)
    });
    user.edit("Borders", |workbook| {
        let border = Border::new(BorderStyle::Thin, Color::Automatic);
        let change =
            StyleChange { bottom: Some(border), horizontal: Some(HorizontalAlignment::Center), ..StyleChange::default() };
        workbook.format(sheet, &[at("A1:C1")], &change)
    });
    user.edit("Number Format", |workbook| {
        let change = StyleChange { number_format: Some("#,##0.00".into()), ..StyleChange::default() };
        workbook.format(sheet, &[at("C2:C6")], &change)
    });
    let lines = user.lines();
    assert_eq!(lines[..2], ["Range(\"A1:C1\").Select", "Selection.Font.Bold = True"]);
    assert!(lines.contains(&"With Selection.Interior".to_owned()), "{lines:#?}");
    assert!(lines.contains(&".Color = 65535".to_owned()), "{lines:#?}");
    assert!(lines.contains(&"With Selection.Borders(xlEdgeBottom)".to_owned()), "{lines:#?}");
    assert!(lines.contains(&"Selection.HorizontalAlignment = xlCenter".to_owned()), "{lines:#?}");
    assert!(lines.contains(&"Range(\"C2:C6\").NumberFormat = \"#,##0.00\"".to_owned()), "{lines:#?}");
}

#[test]
fn copies_are_pasted() {
    let mut user = User::with_list();
    let sheet = user.sheet();
    user.select("A1:C2");
    let clip = Clip::new(user.document.workbook(), sheet, &[at("A1:C2")], false).unwrap();
    user.recorder.record_copy(Some(false));
    user.select("E1");
    user.edit("Paste", |workbook| workbook.paste(sheet, at("E1"), &clip, PasteOptions::default()).map(drop));
    // The editor selects what was pasted, as the statement does.
    user.select("E1:G2");
    user.select("E5");
    let options = PasteOptions { what: PasteWhat::Values, transpose: true, ..PasteOptions::default() };
    user.document.edit("Paste", |workbook| workbook.paste(sheet, at("E5"), &clip, options).map(drop)).unwrap();
    user.record("Paste", Some(&StepDetails::Paste(options)));
    user.select("E5:F7");
    user.recorder.record_copy(None);
    assert_eq!(
        user.lines(),
        [
            "Range(\"A1:C2\").Select",
            "Selection.Copy",
            "Range(\"E1\").Select",
            "ActiveSheet.Paste",
            "Range(\"E5\").Select",
            "Selection.PasteSpecial Paste:=xlPasteValues, Operation:=xlNone, SkipBlanks:=False, Transpose:=True",
            "Application.CutCopyMode = False",
        ]
    );
}

#[test]
fn rows_and_columns_change() {
    let mut user = User::with_list();
    let sheet = user.sheet();
    user.select("2:3");
    user.edit("Insert Rows", |workbook| workbook.insert_cells(sheet, at("2:3"), Shift::Rows).map(drop));
    user.select("B:B");
    user.edit("Delete Columns", |workbook| workbook.delete_cells(sheet, at("B:B"), Shift::Columns).map(drop));
    user.edit("Column Width", |workbook| {
        workbook.change_columns(sheet, 1, 1, |entry| (entry.size, entry.is_custom_size) = (Some(150.0), true))
    });
    user.select("5:6");
    user.edit("Hide", |workbook| workbook.change_rows(sheet, 4, 5, |entry| entry.is_hidden = true));
    user.edit("Group", |workbook| workbook.change_rows(sheet, 4, 5, |entry| entry.outline_level = 1));
    let lines = user.lines();
    assert_eq!(
        lines[..5],
        [
            "Rows(\"2:3\").Select",
            "Selection.Insert Shift:=xlDown",
            "Columns(\"B:B\").Select",
            "Selection.Delete Shift:=xlToLeft",
            &*lines[4],
        ]
    );
    assert!(lines[4].starts_with("Selection.ColumnWidth = "), "{lines:#?}");
    assert_eq!(lines[5..], ["Rows(\"5:6\").Select", "Selection.EntireRow.Hidden = True", "Selection.Rows.Group"]);
}

#[test]
fn lists_are_sorted_and_filtered() {
    let mut user = User::with_list();
    let sheet = user.sheet();
    let key = SortKey { range: at("C2:C6"), by: SortBy::Value, is_descending: true, custom_list: None };
    let sort = SortState { range: at("A2:C6"), keys: vec![key], case_sensitive: false, by_columns: false };
    let (own, details) = (sort.clone(), StepDetails::Sort(sort));
    user.document.edit("Sort", |workbook| workbook.sort(sheet, &own).map(drop)).unwrap();
    user.record("Sort", Some(&details));
    user.select("A1:C6");
    user.edit("Filter", |workbook| workbook.toggle_filter(sheet, at("A1:C6")).map(drop));
    user.edit("Filter", |workbook| {
        let criteria = FilterCriteria::Values { values: vec!["North".into()], dates: Vec::new(), blanks: false };
        workbook.set_filter(sheet, None, 1, Some(criteria), &CalculationEnvironment::default()).map(drop)
    });
    user.edit("Filter", |workbook| {
        let condition = FilterCondition { operator: ComparisonOperator::GreaterThan, value: "50".into() };
        let criteria = FilterCriteria::Custom { conditions: vec![condition], all: true };
        workbook.set_filter(sheet, None, 2, Some(criteria), &CalculationEnvironment::default()).map(drop)
    });
    let lines = user.lines();
    assert!(lines.iter().any(|line| line.ends_with(".Sort.SortFields.Clear")), "{lines:#?}");
    assert_eq!(
        lines[lines.len() - 3..],
        [
            "Selection.AutoFilter",
            "Selection.AutoFilter Field:=2, Criteria1:=Array(\"North\"), Operator:=xlFilterValues",
            "Selection.AutoFilter Field:=3, Criteria1:=\">50\"",
        ]
    );
}

#[test]
fn worksheets_come_and_go() {
    let mut user = User::with_list();
    user.edit("Insert Sheet", |workbook| {
        let id = workbook.insert_sheet(1, "Sheet2")?;
        workbook.active_sheet = id;
        Ok(())
    });
    user.edit("Rename Sheet", |workbook| Ok(workbook.rename_sheet(SheetId(2), "Summary")?));
    user.edit("Move Sheet", |workbook| workbook.move_sheets(&[SheetId(2)], Some(SheetId(1))));
    user.edit("Tab Color", |workbook| {
        workbook.sheet_mut(SheetId(2)).unwrap().tab_color = Some(Color::rgb(0x00_B050));
        Ok(())
    });
    user.edit("Copy Sheet", |workbook| {
        let copy = workbook.copy_sheet(SheetId(1), 2)?;
        workbook.active_sheet = copy;
        Ok(())
    });
    user.edit("Hide Sheet", |workbook| workbook.set_visibility(SheetId(1), Visibility::Hidden).map(drop));
    user.edit("Unhide Sheet", |workbook| workbook.set_visibility(SheetId(1), Visibility::Visible).map(drop));
    user.edit("Delete Sheet", |workbook| Ok(workbook.remove_sheet(SheetId(1))?));
    let lines = user.lines();
    assert_eq!(
        lines[..3],
        [
            "Sheets.Add After:=Sheets(\"Sheet1\")",
            "Sheets(\"Sheet2\").Name = \"Summary\"",
            "Sheets(\"Summary\").Move Before:=Sheets(\"Sheet1\")",
        ]
    );
    assert!(lines.contains(&"Sheets(\"Sheet1\").Copy After:=Sheets(\"Sheet1\")".to_owned()), "{lines:#?}");
    assert_eq!(lines.last().map(String::as_str), Some("Sheets(\"Sheet1\").Delete"));
}

#[test]
fn rules_have_their_looks() {
    let mut user = User::with_list();
    let sheet = user.sheet();
    user.select("C2:C6");
    user.edit("Conditional Formatting", |workbook| {
        let style = StyleChange {
            font_color: Some(Color::rgb(0x9C_0006)),
            fill: Some(Fill::solid(Color::rgb(0xFF_C7CE))),
            ..StyleChange::default()
        };
        let kind = ConditionKind::Value {
            operator: ComparisonOperator::GreaterThan,
            first: Arc::new(parse_formula("=$C$3").unwrap()),
            second: None,
        };
        let rule = ConditionalFormat { ranges: vec![at("C2:C6")], kind, style, stop_if_true: false, is_pivot: false };
        workbook.add_conditional_format(sheet, rule)
    });
    for kind in [
        ConditionKind::DataBar(Box::new(DataBar { is_gradient: false, ..DataBar::default() })),
        ConditionKind::Top { rank: 3, is_percent: false, is_bottom: true },
        ConditionKind::Formula(Arc::new(parse_formula("=C2>AVERAGE($C$2:$C$6)").unwrap())),
        ConditionKind::Text { condition: TextCondition::BeginsWith, text: "1".into(), formula: None },
    ] {
        user.edit("Conditional Formatting", |workbook| {
            let italic = (!matches!(kind, ConditionKind::DataBar(_))).then_some(true);
            let style = StyleChange { italic, ..StyleChange::default() };
            let rule = ConditionalFormat { ranges: vec![at("C2:C6")], kind, style, stop_if_true: false, is_pivot: false };
            workbook.add_conditional_format(sheet, rule)
        });
    }
    user.edit("Data Validation", |workbook| {
        let validation = DataValidation {
            kind: ValidationKind::List,
            formula1: Some(Arc::new(ferroui_spreadsheet_core::Expression::Text("1,2,3".into()))),
            show_drop_down: true,
            error: "One, two or three".into(),
            ..DataValidation::default()
        };
        workbook.set_validation(sheet, &[at("C2:C6")], Some(validation)).map(drop)
    });
    let lines = user.lines();
    assert_eq!(
        lines[1..3],
        [
            "Selection.FormatConditions.Add Type:=xlCellValue, Operator:=xlGreater, Formula1:=\"=$C$3\"",
            "With Selection.FormatConditions(1).Font",
        ]
    );
}

#[test]
fn links_notes_and_names() {
    let mut user = User::with_list();
    let sheet = user.sheet();
    user.select("A2");
    user.edit("Hyperlink", |workbook| {
        let link = Hyperlink {
            range: at("A2"),
            target: Some("https://example.com/".into()),
            location: None,
            tooltip: Some("Open".into()),
            display: None,
        };
        workbook.set_hyperlink(sheet, link)
    });
    user.edit("Note", |workbook| {
        let text = RichText { text: "Look\nhere".into(), ..RichText::default() };
        workbook.set_comment(sheet, cell("B2"), Some(Comment { text, author: "User".into(), ..Comment::default() }))
    });
    user.edit("Define Name", |workbook| {
        Ok(workbook.set_name(ferroui_spreadsheet_core::DefinedName {
            name: "Sales".into(),
            sheet: None,
            expression: parse_formula("=Sheet1!$C$2:$C$6").unwrap().into(),
            comment: None,
            is_hidden: false,
        })?)
    });
    let lines = user.lines();
    assert_eq!(
        lines[1..],
        [
            "ActiveSheet.Hyperlinks.Add Anchor:=Selection, Address:=\"https://example.com/\", ScreenTip:=\"Open\"",
            "Range(\"B2\").AddComment \"Look\" & vbLf & \"here\"",
            "ActiveWorkbook.Names.Add Name:=\"Sales\", RefersToR1C1:=\"=Sheet1!R2C3:R6C3\"",
        ]
    );
}

#[test]
fn pages_views_and_protection() {
    let mut user = User::with_list();
    let sheet = user.sheet();
    user.edit("Page Setup", |workbook| {
        workbook.change_page(sheet, |page| {
            page.is_landscape = true;
            page.margins[0] = 0.5;
            page.fit_to = Some((1, 0));
            page.header_footer.odd_header = "&CReport&RPage &P".to_owned();
        })
    });
    user.edit("Set Print Area", |workbook| {
        workbook.set_sheet_name(sheet, ferroui_spreadsheet_core::workbook::PRINT_AREA, &[at("A1:C6")])
    });
    user.view(|view| view.zoom = 150);
    user.view(|view| view.show_grid_lines = false);
    user.view(|view| (view.frozen, view.top_left) = ((1, 0), cell("A2")));
    user.edit("Protect Sheet", |workbook| {
        workbook.protect_sheet(sheet, SheetProtection { is_enabled: true, sort: true, ..SheetProtection::default() })
    });
    let lines = user.lines();
    for line in [
        ".Orientation = xlLandscape",
        ".LeftMargin = Application.InchesToPoints(0.5)",
        ".CenterHeader = \"Report\"",
        ".RightHeader = \"Page &P\"",
        ".FitToPagesTall = False",
        "ActiveSheet.PageSetup.PrintArea = \"$A$1:$C$6\"",
        "ActiveWindow.Zoom = 150",
        "ActiveWindow.DisplayGridlines = False",
        ".SplitRow = 1",
        ".FreezePanes = True",
    ] {
        assert!(lines.iter().any(|own| own == line), "{line}: {lines:#?}");
    }
    assert!(lines.last().unwrap().starts_with("ActiveSheet.Protect DrawingObjects:="), "{lines:#?}");
}

#[test]
fn cells_from_the_active_one() {
    let mut user = User::with_list();
    let sheet = user.sheet();
    user.recorder.set_relative(true);
    user.select("E3");
    user.edit("Typing", |workbook| type_into(workbook, cell("E3"), "x"));
    user.select("D2:E3");
    user.edit("Clear", |workbook| workbook.clear(sheet, &[at("D2:E3")], Clear::CONTENTS).map(drop));
    user.edit("Merge Cells", |workbook| workbook.merge(sheet, at("D2:E3"), Merge::Cells).map(drop));
    assert_eq!(
        user.lines(),
        [
            "ActiveCell.Offset(2, 4).Range(\"A1\").Select",
            "ActiveCell.FormulaR1C1 = \"x\"",
            "ActiveCell.Offset(-1, -1).Range(\"A1:B2\").Select",
            "Selection.ClearContents",
            "Selection.Merge",
        ]
    );
}

#[test]
fn undone_steps_are_gone() {
    let mut user = User::with_list();
    let sheet = user.sheet();
    user.select("A7");
    user.edit("Typing", |workbook| type_into(workbook, cell("A7"), "x"));
    user.edit("Fill", |workbook| workbook.fill(sheet, at("A7"), at("A7:A9"), FillMode::Copy).map(drop));
    user.document.undo();
    user.record("", None);
    user.recorder.note("ActiveWorkbook.Save");
    let lines = user.recorder.code();
    assert!(lines.contains("ActiveCell.FormulaR1C1 = \"x\""), "{lines}");
    assert!(!lines.contains("Fill"), "{lines}");
    assert!(lines.ends_with("    ActiveWorkbook.Save\nEnd Sub\n"), "{lines}");
}

#[test]
fn shapes_are_drawn() {
    let mut user = User::with_list();
    user.by("Insert Shape", "ActiveSheet.Shapes.AddShape(msoShapeRectangle, 10, 20, 100, 50).Select");
    user.by(
        "Move",
        "With ActiveSheet.Shapes(1)\n.Left = 20\n.Height = 100\n.Rotation = 30\n.Fill.ForeColor.RGB = vbRed\n\
         .TextFrame2.TextRange.Characters.Text = \"Total\"\nEnd With",
    );
    user.by("Insert Shape", "ActiveSheet.Shapes.AddTextbox(msoTextOrientationHorizontal, 200, 20, 80, 30).Select");
    user.by("Insert Line", "ActiveSheet.Shapes.AddConnector(msoConnectorStraight, 300, 90, 200, 50).Select");
    user.by("Insert Control", "ActiveSheet.Shapes.AddFormControl(xlDropDown, 20, 200, 90, 20).Select");
    user.by(
        "Format Control",
        "With ActiveSheet.Shapes(4).ControlFormat\n.ListFillRange = \"$A$2:$A$6\"\n.LinkedCell = \"$E$1\"\nEnd With",
    );
    user.by("Order", "ActiveSheet.Shapes(1).ZOrder msoBringToFront");
    user.by("Delete", "ActiveSheet.Shapes(1).Delete");
    let lines = user.lines();
    assert_eq!(lines[0], "ActiveSheet.Shapes.AddShape(msoShapeRectangle, 10, 20, 100, 50).Select", "{lines:#?}");
    for line in [
        "ActiveSheet.Shapes(\"Rectangle 1\").IncrementLeft 10",
        "ActiveSheet.Shapes(\"Rectangle 1\").IncrementRotation 30",
        "ActiveSheet.Shapes.AddTextbox(msoTextOrientationHorizontal, 200, 20, 80, 30).Select",
        "ActiveSheet.Shapes.AddConnector(msoConnectorStraight, 300, 90, 200, 50).Select",
        "ActiveSheet.Shapes.AddFormControl(xlDropDown, 20, 200, 90, 20).Select",
        "ActiveSheet.Shapes(\"Rectangle 1\").ZOrder msoBringToFront",
    ] {
        assert!(lines.iter().any(|own| own == line), "{line}: {lines:#?}");
    }
}

#[test]
fn charts_are_made() {
    let mut user = User::with_list();
    user.select("A1:A6,C1:C6");
    user.by("Insert Chart", "ActiveSheet.Shapes.AddChart2(201, xlColumnClustered, 200, 20, 300, 180).Select");
    user.by("Chart Title", "ActiveSheet.ChartObjects(1).Chart.ChartTitle.Text = \"Fruit\"");
    user.by("Chart Type", "ActiveSheet.ChartObjects(1).Chart.ChartType = xlLine");
    user.by(
        "Format",
        "With ActiveSheet.ChartObjects(1).Chart\n.HasLegend = True\n.Axes(xlValue).MaximumScale = 200\n\
         .SeriesCollection(1).Format.Line.ForeColor.RGB = vbRed\n.SeriesCollection(1).HasDataLabels = True\nEnd With",
    );
    user.by(
        "Select Data",
        "With ActiveSheet.ChartObjects(1).Chart.SeriesCollection.NewSeries\n.Name = \"Goal\"\n.Values = \"=Sheet1!$C$2:$C$4\"\nEnd With",
    );
    assert_eq!(
        user.lines(),
        [
            "Range(\"A1:A6,C1:C6\").Select",
            "ActiveSheet.Shapes.AddChart2(-1, xlColumnClustered, 200, 20, 300, 180).Select",
            "ActiveSheet.ChartObjects(\"Chart 1\").Activate",
            "ActiveChart.ChartTitle.Text = \"Fruit\"",
            "ActiveChart.ChartType = xlLine",
            "ActiveChart.HasLegend = True",
            "ActiveChart.FullSeriesCollection(1).HasDataLabels = True",
            "ActiveChart.FullSeriesCollection(1).Format.Line.ForeColor.RGB = RGB(255, 0, 0)",
            "ActiveChart.Axes(xlValue).MaximumScale = 200",
            "ActiveChart.SeriesCollection.NewSeries",
            "ActiveChart.FullSeriesCollection(2).Name = \"Goal\"",
            "ActiveChart.FullSeriesCollection(2).Values = \"=Sheet1!$C$2:$C$4\"",
        ]
    );
}

#[test]
fn pivot_tables_are_arranged() {
    let mut user = User::with_list();
    user.by(
        "Insert PivotTable",
        "ActiveWorkbook.PivotCaches.Create(xlDatabase, \"Sheet1!R1C1:R6C3\").CreatePivotTable \"Sheet1!R1C5\", \"PivotTable1\"",
    );
    user.by("PivotTable", "ActiveSheet.PivotTables(1).PivotFields(\"Product\").Orientation = xlRowField");
    user.by("PivotTable", "ActiveSheet.PivotTables(1).PivotFields(\"Region\").Orientation = xlColumnField");
    user.by("PivotTable", "With ActiveSheet.PivotTables(1)\n.AddDataField .PivotFields(\"Sales\"), \"Total\", xlSum\nEnd With");
    user.by("PivotTable", "ActiveSheet.PivotTables(1).PivotFields(\"Product\").PivotItems(\"Pears\").Visible = False");
    user.by("PivotTable", "ActiveSheet.PivotTables(1).PivotFields(\"Region\").Orientation = xlPageField");
    user.by("PivotTable", "ActiveSheet.PivotTables(1).PivotFields(\"Region\").CurrentPage = \"North\"");
    user.by("PivotTable", "ActiveSheet.PivotTables(1).DataBodyRange.Cells(1, 1).PivotField.Function = xlMax");
    user.by("PivotTable", "ActiveSheet.PivotTables(1).ColumnGrand = False");
    user.select("A1");
    let lines = user.lines();
    assert_eq!(
        lines[lines.len() - 8..],
        [
            "With ActiveSheet.PivotTables(\"PivotTable1\").PivotFields(\"Region\")",
            ".Orientation = xlPageField",
            ".Position = 1",
            "End With",
            "ActiveSheet.PivotTables(\"PivotTable1\").PivotFields(\"Region\").ClearAllFilters",
            "ActiveSheet.PivotTables(\"PivotTable1\").PivotFields(\"Region\").CurrentPage = \"North\"",
            "ActiveSheet.PivotTables(\"PivotTable1\").PivotFields(\"Total\").Function = xlMax",
            "ActiveSheet.PivotTables(\"PivotTable1\").ColumnGrand = False",
        ]
    );
}

#[test]
fn more_steps_do_the_same() {
    // Each of these is done by statements, recorded, and done again by what was recorded.
    for steps in [
        &["ActiveSheet.ListObjects.Add(xlSrcRange, Range(\"A1:C6\"), , xlYes).Name = \"Fruit\"",
          "ActiveSheet.ListObjects(1).ShowTotals = True",
          "ActiveSheet.ListObjects(1).TableStyle = \"TableStyleDark3\"",
          "ActiveSheet.ListObjects(1).Range.AutoFilter Field:=1, Criteria1:=\"=*p*\", Operator:=xlAnd, Criteria2:=\"<>Plums\"",
          "ActiveWorkbook.SlicerCaches.Add2(ActiveSheet.ListObjects(1), \"Region\").Slicers.Add ActiveSheet, , \"Region\", \"Region\", 20, 300, 120, 150"][..],
        &["Range(\"E2\").SparklineGroups.Add Type:=xlSparkColumn, SourceData:=\"C2:C6\"",
          "Range(\"E2\").SparklineGroups.Item(1).Points.Highpoint.Visible = True",
          "Range(\"E2\").SparklineGroups.Item(1).Axes.Vertical.MinScaleType = xlSparkScaleGroup"],
        &["Range(\"E1:E3\").FormulaArray = \"=C2:C4*2\"",
          "Range(\"F1\").Formula2 = \"=SORT(A2:A6)\"",
          "Range(\"G1\").Value = \"'007\"",
          "Range(\"G2\").Value = DateSerial(2026, 5, 17)",
          "Range(\"A1\").Characters(1, 3).Font.Bold = True"],
        &["Range(\"B1:C6\").Interior.ThemeColor = xlThemeColorAccent2",
          "Range(\"B1:C6\").Interior.TintAndShade = 0.4",
          "Range(\"A1:C6\").Borders.LineStyle = xlContinuous",
          "Range(\"A1:C6\").BorderAround xlDouble, xlThick, 3",
          "Range(\"A1:A6\").Style = \"Good\"",
          "With Range(\"B2:B4\")\n.Orientation = 45\n.IndentLevel = 1\n.WrapText = True\n.Font.Name = \"Arial\"\nEnd With",
          "Rows(3).Interior.Color = vbYellow",
          "Cells.Font.Size = 14"],
        &["Charts.Add2 After:=Sheets(1)",
          "ActiveChart.ChartTitle.Text = \"Sheet\"",
          "Sheets(1).Activate",
          "Sheets(1).Range(\"A1\").Value = \"Copy\""],
        &["Range(\"A1:C6\").Subtotal GroupBy:=1, Function:=xlSum, TotalList:=Array(3)",
          "ActiveSheet.Outline.ShowLevels 2",
          "Rows(4).RowHeight = 40",
          "Columns(2).AutoFit",
          "ActiveSheet.Scenarios.Add \"Best\", Range(\"C2\"), Array(\"200\")",
          "ActiveWorkbook.Names.Add \"Rate\", \"=0.19\"",
          "ActiveWorkbook.Names(\"Rate\").Delete"],
    ] {
        let mut user = User::with_list();
        for step in steps {
            user.by("Step", step);
        }
        user.lines();
    }
}
