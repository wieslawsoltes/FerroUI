//! Statements for the commands that change many cells at once, by the name that a step has for undo.

use super::text::{constant, flag, number, quoted};
use super::{Scene, Statement, StepDetails};
use ferroui_spreadsheet_core::edit::{FindOptions, LookIn, PasteOperation, PasteOptions, PasteWhat};
use ferroui_spreadsheet_core::filter::{SortBy, SortState};
use ferroui_spreadsheet_core::{CellRef, CellValue, RangeRef, SheetId, Worksheet};

/// The statements that the step could be. The one that comes nearest to it is written.
pub(super) fn proposals(scene: &Scene<'_>) -> Vec<Statement> {
    let Some((old, new)) = scene.active() else { return Vec::new() };
    let id = old.id;
    let selected = scene.selected(old);
    let selection = scene.places.selection(id, &selected);
    let of =
        |members: &[&str]| -> Vec<Statement> { members.iter().map(|member| vec![format!("{selection}.{member}")]).collect() };
    let is_rows = selected.iter().all(RangeRef::is_whole_rows);
    let is_columns = selected.iter().all(RangeRef::is_whole_columns);
    match scene.step.name {
        "Insert Rows" if is_rows => of(&["Insert Shift:=xlDown"]),
        "Insert Rows" => of(&["EntireRow.Insert", "Insert Shift:=xlDown"]),
        "Insert Columns" if is_columns => of(&["Insert Shift:=xlToRight"]),
        "Insert Columns" => of(&["EntireColumn.Insert", "Insert Shift:=xlToRight"]),
        "Insert Cells" | "Insert Copied Cells" => {
            of(&["Insert Shift:=xlDown", "Insert Shift:=xlToRight", "EntireRow.Insert", "EntireColumn.Insert"])
        }
        "Delete Rows" if is_rows => of(&["Delete Shift:=xlUp"]),
        "Delete Rows" => of(&["EntireRow.Delete", "Delete Shift:=xlUp"]),
        "Delete Columns" if is_columns => of(&["Delete Shift:=xlToLeft"]),
        "Delete Columns" => of(&["EntireColumn.Delete", "Delete Shift:=xlToLeft"]),
        "Delete Cells" => of(&["Delete Shift:=xlUp", "Delete Shift:=xlToLeft", "EntireRow.Delete", "EntireColumn.Delete"]),
        "Clear" | "Typing" => {
            of(&["ClearContents", "ClearFormats", "ClearComments", "ClearHyperlinks", "FormatConditions.Delete", "Clear"])
        }
        "Merge Cells" => of(&["Merge", "Merge True", "UnMerge"]),
        "Paste" => match scene.step.details {
            Some(StepDetails::Paste(options)) => pasted_with(&selection, options),
            _ => pasted(&selection),
        },
        "Auto Fill" => auto_fill(scene, new, &selection),
        "Fill" => filled(new, &selected, &selection),
        "Flash Fill" => of(&["FlashFill"]),
        "Group" => of(&["Rows.Group", "Columns.Group"]),
        "Ungroup" => of(&["Rows.Ungroup", "Columns.Ungroup"]),
        "Auto Outline" => of(&["AutoOutline"]),
        "Outline Level" => outline_levels(scene, old, new),
        "Remove Duplicates" => without_duplicates(scene, old, &selected),
        "Text to Columns" => text_to_columns(scene, &selection, selected.first().map_or(CellRef::new(0, 0), |range| range.start)),
        "Subtotal" => subtotals(scene, old, new, &selection),
        "Create Names" => named_by_cells(&selection),
        "Sort" => match scene.step.details {
            Some(StepDetails::Sort(sort)) => vec![sorted(scene, new, sort)],
            _ => Vec::new(),
        },
        "Replace" => match scene.step.details {
            Some(StepDetails::Replace { range, options, new }) => vec![replaced(scene, id, *range, options, new)],
            _ => Vec::new(),
        },
        "Goal Seek" => match scene.step.details {
            Some(StepDetails::GoalSeek { formula, goal, changing }) => {
                let cell = |cell: &CellRef| scene.places.range(&[RangeRef::cell(*cell)]);
                vec![vec![format!("{}.GoalSeek Goal:={}, ChangingCell:={}", cell(formula), number(*goal), cell(changing))]]
            }
            _ => Vec::new(),
        },
        _ => Vec::new(),
    }
}

impl Scene<'_> {
    /// The active worksheet in both workbooks.
    pub fn active(&self) -> Option<(&Worksheet, &Worksheet)> {
        let id = self.state.active_sheet;
        Some((self.state.sheet(id)?, self.goal.sheet(id)?))
    }

    /// The selected cells of a worksheet.
    pub fn selected(&self, sheet: &Worksheet) -> Vec<RangeRef> {
        if sheet.view.selection.is_empty() {
            return vec![RangeRef::cell(sheet.view.active_cell)];
        }
        sheet.view.selection.clone()
    }
}

