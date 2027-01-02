//! `Application` and `WorksheetFunction`.

use crate::excel::{failed, KeyMacro, Timer};
use crate::range::{self, Range};
use crate::sheets::{Sheets, SheetsKind};
use crate::windows::{self, Windows};
use crate::{calls, reference, values, workbook, Book, Excel};
use ferroui_spreadsheet_core::formula::{r1c1_to_a1, Area, Reference};
use ferroui_spreadsheet_core::workbook::CalculationMode;
use ferroui_spreadsheet_core::{parse_formula, CellRef, Expression, RangeRef, StyleId};
use ferroui_visualbasic_host::{parse_macro_name, FileDialog, FileFilter, FileRequest, FileRequestKind, Prompt};
use ferroui_visualbasic_runtime::{
    Call, ClassBuilder, Connections, Fault, HostObject, Library, Machine, Object, Outcome, Request, Text, Value,
};
use std::rc::Rc;

/// `Application`
pub(crate) struct Application(pub Excel);

impl HostObject for Application {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "Application")
    }

    fn is(&self, other: &dyn HostObject) -> bool {
        other.class() == self.class()
    }

    fn connections(&self) -> Option<&Connections> {
        Some(&self.0 .0.connections)
    }
}

/// `WorksheetFunction`
pub(crate) struct WorksheetFunction(pub Excel);

impl HostObject for WorksheetFunction {
    fn class(&self) -> (&'static str, &'static str) {
        ("Excel", "WorksheetFunction")
    }
}

/// The object of the application.
pub(crate) fn object(excel: &Excel) -> Object {
    Object::new(Application(excel.clone()))
}

/// The workbook whose macro runs.
pub(crate) fn home_of(machine: &Machine) -> Option<Rc<dyn Book>> {
    let object = machine.environment().global_object("Excel", "Workbook")?;
    object.downcast::<workbook::WorkbookObject>().map(|own| own.book.clone())
}

impl Application {
    fn active(&self) -> Outcome<(Rc<dyn Book>, ferroui_spreadsheet_core::SheetId)> {
        let book = self.0.active_book()?;
        let sheet = self.0.read(&book, |workbook| workbook.active_sheet)?;
        Ok((book, sheet))
    }

    fn active_cells(&self) -> Outcome<Range> {
        let (book, sheet) = self.active()?;
        Ok(Range::new(&self.0, &book, sheet, vec![RangeRef::ALL]))
    }

    fn sheets(&self, kind: SheetsKind) -> Outcome {
        Ok(Object::new(Sheets::new(&self.0, &self.0.active_book()?, kind)).into())
    }

    /// `Run(Macro, Arguments…)`
    fn run(&self, call: &mut Call<'_>) -> Outcome {
        let arguments: Vec<Value> = call.list(1).to_vec();
        let name = parse_macro_name(&call.string(0)?);
        let arguments = if arguments.is_empty() { name.arguments } else { arguments };
        let other = match &name.document {
            Some(document) => {
                let found = self.0 .0.host.books().into_iter().find(|book| book.name().eq_ignore_ascii_case(document));
                Some(found.ok_or_else(|| cannot_run(&name.name))?)
            }
            None => None,
        };
        let home = home_of(call.machine);
        let is_own = other.as_ref().is_none_or(|book| home.as_ref().is_some_and(|home| home.id() == book.id()));
        if is_own {
            if let Some(planned) = call.machine.plan_named(&name.name, arguments.clone()) {
                return Err(Fault::after(vec![planned], |_, mut finished| {
                    Ok(finished.pop().map(|last| last.result).unwrap_or_default())
                }));
            }
        }
        // A macro of another workbook runs at once.
        for book in other.map_or_else(|| self.0 .0.host.books(), |book| vec![book]) {
            let Some(macros) = book.macros() else { continue };
            if home.as_ref().is_some_and(|home| home.id() == book.id()) {
                continue;
            }
            if macros.compilation().program.procedure_named(&name.name).is_some() {
                return macros.call_function(&name.name, arguments);
            }
        }
        Err(cannot_run(&name.name))
    }

