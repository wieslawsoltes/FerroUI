//! Calculation: what formulas result in, and which of them a change affects.

mod calculator;
mod criteria;
mod evaluate;
mod functions;
mod graph;
mod value;

pub use calculator::{Calculator, Recalculation};
pub use evaluate::{evaluate, Environment, Evaluator, Lambda};
pub(crate) use functions::file_prefix;
pub(crate) use functions::with_intersections;
pub use functions::{can_be_array, can_be_array_with, function_names, is_known_function, legacy_form};
pub use value::{compare, AreaRef, Array, Value};
