//! Utility modules shared by [`ferroui-geometry`](crate) and re-exported by `ferroui-base`.

pub mod math_utilities;
pub mod span_helpers;
mod span_string_tokenizer;

pub use span_string_tokenizer::{FormatError, SpanStringTokenizer};
