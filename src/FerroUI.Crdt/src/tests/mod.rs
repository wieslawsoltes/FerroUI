//! Unit and integration tests for `ferroui-crdt`.

mod convergence;
mod undo_presence;

#[cfg(feature = "signals")]
mod signals_tests;

#[cfg(feature = "controls")]
mod table_overlay_tests;

#[cfg(feature = "treedatagrid")]
mod treedatagrid_tests;
