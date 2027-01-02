//! Functions: those of formulas that macros call, and those of macros that formulas call.

use crate::excel::failed;
use crate::{values, Book, Excel};
use ferroui_base::ferro_thread_local;
use ferroui_spreadsheet_core::calc::{self, CustomCall, CustomFunctions, FunctionSet};
use ferroui_spreadsheet_core::{CalculationEnvironment, CellRef, ErrorKind, SheetId, Workbook};
use ferroui_visualbasic_host::Macros;
use ferroui_visualbasic_runtime::{Call, CallKind, ClassBuilder, Fault, HostObject, Outcome, Value};
use rustc_hash::FxHashMap;
use std::cell::RefCell;
use std::rc::{Rc, Weak};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

/// The workbook as it is while a formula calls a function.
pub(crate) struct Evaluating {
    pub book: Rc<dyn Book>,
    pub workbook: Workbook,
    pub environment: CalculationEnvironment,
    /// The cell of the formula: `Application.Caller`.
    pub cell: (SheetId, CellRef),
}

/// The functions of the macros of a workbook, for the thread that runs them. A calculation can be
/// sent to another thread, so a [`FunctionSet`] only knows the number of an entry.
struct Entry {
    excel: Excel,
    book: u64,
    macros: Weak<Macros>,
}

ferro_thread_local! {
    static KNOWN: RefCell<FxHashMap<u64, Entry>> = RefCell::default();
}

static NEXT: AtomicU64 = AtomicU64::new(1);

/// Keeps the functions of a workbook known. Without it, formulas do not find them any more.
pub struct Registration(u64);

impl Drop for Registration {
    fn drop(&mut self) {
        // The thread may be at its end.
        let _ = KNOWN.try_with(|known| known.borrow_mut().remove(&self.0));
    }
}

impl Registration {
    /// The functions for the calculation of the workbook.
    pub fn functions(&self) -> FunctionSet {
        FunctionSet::new(Arc::new(MacroFunctions { number: self.0 }))
    }
}

impl Excel {
    /// Lets formulas of a workbook call the functions of its macros.
    pub fn register_functions(&self, book: &Rc<dyn Book>, macros: &Rc<Macros>) -> Registration {
        let number = NEXT.fetch_add(1, Ordering::Relaxed);
        let entry = Entry { excel: self.clone(), book: book.id(), macros: Rc::downgrade(macros) };
        KNOWN.with(|known| known.borrow_mut().insert(number, entry));
        Registration(number)
    }
}

struct MacroFunctions {
    number: u64,
}

impl MacroFunctions {
    fn with<T>(&self, work: impl FnOnce(&Excel, u64, &Rc<Macros>) -> T) -> Option<T> {
        let (excel, book, macros) = KNOWN.with(|known| {
            let known = known.borrow();
            let entry = known.get(&self.number)?;
            Some((entry.excel.clone(), entry.book, entry.macros.upgrade()?))
        })?;
        Some(work(&excel, book, &macros))
    }
}

impl CustomFunctions for MacroFunctions {
    fn name(&self, name: &str) -> Option<Arc<str>> {
        let folded = name.to_lowercase();
        let found = self.with(|_, _, macros| {
            macros.is_enabled().then(|| macros.functions().get(&*folded).map(|name| Arc::from(&**name))).flatten()
        });
        found.flatten()
    }

    fn call(&self, call: &CustomCall<'_>) -> calc::Value {
        let called = self.with(|excel, book, macros| -> Outcome<calc::Value> {
            let book = excel.book(book).ok_or_else(|| Fault::error(91))?;
            // The workbook is lent to the calculation, so the function gets a copy, which is cheap.
            let evaluating = Evaluating {
                book: book.clone(),
                workbook: call.workbook.clone(),
                environment: CalculationEnvironment::default(),
                cell: (call.sheet, call.cell),
            };
            let outer = excel.0.evaluating.borrow_mut().replace(evaluating);
            let arguments = call.arguments.iter().map(|value| match value {
                calc::Value::Missing => Value::Missing,
                calc::Value::Area(area) => excel.range_object(&book, area.sheet, vec![area.range]).into(),
                calc::Value::Areas(areas) => match areas.first() {
                    Some(first) => excel.range_object(&book, first.sheet, areas.iter().map(|area| area.range).collect()).into(),
                    None => Value::Error(2023),
                },
                other => values::result(other),
            });
            let arguments = arguments.collect();
            let result = macros.call_function(call.name, arguments).and_then(|value| match &value {
                // A function that gives a range gives its cells.
                Value::Object(Some(object)) => match object.downcast::<crate::range::Range>() {
                    Some(range) => range.to_argument(excel),
                    None => Ok(ErrorKind::Value.into()),
                },
                Value::Empty => Ok(0.0.into()),
                Value::Array(array) => {
                    let (rows, columns) = values::table_size(array);
                    Ok(calc::Array::from_fn(rows, columns, |row, column| {
                        let value = values::table_value(array, rows, row, column);
                        value.as_ref().map_or(ErrorKind::Value.into(), values::cell_value)
                    })
                    .into())
                }
                other => Ok(values::cell_value(other).into()),
            });
            *excel.0.evaluating.borrow_mut() = outer;
            result
        });
        match called {
            Some(Ok(value)) => value,
            _ => ErrorKind::Value.into(),
        }
    }