    /// `Union` and `Intersect`
    fn joined(&self, call: &mut Call<'_>, is_union: bool) -> Outcome {
        let mut ranges = Vec::new();
        for value in [call.argument(0).clone(), call.argument(1).clone()].into_iter().chain(call.list(2).to_vec()) {
            match value {
                Value::Missing => {}
                Value::Object(Some(object)) => {
                    ranges.push(object.downcast::<Range>().cloned().ok_or_else(Fault::mismatch)?);
                }
                _ => return Err(Fault::argument()),
            }
        }
        let first = ranges.first().ok_or_else(Fault::argument)?.clone();
        let is_apart = |other: &Range| other.sheet != first.sheet || other.book.id() != first.book.id();
        if ranges.iter().any(is_apart) {
            let name = if is_union { "Union" } else { "Intersect" };
            return Err(failed(format!("Method '{name}' of object '_Application' failed")));
        }
        let mut areas = first.areas()?;
        for other in &ranges[1..] {
            let others = other.areas()?;
            if is_union {
                for area in others {
                    if !areas.iter().any(|own| own.contains_range(&area)) {
                        areas.push(area);
                    }
                }
            } else {
                areas = areas.iter().flat_map(|own| others.iter().filter_map(|area| own.intersection(area))).collect();
            }
        }
        if is_union {
            areas = range::joined(areas);
        }
        Ok(if areas.is_empty() { Value::NOTHING } else { Object::new(first.with(areas)).into() })
    }

    /// `Goto([Reference], [Scroll])`
    fn go_to(&self, call: &mut Call<'_>) -> Outcome<()> {
        let range = match call.argument(0) {
            Value::Object(_) => range::range_argument(call, 0, &self.0)?,
            Value::Missing => return Ok(()),
            _ => {
                let text = call.string(0)?;
                let (book, sheet) = self.active()?;
                // A text has its references as `R1C1`, or is a name.
                let found = reference::cells_named(&self.0, &book, sheet, &r1c1_to_a1(&format!("={text}"), CellRef::new(0, 0)))?;
                let (sheet, areas) = found.ok_or_else(|| failed("Reference is not valid."))?;
                Range::new(&self.0, &book, sheet, areas)
            }
        };
        let scrolls = call.flag_or(1, false)?;
        range.go_to(call.machine, scrolls)
    }

    /// `InputBox(Prompt, [Title], [Default], …, [Type])`
    fn ask(&self, call: &mut Call<'_>) -> Outcome {
        let (text, kind) = (call.string(0)?, call.long_or(7, 2)?);
        let title = call.optional_text(1)?.map_or_else(|| "Input".to_owned(), |text| text.to_str());
        let usual = match call.argument(2) {
            Value::Object(Some(object)) => match object.downcast::<Range>() {
                Some(range) => range.address()?,
                None => String::new(),
            },
            Value::Missing => String::new(),
            _ => call.string(2)?,
        };
        Err(question(self.0.clone(), (text, title, usual), kind))
    }
}

/// A question whose answer has to be of one of the types that the bits of `kind` name.
fn question(excel: Excel, (text, title, usual): (String, String, String), kind: i32) -> Fault {
    let parts = (text.clone(), title.clone(), usual.clone());
    let mut prompt = Prompt::new(text, title, move |answer| {
        let Some(answer) = answer else { return Ok(Value::FALSE) };
        match answer_of(&excel, answer.trim(), kind) {
            Some(value) => Ok(value),
            // It asks again until the answer fits.
            None => Err(question(excel.clone(), parts.clone(), kind)),
        }
    });
    prompt.usual = usual;
    prompt.takes_places = kind & 8 != 0;
    prompt.ask()
}

fn answer_of(excel: &Excel, answer: &str, kind: i32) -> Option<Value> {
    let book = excel.active_book().ok()?;
    let sheet = excel.read(&book, |workbook| workbook.active_sheet).ok()?;
    let plain = answer.trim_start_matches('=');
    if kind & 8 != 0 {
        if let Ok(Some((sheet, areas))) = reference::cells_named(excel, &book, sheet, plain) {
            return Some(excel.range_object(&book, sheet, areas).into());
        }
        if kind == 8 {
            return None;
        }
    }
    if kind & 4 != 0 {
        if let Some(flag) = [("TRUE", true), ("FALSE", false)].iter().find(|(name, _)| name.eq_ignore_ascii_case(plain)) {
            return Some(Value::Boolean(flag.1));
        }
    }
    if kind & 1 != 0 {
        if let Ok(number) = plain.parse::<f64>() {
            return Some(Value::Double(number));
        }
        if answer.starts_with('=') || kind == 1 {
            let result = reference::evaluate(excel, &book, sheet, answer).ok()?;
            if let Value::Double(number) = values::result(&result) {
                return Some(Value::Double(number));
            }
        }
    }
    if kind & 64 != 0 && answer.starts_with(['{', '=']) {
        let result = reference::evaluate(excel, &book, sheet, answer).ok()?;
        return Some(values::result(&result));
    }
    // A formula is a text, and a text is what was typed.
    if kind & 2 != 0 || kind == 0 {
        return Some(Value::text(answer));
    }
    None
}

