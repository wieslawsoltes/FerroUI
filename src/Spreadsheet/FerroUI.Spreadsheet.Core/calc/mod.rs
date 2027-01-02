//! Calculation: what formulas result in, and which of them a change affects.

mod calculator;
mod criteria;
mod custom;
mod evaluate;
mod functions;
mod graph;
mod steps;
mod value;

pub use calculator::{Calculator, Recalculation};
pub(crate) use criteria::{Criteria, Pattern};
pub use custom::{CustomCall, CustomFunctions, FunctionSet};
pub(crate) use evaluate::table_area;
pub use evaluate::{areas_of, call_function, evaluate, evaluate_value, CalculationEnvironment, Evaluator, Lambda};
pub(crate) use evaluate::{evaluate_area, fitting_rows};
pub(crate) use functions::file_prefix;
pub(crate) use functions::with_intersections;
pub use functions::{
    can_be_array, can_be_array_with, function_categories, function_help, function_names, help_of, is_known_function, legacy_form,
    FunctionHelp,
};
pub use steps::EvaluationSteps;
pub use value::{compare, AreaRef, Array, Value};
pub(crate) use value::{compare_numbers, compare_texts, number_text, round_to_15_digits, Key, Sum};