/// What can be pasted, the usual first.
const PASTES: [&str; 9] = [
    "xlPasteValues",
    "xlPasteFormulas",
    "xlPasteFormats",
    "xlPasteValuesAndNumberFormats",
    "xlPasteFormulasAndNumberFormats",
    "xlPasteAllExceptBorders",
    "xlPasteColumnWidths",
    "xlPasteComments",
    "xlPasteValidation",
];

/// The statement for the choices of the user.
fn pasted_with(selection: &str, options: &PasteOptions) -> Vec<Statement> {
    let what = match options.what {
        PasteWhat::Links => return vec![vec!["ActiveSheet.Paste Link:=True".to_owned()]],
        PasteWhat::All => "xlPasteAll",
        PasteWhat::AllExceptBorders => "xlPasteAllExceptBorders",
        PasteWhat::Formulas => "xlPasteFormulas",
        PasteWhat::FormulasAndNumberFormats => "xlPasteFormulasAndNumberFormats",
        PasteWhat::Values | PasteWhat::ValuesAndFormats => "xlPasteValues",
        PasteWhat::ValuesAndNumberFormats => "xlPasteValuesAndNumberFormats",
        PasteWhat::Formats => "xlPasteFormats",
        PasteWhat::Comments => "xlPasteComments",
        PasteWhat::Validations => "xlPasteValidation",
        PasteWhat::ColumnWidths => "xlPasteColumnWidths",
    };
    let operation = match options.operation {
        PasteOperation::None => "xlNone",
        PasteOperation::Add => "xlPasteSpecialOperationAdd",
        PasteOperation::Subtract => "xlPasteSpecialOperationSubtract",
        PasteOperation::Multiply => "xlPasteSpecialOperationMultiply",
        PasteOperation::Divide => "xlPasteSpecialOperationDivide",
    };
    let special = |what: &str| {
        let (skips, transposes) = (flag(options.skip_blanks), flag(options.transpose));
        format!("{selection}.PasteSpecial Paste:={what}, Operation:={operation}, SkipBlanks:={skips}, Transpose:={transposes}")
    };
    if *options == PasteOptions::default() {
        return vec![vec!["ActiveSheet.Paste".to_owned()]];
    }
    let mut lines = vec![special(what)];
    if options.what == PasteWhat::ValuesAndFormats {
        lines.push(special("xlPasteFormats"));
    }
    if options.column_widths {
        lines.insert(0, special("xlPasteColumnWidths"));
    }
    vec![lines]
}

fn pasted(selection: &str) -> Vec<Statement> {
    let special = |what: &str, operation: &str, skips: bool, transposes: bool| {
        vec![format!(
            "{selection}.PasteSpecial Paste:={what}, Operation:={operation}, SkipBlanks:={}, Transpose:={}",
            flag(skips),
            flag(transposes)
        )]
    };
    let mut proposals = vec![vec!["ActiveSheet.Paste".to_owned()]];
    proposals.extend(PASTES.map(|what| special(what, "xlNone", false, false)));
    proposals.push(vec!["ActiveSheet.Paste Link:=True".to_owned()]);
    proposals.extend(["xlPasteAll", "xlPasteValues", "xlPasteFormulas"].map(|what| special(what, "xlNone", false, true)));
    for operation in ["Add", "Subtract", "Multiply", "Divide"].map(|name| format!("xlPasteSpecialOperation{name}")) {
        proposals.extend(["xlPasteAll", "xlPasteValues"].map(|what| special(what, &operation, false, false)));
    }
    proposals.push(special("xlPasteAll", "xlNone", true, false));
    proposals
}

fn auto_fill(scene: &Scene<'_>, new: &Worksheet, selection: &str) -> Vec<Statement> {
    let [target] = scene.selected(new)[..] else { return Vec::new() };
    let target = scene.places.range(&[target]);
    let kinds = [
        "xlFillDefault",
        "xlFillSeries",
        "xlFillCopy",
        "xlFillFormats",
        "xlFillValues",
        "xlFillDays",
        "xlFillWeekdays",
        "xlFillMonths",
        "xlFillYears",
        "xlGrowthTrend",
    ];
    kinds.iter().map(|kind| vec![format!("{selection}.AutoFill Destination:={target}, Type:={kind}")]).collect()
}