fn cannot_run(name: &str) -> Fault {
    failed(format!(
        "Cannot run the macro '{name}'. The macro may not be available in this workbook or all macros may be disabled."
    ))
}

/// `ConvertFormula(Formula, FromReferenceStyle, [ToReferenceStyle], [ToAbsolute], [RelativeTo])`
fn convert_formula(call: &mut Call<'_>) -> Outcome {
    const R1C1: i32 = -4150;
    let text = call.string(0)?;
    let from = call.long(1)?;
    let to = call.long_or(2, from)?;
    let base = match call.argument(4) {
        Value::Object(Some(object)) => object.downcast::<Range>().ok_or_else(Fault::mismatch)?.corner()?,
        _ => CellRef::new(0, 0),
    };
    let source = if from == R1C1 { r1c1_to_a1(&text, base) } else { text.clone() };
    let expression = parse_formula(&source).map_err(|_| Fault::argument())?;
    let expression = match call.long_or(3, 0)? {
        kind @ 1..=4 => {
            let (is_row, is_column) = (kind == 1 || kind == 2, kind == 1 || kind == 3);
            expression.map(&mut |part| {
                let Expression::Reference(own) = part else { return None };
                Some(Expression::Reference(Reference { area: with_marks(&own.area, is_row, is_column), ..own.clone() }))
            })
        }
        _ => expression,
    };
    let result = if to == R1C1 { expression.to_r1c1(base) } else { expression.to_string() };
    Ok(Value::text(if text.trim_start().starts_with('=') { format!("={result}") } else { result }))
}

/// The same cells with other marks for rows and columns that stay.
fn with_marks(area: &Area, is_row: bool, is_column: bool) -> Area {
    let mut area = *area;
    match &mut area {
        Area::Cell { row, column } => (row.is_absolute, column.is_absolute) = (is_row, is_column),
        Area::Range { first, last } => {
            for (row, column) in [first, last] {
                (row.is_absolute, column.is_absolute) = (is_row, is_column);
            }
        }
        Area::Rows(first, last) => (first.is_absolute, last.is_absolute) = (is_row, is_row),
        Area::Columns(first, last) => (first.is_absolute, last.is_absolute) = (is_column, is_column),
    }
    area
}

/// What `International` tells of the language, which is always that of the United States.
fn international(index: i32) -> Outcome {
    Ok(match index {
        1 | 2 => Value::Double(1.0),
        3 => Value::text("."),
        4 | 5 | 14 => Value::text(","),
        6 => Value::text("R"),
        7 => Value::text("C"),
        8 => Value::text("r"),
        9 => Value::text("c"),
        10 => Value::text("["),
        11 => Value::text("]"),
        12 => Value::text("{"),
        13 => Value::text("}"),
        15 => Value::text(";"),
        16 => Value::text("@"),
        17 => Value::text("/"),
        18 => Value::text(":"),
        19 => Value::text("y"),
        20 => Value::text("m"),
        21 => Value::text("d"),
        22 => Value::text("h"),
        23 => Value::text("m"),
        24 => Value::text("s"),
        25 => Value::text("$"),
        26 => Value::text("General"),
        27 | 29 => Value::Double(2.0),
        28 => Value::Double(0.0),
        30 | 31 => Value::Double(3.0),
        32 => Value::Double(0.0),
        33 | 34 | 35 | 36 | 41 | 42 | 45 => Value::FALSE,
        37 | 38 | 39 | 40 | 43 | 44 => Value::TRUE,
        _ => return Err(failed("Method 'International' of object '_Application' failed")),
    })
}

const GOTO: &str = "Goto([Reference], [Scroll])";
const INPUT_BOX: &str = "InputBox(Prompt As String, [Title], [Default], [Left], [Top], [HelpFile], [HelpContextID], \
                         [Type]) As Variant";
const CONVERT: &str = "ConvertFormula(Formula, FromReferenceStyle As XlReferenceStyle, [ToReferenceStyle], [ToAbsolute], \
                       [RelativeTo]) As Variant";

