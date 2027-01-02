//! Functions that an application adds to those of formulas, such as the ones that macros define.

use super::value::Value;
use crate::address::CellRef;
use crate::workbook::Workbook;
use crate::worksheet::SheetId;
use std::fmt;
use std::sync::Arc;

/// Functions that formulas can call beside those that the crate has.
///
/// They are called on the thread that calculates only, while the workbook is borrowed: they get it
/// as it is so far.
pub trait CustomFunctions: Send + Sync {
    /// The name of a function as its author wrote it, if there is one with this name in any case.
    fn name(&self, name: &str) -> Option<Arc<str>>;

    /// What a function results in.
    fn call(&self, call: &CustomCall<'_>) -> Value;

    /// Whether a function has another value each time, and not only after a change of its arguments.
    fn is_volatile(&self, _name: &str) -> bool {
        false
    }

    /// The names of all functions, for the lists of an editor.
    fn names(&self) -> Vec<Arc<str>> {
        Vec::new()
    }
}

/// The call of a custom function.
pub struct CustomCall<'a> {
    pub name: &'a str,
    /// Ranges are [`Value::Area`]; an argument that was left out is [`Value::Missing`].
    pub arguments: &'a [Value],
    pub workbook: &'a Workbook,
    /// The cell that the formula is in.
    pub sheet: SheetId,
    pub cell: CellRef,
}

/// The custom functions that a calculation knows; none by default.
#[derive(Clone, Default)]
pub struct FunctionSet(Option<Arc<dyn CustomFunctions>>);

impl FunctionSet {
    pub fn new(functions: Arc<dyn CustomFunctions>) -> Self {
        Self(Some(functions))
    }

    pub fn get(&self) -> Option<&dyn CustomFunctions> {
        self.0.as_deref()
    }
}

impl fmt::Debug for FunctionSet {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(if self.0.is_some() { "FunctionSet(..)" } else { "FunctionSet(none)" })
    }
}

impl PartialEq for FunctionSet {
    fn eq(&self, other: &Self) -> bool {
        match (&self.0, &other.0) {
            (Some(one), Some(two)) => Arc::ptr_eq(one, two),
            (None, None) => true,
            _ => false,
        }
    }
}