fn filled(new: &Worksheet, selected: &[RangeRef], selection: &str) -> Vec<Statement> {
    let mut proposals: Vec<Statement> =
        ["FillDown", "FillRight", "FillUp", "FillLeft"].iter().map(|member| vec![format!("{selection}.{member}")]).collect();
    let Some(range) = selected.first() else { return proposals };
    // The step of a series is the one between its first values.
    for (direction, at) in [("xlColumns", (1, 0)), ("xlRows", (0, 1))] {
        let value = |times: i64| {
            let cell = range.start.offset(at.0 * times, at.1 * times)?;
            match new.cells.value(cell) {
                CellValue::Number(number) => Some(number),
                _ => None,
            }
        };
        let (Some(first), Some(second)) = (value(0), value(1)) else { continue };
        let mut add = |kind: &str, unit: &str, step: f64| {
            let step = number(step);
            proposals.push(vec![format!(
                "{selection}.DataSeries Rowcol:={direction}, Type:={kind}, Date:={unit}, Step:={step}, Trend:=False"
            )]);
        };
        add("xlDataSeriesLinear", "xlDay", second - first);
        if first != 0.0 {
            add("xlGrowth", "xlDay", second / first);
        }
        for unit in ["xlWeekday", "xlMonth", "xlYear"] {
            add("xlChronological", unit, 1.0);
        }
    }
    proposals
}

fn outline_levels(scene: &Scene<'_>, old: &Worksheet, new: &Worksheet) -> Vec<Statement> {
    let sheet = scene.places.sheet(old.id);
    let mut proposals = Vec::new();
    for level in 1..=8 {
        proposals.push(vec![format!("{sheet}.Outline.ShowLevels RowLevels:={level}")]);
        proposals.push(vec![format!("{sheet}.Outline.ShowLevels ColumnLevels:={level}")]);
    }
    for (axis, other, member) in [(&old.rows, &new.rows, "Rows"), (&old.columns, &new.columns, "Columns")] {
        let collapsed = other.spans_in(0, u32::MAX).filter(|(from, _, entry)| entry.is_collapsed != axis.get(*from).is_collapsed);
        let opened = axis.spans_in(0, u32::MAX).filter(|(from, _, entry)| entry.is_collapsed && !other.get(*from).is_collapsed);
        for (at, is_open) in collapsed.map(|(at, _, entry)| (at, !entry.is_collapsed)).chain(opened.map(|(at, ..)| (at, true))) {
            proposals.push(vec![format!("{sheet}.{member}({}).ShowDetail = {}", at + 1, flag(is_open))]);
        }
    }
    proposals
}

fn without_duplicates(scene: &Scene<'_>, old: &Worksheet, selected: &[RangeRef]) -> Vec<Statement> {
    let Some(first) = selected.first() else { return Vec::new() };
    let table = old.table_at(first.start).map(|table| table.range);
    let list = table.unwrap_or_else(|| if first.is_single_cell() { old.region_at(first.start) } else { *first });
    let range = scene.places.cells(old.id, &[list]);
    let columns = list.column_count().min(64);
    let mut keys = vec![(1..=columns).map(|column| column.to_string()).collect::<Vec<_>>().join(", ")];
    keys.extend((1..=columns).filter(|_| columns > 1).map(|column| column.to_string()));
    let mut proposals = Vec::new();
    for key in keys {
        for header in ["xlYes", "xlNo"] {
            proposals.push(vec![format!("{range}.RemoveDuplicates Columns:=Array({key}), Header:={header}")]);
        }
    }
    proposals
}

fn text_to_columns(scene: &Scene<'_>, selection: &str, start: CellRef) -> Vec<Statement> {
    let target = scene.places.range(&[RangeRef::cell(start)]);
    let separators = ["Tab", "Semicolon", "Comma", "Space"];
    let mut proposals = Vec::new();
    for joins in [false, true] {
        for own in separators {
            let list = separators.map(|name| format!("{name}:={}", flag(name == own))).join(", ");
            proposals.push(vec![format!(
                "{selection}.TextToColumns Destination:={target}, DataType:=xlDelimited, TextQualifier:=xlDoubleQuote, \
                 ConsecutiveDelimiter:={}, {list}",
                flag(joins)
            )]);
        }
    }
    proposals
}

/// The functions of `SUBTOTAL` by their numbers.
const SUMMARIES: [(u32, &str); 11] = [
    (9, "xlSum"),
    (3, "xlCount"),
    (1, "xlAverage"),
    (4, "xlMax"),
    (5, "xlMin"),
    (6, "xlProduct"),
    (2, "xlCountNums"),
    (7, "xlStDev"),
    (8, "xlStDevP"),
    (10, "xlVar"),
    (11, "xlVarP"),
];