fn add_active(class: &mut ClassBuilder<'_, Application>) {
    class
        .get("Workbooks As Workbooks", |_, this| Ok(Object::new(workbook::Workbooks(this.0.clone())).into()))
        .get("ActiveWorkbook As Workbook", |_, this| {
            Ok(this.0.active_book().map_or(Value::NOTHING, |book| this.0.book_object(&book).into()))
        })
        .get("ThisWorkbook As Workbook", |call, this| {
            let book = home_of(call.machine).map_or_else(|| this.0.active_book(), Ok)?;
            Ok(this.0.book_object(&book).into())
        })
        .get("ActiveSheet As Object", |_, this| {
            let Ok((book, sheet)) = this.active() else { return Ok(Value::NOTHING) };
            Ok(this.0.sheet_object(&book, sheet).into())
        })
        .get("ActiveCell As Range", |_, this| {
            let Ok((book, sheet)) = this.active() else { return Ok(Value::NOTHING) };
            let cell = this.0.read(&book, |workbook| workbook.sheet(sheet).map(|sheet| sheet.view.active_cell))?;
            let Some(cell) = cell else { return Ok(Value::NOTHING) };
            Ok(this.0.range_object(&book, sheet, vec![RangeRef::cell(cell)]).into())
        })
        .get("ActiveChart As Chart", |_, this| {
            this.active().map_or(Ok(Value::NOTHING), |(book, _)| crate::charts::active_chart(&this.0, &book))
        })
        .get("ActiveWindow As Window", |_, this| {
            Ok(this.0.active_book().map_or(Value::NOTHING, |book| windows::window_object(&this.0, &book).into()))
        })
        .get("Windows As Windows", |_, this| Ok(Object::new(Windows { excel: this.0.clone(), book: None }).into()))
        .get("Selection As Object", |_, this| {
            this.active().map_or(Ok(Value::NOTHING), |(book, _)| Ok(windows::selection(&this.0, &book)?.into()))
        })
        .get("Sheets As Sheets", |_, this| this.sheets(SheetsKind::All))
        .get("Worksheets As Worksheets", |_, this| this.sheets(SheetsKind::Worksheets))
        .get("Charts As Charts", |_, this| this.sheets(SheetsKind::Charts))
        .get("Names As Names", |_, this| {
            let book = this.0.active_book()?;
            Ok(Object::new(crate::names::Names { excel: this.0.clone(), book, sheet: None }).into())
        })
        .get("Cells([RowIndex], [ColumnIndex]) As Range", |call, this| {
            let all = this.active_cells()?;
            Ok(Object::new(if call.has(0) { all.item(call, 0)? } else { all }).into())
        })
        .get("Range(Cell1, [Cell2]) As Range", |call, this| {
            let (book, sheet) = this.active()?;
            Ok(Object::new(range::cells_of(call, 0, &this.0, &book, sheet)?).into())
        })
        .get("Rows([RowIndex]) As Range", |call, this| {
            let rows = this.active_cells()?.whole(true)?;
            Ok(Object::new(if call.has(0) { rows.item(call, 0)? } else { rows }).into())
        })
        .get("Columns([ColumnIndex]) As Range", |call, this| {
            let columns = this.active_cells()?.whole(false)?;
            Ok(Object::new(if call.has(0) { columns.item(call, 0)? } else { columns }).into())
        })
        .get("ThisCell As Range", |_, this| {
            let evaluating = this.0 .0.evaluating.borrow();
            let own = evaluating.as_ref().ok_or_else(|| Fault::error(1004))?;
            Ok(this.0.range_object(&own.book, own.cell.0, vec![RangeRef::cell(own.cell.1)]).into())
        })
        .get("Caller([Index]) As Variant", |_, this| {
            if let Some(own) = &*this.0 .0.evaluating.borrow() {
                return Ok(this.0.range_object(&own.book, own.cell.0, vec![RangeRef::cell(own.cell.1)]).into());
            }
            // The shape that was clicked, where one started the macro.
            Ok(this.0 .0.caller.borrow().as_ref().map_or(Value::Error(2023), |name| Value::text(name.as_str())))
        })
        .get("WorksheetFunction As WorksheetFunction", |_, this| Ok(Object::new(WorksheetFunction(this.0.clone())).into()))
        .get("CommandBars As CommandBars", |_, this| Ok(Object::new(this.0 .0.bars.clone()).into()))
        .get("FileDialog(FileDialogType As MsoFileDialogType) As FileDialog", |call, _| {
            Ok(FileDialog::object(call.long(0)?)?.into())
        });
}