    fn names(&self) -> Vec<Arc<str>> {
        self.with(|_, _, macros| macros.functions().values().map(|name| Arc::from(&**name)).collect()).unwrap_or_default()
    }
}

/// Calls a function of formulas with the arguments of a macro.
fn call_formula_function(call: &mut Call<'_>, excel: &Excel, name: &str, parameters: usize) -> Outcome {
    let mut given: Vec<Value> = (0..call.count().min(parameters)).map(|at| call.argument(at).clone()).collect();
    // The last parameter takes all arguments that are left.
    if call.count() > parameters {
        given.extend(call.list(parameters));
    }
    let mut arguments = Vec::with_capacity(given.len());
    for value in given {
        arguments.push(values::argument(call.machine, &value, excel)?);
    }
    while arguments.last().is_some_and(calc::Value::is_missing) {
        arguments.pop();
    }
    let book = excel.active_book()?;
    let environment = crate::reference::environment_of(excel, &book)?;
    let result = excel.settled(call.machine, &book, |workbook| {
        calc::call_function(workbook, &environment, workbook.active_sheet, name, arguments)
    })?;
    if let calc::Value::Area(area) = result {
        return Ok(excel.range_object(&book, area.sheet, vec![area.range]).into());
    }
    Ok(values::result(&result))
}

/// The functions that macros know, by the names that they have there: `Norm_Dist` for `NORM.DIST`.
const FUNCTIONS: &str = include_str!("functions.txt");

/// Adds the functions of formulas as methods. Those of `WorksheetFunction` raise an error where the
/// function gives one; those of the application give it as a value.
pub(crate) fn add_functions<T: HostObject>(class: &mut ClassBuilder<'_, T>, excel_of: fn(&T) -> &Excel, raises: bool) {
    let known: FxHashMap<String, &'static str> =
        calc::function_names().into_iter().map(|name| (name.replace('.', "_").to_lowercase(), name)).collect();
    for in_code in FUNCTIONS.lines() {
        if class.has(in_code) {
            continue;
        }
        let Some(name) = known.get(&in_code.to_lowercase()).copied() else { continue };
        let list = calc::help_of(name).map(|help| help.arguments).unwrap_or_default();
        let mut parameters: Vec<String> = Vec::new();
        for argument in list.split(',').map(str::trim).filter(|one| !one.is_empty()) {
            if argument.contains(['…', '.']) {
                break;
            }
            let is_optional = argument.starts_with('[') || argument.ends_with(']');
            let plain: String = argument.chars().filter(|sign| sign.is_alphanumeric() || *sign == '_').collect();
            if plain.is_empty() {
                break;
            }
            parameters.push(if is_optional { format!("[{plain}]") } else { plain });
        }
        let count = parameters.len();
        parameters.push("ParamArray More".into());
        let signature = format!("{in_code}({}) As Variant", parameters.join(", "));
        class.member(CallKind::Method, signature, move |call| {
            let this = call.this.clone().ok_or_else(|| Fault::error(91))?;
            let excel = excel_of(this.downcast::<T>().ok_or_else(|| Fault::error(438))?).clone();
            let value = call_formula_function(call, &excel, name, count)?;
            if raises && matches!(value, Value::Error(_)) {
                return Err(failed(format!("Unable to get the {in_code} property of the WorksheetFunction class")));
            }
            Ok(value)
        });
        if !raises {
            class.is_hidden();
        }
    }
}