fn subtotals(scene: &Scene<'_>, old: &Worksheet, new: &Worksheet, selection: &str) -> Vec<Statement> {
    let mut proposals = vec![vec![format!("{selection}.RemoveSubtotal")]];
    let list = old.region_at(old.view.active_cell);
    let (mut totals, mut function) = (Vec::new(), None);
    new.cells.for_each_formula(RangeRef::ALL, |cell, formula| {
        let text = formula.text(cell);
        let Some(arguments) = text.strip_prefix("SUBTOTAL(") else { return };
        let Some(number) = arguments.split(',').next().and_then(|number| number.trim().parse::<u32>().ok()) else { return };
        let column = cell.column.saturating_sub(list.start.column) + 1;
        if !totals.contains(&column) {
            totals.push(column);
        }
        function = function.or(SUMMARIES.iter().find(|(own, _)| *own == number).map(|(_, name)| *name));
    });
    let Some(function) = function else { return proposals };
    totals.sort_unstable();
    let totals = totals.iter().map(u32::to_string).collect::<Vec<_>>().join(", ");
    for group in 1..=list.column_count().min(32) {
        for replaces in [true, false] {
            proposals.push(vec![format!(
                "{selection}.Subtotal GroupBy:={group}, Function:={function}, TotalList:=Array({totals}), Replace:={}, \
                 PageBreaks:=False, SummaryBelowData:={}",
                flag(replaces),
                if scene.goal.sheet(new.id).is_none_or(|sheet| sheet.summary_below) {
                    "xlSummaryBelow"
                } else {
                    "xlSummaryAbove"
                }
            )]);
        }
    }
    proposals
}

fn named_by_cells(selection: &str) -> Vec<Statement> {
    (1..16_u32)
        .map(|sides| {
            let is_on = |side: u32| flag(sides & side != 0);
            vec![format!(
                "{selection}.CreateNames Top:={}, Left:={}, Bottom:={}, Right:={}",
                is_on(1),
                is_on(2),
                is_on(4),
                is_on(8)
            )]
        })
        .collect()
}

/// The statements for a sort: those of a table, of a filter or of the worksheet.
fn sorted(scene: &Scene<'_>, new: &Worksheet, sort: &SortState) -> Statement {
    let sheet = format!("ActiveWorkbook.Worksheets({})", quoted(&new.name));
    let has_list = |filter: &ferroui_spreadsheet_core::filter::AutoFilter| filter.range.contains_range(&sort.range);
    let table = new.tables.iter().find(|table| table.range.contains_range(&sort.range));
    let (object, has_range) = match table {
        Some(table) => (format!("{sheet}.ListObjects({}).Sort", quoted(&table.name)), false),
        None if new.auto_filter.as_deref().is_some_and(has_list) => (format!("{sheet}.AutoFilter.Sort"), false),
        None => (format!("{sheet}.Sort"), true),
    };
    let mut lines = vec![format!("{object}.SortFields.Clear")];
    for key in &sort.keys {
        let on = match &key.by {
            SortBy::Value => "xlSortOnValues",
            SortBy::CellColor(_) => "xlSortOnCellColor",
            SortBy::FontColor(_) => "xlSortOnFontColor",
            SortBy::Icon(_) => "xlSortOnIcon",
        };
        let order = if key.is_descending { "xlDescending" } else { "xlAscending" };
        let custom = key.custom_list.as_ref().map(|list| format!("CustomOrder:={}, ", quoted(list))).unwrap_or_default();
        let add = format!(
            "{object}.SortFields.Add2 Key:={}, SortOn:={on}, Order:={order}, {custom}DataOption:=xlSortNormal",
            scene.places.range(&[key.range])
        );
        match key.by {
            SortBy::CellColor(color) | SortBy::FontColor(color) => {
                let rgb = scene.goal.palette.resolve(color).map_or(0, crate::format::color_number);
                let call = add.replacen("Add2 ", "Add2(", 1);
                lines.push(format!("{call}).SortOnValue.Color = {rgb}"));
            }
            _ => lines.push(add),
        }
    }
    lines.push(format!("With {object}"));
    if has_range {
        lines.push(format!("    .SetRange {}", scene.places.range(&[sort.range])));
        lines.push("    .Header = xlNo".to_owned());
    }
    lines.push(format!("    .MatchCase = {}", flag(sort.case_sensitive)));
    lines.push(format!("    .Orientation = {}", if sort.by_columns { "xlLeftToRight" } else { "xlTopToBottom" }));
    lines.push("    .Apply".to_owned());
    lines.push("End With".to_owned());
    lines
}

fn replaced(scene: &Scene<'_>, sheet: SheetId, range: Option<RangeRef>, options: &FindOptions, new: &str) -> Statement {
    let cells = range.map_or_else(|| "Cells".to_owned(), |range| scene.places.cells(sheet, &[range]));
    debug_assert!(options.look_in != LookIn::Comments, "notes are only searched");
    vec![format!(
        "{cells}.Replace What:={}, Replacement:={}, LookAt:={}, SearchOrder:={}, MatchCase:={}",
        quoted(&options.text),
        quoted(new),
        if options.whole_cell { "xlWhole" } else { "xlPart" },
        constant("XlSearchOrder", if options.by_columns { 2 } else { 1 }),
        flag(options.match_case)
    )]
}