fn add_actions(class: &mut ClassBuilder<'_, Application>) {
    class
        .function("Run(Macro, ParamArray Arguments) As Variant", |call, this| this.run(call))
        .function("Union(Arg1 As Range, Arg2 As Range, ParamArray More) As Range", |call, this| this.joined(call, true))
        .function("Intersect(Arg1 As Range, Arg2 As Range, ParamArray More) As Range", |call, this| this.joined(call, false))
        .method(GOTO, |call, this| this.go_to(call))
        .function("Evaluate(Name) As Variant", |call, this| {
            let (book, sheet) = this.active()?;
            let text = call.string(0)?;
            crate::sheets::evaluate(call.machine, &this.0, &book, sheet, &text)
        })
        .function(INPUT_BOX, |call, this| this.ask(call))
        .function(CONVERT, |call, _| convert_formula(call))
        .function("Wait(Time) As Boolean", |call, _| Err(Fault::ask(Request::Wait(call.date(0)?))))
        .method("Calculate", |call, this| {
            for book in this.0 .0.host.books() {
                this.0.calculate(call.machine, &book, |document| document.calculate())?;
            }
            Ok(())
        })
        .method("CalculateFull", |call, this| {
            for book in this.0 .0.host.books() {
                this.0.calculate(call.machine, &book, |document| document.calculate_all())?;
            }
            Ok(())
        })
        .method("CalculateFullRebuild", |call, this| {
            for book in this.0 .0.host.books() {
                this.0.calculate(call.machine, &book, |document| document.calculate_all())?;
            }
            Ok(())
        })
        .method("CalculateUntilAsyncQueriesDone", |_, _| Ok(()))
        .method("Undo", |_, this| {
            let book = this.0.active_book()?;
            this.0.with(&book, |document| document.undo())?;
            Ok(())
        })
        .method("Repeat", |_, _| Ok(()))
        .method("Quit", |_, this| {
            this.0 .0.host.quit();
            Ok(())
        })
        .method("SendKeys(Keys, [Wait])", |call, _| {
            let keys = call.string(0)?;
            call.machine.environment().clone().send_keys(&keys)
        })
        .method("OnTime(EarliestTime, Procedure As String, [LatestTime], [Schedule])", |call, this| {
            let (at, macro_name) = (call.date(0)?, call.string(1)?);
            let mut timers = this.0 .0.timers.borrow_mut();
            if call.flag_or(3, true)? {
                timers.push(Timer { at, macro_name, book: home_of(call.machine).map(|book| book.id()) });
                return Ok(());
            }
            let is_it = |own: &Timer| (own.at - at).abs() < 1e-6 && own.macro_name.eq_ignore_ascii_case(&macro_name);
            let place = timers.iter().position(is_it);
            timers.remove(place.ok_or_else(|| failed("Method 'OnTime' of object '_Application' failed"))?);
            Ok(())
        })
        .method("OnKey(Key As String, [Procedure])", |call, this| {
            let key = crate::excel::normal_key(&call.string(0)?);
            let name = call.optional_text(1)?.map(|text| text.to_str());
            let mut keys = this.0 .0.keys.borrow_mut();
            keys.retain(|own| own.key != key);
            if let Some(macro_name) = name {
                keys.push(KeyMacro { key, macro_name, book: home_of(call.machine).map(|book| book.id()) });
            }
            Ok(())
        })
        .method("OnUndo(Text As String, Procedure As String)", |_, _| Ok(()))
        .method("OnRepeat(Text As String, Procedure As String)", |_, _| Ok(()))
        .method(MACRO_OPTIONS, |_, _| Ok(()))
        // The function of a formula is calculated when its arguments change, or each time.
        .method("Volatile([Volatile])", |_, _| Ok(()))
        .function("InchesToPoints(Inches As Double) As Double", |call, _| Ok(Value::Double(call.number(0)? * 72.0)))
        .function("CentimetersToPoints(Centimeters As Double) As Double", |call, _| {
            Ok(Value::Double(call.number(0)? * 72.0 / 2.54))
        })
        .function(GET_OPEN, |call, _| {
            let is_several = call.flag_or(4, false)?;
            let kind = if is_several { FileRequestKind::OpenSeveral } else { FileRequestKind::Open };
            let title = call.optional_text(2)?.map_or_else(|| "Open".to_owned(), |text| text.to_str());
            let mut request = FileRequest::new(kind, title, move |chosen| {
                let Some(chosen) = chosen.filter(|chosen| !chosen.is_empty()) else { return Ok(Value::FALSE) };
                if is_several {
                    return Ok(values::list_from_1(chosen.into_iter().map(Value::text).collect()));
                }
                Ok(chosen.into_iter().next().map_or(Value::FALSE, Value::text))
            });
            request.filters = filters_of(call, 0)?;
            request.filter = usize::try_from(call.long_or(1, 1)? - 1).unwrap_or(0);
            Err(request.ask())
        })
        .function(GET_SAVE_AS, |call, _| {
            let title = call.optional_text(3)?.map_or_else(|| "Save As".to_owned(), |text| text.to_str());
            let mut request = FileRequest::new(FileRequestKind::Save, title, |chosen| {
                Ok(chosen.and_then(|chosen| chosen.into_iter().next()).map_or(Value::FALSE, Value::text))
            });
            request.name = call.optional_text(0)?.map(|text| text.to_str()).unwrap_or_default();
            request.filters = filters_of(call, 1)?;
            request.filter = usize::try_from(call.long_or(2, 1)? - 1).unwrap_or(0);
            Err(request.ask())
        });
}

