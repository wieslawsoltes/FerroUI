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
pub use functions::{function_names, is_known_function};
pub use value::{compare, AreaRef, Array, Value};
