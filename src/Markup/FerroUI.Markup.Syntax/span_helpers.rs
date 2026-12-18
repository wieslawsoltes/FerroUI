//! Invariant numeric helpers shared by the parsers and FerroUI.Base.
pub use ferroui_system::invariant_numbers::{
    parse_double, try_parse_byte, try_parse_double, try_parse_int, try_parse_uint, write_double, FixedF2,
    InvariantF64, NumberParseFlags, NumberParseFlags as NumberStyles,
};