fn filters_of(call: &mut Call<'_>, at: usize) -> Outcome<Vec<FileFilter>> {
    let text = call.optional_text(at)?.map(|text| text.to_str());
    Ok(FileFilter::parse(text.as_deref().unwrap_or("All Files (*.*),*.*")))
}

const MACRO_OPTIONS: &str = "MacroOptions([Macro], [Description], [HasMenu], [MenuText], [HasShortcutKey], [ShortcutKey], \
                             [Category], [StatusBar], [HelpContextID], [HelpFile], [ArgumentDescriptions])";
const GET_OPEN: &str = "GetOpenFilename([FileFilter], [FilterIndex], [Title], [ButtonText], [MultiSelect]) As Variant";
const GET_SAVE_AS: &str = "GetSaveAsFilename([InitialFilename], [FileFilter], [FilterIndex], [Title], [ButtonText]) \
                           As Variant";

fn mode_number(mode: CalculationMode) -> i32 {
    match mode {
        CalculationMode::Automatic => -4105,
        CalculationMode::AutomaticExceptTables => 2,
        CalculationMode::Manual => -4135,
    }
}

fn add_settings(class: &mut ClassBuilder<'_, Application>) {
    class
        .get("ScreenUpdating As Boolean", |_, this| Ok(Value::Boolean(this.0.appearance().screen_updating)))
        .set("ScreenUpdating(Value As Boolean)", |call, this| {
            let is_set = call.flag(0)?;
            this.0.change_appearance(|own| own.screen_updating = is_set);
            Ok(())
        })
        .get("EnableEvents As Boolean", |_, this| Ok(Value::Boolean(this.0 .0.raises_events.get())))
        .set("EnableEvents(Value As Boolean)", |call, this| {
            this.0 .0.raises_events.set(call.flag(0)?);
            Ok(())
        })
        .get("DisplayAlerts As Boolean", |_, this| Ok(Value::Boolean(this.0 .0.shows_alerts.get())))
        .set("DisplayAlerts(Value As Boolean)", |call, this| {
            this.0 .0.shows_alerts.set(call.flag(0)?);
            Ok(())
        })
        .get("StatusBar As Variant", |_, this| {
            Ok(this.0.appearance().status.map_or(Value::FALSE, |text| Value::String(Text::from(text))))
        })
        .set("StatusBar(Value)", |call, this| {
            let text = match call.plain(0)? {
                Value::Boolean(false) => None,
                value => Some(value.to_str()?),
            };
            this.0.change_appearance(|own| own.status = text);
            Ok(())
        })
        .get("Caption As String", |_, this| {
            Ok(Value::text(this.0.appearance().caption.unwrap_or_else(|| "Microsoft Excel".to_owned())))
        })
        .set("Caption(Value As String)", |call, this| {
            let text = call.string(0)?;
            this.0.change_appearance(|own| own.caption = (!text.is_empty()).then_some(text));
            Ok(())
        })
        .get("Cursor As XlMousePointer", |_, this| Ok(Value::Long(this.0.appearance().cursor)))
        .set("Cursor(Value As XlMousePointer)", |call, this| {
            let cursor = call.long(0)?;
            this.0.change_appearance(|own| own.cursor = cursor);
            Ok(())
        })
        .get("Visible As Boolean", |_, this| Ok(Value::Boolean(this.0.appearance().is_visible)))
        .set("Visible(Value As Boolean)", |call, this| {
            let is_set = call.flag(0)?;
            this.0.change_appearance(|own| own.is_visible = is_set);
            Ok(())
        })
        .get("DisplayFormulaBar As Boolean", |_, this| Ok(Value::Boolean(this.0.appearance().shows_formula_bar)))
        .set("DisplayFormulaBar(Value As Boolean)", |call, this| {
            let is_set = call.flag(0)?;
            this.0.change_appearance(|own| own.shows_formula_bar = is_set);
            Ok(())
        })
        .get("DisplayStatusBar As Boolean", |_, this| Ok(Value::Boolean(this.0.appearance().shows_status_bar)))
        .set("DisplayStatusBar(Value As Boolean)", |call, this| {
            let is_set = call.flag(0)?;
            this.0.change_appearance(|own| own.shows_status_bar = is_set);
            Ok(())
        })
        .get("DisplayFullScreen As Boolean", |_, this| Ok(Value::Boolean(this.0.appearance().is_full_screen)))
        .set("DisplayFullScreen(Value As Boolean)", |call, this| {
            let is_set = call.flag(0)?;
            this.0.change_appearance(|own| own.is_full_screen = is_set);
            Ok(())
        })
        .get("CutCopyMode As XlCutCopyMode", |_, this| {
            let clip = this.0 .0.clip.borrow();
            Ok(clip
                .as_ref()
                .filter(|own| own.is_marked)
                .map_or(Value::FALSE, |own| Value::Long(if own.clip.is_cut { 2 } else { 1 })))
        })
        .set("CutCopyMode(Value)", |call, this| {
            if !call.flag(0).unwrap_or(false) {
                this.0 .0.clip.borrow_mut().take();
                this.0 .0.host.copied(None);
            }
            Ok(())
        })
        .get("Calculation As XlCalculation", |_, this| {
            let book = this.0.active_book()?;
            Ok(Value::Long(mode_number(this.0.read(&book, |workbook| workbook.calculation.mode)?)))
        })
        .set("Calculation(Value As XlCalculation)", |call, this| {
            let mode = match call.long(0)? {
                -4135 => CalculationMode::Manual,
                2 => CalculationMode::AutomaticExceptTables,
                _ => CalculationMode::Automatic,
            };
            // It is the same for all workbooks.
            for book in this.0 .0.host.books() {
                this.0.write(&book, |workbook| {
                    workbook.calculation.mode = mode;
                    Ok(())
                })?;
                if mode == CalculationMode::Automatic {
                    this.0.calculate(call.machine, &book, |document| document.calculate())?;
                }
            }
            Ok(())
        })
        .get("CalculationState As XlCalculationState", |_, _| Ok(Value::Long(0)))
        .get("Iteration As Boolean", |_, this| {
            let book = this.0.active_book()?;
            Ok(Value::Boolean(this.0.read(&book, |workbook| workbook.calculation.is_iterative)?))
        })
        .set("Iteration(Value As Boolean)", |call, this| {
            let (book, is_set) = (this.0.active_book()?, call.flag(0)?);
            this.0.write(&book, |workbook| {
                workbook.calculation.is_iterative = is_set;
                Ok(())
            })
        })
        .get("MaxIterations As Long", |_, this| {
            let book = this.0.active_book()?;
            Ok(Value::Long(this.0.read(&book, |workbook| workbook.calculation.iterations)? as i32))
        })
        .set("MaxIterations(Value As Long)", |call, this| {
            let (book, count) = (this.0.active_book()?, call.long(0)?.clamp(1, 32_767));
            this.0.write(&book, |workbook| {
                workbook.calculation.iterations = count as u32;
                Ok(())
            })
        })
        .get("MaxChange As Double", |_, this| {
            let book = this.0.active_book()?;
            Ok(Value::Double(this.0.read(&book, |workbook| workbook.calculation.maximum_change)?))
        })
        .set("MaxChange(Value As Double)", |call, this| {
            let (book, change) = (this.0.active_book()?, call.number(0)?);
            this.0.write(&book, |workbook| {
                workbook.calculation.maximum_change = change;
                Ok(())
            })
        });
}

