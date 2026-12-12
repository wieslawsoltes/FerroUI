//! The bindings of the Fluent dock theme against the ReactiveUI models, built without the tables of
//! types (#1549, item 2).
//!
//! A crate of its own, run alone (`.github/workflows/dock.yml`): the development dependencies of
//! `ferrodock` turn on full reflection for its inspector tests, and so the tables of types, which
//! these tests must be built without.
#[cfg(test)]
mod bindings_without_type_tables_tests;