/// Settings that are read and kept, without an effect here.
const KEPT: [(&str, &str, i32); 33] = [
    ("EnableCancelKey", "XlEnableCancelKey", 1),
    ("Interactive", "Boolean", 1),
    ("AskToUpdateLinks", "Boolean", 1),
    ("AutomationSecurity", "MsoAutomationSecurity", 1),
    ("ReferenceStyle", "XlReferenceStyle", 1),
    ("WindowState", "XlWindowState", -4137),
    ("CellDragAndDrop", "Boolean", 1),
    ("EditDirectlyInCell", "Boolean", 1),
    ("EnableAutoComplete", "Boolean", 1),
    ("EnableAnimations", "Boolean", 1),
    ("EnableSound", "Boolean", 0),
    ("EnableLivePreview", "Boolean", 1),
    ("EnableLargeOperationAlert", "Boolean", 0),
    ("EnableCheckFileExtensions", "Boolean", 1),
    ("DisplayCommentIndicator", "XlCommentDisplayMode", -1),
    ("DisplayFunctionToolTips", "Boolean", 1),
    ("DisplayFormulaAutoComplete", "Boolean", 1),
    ("DisplayInsertOptions", "Boolean", 1),
    ("DisplayPasteOptions", "Boolean", 1),
    ("DisplayRecentFiles", "Boolean", 1),
    ("DisplayScrollBars", "Boolean", 1),
    ("DisplayClipboardWindow", "Boolean", 0),
    ("AlertBeforeOverwriting", "Boolean", 1),
    ("MoveAfterReturn", "Boolean", 1),
    ("MoveAfterReturnDirection", "XlDirection", -4121),
    ("SheetsInNewWorkbook", "Long", 1),
    ("CalculateBeforeSave", "Boolean", 1),
    ("PrintCommunication", "Boolean", 1),
    ("IgnoreRemoteRequests", "Boolean", 0),
    ("UseSystemSeparators", "Boolean", 1),
    ("UserControl", "Boolean", 1),
    ("ShowDevTools", "Boolean", 1),
    ("CopyObjectsWithCells", "Boolean", 1),
];

fn add_facts(class: &mut ClassBuilder<'_, Application>) {
    class
        .get("Name As String", |_, _| Ok(Value::text("Microsoft Excel")))
        .get("_Default As String", |_, _| Ok(Value::text("Microsoft Excel")))
        .is_default()
        .get("Value As String", |_, _| Ok(Value::text("Microsoft Excel")))
        .get("Version As String", |_, _| Ok(Value::text("16.0")))
        .get("Build As Long", |_, _| Ok(Value::Long(17_000)))
        .get("OperatingSystem As String", |_, _| {
            Ok(Value::text(if cfg!(target_os = "macos") { "Macintosh (64-bit) 14.0" } else { "Windows (64-bit) NT 10.00" }))
        })
        .get("UserName As String", |_, this| Ok(Value::text(this.0 .0.host.user_name())))
        .set("UserName(Value As String)", |_, _| Ok(()))
        .get("Ready As Boolean", |_, _| Ok(Value::TRUE))
        .get("PathSeparator As String", |call, _| {
            let files = call.machine.environment().clone();
            Ok(Value::text(files.files().map_or('\\', |files| files.separator()).to_string()))
        })
        .get("DefaultFilePath As String", |call, _| {
            let files = call.machine.environment().clone();
            Ok(Value::text(files.files().map(|files| files.current_folder()).unwrap_or_default()))
        })
        .get("Path As String", |_, _| Ok(Value::text("")))
        .get("DecimalSeparator As String", |_, _| Ok(Value::text(".")))
        .get("ThousandsSeparator As String", |_, _| Ok(Value::text(",")))
        .get("International([Index]) As Variant", |call, _| international(call.long_or(0, 1)?))
        .get("StandardFont As String", |_, this| {
            let book = this.0.active_book()?;
            let style = this.0.read(&book, |workbook| workbook.styles.get(StyleId::default()).clone())?;
            Ok(Value::text(&*style.font.name))
        })
        .get("StandardFontSize As Double", |_, this| {
            let book = this.0.active_book()?;
            let style = this.0.read(&book, |workbook| workbook.styles.get(StyleId::default()).clone())?;
            Ok(Value::Double(style.font.size.0))
        })
        .get("DefaultSaveFormat As XlFileFormat", |_, _| Ok(Value::Long(51)))
        .get("Left As Double", |_, _| Ok(Value::Double(0.0)))
        .get("Top As Double", |_, _| Ok(Value::Double(0.0)))
        .get("Width As Double", |_, this| Ok(Value::Double(this.0.active_book().map_or(960.0, |book| book.window_size().0))))
        .get("Height As Double", |_, this| Ok(Value::Double(this.0.active_book().map_or(540.0, |book| book.window_size().1))))
        .get("UsableWidth As Double", |_, this| {
            Ok(Value::Double(this.0.active_book().map_or(960.0, |book| book.window_size().0)))
        })
        .get("UsableHeight As Double", |_, this| {
            Ok(Value::Double(this.0.active_book().map_or(540.0, |book| book.window_size().1)))
        })
        .get("Hwnd As Long", |_, _| Ok(Value::Long(0)));
}

/// The functions that macros know, by the names they have there: `Norm_Dist` for `NORM.DIST`.
fn add_functions(library: &mut Library) {
    library.class::<WorksheetFunction>("WorksheetFunction", |class| {
        crate::common(class, |this| &this.0, |this| object(&this.0));
        calls::add_functions(class, |this| &this.0, true);
    });
}

pub(crate) fn add(library: &mut Library) {
    library.class::<Application>("Application", |class| {
        crate::common(class, |this| &this.0, |this| object(&this.0));
        add_active(class);
        add_actions(class);
        add_settings(class);
        add_facts(class);
        crate::keep(class, &KEPT, |call| {
            let object = call.this.clone().ok_or_else(|| Fault::error(91))?;
            Ok(object.downcast::<Application>().ok_or_else(|| Fault::error(438))?.0.clone())
        });
        crate::extras::add_to_application(class);
        crate::dialogs::add_to_application(class);
        calls::add_functions(class, |this| &this.0, false);
        class.is_global();
        for event in workbook::application_events() {
            class.event(&event);
        }
        class.event("AfterCalculate");
    });
    add_functions(library);
}
